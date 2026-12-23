//! Layered surfaces with per-pixel alpha and soft round corners, painted on a plain fill.
//!
//! They were the Liquid Glass of the Oxid style. YRust has neither the style nor its GPU renderer; what is left is what
//! the shared painting code calls: the plain surface, its frame, the fast fills and the trace.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::null_mut;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// What a surface is made of.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Mat {
    /// The dock: clear enough to see the wallpaper through.
    Bar,
    /// Start, menus and panels: thicker, so text over busy windows stays legible.
    Panel,
    /// Small labels over the dock: a plain fill, no glass (they come and go with the pointer).
    Label,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Key {
    w: i32,
    h: i32,
    radius: i32,
    mat: u8,
    light: bool,
}

/// What a surface remembers between frames.
#[derive(Default)]
struct Cache {
    /// A frame of this window is on screen.
    shown: bool,
    /// The finished surface: what it was made from, its pixels (premultiplied BGRA, corners cut) and, per row,
    /// where the fully solid pixels start and end.
    key: Key,
    baked: Vec<u32>,
    spans: Vec<(i32, i32)>,
    /// A surface that stays (the dock) goes over to new glass in a moment (see fade.rs). `last`: the frame painted
    /// last, kept only for a surface `present` shows; `was`: the glass that frame was painted over, kept from when
    /// the glass is made anew until the next frame; `fade`: the way under way.
    live: bool,
    last: Vec<u32>,
    was: Vec<u32>,
    fade: Option<Fade>,
}

/// A frame on its way to `Cache::last`: where it comes from, since when, and a picture of its own to show the steps
/// with (a paint's picture is gone when the paint is over).
struct Fade {
    from: Vec<u32>,
    t0: std::time::Instant,
    ms: u32,
    w: i32,
    h: i32,
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
}

impl Fade {
    fn k(&self) -> u32 {
        crate::fade::part(self.t0.elapsed().as_millis().min(60_000) as u32, self.ms)
    }
}

impl Drop for Fade {
    fn drop(&mut self) {
        unsafe {
            if !self.old.is_null() {
                SelectObject(self.dc, self.old);
            }
            DeleteDC(self.dc);
            DeleteObject(self.bmp);
        }
    }
}

const FADE_TIMER: usize = 0x4C51; // on the surface's own window, with a procedure of its own
const FADE_STEP_MS: u32 = 30;

/// A step of the way of `hwnd`'s frame to its new glass: the two kept frames mixed and shown, nothing painted.
unsafe extern "system" fn fade_step(hwnd: HWND, _msg: u32, id: usize, _time: u32) {
    let leans = TILT.with_borrow(|t| t.hwnd == hwnd as isize && t.k > 0.0);
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut wr);
    let step = CACHE.with_borrow_mut(|c| {
        let e = c.get_mut(&(hwnd as isize))?;
        let f = e.fade.as_ref()?;
        // Animation effects turned off mid-fade: jump to the final frame instead of
        // freezing on the half-blended one. `mix(.., 256)` writes exactly `e.last`,
        // which the tail below presents once before ending the way.
        let k = if winrust_common::motion::enabled() { f.k() } else { 256 };
        // lying down, or of another size by now (its next paint shows it as it is): the way ends here
        if leans || (f.w, f.h) != (wr.right - wr.left, wr.bottom - wr.top) || e.last.len() != f.from.len() {
            e.fade = None;
            return None;
        }
        crate::fade::mix(&f.from, &e.last, std::slice::from_raw_parts_mut(f.bits, f.from.len()), k);
        Some((f.dc, f.w, f.h, k >= 256))
    });
    let Some((dc, w, h, done)) = step else {
        KillTimer(hwnd, id);
        return;
    };
    let (size, src) = (SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    UpdateLayeredWindow(hwnd, null_mut(), std::ptr::null(), &size, dc, &src, 0, &blend, ULW_ALPHA);
    if done {
        KillTimer(hwnd, id);
        CACHE.with_borrow_mut(|c| {
            if let Some(e) = c.get_mut(&(hwnd as isize)) {
                e.fade = None;
            }
        });
    }
}

