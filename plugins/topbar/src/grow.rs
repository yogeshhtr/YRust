//! The macOS style's growing icons: the app under the pointer, and its neighbours a little, stand taller than the
//! dock. The dock's window ends at its upper edge, so while icons are grown they are drawn on a clear window of their
//! own over it, and the dock leaves them out. The cells stay where they are: what a click hits does not move.
//! Nothing runs while the pointer is elsewhere, and with Windows' animation effects off nothing grows.
use super::*;
use windows_sys::Win32::Graphics::GdiPlus::{GdipCreateBitmapFromScan0, GdipDisposeImage, GdipGetImageGraphicsContext, GpBitmap, GpImage};

/// How many times its size the icon right under the pointer gets.
pub(crate) const MOST: f32 = 1.5;
/// How far the growing reaches to each side, in cells.
const REACH: f32 = 2.4;
const GROW_MS: f32 = 120.0;
const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;
const CLASS: &str = "topbar-grow";

/// One app icon as the dock would draw it, in the dock's px.
#[derive(Clone, Copy)]
pub(crate) struct Icon {
    pub ic: HICON,
    pub cx: f32,
    pub y: f32, // its upper edge
    pub s: f32,
    pub dark: f32,
}

struct State {
    hwnd: HWND,
    icons: Vec<Icon>,
    cell: f32,
    on: bool, // the dock leaves its icons to this window
    k: f32,   // 0 = at rest .. 1 = grown
    x: f32,   // the middle of the bulge, dock px
    at: u64,
    dc: HDC,
    bmp: HBITMAP,
    bits: *mut u32,
    size: (i32, i32),
}

thread_local! {
    static ST: RefCell<State> = const { RefCell::new(State { hwnd: null_mut(), icons: Vec::new(), cell: 1.0, on: false, k: 0.0, x: 0.0, at: 0, dc: null_mut(), bmp: null_mut(), bits: null_mut(), size: (0, 0) }) };
}

/// Times its size for an icon whose middle is `d` cells from the pointer.
fn times(d: f32, most: f32) -> f32 {
    let d = d.abs();
    if d >= REACH {
        return 1.0;
    }
    let c = (std::f32::consts::FRAC_PI_2 * d / REACH).cos();
    1.0 + (most - 1.0) * c * c
}

/// The most an icon `s` px wide may grow in a cell of `cell` px without touching its neighbour.
fn most(s: f32, cell: f32) -> f32 {
    if s <= 0.0 { 1.0 } else { MOST.min(cell / s).max(1.0) }
}

/// The dock leaves its icons to this window now.
pub(crate) fn on() -> bool {
    ST.with_borrow(|s| s.on)
}

/// How far a grown icon stands over the dock's upper edge, px (0 while none is): its label goes above that.
pub(crate) fn rise() -> i32 {
    ST.with_borrow(|s| if !s.on { 0 } else { s.icons.iter().map(|i| (i.s * most(i.s, s.cell) - i.s - i.y).ceil() as i32).max().unwrap_or(0).max(0) })
}

fn allowed() -> bool {
    mac_dock() && i18n::style::glass_cfg().grow && yrust_common::motion::enabled()
}

/// Where the pointer is along the dock while icons should stand grown for it, None otherwise.
unsafe fn pointer(bar: HWND) -> Option<f32> {
    if !allowed() || fly::any_open() || thumbs::preview_of() != NONE || BUTTON_DRAG.with_borrow(|d| d.as_ref().is_some_and(|d| d.moved)) {
        return None;
    }
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    if WindowFromPoint(p) != bar {
        return None;
    }
    let mut r: RECT = zeroed();
    GetWindowRect(bar, &mut r);
    let l = bar_layout(bar);
    let x = p.x - r.left;
    let n = PRIMARY_N.get() as i32;
    let a0 = mac::apps_x0();
    (n > 1 && x >= a0 - l.bw / 2 && x < a0 + (n - 1) * l.bw + l.bw / 2).then_some(x as f32)
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_TIMER {
        step(h);
        return 0;
    }
    DefWindowProcW(h, msg, wp, lp)
}

