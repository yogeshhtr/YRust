//! Shared DirectWrite + Direct2D text rendering onto GDI device contexts.
//!
//! Callers keep their existing `HFONT` selection (`SelectObject(dc, f)`); `draw_text`,
//! `draw_text_clipped`, and `measure_text` read the active `LOGFONTW` from `dc`, render via
//! Direct2D + `IDWriteFactory`, and fall back cleanly to GDI `DrawTextW` if
//! Direct2D/DirectWrite is unavailable or fails.
//!
//! The text is drawn by the processor into a bitmap in memory that holds a copy of what is behind it, and copied back.
//! `ID2D1DCRenderTarget` does the same through the display driver: 30 to 55 ms for every label on a laptop with an AMD and
//! an NVIDIA card (measured, with nothing drawn too), which froze the bar for over half a second per repaint. This is 0.1 ms.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;
use std::sync::OnceLock;

use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
    D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1Factory, ID2D1RenderTarget,
    ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_FAR,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    GUID_WICPixelFormat32bppBGR, GUID_WICPixelFormat32bppPBGRA, IWICBitmap, IWICImagingFactory,
    WICBitmapCacheOnLoad, WICBitmapLockRead, WICBitmapLockWrite, WICRect,
};
use windows::core::{Interface, PCWSTR, w};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DT_CALCRECT, DeleteDC,
    DeleteObject, DrawTextW, GdiFlush, GetClipBox, GetCurrentObject, GetObjectW, HBITMAP, HDC, HGDIOBJ, IntersectRect,
    LOGFONTW, OBJ_FONT, SRCCOPY, SelectObject, SetTextColor,
};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};

const MAX_CACHED_FORMATS: usize = 128;

// Win32 DT_* bit values used for flag parsing (kept as constants so pure tests stay platform-neutral).
const FLAG_CENTER: u32 = 0x0001;
const FLAG_RIGHT: u32 = 0x0002;
const FLAG_VCENTER: u32 = 0x0004;
const FLAG_BOTTOM: u32 = 0x0008;
const FLAG_WORDBREAK: u32 = 0x0010;
const FLAG_SINGLELINE: u32 = 0x0020;
const FLAG_NOCLIP: u32 = 0x0100;
const FLAG_END_ELLIPSIS: u32 = 0x8000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ParsedFlags {
    pub(crate) h_align: u8,
    pub(crate) v_align: u8,
    pub(crate) word_break: bool,
    pub(crate) ellipsis: bool,
    pub(crate) no_clip: bool,
}

pub(crate) fn parse_flags(flags: u32) -> ParsedFlags {
    let h_align = match flags & (FLAG_CENTER | FLAG_RIGHT) {
        FLAG_CENTER => 1,
        FLAG_RIGHT => 2,
        _ => 0,
    };
    let single = flags & FLAG_SINGLELINE != 0;
    // Matches GDI DrawTextW: DT_VCENTER and DT_BOTTOM apply only with DT_SINGLELINE.
    let v_align = if single {
        match flags & (FLAG_VCENTER | FLAG_BOTTOM) {
            FLAG_VCENTER => 1,
            FLAG_BOTTOM => 2,
            _ => 0,
        }
    } else {
        0
    };
    let word_break = !single && (flags & FLAG_WORDBREAK != 0);
    ParsedFlags {
        h_align,
        v_align,
        word_break,
        ellipsis: flags & FLAG_END_ELLIPSIS != 0,
        no_clip: flags & FLAG_NOCLIP != 0,
    }
}

/// Maps `Segoe UI Variable` to its Display optical sub-family at large sizes (`>= 24` px).
pub fn optical_face(face: &str, px: i32) -> &str {
    if px >= 24 && (face == "Segoe UI Variable Text" || face == "Segoe UI Variable") {
        "Segoe UI Variable Display"
    } else {
        face
    }
}

