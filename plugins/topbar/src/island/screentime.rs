//! topbar: how long each app was in front, day by day, for the island's page. Counted only with the setting on, and kept only on
//! this PC (`%APPDATA%\YRust\screentime.txt`: day, seconds, app). The idea: PixelPerch's Screen time.
use super::*;
use std::collections::BTreeMap;

const LOOK_MS: u64 = 5_000;
const AWAY_MS: u32 = 120_000; // nobody is there after this long without keys or mouse, unless something plays
const SAVE_MS: u64 = 60_000;
const KEEP: i64 = 31; // days
pub(super) const WEEK: i64 = 7;

#[derive(Default, Debug, PartialEq)]
struct Log(BTreeMap<i64, BTreeMap<String, u32>>); // day (when.rs) -> app -> seconds

#[derive(Default)]
struct Counter {
    log: Log,
    last: u64,
    saved: u64,
    left: u64, // ms not counted as a second yet
}

thread_local!(static COUNTER: RefCell<Option<Counter>> = const { RefCell::new(None) });

impl Log {
    fn read(text: &str) -> Log {
        let mut log = Log::default();
        for l in text.lines() {
            let mut f = l.splitn(3, '\t');
            if let (Some(Ok(day)), Some(Ok(secs)), Some(app)) = (f.next().map(str::parse), f.next().map(str::parse), f.next()) {
                log.0.entry(day).or_default().insert(app.to_string(), secs);
            }
        }
        log
    }

    fn write(&self) -> String {
        self.0.iter().flat_map(|(d, apps)| apps.iter().map(move |(a, s)| format!("{d}\t{s}\t{a}\n"))).collect()
    }

    fn add(&mut self, day: i64, app: &str, secs: u32) {
        let app: String = app.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        *self.0.entry(day).or_default().entry(app).or_default() += secs;
        self.0.retain(|d, _| *d > day - KEEP);
    }

    fn total(&self, day: i64) -> u32 {
        self.0.get(&day).map_or(0, |a| a.values().sum())
    }

    /// The apps of a day, the most used first.
    fn apps(&self, day: i64) -> Vec<(String, u32)> {
        let mut v: Vec<(String, u32)> = self.0.get(&day).into_iter().flatten().map(|(a, s)| (a.clone(), *s)).collect();
        v.sort_by_key(|a| std::cmp::Reverse(a.1));
        v
    }
}

fn file() -> PathBuf {
    pages::file("screentime.txt")
}

fn with<T>(f: impl FnOnce(&mut Counter) -> T) -> T {
    COUNTER.with_borrow_mut(|c| f(c.get_or_insert_with(|| Counter { log: Log::read(&std::fs::read_to_string(file()).unwrap_or_default()), ..Counter::default() })))
}

pub(super) fn on() -> bool {
    crate::opt(Opt::ScreenTime) != 0
}

fn today() -> i64 {
    crate::rem::minutes(crate::rem::now()).div_euclid(crate::when::DAY_MIN)
}

/// Is somebody there: keys or the mouse lately, or something plays and keeps the screen on.
unsafe fn present() -> bool {
    use windows_sys::Win32::System::{Power::{CallNtPowerInformation, ES_DISPLAY_REQUIRED, SystemExecutionState}, SystemInformation::GetTickCount};
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if GetLastInputInfo(&mut i) != 0 && GetTickCount().wrapping_sub(i.dwTime) < AWAY_MS {
        return true;
    }
    let mut state = 0u32;
    CallNtPowerInformation(SystemExecutionState, null(), 0, &mut state as *mut u32 as *mut _, 4) == 0 && state & ES_DISPLAY_REQUIRED != 0
}

/// Called on the island's ticks; looks every few seconds which app is in front.
pub(super) unsafe fn look(t: u64) {
    if !on() {
        return;
    }
    let gap = with(|c| {
        let gap = t.saturating_sub(c.last);
        if gap < LOOK_MS {
            return None;
        }
        c.last = t;
        Some(gap).filter(|g| *g < 2 * LOOK_MS) // longer was sleep, or the first look
    });
    let Some(gap) = gap else { return };
    let w = GetForegroundWindow();
    if w.is_null() || !present() {
        return;
    }
    let exe = crate::apps::exe_of(w);
    if exe.is_empty() || exe.ends_with(r"\lockapp.exe") {
        return;
    }
    let mut app = crate::mac::real_name(&exe, w, "");
    if app.is_empty() {
        app = crate::mac::app_name(&exe);
    }
    with(|c| {
        c.left += gap;
        c.log.add(today(), &app, (c.left / 1000) as u32);
        c.left %= 1000;
        if t.saturating_sub(c.saved) >= SAVE_MS {
            c.saved = t;
            let _ = file().parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(file(), c.log.write());
        }
    });
}

/// Switches the counting on, or off with everything counted forgotten.
pub(super) fn set(count: bool) {
    crate::set_opt(Opt::ScreenTime, count as u32);
    if !count {
        COUNTER.set(None);
        let _ = std::fs::remove_file(file());
    }
}

/// The seconds of each of the last seven days, today last, and today's apps.
pub(super) fn week() -> ([u32; WEEK as usize], Vec<(String, u32)>) {
    let today = today();
    with(|c| (std::array::from_fn(|i| c.log.total(today - WEEK + 1 + i as i64)), c.log.apps(today)))
}

/// "2 h 5 min", "12 min"
pub(super) fn text(secs: u32) -> String {
    match (secs / 3600, secs / 60 % 60) {
        (0, m) => tf!("{m} мин", "{m} min"),
        (h, m) => tf!("{h} ч {m} мин", "{h} h {m} min"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_add_up_and_old_days_go() {
        let mut l = Log::default();
        l.add(100, "Old", 5);
        l.add(140, "Edge", 60);
        l.add(140, "Code\twith a tab", 90);
        l.add(140, "Edge", 60);
        assert_eq!((l.total(100), l.total(140)), (0, 210));
        assert_eq!(l.apps(140), [("Edge".to_string(), 120), ("Code with a tab".to_string(), 90)]);
        assert_eq!(Log::read(&l.write()), l);
        assert_eq!(Log::read("x\ty\n1\t2"), Log::default());
        assert_eq!((text(59), text(3900)), ("0 мин".to_string(), "1 ч 5 мин".to_string()));
    }
}