/// The frame `present` is about to show, on its way: when the glass under it was made anew the way starts (and the
/// frame on screen is put into `frame`, to be shown once more); painted again on the way, it is shown as far as the
/// way is. Returns whether a way is under way.
unsafe fn fade_frame(hwnd: HWND, frame: &mut [u32], w: i32, h: i32, lean: bool) -> bool {
    fade_frame_with(hwnd, frame, w, h, lean, winrust_common::motion::enabled())
}

unsafe fn fade_frame_with(hwnd: HWND, frame: &mut [u32], w: i32, h: i32, lean: bool, animate: bool) -> bool {
    let look = winrust_common::style::glass_cfg().look;
    CACHE.with_borrow_mut(|c| {
        let Some(e) = c.get_mut(&(hwnd as isize)) else { return false };
        if !e.live {
            return false;
        }
        if !animate {
            e.was.clear();
            if e.fade.take().is_some() {
                KillTimer(hwnd, FADE_TIMER);
            }
            e.last.clear();
            e.last.extend_from_slice(frame);
            return false;
        }
        let was = std::mem::take(&mut e.was);
        if lean || e.last.len() != frame.len() || e.fade.as_ref().is_some_and(|f| (f.w, f.h) != (w, h)) {
            e.fade = None;
        } else if was.len() == frame.len() && e.baked.len() == frame.len() {
            // new glass under this frame: from what is on screen now
            let from = match &e.fade {
                Some(f) => {
                    let mut shown = vec![0; frame.len()];
                    crate::fade::mix(&f.from, &e.last, &mut shown, f.k());
                    crate::fade::begin(&shown, &e.last, &was, &e.baked, frame)
                }
                None => crate::fade::begin(&e.last, &e.last, &was, &e.baked, frame),
            };
            if from[..] == frame[..] {
                e.fade = None;
            } else if let Some(f) = &mut e.fade {
                (f.from, f.t0, f.ms) = (from, std::time::Instant::now(), crate::fade::length_ms(look));
            } else {
                let screen = GetDC(null_mut());
                let dc = CreateCompatibleDC(screen);
                let (bmp, bits) = crate::mac::dib(screen, w, h);
                ReleaseDC(null_mut(), screen);
                if dc.is_null() || bmp.is_null() || bits.is_null() {
                    if !bmp.is_null() {
                        DeleteObject(bmp);
                    }
                    if !dc.is_null() {
                        DeleteDC(dc);
                    }
                } else {
                    let old = SelectObject(dc, bmp);
                    e.fade = Some(Fade { from, t0: std::time::Instant::now(), ms: crate::fade::length_ms(look), w, h, dc, bmp, old, bits });
                    SetTimer(hwnd, FADE_TIMER, FADE_STEP_MS, Some(fade_step));
                }
            }
        } else if let Some(f) = &mut e.fade {
            crate::fade::carry(&mut f.from, &e.last, frame);
        }
        e.last.clear();
        e.last.extend_from_slice(frame);
        match &e.fade {
            Some(f) => {
                crate::fade::mix(&f.from, &e.last, frame, f.k());
                true
            }
            None => false,
        }
    })
}

thread_local! {
    static CACHE: RefCell<HashMap<isize, Cache>> = RefCell::new(HashMap::new());
}
/// Forgets a window that closed.
pub(crate) fn forget(hwnd: HWND) {
    CACHE.with_borrow_mut(|c| c.remove(&(hwnd as isize)));
    unsafe {
        if IsWindow(hwnd) != 0 {
            KillTimer(hwnd, FADE_TIMER);
        }
    }
}

/// Timings for tuning: set WINRUST_GLASS_TRACE to a file name and every surface and frame is written there.
fn trace(what: &str, t0: std::time::Instant, w: i32, h: i32) {
    static F: OnceLock<Option<String>> = OnceLock::new();
    if let Some(f) = F.get_or_init(|| std::env::var("WINRUST_GLASS_TRACE").ok()) {
        use std::io::Write;
        if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
            let _ = writeln!(o, "[{:>7.1}] {what} {w}x{h} {:.1} ms", since_start(), t0.elapsed().as_secs_f32() * 1000.0);
        }
    }
}