/// Converts a Win32 `COLORREF` (`0x00BBGGRR`) to normalized `(r, g, b)` channels.
pub(crate) fn colorref_to_rgb(color: u32) -> (f32, f32, f32) {
    (
        (color & 0xFF) as f32 / 255.0,
        ((color >> 8) & 0xFF) as f32 / 255.0,
        ((color >> 16) & 0xFF) as f32 / 255.0,
    )
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct FontSpec {
    face: String,
    px: i32,
    weight: i32,
    italic: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct FormatKey {
    spec: FontSpec,
    h_align: u8,
    v_align: u8,
    word_break: bool,
    ellipsis: bool,
}

/// A canvas side: whole steps, so that a slightly longer text finds room in the canvas of the last one.
fn canvas_side(need: i32, step: i32) -> i32 {
    (need.max(1) + step - 1) / step * step
}

impl FormatKey {
    fn new(spec: FontSpec, flags: ParsedFlags) -> Self {
        let face = optical_face(&spec.face, spec.px).to_string();
        Self {
            spec: FontSpec { face, ..spec },
            h_align: flags.h_align,
            v_align: flags.v_align,
            word_break: flags.word_break,
            ellipsis: flags.ellipsis,
        }
    }
}

fn dwrite_dlls_present() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| {
        let has = |dll: &str| {
            let w: Vec<u16> = dll.encode_utf16().chain([0]).collect();
            !unsafe { LoadLibraryExW(w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_null()
        };
        has("d2d1.dll") && has("dwrite.dll")
    })
}

/// The factory of bitmaps in memory. Not through `CoCreateInstance`: a thread that draws text need not have started COM.
unsafe fn imaging() -> Option<IWICImagingFactory> {
    const SDK_VERSION: u32 = 0x0236;
    type Create = unsafe extern "system" fn(u32, *mut *mut c_void) -> i32;
    let dll: Vec<u16> = "windowscodecs.dll".encode_utf16().chain([0]).collect();
    unsafe {
        let module = LoadLibraryExW(dll.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if module.is_null() {
            return None;
        }
        let create = std::mem::transmute::<unsafe extern "system" fn() -> isize, Create>(GetProcAddress(module, c"WICCreateImagingFactory_Proxy".as_ptr().cast())?);
        let mut p = null_mut();
        (create(SDK_VERSION, &mut p) >= 0 && !p.is_null()).then(|| IWICImagingFactory::from_raw(p))
    }
}

/// A bitmap in memory that Direct2D draws text on, and a GDI bitmap of the same size to carry pixels from and to a DC.
struct Canvas {
    bmp: IWICBitmap,
    rt: ID2D1RenderTarget,
    brush: ID2D1SolidColorBrush,
    dc: HDC,
    dib: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    w: i32,
    h: i32,
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.dib);
            DeleteDC(self.dc);
        }
    }
}

impl Canvas {
    unsafe fn new(factory: &ID2D1Factory, wic: &IWICImagingFactory, w: i32, h: i32, premul: bool) -> Option<Canvas> {
        let (format, alpha_mode, antialias) = if premul {
            (GUID_WICPixelFormat32bppPBGRA, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE)
        } else {
            (GUID_WICPixelFormat32bppBGR, D2D1_ALPHA_MODE_IGNORE, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE)
        };
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: alpha_mode },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        unsafe {
            let bmp = wic.CreateBitmap(w as u32, h as u32, &format, WICBitmapCacheOnLoad).ok()?;
            let rt = factory.CreateWicBitmapRenderTarget(&bmp, &props).ok()?;
            rt.SetTextAntialiasMode(antialias);
            let brush = rt.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None).ok()?;
            let mut bmi: BITMAPINFO = zeroed();
            bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            (bmi.bmiHeader.biWidth, bmi.bmiHeader.biHeight) = (w, -h);
            (bmi.bmiHeader.biPlanes, bmi.bmiHeader.biBitCount) = (1, 32);
            let mut bits = null_mut();
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let dib = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if dib.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, dib);
            Some(Canvas { bmp, rt, brush, dc, dib, old, bits: bits.cast(), w, h })
        }
    }

    /// Calls `f` with every row of the top left `w` x `h` pixels: the row in Direct2D's bitmap and the one in GDI's.
    unsafe fn rows(&self, w: i32, h: i32, write: bool, f: impl Fn(&mut [u32], &mut [u32])) -> Option<()> {
        let flags = if write { WICBitmapLockWrite } else { WICBitmapLockRead };
        unsafe {
            let lock = self.bmp.Lock(&WICRect { X: 0, Y: 0, Width: w, Height: h }, flags.0 as u32).ok()?;
            let stride = lock.GetStride().ok()? as usize;
            let (mut n, mut p) = (0, null_mut());
            lock.GetDataPointer(&mut n, &mut p).ok()?;
            for y in 0..h as usize {
                let theirs = std::slice::from_raw_parts_mut(p.add(y * stride).cast::<u32>(), w as usize);
                let ours = std::slice::from_raw_parts_mut(self.bits.add(y * self.w as usize), w as usize);
                f(theirs, ours);
            }
        }
        Some(())
    }
}

