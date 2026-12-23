//! topbar: small tools in the manner of PowerToys: a window kept above the others, paste as plain text, the PC kept awake.
//! The keyboard hook posts `TOOL` to the bar; the keys are in the shortcut registry (`BarOnTop`, `BarPlainPaste`, `BarAwake`).
use super::*;
use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};

pub(crate) const TOOL: u32 = WM_APP + 28; // posted by the keyboard hook: wp = one of those below
pub(crate) const ON_TOP: usize = 0;
pub(crate) const PLAIN_PASTE: usize = 1;
pub(crate) const AWAKE: usize = 2;
pub(crate) const SCRATCH: usize = 3;

const MAX_CHARS: usize = 4_000_000; // a longer text is not worth a stalled bar

pub(crate) unsafe fn run(bar: HWND, what: usize) {
    match what {
        ON_TOP => on_top(bar),
        PLAIN_PASTE => plain_paste(bar),
        SCRATCH => scratch(bar),
        _ => {
            crate::set_opt(Opt::Awake, (crate::opt(Opt::Awake) == 0) as u32);
            keep_awake();
            crate::shot::say(bar, if crate::opt(Opt::Awake) != 0 { t!("ПК не будет засыпать", "The PC stays awake") } else { t!("ПК снова может засыпать", "The PC may sleep again") }.into());
        }
    }
}

