//! Where a window is and where to put one, without nwg's `position()`, `size()`, `set_position()`, `set_size()` and
//! `scale_factor()`: in native-windows-gui 1.0.13 each takes the screen DC to read the DPI and never gives it back, so every call
//! costs a GDI object, and Windows gives a process 10,000 of them.
use std::{ptr::null_mut, sync::OnceLock};
use winapi::shared::windef::{HWND, RECT};
use winapi::um::{winbase::MulDiv, wingdi::{GetDeviceCaps, LOGPIXELSX}, winuser::*};

/// The dpi nwg counts with: the main monitor's at the start of the program.
fn dpi() -> i32 {
    static DPI: OnceLock<i32> = OnceLock::new();
    *DPI.get_or_init(|| unsafe {
        let dc = GetDC(null_mut());
        let dpi = GetDeviceCaps(dc, LOGPIXELSX);
        ReleaseDC(null_mut(), dc);
        if dpi > 0 { dpi } else { USER_DEFAULT_SCREEN_DPI }
    })
}

/// The corner of a top-level window on the screen and the size of its client area, in nwg's logical pixels: the settings
/// keep these, and the next start hands them to nwg.
pub fn bounds(h: HWND) -> ((i32, i32), (u32, u32)) {
    unsafe {
        let (mut outer, mut client): (RECT, RECT) = std::mem::zeroed();
        GetWindowRect(h, &mut outer);
        GetClientRect(h, &mut client);
        let l = |v| MulDiv(v, USER_DEFAULT_SCREEN_DPI, dpi());
        ((l(outer.left), l(outer.top)), (l(client.right) as u32, l(client.bottom) as u32))
    }
}

/// Puts a control at this corner of its parent, with this size, in real pixels.
pub fn place(h: HWND, (x, y): (i32, i32), (w, t): (i32, i32)) {
    unsafe { SetWindowPos(h, null_mut(), x, y, w, t, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOCOPYBITS) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use native_windows_gui as nwg;
    use std::ptr::null;
    use winapi::{shared::ntdef::HANDLE, um::processthreadsapi::GetCurrentProcess};

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetGuiResources(process: HANDLE, kind: u32) -> u32;
    }

    /// An edit box in a message-only window: never on screen.
    fn with_edit(test: impl FnOnce(HWND, HWND)) {
        let class = |s: &str| super::super::wide(s);
        unsafe {
            let parent = CreateWindowExW(0, class("STATIC").as_ptr(), null(), 0, 0, 0, 300, 100, HWND_MESSAGE, null_mut(), null_mut(), null_mut());
            let edit = CreateWindowExW(0, class("EDIT").as_ptr(), null(), WS_CHILD, 0, 0, 0, 0, parent, null_mut(), null_mut(), null_mut());
            assert!(!parent.is_null() && !edit.is_null());
            test(parent, edit);
            DestroyWindow(parent);
        }
    }

    #[test]
    fn reading_and_placing_leave_no_gdi_objects_behind() {
        // in a child: the count is of the whole process, and other tests draw at the same time
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "sys::bounds::tests::gdi_objects_child"])
            .status()
            .unwrap();
        assert!(status.success());
    }

    #[test]
    #[ignore = "run by reading_and_placing_leave_no_gdi_objects_behind"]
    fn gdi_objects_child() {
        with_edit(|parent, edit| {
            let objects = || unsafe { GetGuiResources(GetCurrentProcess(), 0 /* GR_GDIOBJECTS */) };
            let round = |i| {
                place(edit, (10, 7), (200 + i % 2, 20));
                bounds(parent);
            };
            round(0); // what Windows makes once
            let before = objects();
            (1..=100).for_each(round);
            let after = objects();
            assert!(after < before + 10, "{before} -> {after}");
        });
    }

    #[test]
    fn sizes_are_the_ones_nwg_reads() {
        with_edit(|_, edit| {
            let mut theirs = nwg::TextInput::default();
            theirs.handle = nwg::ControlHandle::Hwnd(edit);
            for size in [(241, 21), (300, 33)] {
                place(edit, (13, 7), size);
                assert_eq!(bounds(edit).1, theirs.size());
            }
        });
    }
}