struct Engine {
    factory: ID2D1Factory,
    wic: IWICImagingFactory,
    canvas: [Option<Canvas>; 2], // for opaque surfaces, for premultiplied ones
    dw: IDWriteFactory,
    formats: HashMap<FormatKey, IDWriteTextFormat>,
}

impl Engine {
    unsafe fn new() -> Option<Self> {
        if !dwrite_dlls_present() {
            return None;
        }
        unsafe {
            Some(Self {
                factory: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok()?,
                wic: imaging()?,
                canvas: [None, None],
                dw: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?,
                formats: HashMap::new(),
            })
        }
    }

    /// Draws with `f` over what `area` of `dc` shows now. `f` gets the point of `dc` that is the target's 0, 0.
    unsafe fn paint(&mut self, dc: HDC, area: RECT, premul: bool, f: impl FnOnce(&ID2D1RenderTarget, &ID2D1SolidColorBrush, (i32, i32))) -> Option<()> {
        unsafe {
            // only what can be seen: a long text in a small window need not be drawn whole
            let (mut seen, mut r): (RECT, RECT) = (zeroed(), area);
            if GetClipBox(dc, &mut seen) != 0 && IntersectRect(&mut r, &area, &seen) == 0 {
                return Some(());
            }
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let slot = &mut self.canvas[premul as usize];
            if slot.as_ref().is_none_or(|c| c.w < w || c.h < h) {
                let (cw, ch) = slot.as_ref().map_or((0, 0), |c| (c.w, c.h));
                *slot = None;
                *slot = Canvas::new(&self.factory, &self.wic, canvas_side(w.max(cw), 256), canvas_side(h.max(ch), 32), premul);
            }
            let c = slot.as_ref()?;
            if BitBlt(c.dc, 0, 0, w, h, dc, r.left, r.top, SRCCOPY) == 0 {
                return None;
            }
            GdiFlush();
            c.rows(w, h, true, |theirs, ours| theirs.copy_from_slice(ours))?;
            c.rt.BeginDraw();
            f(&c.rt, &c.brush, (r.left, r.top));
            c.rt.EndDraw(None, None).ok()?;
            // an opaque surface keeps the alpha it had, as with GDI: some callers tell by it what was drawn
            c.rows(w, h, false, |theirs, ours| ours.iter_mut().zip(theirs).for_each(|(o, t)| *o = if premul { *t } else { (*o & 0xFF00_0000) | (*t & 0x00FF_FFFF) }))?;
            (BitBlt(dc, r.left, r.top, w, h, c.dc, 0, 0, SRCCOPY) != 0).then_some(())
        }
    }