/// Milliseconds since the first trace line: where the time between two steps went.
fn since_start() -> f32 {
    static T0: OnceLock<std::time::Instant> = OnceLock::new();
    T0.get_or_init(std::time::Instant::now).elapsed().as_secs_f32() * 1000.0
}

/// A line in the trace (see `trace`).
pub(crate) fn note(what: &str) {
    static F: OnceLock<Option<String>> = OnceLock::new();
    if let Some(f) = F.get_or_init(|| std::env::var("WINRUST_GLASS_TRACE").ok()) {
        use std::io::Write;
        if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
            let _ = writeln!(o, "[{:>7.1}] {what}", since_start());
        }
    }
}

/// The plain colour of a surface without glass, 0x00RRGGBB.
fn flat(mat: Mat, light: bool) -> u32 {
    match (mat, light) {
        (Mat::Bar, true) => 0xECEEF2,
        (Mat::Bar, false) => 0x1E1E22,
        (Mat::Panel, true) => 0xF2F3F6,
        (Mat::Panel, false) => 0x1C1C1F,
        (Mat::Label, true) => 0xFBFBFC,
        (Mat::Label, false) => 0x2C2C30,
    }
}

/// Cuts the rounded corners into an opaque picture: soft edges, alpha premultiplied. Returns the solid span of each row.
fn cut(px: &mut [u32], w: i32, h: i32, radius: i32) -> Vec<(i32, i32)> {
    let r = radius.clamp(0, w.min(h) / 2);
    let mut spans = vec![(0, w); h as usize];
    if r == 0 {
        return spans;
    }
    let rf = r as f32;
    for y in 0..h {
        let cy = if y < r { rf } else if y >= h - r { h as f32 - rf } else { continue };
        let py = y as f32 + 0.5;
        let mut first = r;
        for x in 0..r {
            // the same on both sides: the left corner's pixel x mirrors to w - 1 - x
            let fx = x as f32 + 0.5;
            let d = ((fx - rf).powi(2) + (py - cy).powi(2)).sqrt() - rf;
            let a = (0.5 - d).clamp(0.0, 1.0);
            if a >= 1.0 {
                first = first.min(x);
                continue;
            }
            for i in [(y * w + x) as usize, (y * w + w - 1 - x) as usize] {
                let p = px[i];
                let k = |c: u32| ((c & 255) as f32 * a) as u32;
                px[i] = ((a * 255.0) as u32) << 24 | k(p >> 16) << 16 | k(p >> 8) << 8 | k(p);
            }
        }
        spans[y as usize] = (first, w - first);
    }
    spans
}

/// Fills the frame of a surface (`bits`: `w` x `h` BGRA pixels): the whole client area is one shape with corners of
/// `radius` px. `live`: the surface stays on screen (a dock), so a new fill fades in.
pub(crate) unsafe fn base(hwnd: HWND, bits: *mut u32, w: i32, h: i32, radius: i32, mat: Mat, live: bool) {
    if bits.is_null() || w <= 0 || h <= 0 {
        return;
    }
    let frame = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
    let light = winrust_common::style::mac_light();
    CACHE.with_borrow_mut(|c| {
        let id = hwnd as isize;
        if c.len() > 12 {
            c.retain(|&k, _| k == id || IsWindow(k as HWND) != 0);
        }
        let e = c.entry(id).or_default();
        e.live = live;
        let key = Key { w, h, radius, mat: mat as u8, light };
        if e.key != key || e.baked.len() != frame.len() {
            let t0 = std::time::Instant::now();
            let mut baked = vec![0xFF00_0000 | flat(mat, light); frame.len()];
            e.spans = cut(&mut baked, w, h, radius);
            // on screen with a fill of this size: the frame goes over to the new one (see `fade_frame`)
            let old = std::mem::replace(&mut e.baked, baked);
            if e.shown && e.was.is_empty() && old.len() == e.last.len() && old.len() == frame.len() {
                e.was = old;
            }
            e.key = key;
            trace("plain", t0, w, h);
        }
        frame.copy_from_slice(&e.baked);
    });
}

