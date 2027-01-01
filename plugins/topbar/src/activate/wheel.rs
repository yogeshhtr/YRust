//! topbar: what the mouse wheel does over an app's button (`Opt::WheelButton`): the volume as anywhere on the bar, the next
//! window of the app, or the window down to the bar and back.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode { Volume, Switch, Minimize }

fn mode(v: u32) -> Mode {
    match v { 1 => Mode::Switch, 2 => Mode::Minimize, _ => Mode::Volume }
}

/// How long the wheel stays with the window of its last notch: minimizing one can put the app's next one in front, and a
/// window just switched to may not be there yet.
const SAME_TURN_MS: u64 = 1000;

thread_local! {
    static LAST: Cell<(HWND, u64)> = const { Cell::new((null_mut(), 0)) }; // the window of the last notch, and when
}

/// The windows of the button at `index`, when the wheel works them instead of the volume.
pub(crate) fn windows_of(index: i32) -> Option<Vec<HWND>> {
    let least = match mode(opt(Opt::WheelButton)) { Mode::Volume => return None, Mode::Switch => 2, Mode::Minimize => 1 };
    if index < 1 { return None; }
    BTNS.with_borrow(|b| b.get(index as usize).map(|b| b.wins.clone())).filter(|w| w.len() >= least)
}

/// The window `steps` notches (up is positive) from `current`, round and round: down is the next one, up the one before.
fn turn_to<T: Copy + PartialEq>(wins: &[T], current: Option<T>, steps: i32) -> Option<T> {
    let n = wins.len() as i64;
    if n == 0 { return None; }
    let down = -(steps as i64);
    let at = match current.and_then(|c| wins.iter().position(|&w| w == c)) {
        Some(i) => i as i64 + down,
        None if down > 0 => down - 1,
        None => down,
    };
    wins.get(at.rem_euclid(n) as usize).copied()
}

/// `steps` notches of the wheel over the button of `wins`. Nothing here waits for the window's program.
pub(crate) unsafe fn turn(wins: &[HWND], steps: i32) {
    let now = now_ms();
    let (last, at) = LAST.get();
    let fg = GetForegroundWindow();
    let recent = Some(last).filter(|w| now.saturating_sub(at) < SAME_TURN_MS && wins.contains(w));
    let Some(current) = recent.or_else(|| last_active_in(wins, (!fg.is_null()).then_some(fg))).or(wins.first().copied()) else { return };
    let w = match mode(opt(Opt::WheelButton)) {
        Mode::Volume => return,
        Mode::Switch => {
            let mut all = wins.to_vec(); // their order follows the front window: sorted, it is the same at every notch
            all.sort_unstable_by_key(|&w| w as usize);
            // none of them in front: the first notch brings the last used one
            let here = recent.is_some() || wins.contains(&fg);
            let next = if here { turn_to(&all, Some(current), steps).unwrap_or(current) } else { current };
            bring(next);
            next
        }
        Mode::Minimize => {
            if steps > 0 {
                bring(current);
            } else if !needs_restore(current) {
                note_minimize(current);
                ShowWindowAsync(current, SW_MINIMIZE);
            }
            current
        }
    };
    LAST.set((w, now));
    thumbs::hide_preview();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn down_is_the_next_window_and_up_the_one_before() {
        let wins = [10, 20, 30];
        assert_eq!([10, 20, 30].map(|w| turn_to(&wins, Some(w), -1)), [Some(20), Some(30), Some(10)]);
        assert_eq!([10, 20, 30].map(|w| turn_to(&wins, Some(w), 1)), [Some(30), Some(10), Some(20)]);
        assert_eq!(turn_to(&wins, Some(10), -4), Some(20));
        assert_eq!(turn_to(&wins, Some(10), i32::MIN), Some(30));
        assert_eq!((turn_to(&wins, Some(99), -1), turn_to(&wins, None, 1)), (Some(10), Some(30)));
        assert_eq!(turn_to::<u32>(&[], None, -1), None);
    }

    #[test]
    fn the_wheel_is_the_volume_unless_chosen() {
        assert_eq!([0, 1, 2, 9].map(mode), [Mode::Volume, Mode::Switch, Mode::Minimize, Mode::Volume]);
    }
}