    unsafe fn format(&mut self, key: FormatKey) -> Option<&IDWriteTextFormat> {
        if self.formats.contains_key(&key) {
            return self.formats.get(&key);
        }
        if self.formats.len() >= MAX_CACHED_FORMATS {
            self.formats.clear();
        }
        let face_w: Vec<u16> = key.spec.face.encode_utf16().chain([0]).collect();
        let style = if key.spec.italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL };
        let fmt = unsafe {
            self.dw.CreateTextFormat(
                PCWSTR(face_w.as_ptr()),
                None,
                DWRITE_FONT_WEIGHT(key.spec.weight),
                style,
                DWRITE_FONT_STRETCH_NORMAL,
                key.spec.px as f32,
                w!(""),
            )
        }
        .ok()?;
        let _ = unsafe {
            fmt.SetTextAlignment(match key.h_align {
                1 => DWRITE_TEXT_ALIGNMENT_CENTER,
                2 => DWRITE_TEXT_ALIGNMENT_TRAILING,
                _ => DWRITE_TEXT_ALIGNMENT_LEADING,
            })
        };
        let _ = unsafe {
            fmt.SetParagraphAlignment(match key.v_align {
                1 => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                2 => DWRITE_PARAGRAPH_ALIGNMENT_FAR,
                _ => DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            })
        };
        let _ = unsafe {
            fmt.SetWordWrapping(if key.word_break {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            })
        };
        if key.ellipsis {
            if let Ok(sign) = unsafe { self.dw.CreateEllipsisTrimmingSign(&fmt) } {
                let trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                let _ = unsafe { fmt.SetTrimming(&trim, &sign) };
            }
        }
        Some(self.formats.entry(key).or_insert(fmt))
    }
}

/// A thread that drew text keeps its Direct2D objects when it ends. Thread-local values are dropped under the loader lock, and
/// some display drivers (AMD's) stop their own threads while the last Direct3D device goes: each waits for the other for ever.
struct Kept(Option<Engine>);

impl Drop for Kept {
    fn drop(&mut self) {
        std::mem::forget(self.0.take());
    }
}

thread_local! {
    static ENGINE: RefCell<Kept> = const { RefCell::new(Kept(None)) };
    static PREMULTIPLIED: Cell<bool> = const { Cell::new(false) };
}

fn with_engine<R>(f: impl FnOnce(&mut Option<Engine>) -> R) -> R {
    ENGINE.with_borrow_mut(|kept| {
        let slot = &mut kept.0;
        if slot.is_none() {
            *slot = unsafe { Engine::new() };
        }
        f(slot)
    })
}

/// RAII guard that switches `draw_text` to premultiplied grayscale alpha for translucent surfaces.
pub struct PremultipliedGuard(bool);

impl Drop for PremultipliedGuard {
    fn drop(&mut self) {
        PREMULTIPLIED.set(self.0);
    }
}

/// Enables or disables premultiplied-alpha grayscale DirectWrite rendering on the current thread
/// until the returned guard is dropped.
pub fn premultiplied_scope(enabled: bool) -> PremultipliedGuard {
    PremultipliedGuard(PREMULTIPLIED.replace(enabled))
}

unsafe fn active_font(dc: HDC) -> Option<FontSpec> {
    let hfont = unsafe { GetCurrentObject(dc, OBJ_FONT as u32) };
    if hfont.is_null() {
        return None;
    }
    let mut lf: LOGFONTW = unsafe { zeroed() };
    let got = unsafe { GetObjectW(hfont, size_of::<LOGFONTW>() as i32, &mut lf as *mut _ as *mut c_void) };
    if got < size_of::<LOGFONTW>() as i32 {
        return None;
    }
    let end = lf.lfFaceName.iter().position(|&c| c == 0).unwrap_or(lf.lfFaceName.len());
    let face = String::from_utf16_lossy(&lf.lfFaceName[..end]);
    if face.is_empty() {
        return None;
    }
    let px = lf.lfHeight.unsigned_abs() as i32;
    let px = if px == 0 { 13 } else { px };
    let weight = if lf.lfWeight <= 0 { 400 } else { lf.lfWeight.clamp(1, 999) };
    Some(FontSpec { face, px, weight, italic: lf.lfItalic != 0 })
}