/// The desktop and the bars are not windows to pin.
fn pinnable(class: &str) -> bool {
    !matches!(class, "Progman" | "WorkerW" | "RustExplorer" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

/// The window in front goes above all others, or back among them.
unsafe fn on_top(bar: HWND) {
    let w = GetAncestor(GetForegroundWindow(), GA_ROOT);
    let mut pid = 0;
    GetWindowThreadProcessId(w, &mut pid);
    let mut class = [0u16; 64];
    let n = GetClassNameW(w, class.as_mut_ptr(), 64).max(0) as usize;
    if w.is_null() || pid == std::process::id() || !pinnable(&String::from_utf16_lossy(&class[..n])) {
        return;
    }
    let on = GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0;
    // asynchronous: a hung program must not hold the bar
    if SetWindowPos(w, if on { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) != 0 {
        crate::shot::say(bar, if on { t!("Окно поверх остальных", "Window stays on top") } else { t!("Окно больше не поверх остальных", "Window no longer on top") }.into());
    }
}

/// One window at hand, like the scratchpad of the i3 window manager: the first press puts the window in front away, the next
/// ones bring it back from anywhere and put it away again. Minimized, not hidden: it stays on the taskbar if the bar goes.
unsafe fn scratch(bar: HWND) {
    thread_local! { static HELD: Cell<(isize, u32)> = const { Cell::new((0, 0)) }; } // the window and its process, as handles are reused
    let owner = |w: HWND| {
        let mut pid = 0;
        GetWindowThreadProcessId(w, &mut pid);
        pid
    };
    let front = GetAncestor(GetForegroundWindow(), GA_ROOT);
    let (held, pid) = HELD.get();
    let held = held as HWND;
    if !held.is_null() && IsWindow(held) != 0 && owner(held) == pid {
        if IsIconic(held) != 0 {
            ShowWindowAsync(held, SW_RESTORE);
            SetForegroundWindow(held);
        } else if held == front {
            ShowWindowAsync(held, SW_MINIMIZE);
        } else {
            SetForegroundWindow(held);
        }
        return;
    }
    let mut class = [0u16; 64];
    let n = GetClassNameW(front, class.as_mut_ptr(), 64).max(0) as usize;
    if front.is_null() || owner(front) == std::process::id() || !pinnable(&String::from_utf16_lossy(&class[..n])) {
        return;
    }
    HELD.set((front as isize, owner(front)));
    ShowWindowAsync(front, SW_MINIMIZE);
    crate::shot::say(bar, t!("Окно убрано: та же клавиша вернёт его", "Window put away: the same keys bring it back").into());
}

/// Low: under 5% of the memory left, or 400 MB. Over again at twice that, so the tip does not flicker around the line.
fn memory_low(was: bool, available: u64, total: u64) -> bool {
    let line = (total / 20).max(400 << 20);
    available < if was { line * 2 } else { line }
}

/// Once a second on the bar's thread, like earlyoom on Linux but it only tells: closing a program stays with the user.
pub(crate) unsafe fn warn_low_memory(bar: HWND) {
    thread_local! { static LOW: Cell<bool> = const { Cell::new(false) }; }
    if crate::opt(Opt::MemWarn) == 0 {
        return;
    }
    let (available, total) = i18n::mem::available();
    let low = memory_low(LOW.get(), available, total);
    if low && !LOW.replace(low) {
        if let Some((name, bytes)) = i18n::eco::heaviest() {
            let gb = format!("{:.1}", bytes as f64 / (1u64 << 30) as f64);
            crate::shot::say(bar, tf!("Мало памяти. Больше всего занимает {}: {} ГБ", "Memory is low. {} uses the most: {} GB", name, gb));
        }
    }
    LOW.set(low);
}

/// The clipboard keeps only its text, then Ctrl+V goes to the window in front once the shortcut's own keys are up.
unsafe fn plain_paste(bar: HWND) {
    let Some(text) = crate::hist::get_text_capped(bar, MAX_CHARS + 1).filter(|s| !s.is_empty()) else {
        return crate::shot::say(bar, t!("В буфере обмена нет текста", "There is no text on the clipboard").into());
    };
    if text.chars().count() > MAX_CHARS || !crate::hist::set_text(bar, &text) {
        return;
    }
    let key = i18n::shortcuts::cached(i18n::shortcuts::Action::BarPlainPaste).vk as i32;
    std::thread::spawn(move || unsafe {
        let held = || [VK_SHIFT as i32, VK_CONTROL as i32, VK_MENU as i32, VK_LWIN as i32, VK_RWIN as i32, key].iter().any(|&k| GetAsyncKeyState(k) < 0);
        for _ in 0..200 {
            if !held() {
                let v = [
                    activate::key_input(VK_CONTROL, 0, 0),
                    activate::key_input(b'V' as u16, 0, 0),
                    activate::key_input(b'V' as u16, KEYEVENTF_KEYUP, 0),
                    activate::key_input(VK_CONTROL, KEYEVENTF_KEYUP, 0),
                ];
                SendInput(v.len() as u32, v.as_ptr(), size_of::<INPUT>() as i32);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    });
}

/// What Windows is asked for: 0 nothing, 1 no sleep, 2 no sleep and the screen on.
fn awake_flags(opt: u32) -> u32 {
    ES_CONTINUOUS
        | match opt {
            0 => 0,
            1 => ES_SYSTEM_REQUIRED,
            _ => ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED,
        }
}

/// Follows the setting, once a second on the bar's thread: the request belongs to the thread that made it and ends with it.
pub(crate) fn keep_awake() {
    thread_local! { static ASKED: Cell<u32> = const { Cell::new(0) }; }
    let now = crate::opt(Opt::Awake);
    if ASKED.replace(now) != now {
        unsafe { SetThreadExecutionState(awake_flags(now)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn awake_asks_only_for_what_is_chosen() {
        assert_eq!(awake_flags(0), ES_CONTINUOUS);
        assert_eq!(awake_flags(1) & ES_DISPLAY_REQUIRED, 0);
        assert_ne!(awake_flags(2) & ES_DISPLAY_REQUIRED, 0);
    }

    #[test]
    fn low_memory_is_told_once() {
        let gb = 1u64 << 30;
        assert!(!memory_low(false, gb, 16 * gb));
        assert!(memory_low(false, gb / 2, 16 * gb));
        assert!(memory_low(true, gb, 16 * gb), "still low until there is room again");
        assert!(!memory_low(true, 2 * gb, 16 * gb));
    }

    #[test]
    fn the_desktop_and_the_bars_are_not_pinned() {
        assert!(!pinnable("Progman") && !pinnable("Shell_TrayWnd"));
        assert!(pinnable("Notepad"));
    }
}
