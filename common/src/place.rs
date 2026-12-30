//! Where a program puts the window it opens.
//!
//! All of them used to pass `CW_USEDEFAULT, CW_USEDEFAULT`, which is the cascade Windows does for a program that has no
//! opinion: the window lands wherever the last one would have, and a size in pixels (1280x800 for the disk and photo
//! windows) does not follow the scaling at all. On a 1280x800 screen at 125% the result hangs off both sides and its
//! title bar ends up under the taskbar. `centered` puts it in the middle of the monitor the user is on, keeps a margin
//! from the edges, and shrinks it when the size asked for is bigger than the work area.
use std::mem::size_of;

use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL},
    UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, GetDpiForSystem, GetDpiForWindow, MDT_EFFECTIVE_DPI, SetProcessDpiAwarenessContext},
    UI::WindowsAndMessaging::{GetCursorPos, SetProcessDPIAware, GetWindowRect, IsWindowVisible, IsZoomed, SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER},
};

/// A rectangle for `CreateWindowExW`: the size after fitting, and the place that centres it.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Place {
    /// `(x, y, width, height)`, the order `CreateWindowExW` wants them in.
    pub fn rect(self) -> (i32, i32, i32, i32) {
        (self.x, self.y, self.w, self.h)
    }
}

/// The program draws at the scaling of the monitor its window is on, instead of Windows stretching it on the others.
/// Call before the first window; the window then follows WM_DPICHANGED. No effect where the manifest says the same.
pub fn per_monitor() {
    unsafe {
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
            SetProcessDPIAware();
        }
    }
}

/// The DPI of the monitor `centered` puts a new window on: the one under the pointer.
pub fn pointer_dpi() -> i32 {
    unsafe {
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        let (mut x, mut y) = (0u32, 0u32);
        if GetDpiForMonitor(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut x, &mut y) >= 0 && x != 0 {
            x as i32
        } else {
            system_dpi()
        }
    }
}

/// The DPI `hwnd` is drawn at.
pub fn window_dpi(hwnd: HWND) -> i32 {
    match unsafe { GetDpiForWindow(hwnd) } {
        0 => system_dpi(),
        d => d as i32,
    }
}

/// The main monitor's DPI.
pub fn system_dpi() -> i32 {
    unsafe { GetDpiForSystem() as i32 }
}

/// The work area of the monitor under the pointer: a window is usually asked for from where the user clicked, and before
/// there is a window there is nothing better to ask.
fn work_area() -> Option<(i32, i32, i32, i32)> {
    unsafe {
        let mut p = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut p) == 0 {
            return None;
        }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
            return None;
        }
        let r = mi.rcWork;
        Some((r.left, r.top, r.right - r.left, r.bottom - r.top))
    }
}

/// `w` x `h` centred on that work area, a margin from every edge; asked for more than fits, the window is made as large
/// as the margin allows instead of hanging off the screen.
pub fn centered(w: i32, h: i32) -> Place {
    let Some((left, top, aw, ah)) = work_area() else {
        return Place { x: 0, y: 0, w, h }; // no work area to speak of: leave it to Windows
    };
    let m = (aw.min(ah) / 24).max(24); // about 4% of the shorter side
    let max_w = (aw - 2 * m).max(aw / 2);
    let max_h = (ah - 2 * m).max(ah / 2);
    let w = w.clamp(1, max_w);
    let h = h.clamp(1, max_h);
    Place { x: left + (aw - w) / 2, y: top + (ah - h) / 2, w, h }
}

/// Computes the `(x, y)` to center a dialog inside `work` when it is off-screen (or when `always_center` is true).
/// Returns `None` if the window is invalid, maximized-like (wider and taller than `work`; either one without `always_center`), or already completely inside `work`
/// with `always_center == false`. Works for any resolution, DPI scale, taskbar edge, and negative multi-monitor coordinates.
pub fn keep_on_screen_pos(win: (i32, i32, i32, i32), work: (i32, i32, i32, i32), always_center: bool) -> Option<(i32, i32)> {
    let (wl, wt, wr, wb) = win;
    let (ww, wh) = (wr - wl, wb - wt);
    let (al, at, ar, ab) = work;
    let (aw, ah) = (ar - al, ab - at);
    if ww <= 0 || wh <= 0 || aw <= 0 || ah <= 0 {
        return None;
    }
    // larger than the work area one way only: `always_center` lines it up with the start of that side, so its title and
    // top stay on screen. Larger both ways is a maximized or fullscreen window.
    if (ww > aw || wh > ah) && !(always_center && (ww <= aw || wh <= ah)) {
        return None;
    }
    let inside = wl >= al && wt >= at && wr <= ar && wb <= ab;
    if inside && !always_center {
        return None;
    }
    let x = al + ((aw - ww) / 2).max(0);
    let y = at + ((ah - wh) / 2).max(0);
    ((x, y) != (wl, wt)).then_some((x, y))
}

