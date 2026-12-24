//! The notifications under the calendar (#126): Windows keeps them, UserNotificationListener reads and dismisses them.
//! The calls wait, so they run in a thread; the flyout paints the last answer.
use std::time::{Duration, Instant, SystemTime};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering::Relaxed},
};
use windows::UI::Notifications::{KnownNotificationBindings, Management::UserNotificationListener, Management::UserNotificationListenerAccessStatus, NotificationKinds, UserNotification};

#[derive(Clone, PartialEq)]
pub struct Note {
    pub id: u32,
    pub aumid: String,
    pub app: String,
    pub text: String,
}

/// How many the panel shows.
pub const ROWS: usize = 3;

/// None: not read yet or Windows does not let us.
pub static LIST: Mutex<Option<Vec<Note>>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

/// One line out of a toast's text elements.
fn one_line(parts: &[String]) -> String {
    parts.iter().flat_map(|p| p.split_whitespace()).collect::<Vec<_>>().join(" ")
}

fn note(n: &UserNotification) -> windows::core::Result<Note> {
    let texts = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?.GetTextElements()?;
    let parts: Vec<String> = texts.into_iter().filter_map(|t| t.Text().ok().map(|s| s.to_string())).collect();
    let app = n.AppInfo().and_then(|a| a.DisplayInfo()).and_then(|d| d.DisplayName()).map(|s| s.to_string()).unwrap_or_default();
    let aumid = n.AppInfo().and_then(|a| a.AppUserModelId()).map(|s| s.to_string()).unwrap_or_default();
    Ok(Note { id: n.Id()?, aumid, app, text: one_line(&parts) })
}

fn read() -> windows::core::Result<Option<Vec<Note>>> {
    let l = UserNotificationListener::Current()?;
    if l.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed {
        return Ok(None);
    }
    let all = l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
    let mut v: Vec<Note> = all.into_iter().filter_map(|n| note(&n).ok()).collect();
    v.reverse(); // newest first
    Ok(Some(v))
}

// GetNotificationsAsync can make WpnUserService rewrite hundreds of MiB even
// when no toast changed. Use timestamps and sizes as hints only, never read the DB.
type Stamp = [Option<(SystemTime, u64)>; 2];

fn stamp() -> Stamp {
    let Some(root) = std::env::var_os("LOCALAPPDATA") else { return [None; 2] };
    let dir = std::path::PathBuf::from(root).join(r"Microsoft\Windows\Notifications");
    ["wpndatabase.db", "wpndatabase.db-wal"].map(|name| {
        let file = dir.join(name).metadata().ok()?;
        Some((file.modified().ok()?, file.len()))
    })
}

struct Snapshot {
    files: Stamp,
    at: Instant,
    delay: Duration,
}

impl Snapshot {
    fn due(&self, files: Stamp, age: Duration) -> bool {
        age >= Duration::from_secs(600) || (files != self.files && age >= self.delay)
    }
}

fn refresh_list(force: bool) {
    static LAST: Mutex<Option<Snapshot>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if !force && last.as_ref().is_some_and(|s| !s.due(stamp(), s.at.elapsed())) {
        return;
    }
    let next = read().ok().flatten();
    let mut list = LIST.lock().unwrap();
    // Back off unrelated writes. Sample after enumeration to ignore our own writes.
    let delay = match last.as_ref() {
        Some(s) if *list == next => (s.delay * 2).min(Duration::from_secs(300)),
        _ => Duration::from_secs(4),
    };
    *list = next;
    *last = Some(Snapshot { files: stamp(), at: Instant::now(), delay });
}

/// Timer ticks share a cache. Opening the calendar and user actions force a read.
fn run(f: Option<Box<dyn FnOnce(&UserNotificationListener) + Send>>, force: bool) {
    if !force && BUSY.swap(true, Relaxed) {
        return;
    }
    let started = crate::shared::spawn(move || {
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); }
        if let Some(f) = f {
            if let Ok(l) = UserNotificationListener::Current() {
                f(&l);
            }
        }
        refresh_list(force);
        if !force { BUSY.store(false, Relaxed); }
    });
    if !started && !force {
        BUSY.store(false, Relaxed);
    }
}

pub fn refresh() {
    run(None, false);
}

pub fn opened() {
    run(None, true);
}

/// Notifications that came since the last look, for the bar's pop-up.
pub static FRESH: Mutex<Vec<Note>> = Mutex::new(Vec::new());
static SEEN: Mutex<Option<Vec<u32>>> = Mutex::new(None);