fn draw_options(no_clip: bool) -> D2D1_DRAW_TEXT_OPTIONS {
    let base = D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT;
    if no_clip { base } else { base | D2D1_DRAW_TEXT_OPTIONS_CLIP }
}

unsafe fn gdi_fallback(dc: HDC, text: &str, mut r: RECT, color: u32, flags: u32) {
    let w: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        SetTextColor(dc, color);
        DrawTextW(dc, w.as_ptr(), -1, &mut r, flags);
    }
}

/// Draws `text` into `r` on `dc` using the `HFONT` currently selected in `dc`, rendered with DirectWrite.
/// Falls back to GDI `DrawTextW` if Direct2D/DirectWrite is unavailable or fails.
///
/// # Safety
/// `dc` must be a valid Win32 device context for the duration of the call.
pub unsafe fn draw_text(dc: HDC, text: &str, r: RECT, color: u32, flags: u32) -> bool {
    unsafe { draw_text_clipped(dc, text, r, r, color, flags) }
}

/// Draws `text` into `r` clipped strictly to `clip` (needed when `r` extends
/// outside a scrolled input field).
///
/// # Safety
/// `dc` must be a valid Win32 device context for the duration of the call.
pub unsafe fn draw_text_clipped(
    dc: HDC,
    text: &str,
    r: RECT,
    clip: RECT,
    color: u32,
    flags: u32,
) -> bool {
    if text.is_empty() || r.right <= r.left || r.bottom <= r.top || clip.right <= clip.left || clip.bottom <= clip.top {
        return true;
    }
    let Some(spec) = (unsafe { active_font(dc) }) else {
        unsafe { gdi_fallback(dc, text, r, color, flags) };
        return false;
    };
    let parsed = parse_flags(flags);
    let key = FormatKey::new(spec, parsed);
    let premul = PREMULTIPLIED.get();
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let (cr, cg, cb) = colorref_to_rgb(color);
    let d2d_col = D2D1_COLOR_F { r: cr, g: cg, b: cb, a: 1.0 };
    let opts = draw_options(parsed.no_clip);

    let ok = with_engine(|slot| {
        let Some(eng) = slot.as_mut() else {
            return false;
        };
        let fmt = match unsafe { eng.format(key) } {
            Some(f) => f.clone(),
            None => return false,
        };
        let done = unsafe {
            eng.paint(dc, clip, premul, |rt, brush, (x, y)| {
                let dr = D2D_RECT_F { left: (r.left - x) as f32, top: (r.top - y) as f32, right: (r.right - x) as f32, bottom: (r.bottom - y) as f32 };
                brush.SetColor(&d2d_col);
                rt.DrawText(&utf16, &fmt, &dr, brush, opts, DWRITE_MEASURING_MODE_NATURAL);
            })
        };
        if done.is_none() {
            *slot = None; // made again for the next text
        }
        done.is_some()
    });

    if !ok {
        unsafe { gdi_fallback(dc, text, r, color, flags) };
    }
    ok
}

