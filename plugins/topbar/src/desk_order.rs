//! topbar: Alt+Tab after Win+D. Windows minimizes the windows one after another, so their z-order afterwards says nothing
//! about which one was used last. The order from before is kept until the windows come back.

use super::*;
use std::sync::atomic::AtomicUsize;

static TOGGLING: AtomicUsize = AtomicUsize::new(0); // Win+D is still at work

thread_local! {
    static SAVED: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
}

/// Win+D: notes the order of the windows, then toggles the desktop on a worker.
pub(super) unsafe fn show_desktop() {
    let mut v: Vec<HWND> = Vec::new();
    EnumWindows(Some(collect), &mut v as *mut _ as LPARAM);
    if v.iter().any(|&w| IsIconic(w) == 0) {
        let front = GetForegroundWindow();
        let tiers: Vec<(HWND, bool)> = v.iter().map(|&w| (w, GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0)).collect();
        let mut cards = alt_order::switcher_order(&tiers, Some(front));
        apply(&mut cards, front);
        SAVED.set(cards);
    }
    TOGGLING.fetch_add(1, Relaxed);
    let started = shared::spawn(|| {
        yrust_common::desktop::toggle_shortcut();
        TOGGLING.fetch_sub(1, Relaxed);
    });
    if !started {
        TOGGLING.fetch_sub(1, Relaxed);
        SAVED.take();
    }
}

/// Puts `cards` into the order from before Win+D. True: no window is in front, so the first card is the one to switch to.
pub(super) unsafe fn apply(cards: &mut [HWND], front: HWND) -> bool {
    // while the windows go down Windows gives the focus to each of them in turn: none of that is a choice of the user's
    let passing = TOGGLING.load(Relaxed) != 0 || IsIconic(front) != 0;
    reorder(cards, front, passing)
}

/// Windows that came back keep their own order. The ones still minimized follow in their old one.
fn reorder(cards: &mut [HWND], front: HWND, passing: bool) -> bool {
    SAVED.with_borrow_mut(|saved| {
        if !cards.iter().any(|w| saved.contains(w)) {
            return false;
        }
        let active = cards.contains(&front) && !(passing && saved.contains(&front));
        if active {
            saved.retain(|&w| w != front);
        }
        cards.sort_by_key(|w| saved.iter().position(|s| s == w));
        !active
    })
}

/// `w` is back on the screen, or gone for good.
pub(super) fn restored(w: HWND) {
    SAVED.with_borrow_mut(|saved| saved.retain(|&s| s != w));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wins<const N: usize>() -> [HWND; N] {
        std::array::from_fn(|i| std::ptr::without_provenance_mut(i + 1))
    }

    #[test]
    fn windows_keep_the_order_from_before_the_desktop() {
        let [a, b, c] = wins();
        SAVED.set(vec![a, b, c]);
        let mut cards = [c, b, a];
        assert!(reorder(&mut cards, c, true)); // c has the focus only in passing
        assert_eq!(cards, [a, b, c]);
        let mut cards = [c, a]; // the other monitor's window is not listed
        assert!(reorder(&mut cards, null_mut(), false));
        assert_eq!(cards, [a, c]);
        SAVED.take();
        let mut cards = [c, b, a];
        assert!(!reorder(&mut cards, null_mut(), false)); // nothing saved: as Windows lists them
        assert_eq!(cards, [c, b, a]);
    }

    #[test]
    fn a_window_that_came_back_leads_the_rest() {
        let [a, b, c, d] = wins();
        SAVED.set(vec![a, b, c, d]);
        restored(b);
        let mut cards = [b, d, c, a];
        assert!(!reorder(&mut cards, b, false));
        assert_eq!(cards, [b, a, c, d]);
        restored(c);
        let mut cards = [c, b, d, a];
        assert!(!reorder(&mut cards, c, false));
        assert_eq!(cards, [c, b, a, d]);
        SAVED.take();
    }
}