fn work_rect_of(mon: windows_sys::Win32::Graphics::Gdi::HMONITOR) -> Option<(i32, i32, i32, i32)> {
    if mon.is_null() {
        return None;
    }
    unsafe {
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) == 0 {
            return None;
        }
        let r = mi.rcWork;
        Some((r.left, r.top, r.right, r.bottom))
    }
}

/// Moves a visible, non-maximized window back to the center of a monitor's work area when it lands outside (or always when
/// `always_center` is true). If the window does not intersect any monitor at all, the monitor under the cursor is used so
/// dialogs never remain stranded off-screen on single- or multi-monitor setups (including 3+ displays and negative coordinates).
pub fn reposition_dialog(hwnd: HWND, always_center: bool) -> bool {
    unsafe {
        if hwnd.is_null() || IsWindowVisible(hwnd) == 0 || IsZoomed(hwnd) != 0 {
            return false;
        }
        let mut r: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut r) == 0 {
            return false;
        }
        let on_any = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
        let mon = if !on_any.is_null() {
            on_any
        } else {
            let mut p = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut p) != 0 {
                MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST)
            } else {
                MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)
            }
        };
        let Some(work) = work_rect_of(mon) else { return false };
        let Some((x, y)) = keep_on_screen_pos((r.left, r.top, r.right, r.bottom), work, always_center) else {
            return false;
        };
        SetWindowPos(hwnd, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) != 0
    }
}

/// Keeps a dialog that has just opened centred until it has settled: Windows' "Open with" shows itself small, then grows to its
/// real size and moves, so centring it once left it hanging over a corner. Ends when the user takes hold of it. Call it on a thread.
pub fn settle_dialog(hwnd: HWND) {
    use windows_sys::Win32::UI::{Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON}, WindowsAndMessaging::IsWindow};
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if unsafe { IsWindow(hwnd) == 0 || GetAsyncKeyState(VK_LBUTTON as i32) < 0 } {
            return;
        }
        reposition_dialog(hwnd, true);
    }
}

#[cfg(test)]
mod tests {
    use super::{keep_on_screen_pos, Place};

    #[test]
    fn rect_keeps_the_order_of_create_window() {
        let p = Place { x: 1, y: 2, w: 3, h: 4 };
        assert_eq!(p.rect(), (1, 2, 3, 4));
    }

    #[test]
    fn keep_on_screen_centers_offscreen_and_clipped_dialogs_across_monitors() {
        let primary = (0, 0, 1920, 1038);
        let left_neg = (-1920, 0, 0, 1040);
        let third_4k = (3840, 0, 7680, 2110);

        // Already completely inside: untouched when always_center is false
        assert_eq!(keep_on_screen_pos((100, 100, 600, 500), primary, false), None);
        // Same dialog, force-centered
        assert_eq!(keep_on_screen_pos((100, 100, 600, 500), primary, true), Some((710, 319)));
        // Partially clipped right edge on primary monitor -> centered inside primary
        assert_eq!(keep_on_screen_pos((1700, 100, 2200, 500), primary, false), Some((710, 319)));
        // Completely off-screen at negative coordinates -> centered on primary
        assert_eq!(keep_on_screen_pos((-5000, -5000, -4500, -4600), primary, false), Some((710, 319)));
        // Negative-coordinate left monitor (3+ monitor layout) -> centered inside that monitor
        assert_eq!(keep_on_screen_pos((-2100, 200, -1600, 600), left_neg, false), Some((-1210, 320)));
        // 4K third monitor -> centered dynamically without hardcoded bounds
        assert_eq!(keep_on_screen_pos((3700, 100, 4200, 500), third_4k, false), Some((5510, 855)));
        // Maximized-like window bigger than work area -> untouched
        assert_eq!(keep_on_screen_pos((0, 0, 1920, 1080), primary, false), None);
        // Taller than the work area only (a small screen at 150%): in the middle, its top on screen
        assert_eq!(keep_on_screen_pos((1500, 400, 2100, 1500), primary, true), Some((660, 0)));
        assert_eq!(keep_on_screen_pos((660, 0, 1260, 1100), primary, true), None); // already there
        assert_eq!(keep_on_screen_pos((-8, -8, 968, 1046), primary, false), None); // a snapped window with its invisible borders
        // Zero-size dummy window -> untouched
        assert_eq!(keep_on_screen_pos((0, 0, 0, 0), primary, true), None);
    }
}