/// The alpha of a frame painted over `base` put right (see `present`, which also shows it): for a window that shows
/// its frame itself (the dock's notch, which adds its feet and fades).
pub(crate) unsafe fn finish(hwnd: HWND, bits: *mut u32, w: i32, h: i32) {
    if bits.is_null() || w <= 0 || h <= 0 {
        return;
    }
    GdiFlush();
    let frame = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
    CACHE.with_borrow_mut(|c| {
        let e = c.entry(hwnd as isize).or_default();
        if e.baked.len() == frame.len() && e.spans.len() == h as usize {
            for y in 0..h as usize {
                let (a, b) = e.spans[y];
                let row = &mut frame[y * w as usize..(y + 1) * w as usize];
                let cut = &e.baked[y * w as usize..(y + 1) * w as usize];
                row[..a as usize].copy_from_slice(&cut[..a as usize]);
                row[b as usize..].copy_from_slice(&cut[b as usize..]);
                for p in &mut row[a as usize..b as usize] {
                    *p |= 0xFF00_0000;
                }
            }
        } else {
            frame.iter_mut().for_each(|p| *p |= 0xFF00_0000);
        }
        e.shown = true;
    });
}

/// Shows the frame painted over `base`: GDI leaves alpha at 0 where it drew, so the solid part of each row is made
/// opaque again and the soft corners are put back as they were cut.
pub(crate) unsafe fn present(hwnd: HWND, dc: HDC, bits: *mut u32, w: i32, h: i32) {
    if bits.is_null() || w <= 0 || h <= 0 {
        return;
    }
    let t0 = std::time::Instant::now();
    finish(hwnd, bits, w, h);
    let frame = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
    if let Some(file) = PICTURE.get() {
        picture(file, frame, w, h);
        return; // never handed to Windows: the panel stays unseen and clicks pass through where it would be
    }
    // the dock that lies down and stands up keeps its frame, to lean it without painting again
    let lean = TILT.with_borrow_mut(|t| {
        if t.hwnd != hwnd as isize {
            return 0.0;
        }
        t.frame.clear();
        t.frame.extend_from_slice(frame);
        (t.w, t.h) = (w, h);
        t.k
    });
    fade_frame(hwnd, frame, w, h, lean > 0.0);
    if lean > 0.0 {
        show_tilted(hwnd);
        trace("present", t0, w, h);
        return;
    }
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut wr);
    let size = SIZE { cx: w, cy: h };
    let src = POINT { x: 0, y: 0 };
    let dst = POINT { x: wr.left, y: wr.top };
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    UpdateLayeredWindow(hwnd, null_mut(), &dst, &size, dc, &src, 0, &blend, ULW_ALPHA);
    trace("present", t0, w, h);
}

/// `topbar --preview <panel>` with OXID_PREVIEW_SHOT=<file.bmp>: every frame is written to that file instead of
/// being shown, and the panel does not take the keyboard, to look at a panel without one appearing.
pub(crate) static PICTURE: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// A frame as a 32-bit BMP, top row first (the alpha is the glass's own).
fn picture(file: &std::path::Path, frame: &[u32], w: i32, h: i32) {
    let bytes = frame.len() as u32 * 4;
    let mut out = Vec::with_capacity(54 + bytes as usize);
    out.extend_from_slice(b"BM");
    for v in [54 + bytes, 0, 54, 40, w as u32, (-h) as u32] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&[1, 0, 32, 0]); // one plane, 32 bits
    for v in [0u32, bytes, 2835, 2835, 0, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend(frame.iter().flat_map(|p| p.to_le_bytes()));
    let _ = std::fs::write(file, out);
}

struct Tilt {
    hwnd: isize,
    k: f32, // 0 = it stands, 1 = it lies flat
    frame: Vec<u32>,
    w: i32,
    h: i32,
}

thread_local! {
    static TILT: RefCell<Tilt> = const { RefCell::new(Tilt { hwnd: 0, k: 0.0, frame: Vec::new(), w: 0, h: 0 }) };
}