/// What is new in `now`; the first look only remembers.
fn fresh(seen: &mut Option<Vec<u32>>, now: &[Note]) -> Vec<Note> {
    let old = seen.replace(now.iter().map(|n| n.id).collect());
    old.map(|o| now.iter().filter(|n| !o.contains(&n.id)).cloned().collect()).unwrap_or_default()
}

/// Looks for new notifications and tells the bar; nothing pops up over a game, a presentation or in quiet hours.
// shortcut: asked every 4 s; Windows gives its own event only to packaged apps
pub fn poll() {
    crate::shared::spawn_one(&BUSY, || {
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); }
        refresh_list(false);
        let new = LIST.lock().unwrap().as_ref().map(|v| fresh(&mut SEEN.lock().unwrap(), v));
        if let Some(new) = new {
            let mut quns = 0;
            let free = unsafe { windows_sys::Win32::UI::Shell::SHQueryUserNotificationState(&mut quns) } < 0 || matches!(quns, 0 | 5); // unknown, or QUNS_ACCEPTS_NOTIFICATIONS
            if !new.is_empty() && free {
                FRESH.lock().unwrap().extend(new.into_iter().take(ROWS));
                unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(super::BAR.load(Relaxed) as _, super::TOAST, 0, 0) };
            }
        }
    });
}

// UserNotificationListener exposes the source app ID, not a toast activation callback.
// Only a confirmed match to an existing taskbar window may take focus.
fn same_app(source: &str, window: &str) -> bool {
    !source.is_empty() && source.eq_ignore_ascii_case(window)
}

pub fn activate(id: u32) -> bool {
    let source = LIST.lock().unwrap().iter().flatten().find(|n| n.id == id).map(|n| n.aumid.clone());
    let Some(source) = source.filter(|s| !s.is_empty()) else { return false };
    let wins: Vec<_> = crate::BTNS.with_borrow(|b| b.iter().flat_map(|b| b.wins.iter().copied()).collect());
    for w in wins {
        unsafe {
            if windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(w) != 0
                && same_app(&source, &crate::buttons::win_meta(w).0) {
                yrust_common::fg::force_restore(w);
                return windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == w;
            }
        }
    }
    false
}

#[test]
fn only_an_exact_nonempty_app_id_can_route_a_toast() {
    assert!(same_app("Mail!App", "mail!app"));
    assert!(!same_app("", ""));
    assert!(!same_app("Mail", "Mail!App"));
}

pub fn dismiss(id: u32) {
    if let Some(v) = LIST.lock().unwrap().as_mut() {
        v.retain(|n| n.id != id); // the row goes at once; the read after corrects it
    }
    run(Some(Box::new(move |l| _ = l.RemoveNotification(id))), true);
}

pub fn clear() {
    let ids: Vec<u32> = LIST.lock().unwrap().as_mut().map(|v| v.drain(..).map(|n| n.id).collect()).unwrap_or_default();
    run(Some(Box::new(move |l| {
        let _ = l.ClearNotifications(); // fails for an unpackaged app like this one: they came back on the next look (#315)
        for id in ids {
            let _ = l.RemoveNotification(id);
        }
    })), true);
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_what_came_since_the_last_look_is_fresh() {
        let n = |id| super::Note { id, aumid: String::new(), app: String::new(), text: String::new() };
        let ids = |v: Vec<super::Note>| v.iter().map(|n| n.id).collect::<Vec<_>>();
        let mut seen = None;
        assert!(super::fresh(&mut seen, &[n(1), n(2)]).is_empty()); // the bar just started
        assert_eq!(ids(super::fresh(&mut seen, &[n(3), n(2)])), [3]);
        assert!(super::fresh(&mut seen, &[n(2)]).is_empty());
    }

    #[test]
    fn idle_ticks_skip_enumeration_but_changes_and_reconciliation_refresh() {
        use super::*;
        let files = [Some((SystemTime::UNIX_EPOCH, 1)), None];
        let s = Snapshot { files, at: Instant::now(), delay: Duration::from_secs(4) };
        assert!(!s.due(files, Duration::from_secs(300)));
        assert!(!s.due([None; 2], Duration::from_secs(1)));
        assert!(s.due([None; 2], Duration::from_secs(4)));
        assert!(s.due(files, Duration::from_secs(600)));
    }

    #[test]
    fn toast_lines_become_one() {
        assert_eq!(super::one_line(&["Title".into(), "two\r\n lines".into(), String::new()]), "Title two lines");
    }
}