/// Draws a batch of strings in a single pass (e.g. emoji grids).
/// Each item is `(text, rect, px, colorref)`.
///
/// # Safety
/// `dc` must be a valid Win32 device context for the duration of the call.
pub unsafe fn draw_text_batch(
    dc: HDC,
    bounds: RECT,
    face: &str,
    weight: i32,
    flags: u32,
    draws: &[(&str, RECT, i32, u32)],
) -> bool {
    if draws.is_empty() {
        return true;
    }
    let parsed = parse_flags(flags);
    let opts = draw_options(parsed.no_clip);

    with_engine(|slot| {
        let Some(eng) = slot.as_mut() else {
            return false;
        };
        let mut fmts: Vec<IDWriteTextFormat> = Vec::with_capacity(draws.len());
        for &(_, _, px, _) in draws {
            let spec = FontSpec { face: face.to_string(), px: px.max(1), weight, italic: false };
            match unsafe { eng.format(FormatKey::new(spec, parsed)) } {
                Some(f) => fmts.push(f.clone()),
                None => return false,
            }
        }
        let done = unsafe {
            eng.paint(dc, bounds, false, |rt, brush, (x, y)| {
                for (&(ch, r, _, col), fmt) in draws.iter().zip(fmts.iter()) {
                    let (cr, cg, cb) = colorref_to_rgb(col);
                    let utf16: Vec<u16> = ch.encode_utf16().collect();
                    let dr = D2D_RECT_F { left: (r.left - x) as f32, top: (r.top - y) as f32, right: (r.right - x) as f32, bottom: (r.bottom - y) as f32 };
                    brush.SetColor(&D2D1_COLOR_F { r: cr, g: cg, b: cb, a: 1.0 });
                    rt.DrawText(&utf16, fmt, &dr, brush, opts, DWRITE_MEASURING_MODE_NATURAL);
                }
            })
        };
        if done.is_none() {
            *slot = None;
        }
        done.is_some()
    })
}