/// The dock lies down (`k` towards 1) or stands up (towards 0), turning on its lower edge. The frame on screen is
/// shown again leaning that far, without a paint; frames painted meanwhile lean as well. One window at a time.
pub(crate) unsafe fn tilt(hwnd: HWND, k: f32) {
    let on = winrust_common::motion::enabled();
    let again = TILT.with_borrow_mut(|t| {
        let k = k.clamp(0.0, 1.0);
        let changed = if on { t.hwnd == hwnd as isize && (t.k - k).abs() > 0.0005 } else { t.hwnd == hwnd as isize && t.k != k };
        if t.hwnd != hwnd as isize {
            t.frame.clear();
        }
        (t.hwnd, t.k) = (hwnd as isize, k);
        changed && !t.frame.is_empty()
    });
    if again {
        show_tilted(hwnd);
    }
}

/// The kept frame as it looks turned back on its lower edge: shorter, its far (upper) edge a little narrower, and
/// fading as it comes to lie flat. Two rows of the frame go into one where it is squeezed, so icons do not flicker.
unsafe fn show_tilted(hwnd: HWND) {
    TILT.with_borrow(|t| {
        let (w, h) = (t.w, t.h);
        if w <= 0 || h <= 0 || t.frame.len() != (w * h) as usize {
            return;
        }
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits: *mut std::ffi::c_void = null_mut();
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bmp.is_null() && !bits.is_null() {
            let old = SelectObject(dc, bmp);
            let out = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
            out.fill(0);
            // flat it is as tall as the notch that takes its place; the height goes evenly, so it moves from the start
            let hk = ((h as f32 * (1.0 - 0.62 * t.k)).round() as i32).clamp(1, h);
            let narrow = 0.06 * t.k;
            let fade = ((1.0 - crate::smooth(0.3, 1.0, t.k)) * 256.0) as u32;
            let (cx, step) = (w as f32 / 2.0, h as f32 / hk as f32);
            for oy in 0..hk {
                let far = 1.0 - (oy as f32 + 0.5) / hk as f32; // 1 at the upper edge
                let sy = ((oy as f32 * step) as i32).clamp(0, h - 1);
                let sy2 = ((oy as f32 * step + step / 2.0) as i32).clamp(0, h - 1);
                let (a, b) = (&t.frame[(sy * w) as usize..][..w as usize], &t.frame[(sy2 * w) as usize..][..w as usize]);
                let scale = 1.0 - narrow * far;
                let (x0, x1) = ((cx - cx * scale).ceil() as i32, (cx + cx * scale).floor() as i32);
                let row = &mut out[((h - hk + oy) * w) as usize..][..w as usize];
                let mut fx = cx + (x0 as f32 + 0.5 - cx) / scale;
                for o in &mut row[x0.max(0) as usize..x1.min(w) as usize] {
                    let i = (fx as i32).clamp(0, w - 1) as usize;
                    fx += 1.0 / scale;
                    let p = ((a[i] >> 1) & 0x7F7F_7F7F) + ((b[i] >> 1) & 0x7F7F_7F7F);
                    *o = ((((p & 0x00FF_00FF) * fade) >> 8) & 0x00FF_00FF) | (((p >> 8 & 0x00FF_00FF) * fade) & 0xFF00_FF00);
                }
            }
            let mut wr: RECT = std::mem::zeroed();
            GetWindowRect(hwnd, &mut wr);
            let (size, src, dst) = (SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 }, POINT { x: wr.left, y: wr.top });
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            UpdateLayeredWindow(hwnd, null_mut(), &dst, &size, dc, &src, 0, &blend, ULW_ALPHA);
            SelectObject(dc, old);
            DeleteObject(bmp);
        }
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
    });
}

/// Makes a window ready for `present`: layered (reset, so an earlier SetLayeredWindowAttributes does not block
/// UpdateLayeredWindow), without DWM's blur, border or rounding.
pub(crate) unsafe fn adopt(hwnd: HWND) {
    let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    let tagged = !GetPropW(hwnd, crate::wide("liquid").as_ptr()).is_null();
    if !tagged || ex & WS_EX_LAYERED as isize == 0 {
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as isize));
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
        SetPropW(hwnd, crate::wide("liquid").as_ptr(), 1 as _);
        CACHE.with_borrow_mut(|c| {
            if let Some(e) = c.get_mut(&(hwnd as isize)) {
                e.shown = false;
            }
        });
    }
}

