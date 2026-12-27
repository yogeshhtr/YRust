//! When Explorer may end: our desktop has to be on screen and answering, a window that merely exists is not enough.
use crate::{bar_up, wide};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{FindWindowW, IsWindowVisible, SMTO_ABORTIFHUNG, SMTO_ERRORONEXIT, SendMessageTimeoutW, WM_NULL}};

/// The rust-explorer desktop: class "Progman" (so Wallpaper Engine finds it), title "rs-desktop" (explorer's is "Program Manager").
pub(crate) fn desktop_window() -> HWND {
    unsafe { FindWindowW(wide("Progman").as_ptr(), wide("rs-desktop").as_ptr()) }
}

/// Counts the looks in a row at which the bar and the same desktop window were ready.
#[derive(Default)]
pub(crate) struct Handoff {
    desktop: isize,
    stable: u8,
}

impl Handoff {
    pub(crate) fn ready(&mut self) -> bool {
        let h = desktop_window();
        let visible = !h.is_null() && bar_up() && unsafe { IsWindowVisible(h) != 0 };
        // with a limit: a stalled desktop must not hold up the watch over the bar too
        self.observe(h as isize, visible, || unsafe { SendMessageTimeoutW(h, WM_NULL, 0, 0, SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT, 250, std::ptr::null_mut()) != 0 })
    }

    fn observe(&mut self, desktop: isize, visible: bool, responds: impl FnOnce() -> bool) -> bool {
        if desktop != self.desktop {
            self.desktop = desktop;
            self.stable = 0;
        }
        self.stable = if visible && responds() { self.stable.saturating_add(1) } else { 0 };
        self.stable >= 3
    }
}

#[cfg(test)]
mod tests {
    use super::Handoff;

    #[test]
    fn a_hidden_desktop_never_counts_and_is_not_asked() {
        let mut handoff = Handoff::default();
        for _ in 0..4 {
            assert!(!handoff.observe(1, false, || panic!("hidden desktop asked")));
        }
        assert!(!handoff.observe(1, true, || true));
        assert!(!handoff.observe(1, true, || true));
        assert!(handoff.observe(1, true, || true));
    }

    #[test]
    fn a_hung_hidden_or_new_desktop_starts_the_count_again() {
        for (window, visible, responds) in [(1, true, false), (1, false, true), (2, true, true)] {
            let mut handoff = Handoff::default();
            assert!(!handoff.observe(1, true, || true));
            assert!(!handoff.observe(1, true, || true));
            assert!(!handoff.observe(window, visible, || responds));
            if window == 1 { assert!(!handoff.observe(window, true, || true)); } // a new, ready window counts at once
            assert!(!handoff.observe(window, true, || true));
            assert!(handoff.observe(window, true, || true));
        }
    }
}