/// Measures `text` using the `HFONT` currently selected in `dc` via DirectWrite `IDWriteTextLayout`.
/// Pass `max_w > 0` with `DT_WORDBREAK` for wrapped height measurement, or `0` for single-line width.
///
/// # Safety
/// `dc` must be a valid Win32 device context for the duration of the call.
pub unsafe fn measure_text(dc: HDC, text: &str, max_w: i32, flags: u32) -> (i32, i32) {
    if text.is_empty() {
        return (0, 0);
    }
    let parsed = parse_flags(flags);
    let measured = unsafe { active_font(dc) }.and_then(|spec| {
        let key = FormatKey::new(spec, parsed);
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let mw = if max_w > 0 && parsed.word_break { max_w as f32 } else { 100_000.0 };
        with_engine(|slot| {
            let eng = slot.as_mut()?;
            let fmt = unsafe { eng.format(key) }?.clone();
            let layout = unsafe { eng.dw.CreateTextLayout(&utf16, &fmt, mw, 100_000.0) }.ok()?;
            let mut m = DWRITE_TEXT_METRICS::default();
            unsafe { layout.GetMetrics(&mut m) }.ok()?;
            Some((m.widthIncludingTrailingWhitespace.ceil() as i32, m.height.ceil() as i32))
        })
    });

    if let Some(sz) = measured {
        return sz;
    }

    // GDI fallback when DirectWrite is unavailable.
    let w: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let mut r = RECT { left: 0, top: 0, right: max_w.max(0), bottom: 0 };
    unsafe { DrawTextW(dc, w.as_ptr(), -1, &mut r, flags | DT_CALCRECT) };
    (r.right, r.bottom)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Graphics::Gdi::CreateFontW;

    /// A 200 x 40 surface with one colour, text drawn on it by `f`, its pixels before and after.
    fn drawn(fill: u32, f: impl FnOnce(HDC)) -> Vec<u32> {
        unsafe {
            let mut bmi: BITMAPINFO = zeroed();
            bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            (bmi.bmiHeader.biWidth, bmi.bmiHeader.biHeight, bmi.bmiHeader.biPlanes, bmi.bmiHeader.biBitCount) = (200, -40, 1, 32);
            let mut bits = null_mut();
            let dc = CreateCompatibleDC(null_mut());
            let dib = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let old = SelectObject(dc, dib);
            let face: Vec<u16> = "Segoe UI".encode_utf16().chain([0]).collect();
            let font = CreateFontW(-15, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
            let old_font = SelectObject(dc, font);
            let px = std::slice::from_raw_parts_mut(bits.cast::<u32>(), 200 * 40);
            px.fill(fill);
            f(dc);
            GdiFlush();
            let out = px.to_vec();
            SelectObject(dc, old_font);
            DeleteObject(font);
            SelectObject(dc, old);
            DeleteObject(dib);
            DeleteDC(dc);
            out
        }
    }

    const BOX: RECT = RECT { left: 20, top: 5, right: 120, bottom: 35 };

    fn inside(i: usize) -> bool {
        (20..120).contains(&(i % 200)) && (5..35).contains(&(i / 200))
    }

    #[test]
    fn text_is_drawn_in_its_box_and_keeps_the_alpha_of_an_opaque_surface() {
        // a thread that never started COM, as most of ours
        std::thread::spawn(|| {
            let px = drawn(0x0010_2030, |dc| assert!(unsafe { draw_text(dc, "YRust 12:45", BOX, 0x00FF_FFFF, FLAG_SINGLELINE | FLAG_VCENTER) }));
            assert!(px.iter().enumerate().filter(|(i, p)| inside(*i) && **p != 0x0010_2030).count() > 50);
            assert!(px.iter().enumerate().all(|(i, p)| inside(i) || *p == 0x0010_2030));
            assert!(px.iter().all(|p| p >> 24 == 0));
        })
        .join()
        .unwrap();
    }

    #[test]
    fn text_on_a_translucent_surface_brings_its_own_alpha() {
        let px = drawn(0, |dc| {
            let _pm = premultiplied_scope(true);
            assert!(unsafe { draw_text(dc, "YRust", BOX, 0x00FF_FFFF, FLAG_SINGLELINE) });
        });
        assert!(px.iter().any(|p| p >> 24 > 200));
        assert!(px.iter().all(|p| (p & 255) <= p >> 24)); // premultiplied
    }

    #[test]
    fn a_text_reaching_over_the_surface_is_cut() {
        let wide = RECT { left: -50, top: -10, right: 900, bottom: 400 };
        let px = drawn(0, |dc| assert!(unsafe { draw_text(dc, "a long text ".repeat(30).as_str(), wide, 0x00FF_FFFF, FLAG_WORDBREAK) }));
        assert!(px.iter().any(|p| *p != 0));
        assert_eq!(canvas_side(1, 256), 256);
        assert_eq!(canvas_side(257, 256), 512);
    }

    #[test]
    fn optical_face_switches_to_display_at_large_sizes() {
        assert_eq!(optical_face("Segoe UI Variable Text", 13), "Segoe UI Variable Text");
        assert_eq!(optical_face("Segoe UI Variable Text", 23), "Segoe UI Variable Text");
        assert_eq!(optical_face("Segoe UI Variable Text", 24), "Segoe UI Variable Display");
        assert_eq!(optical_face("Segoe UI Variable", 34), "Segoe UI Variable Display");
        assert_eq!(optical_face("Segoe UI", 34), "Segoe UI");
        assert_eq!(optical_face("Consolas", 28), "Consolas");
    }

    #[test]
    fn parse_flags_decodes_alignment_wrap_and_ellipsis() {
        let f = parse_flags(FLAG_CENTER | FLAG_VCENTER | FLAG_SINGLELINE | FLAG_END_ELLIPSIS);
        assert_eq!(f.h_align, 1);
        assert_eq!(f.v_align, 1);
        assert!(!f.word_break);
        assert!(f.ellipsis);
        assert!(!f.no_clip);

        let w = parse_flags(FLAG_RIGHT | FLAG_VCENTER | FLAG_WORDBREAK | FLAG_NOCLIP);
        assert_eq!(w.h_align, 2);
        assert_eq!(w.v_align, 0); // DT_VCENTER ignored without DT_SINGLELINE
        assert!(w.word_break);
        assert!(!w.ellipsis);
        assert!(w.no_clip);
    }

    #[test]
    fn singleline_overrides_wordbreak() {
        let f = parse_flags(FLAG_SINGLELINE | FLAG_WORDBREAK);
        assert!(!f.word_break);
    }

    #[test]
    fn colorref_splits_bgr_channels() {
        let (r, g, b) = colorref_to_rgb(0x00FF_8000);
        assert!(r.abs() < 1e-6);
        assert!((g - 128.0 / 255.0).abs() < 1e-6);
        assert!((b - 1.0).abs() < 1e-6);
    }
}