/// Undoes `adopt` for the other styles.
pub(crate) unsafe fn release(hwnd: HWND) {
    if !GetPropW(hwnd, crate::wide("liquid").as_ptr()).is_null() {
        RemovePropW(hwnd, crate::wide("liquid").as_ptr());
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as isize));
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
        forget(hwnd);
    }
}

/// Times a whole frame for the trace (written when it is dropped).
pub(crate) struct Span(&'static str, std::time::Instant);

impl Span {
    pub(crate) fn new(what: &'static str) -> Span {
        Span(what, std::time::Instant::now())
    }
}

impl Drop for Span {
    fn drop(&mut self) {
        trace(self.0, self.1, 0, 0);
    }
}

// ---------- fast fills ----------
//
// GDI+ fills a rounded rectangle with its software rasteriser: a panel of twenty cards at 300 % scaling spent 50 ms a
// frame there. A glass surface paints into a DIB this program owns, so its rounded fills are written straight into
// the pixels: solid rows as runs, the four corners by distance to the arc.

thread_local! {
    static FRAME: std::cell::Cell<(isize, *mut u32, i32, i32)> = const { std::cell::Cell::new((0, null_mut(), 0, 0)) };
}

/// While it lives, fills on `dc` go straight into `bits` (`w` x `h` BGRA pixels, the DIB selected into `dc`).
pub(crate) struct Frame;

pub(crate) fn frame(dc: HDC, bits: *mut u32, w: i32, h: i32) -> Frame {
    FRAME.set((dc as isize, bits, w, h));
    Frame
}

impl Drop for Frame {
    fn drop(&mut self) {
        FRAME.set((0, null_mut(), 0, 0));
    }
}

#[inline]
fn blend(p: &mut u32, src: [f32; 3], a: f32) {
    if a >= 0.996 {
        *p = 0xFF00_0000 | (src[2] as u32) << 16 | (src[1] as u32) << 8 | src[0] as u32;
    } else if a > 0.003 {
        let d = *p;
        let m = |dc: u32, sc: f32| (dc as f32 + (sc - dc as f32) * a) as u32;
        *p = 0xFF00_0000 | m(d >> 16 & 255, src[2]) << 16 | m(d >> 8 & 255, src[1]) << 8 | m(d & 255, src[0]);
    }
}

/// Fills a rounded rectangle (corner radius `radius`) with COLORREF `c` at opacity `a`, if `dc` draws on a frame of
/// glass. Returns false when it does not: the caller then fills with GDI+.
pub(crate) unsafe fn fill(dc: HDC, x: f32, y: f32, w: f32, h: f32, radius: f32, c: u32, a: f32) -> bool {
    let (fdc, bits, fw, fh) = FRAME.get();
    if fdc != dc as isize || bits.is_null() {
        return false;
    }
    if w <= 0.0 || h <= 0.0 || a <= 0.003 {
        return true;
    }
    GdiFlush();
    let px = std::slice::from_raw_parts_mut(bits, (fw * fh) as usize);
    let (x0, y0, x1, y1) = (x, y, x + w, y + h);
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    let src = [(c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32]; // B, G, R
    let (ya, yb) = ((y0.floor() as i32).max(0), (y1.ceil() as i32).min(fh));
    let (xa, xb) = ((x0.floor() as i32).max(0), (x1.ceil() as i32).min(fw));
    if xa >= xb {
        return true;
    }
    for yy in ya..yb {
        let py = yy as f32 + 0.5;
        let cv = ((py + 0.5).min(y1) - (py - 0.5).max(y0)).clamp(0.0, 1.0) * a; // a straight edge through this row
        let dy = if py < y0 + r { y0 + r - py } else if py > y1 - r { py - (y1 - r) } else { 0.0 };
        let row = &mut px[(yy * fw) as usize..((yy + 1) * fw) as usize];
        if dy <= 0.0 || r < 0.5 {
            if cv >= 0.996 {
                row[xa as usize..xb as usize].fill(0xFF00_0000 | (src[2] as u32) << 16 | (src[1] as u32) << 8 | src[0] as u32);
            } else {
                row[xa as usize..xb as usize].iter_mut().for_each(|p| blend(p, src, cv));
            }
            continue;
        }
        // a row through the corners: by distance to the arc at both ends, a run in between
        let (la, rb) = (((x0 + r).ceil() as i32).clamp(xa, xb), ((x1 - r).floor() as i32).clamp(xa, xb));
        for xx in xa..la {
            let dx = x0 + r - (xx as f32 + 0.5);
            let cov = if dx <= 0.0 { 1.0 } else { (0.5 - ((dx * dx + dy * dy).sqrt() - r)).clamp(0.0, 1.0) };
            blend(&mut row[xx as usize], src, cov * a);
        }
        if la < rb {
            if a >= 0.996 {
                row[la as usize..rb as usize].fill(0xFF00_0000 | (src[2] as u32) << 16 | (src[1] as u32) << 8 | src[0] as u32);
            } else {
                row[la as usize..rb as usize].iter_mut().for_each(|p| blend(p, src, a));
            }
        }
        for xx in rb.max(la)..xb {
            let dx = xx as f32 + 0.5 - (x1 - r);
            let cov = if dx <= 0.0 { 1.0 } else { (0.5 - ((dx * dx + dy * dy).sqrt() - r)).clamp(0.0, 1.0) };
            blend(&mut row[xx as usize], src, cov * a);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dock's frame over new glass: shown once more as it was, then on its way, then the new frame.
    #[test]
    fn a_frame_over_new_glass_is_blended_in() {
        let hwnd = 0x7777usize as HWND; // no such window: nothing is shown, the frames are what is looked at
        let (w, h) = (4, 2);
        let (old, new) = (vec![0xFF20_2020u32; 8], vec![0xFF60_6060u32; 8]);
        CACHE.with_borrow_mut(|c| {
            let e = c.entry(hwnd as isize).or_default();
            (e.live, e.shown, e.baked, e.last, e.was) = (true, true, new.clone(), old.clone(), old.clone());
        });
        let mut frame = new.clone();
        unsafe {
            assert!(fade_frame_with(hwnd, &mut frame, w, h, false, true));
            assert_eq!(frame, old, "no jump: the way starts at what is on screen");
            // half a second later the dock is painted again (the same picture)
            let back = |ms| CACHE.with_borrow_mut(|c| {
                let f = c.get_mut(&(hwnd as isize)).unwrap().fade.as_mut().unwrap();
                f.t0 -= std::time::Duration::from_millis(ms);
            });
            back(500);
            frame.copy_from_slice(&new);
            assert!(fade_frame_with(hwnd, &mut frame, w, h, false, true));
            let grey = frame[0] & 255;
            assert!((0x38..=0x48).contains(&grey), "half way after half the time: {grey:#x}");
            back(600);
            frame.copy_from_slice(&new);
            fade_frame_with(hwnd, &mut frame, w, h, false, true);
            assert_eq!(frame, new, "there after a second");
            // the same glass again: nothing to go over to
            CACHE.with_borrow_mut(|c| {
                let e = c.get_mut(&(hwnd as isize)).unwrap();
                (e.fade, e.was) = (None, new.clone());
            });
            assert!(!fade_frame_with(hwnd, &mut frame, w, h, false, true));
            // a dock that lies down is shown as it is
            CACHE.with_borrow_mut(|c| c.get_mut(&(hwnd as isize)).unwrap().was = old.clone());
            assert!(!fade_frame_with(hwnd, &mut frame, w, h, true, true));
            assert_eq!(frame, new);
            // with Windows' animation effects off the new glass is there at once, nothing kept for a way
            CACHE.with_borrow_mut(|c| {
                let e = c.get_mut(&(hwnd as isize)).unwrap();
                (e.fade, e.was) = (None, old.clone());
            });
            frame.copy_from_slice(&new);
            assert!(!fade_frame_with(hwnd, &mut frame, w, h, false, false));
            assert_eq!(frame, new);
            assert!(CACHE.with_borrow(|c| c.get(&(hwnd as isize)).is_some_and(|e| e.fade.is_none() && e.was.is_empty())));
        }
        forget(hwnd);
    }
}