unsafe fn window(bar: HWND) -> HWND {
    let h = ST.with_borrow(|s| s.hwnd);
    if !h.is_null() {
        return h;
    }
    let inst = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null());
    let class = wide(CLASS);
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: class.as_ptr(), ..zeroed() });
    // clicks go through it to the dock; owned by the dock, so it always stays right over it
    let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
    let h = CreateWindowExW(ex, class.as_ptr(), null(), WS_POPUP, 0, 0, 1, 1, bar, null_mut(), inst, null());
    ST.with_borrow_mut(|s| s.hwnd = h);
    h
}

/// The pointer moved on the dock or left it.
pub(crate) unsafe fn poke(bar: HWND) {
    if on() {
        yrust_common::frames::next(ST.with_borrow(|s| s.hwnd), 1);
        return;
    }
    let ready = BAR_P.get() >= 1.0 && !bar_sliding();
    let Some(x) = pointer(bar).filter(|_| ready) else { return };
    let h = window(bar);
    if h.is_null() {
        return;
    }
    ST.with_borrow_mut(|s| (s.on, s.k, s.x, s.at) = (true, 0.0, x, now_ms()));
    // the dock's next frame hands its icons over (`draw`), which shows them here before the dock shows itself without
    RedrawWindow(bar, null(), null_mut(), RDW_INVALIDATE | RDW_UPDATENOW);
    yrust_common::frames::next(h, 1);
}

/// The icons go back to the dock.
unsafe fn stop(h: HWND, bar: HWND) {
    KillTimer(h, 2);
    ST.with_borrow_mut(|s| {
        s.on = false;
        s.icons.clear();
    });
    RedrawWindow(bar, null(), null_mut(), RDW_INVALIDATE | RDW_UPDATENOW); // first there, then gone here: no gap
    ShowWindow(h, SW_HIDE);
    // the picture is not kept: a dock at rest costs nothing
    let (dc, bmp) = ST.with_borrow_mut(|s| {
        (s.bits, s.size) = (null_mut(), (0, 0));
        (std::mem::replace(&mut s.dc, null_mut()), std::mem::replace(&mut s.bmp, null_mut()))
    });
    if !dc.is_null() {
        DeleteDC(dc);
    }
    if !bmp.is_null() {
        DeleteObject(bmp);
    }
}

unsafe fn step(h: HWND) {
    if !on() {
        return;
    }
    let bar = BAR.load(Relaxed) as HWND;
    if IsWindowVisible(bar) == 0 || BAR_P.get() < 1.0 || !mac_dock() {
        stop(h, bar);
        return;
    }
    KillTimer(h, 2);
    let at = pointer(bar);
    let now = now_ms();
    let (moved, rests, done) = ST.with_borrow_mut(|s| {
        let dt = now.saturating_sub(s.at).min(50) as f32;
        s.at = now;
        let (k, x) = (s.k, s.x);
        let way = if at.is_some() { dt } else { -dt };
        s.k = (s.k + way / GROW_MS).clamp(0.0, 1.0);
        if let Some(to) = at {
            s.x += (to - s.x) * (1.0 - (-dt / 30.0).exp());
            if (to - s.x).abs() < 0.3 {
                s.x = to;
            }
        }
        (s.k != k || s.x != x, at == Some(s.x) && s.k >= 1.0, at.is_none() && s.k <= 0.0)
    });
    if done {
        stop(h, bar);
        return;
    }
    if moved {
        render(bar);
    }
    if rests {
        SetTimer(h, 2, 120, None); // the pointer rests on the dock: only a look whether a menu or a preview opened
    } else {
        yrust_common::frames::next(h, 1);
    }
}

/// The dock's icons for this frame, `cell` px apart; the dock does not draw them itself.
pub(crate) unsafe fn draw(bar: HWND, icons: Vec<Icon>, cell: i32) {
    ST.with_borrow_mut(|s| (s.icons, s.cell) = (icons, cell as f32));
    render(bar);
}

unsafe fn render(bar: HWND) {
    let mut r: RECT = zeroed();
    GetWindowRect(bar, &mut r);
    let shown = ST.with_borrow_mut(|s| {
        let widest = s.icons.iter().fold(0.0f32, |m, i| m.max(i.s));
        let (Some(first), Some(last)) = (s.icons.first(), s.icons.last()) else { return false };
        let (left, right) = ((first.cx - widest).floor() as i32, (last.cx + widest).ceil() as i32);
        let over = (widest * (MOST - 1.0)).ceil() as i32 + sc(8); // room above the dock, a hop included
        let (w, h) = (right - left, r.bottom - r.top + over);
        if s.dc.is_null() || s.size != (w, h) {
            let screen = GetDC(null_mut());
            if s.dc.is_null() {
                s.dc = CreateCompatibleDC(screen);
            }
            let (bmp, bits) = mac::dib(screen, w, h);
            ReleaseDC(null_mut(), screen);
            if s.dc.is_null() || bmp.is_null() || bits.is_null() {
                if !bmp.is_null() {
                    DeleteObject(bmp);
                }
                return false;
            }
            SelectObject(s.dc, bmp);
            if !s.bmp.is_null() {
                DeleteObject(s.bmp);
            }
            (s.bmp, s.bits, s.size) = (bmp, bits, (w, h));
        }
        std::slice::from_raw_parts_mut(s.bits, (w * h) as usize).fill(0);
        // GDI+ straight on the pixels: through a device context it would leave no alpha
        let mut b: *mut GpBitmap = null_mut();
        if GdipCreateBitmapFromScan0(w, h, w * 4, PIXEL_FORMAT_32BPP_PARGB, s.bits as *const u8, &mut b) != 0 || b.is_null() {
            return false;
        }
        let mut g = null_mut();
        if GdipGetImageGraphicsContext(b as *mut GpImage, &mut g) == 0 && !g.is_null() {
            mac::smooth_canvas(g);
            let k = ease(s.k);
            for i in &s.icons {
                let size = i.s * (1.0 + (times((i.cx - s.x) / s.cell.max(1.0), most(i.s, s.cell)) - 1.0) * k);
                // it stands on the line it stood on
                mac::draw_icon_on(g, i.ic, i.cx - size / 2.0 - left as f32, i.y + i.s - size + over as f32, size, i.dark);
            }
            GdipDeleteGraphics(g);
        }
        GdipDisposeImage(b as *mut GpImage);
        let (dst, size, src) = (POINT { x: r.left + left, y: r.top - over }, SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        UpdateLayeredWindow(s.hwnd, null_mut(), &dst, &size, s.dc, &src, 0, &blend, ULW_ALPHA) != 0
    });
    let h = ST.with_borrow(|s| s.hwnd);
    if shown && IsWindowVisible(h) == 0 {
        ShowWindow(h, SW_SHOWNOACTIVATE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grows_most_under_the_pointer_and_not_far_away() {
        assert_eq!(times(0.0, 1.5), 1.5);
        assert_eq!(times(REACH, 1.5), 1.0);
        assert_eq!(times(-9.0, 1.5), 1.0);
        assert!(times(1.0, 1.5) < times(0.5, 1.5) && times(1.0, 1.5) > times(2.0, 1.5));
        assert_eq!(times(-1.0, 1.5), times(1.0, 1.5));
    }

    #[test]
    fn neighbours_never_touch() {
        for (s, cell) in [(24.0, 42.0), (32.0, 50.0), (38.0, 56.0), (44.0, 62.0), (30.0, 34.0), (12.0, 12.0)] {
            let m = most(s, cell);
            for at in 0..=20 {
                let d = at as f32 / 20.0; // the pointer on its way from one icon to the next
                assert!(s * (times(d, m) + times(1.0 - d, m)) / 2.0 <= cell + 0.01, "{s} px in {cell}, {d}");
            }
        }
    }

    #[test]
    fn at_rest_nothing_stands_over_the_dock() {
        assert!(!on());
        assert_eq!(rise(), 0);
    }
}
