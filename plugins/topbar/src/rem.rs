//! Reminders of the calendar flyout: added for a day with "HH:MM text", kept in `%APPDATA%\topbar-reminders.txt`
//! (one `yyyy-mm-dd hh:mm|text` per line), shown in a message box when they fall due.

use crate::when::{self, DAY_MIN, Day, Why};
use std::sync::{LazyLock, Mutex};

#[derive(Clone, Debug, PartialEq)]
pub struct Rem {
    pub at: (i32, i32, i32, i32, i32), // y, m, d, hh, mm
    pub text: String,
}

static LIST: LazyLock<Mutex<Vec<Rem>>> = LazyLock::new(|| Mutex::new(load()));

fn file() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("topbar-reminders.txt")
}

fn load() -> Vec<Rem> {
    let mut v: Vec<Rem> = std::fs::read_to_string(file()).unwrap_or_default().lines().filter_map(line).collect();
    v.sort_by_key(|r| r.at);
    v
}

pub(crate) fn line(l: &str) -> Option<Rem> {
    let (when, text) = l.split_once('|')?;
    let (date, time) = when.split_once(' ')?;
    let mut d = date.split('-').map(|x| x.parse::<i32>());
    let mut t = time.split(':').map(|x| x.parse::<i32>());
    let at = (d.next()?.ok()?, d.next()?.ok()?, d.next()?.ok()?, t.next()?.ok()?, t.next()?.ok()?);
    Some(Rem { at, text: text.to_string() })
}

fn save(v: &[Rem]) {
    let s: String = v.iter().map(|r| format!("{}|{}\n", stamp(r.at), r.text)).collect();
    let _ = std::fs::write(file(), s);
}

/// "2026-12-30 18:00", as in the file.
pub(crate) fn stamp(at: (i32, i32, i32, i32, i32)) -> String {
    format!("{:04}-{:02}-{:02} {:02}:{:02}", at.0, at.1, at.2, at.3, at.4)
}

/// Minutes of local time since 1970, as when.rs counts them, and back.
pub(crate) fn minutes(at: (i32, i32, i32, i32, i32)) -> i64 {
    Day { year: at.0, month: at.1 as u8, day: at.2 as u8 }.number() * DAY_MIN + i64::from(at.3 * 60 + at.4)
}
pub(crate) fn at_of(minutes: i64) -> (i32, i32, i32, i32, i32) {
    let (d, m) = (Day::from_number(minutes.div_euclid(DAY_MIN)), minutes.rem_euclid(DAY_MIN) as i32);
    (d.year, d.month.into(), d.day.into(), m / 60, m % 60)
}

/// "15:30 call mum" → 15:30 on `day`, "call mum friday 6pm" → then (when.rs); without a time: 09:00, or an hour from now when
/// the day is today. A time that is over comes back as it is, for the caller to refuse.
pub fn parse(input: &str, day: (i32, i32, i32), now: (i32, i32, i32, i32, i32)) -> Option<Rem> {
    let s: String = input.chars().map(|c| if c == '|' || c.is_control() { ' ' } else { c }).collect();
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    Some(match when::read(s, Day { year: day.0, month: day.1 as u8, day: day.2 as u8 }, minutes(now)) {
        Ok((text, at)) => Rem { at: at_of(at), text: if text.is_empty() { "Reminder".into() } else { text } },
        Err(Why::Past) => Rem { at: now, text: s.into() },
        Err(Why::NoTime) => {
            let later = (now.3 * 60 + now.4 + 60).min(23 * 60 + 59);
            let (h, m) = if day == (now.0, now.1, now.2) { (later / 60, later % 60) } else { (9, 0) };
            Rem { at: (day.0, day.1, day.2, h, m), text: s.into() }
        }
    })
}

pub fn now() -> (i32, i32, i32, i32, i32) {
    use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    (t.wYear as i32, t.wMonth as i32, t.wDay as i32, t.wHour as i32, t.wMinute as i32)
}

pub fn add(r: Rem) {
    let mut v = LIST.lock().unwrap();
    v.push(r);
    v.sort_by_key(|r| r.at);
    save(&v);
}

pub fn remove(r: &Rem) {
    let mut v = LIST.lock().unwrap();
    if let Some(i) = v.iter().position(|x| x == r) {
        v.remove(i);
        save(&v);
    }
}

/// The reminders of one day, in time order.
pub fn on_day(d: (i32, i32, i32)) -> Vec<Rem> {
    LIST.lock().unwrap().iter().filter(|r| (r.at.0, r.at.1, r.at.2) == d).cloned().collect()
}

/// The ones still to come: minute and text.
pub(crate) fn ahead(now: i64) -> Vec<(i64, String)> {
    LIST.lock().unwrap().iter().map(|r| (minutes(r.at), r.text.clone())).filter(|r| r.0 >= now).collect()
}

/// Called every second: the ones that fell due are shown (one box for all) and dropped.
pub fn check() {
    let n = now();
    let due: Vec<Rem> = {
        let mut v = LIST.lock().unwrap();
        if !v.iter().any(|r| r.at <= n) {
            return;
        }
        let (due, keep): (Vec<_>, Vec<_>) = v.drain(..).partition(|r| r.at <= n);
        *v = keep;
        save(&v);
        due
    };
    for r in &due {
        crate::island::remind(&r.text); // the island shows it too, without taking the keyboard
    }
    show(due.iter().map(|r| format!("{:02}:{:02}  {}", r.at.3, r.at.4, r.text)).collect());
}

/// A box with these lines over everything, until it is closed.
pub(crate) fn show(lines: Vec<String>) {
    crate::shared::spawn(move || {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW};
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        unsafe { MessageBoxW(std::ptr::null_mut(), wide(&lines.join("\n")).as_ptr(), wide("Reminder").as_ptr(), MB_TOPMOST | MB_SETFOREGROUND | MB_ICONINFORMATION) };
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: (i32, i32, i32, i32, i32) = (2026, 12, 9, 14, 30);

    #[test]
    fn timed_untimed_and_junk() {
        assert_eq!(parse("15:30 call mum", (2026, 12, 10), NOW).unwrap().at, (2026, 12, 10, 15, 30));
        assert_eq!(parse("buy milk", (2026, 12, 10), NOW).unwrap().at, (2026, 12, 10, 9, 0)); // other day: 09:00
        assert_eq!(parse("buy milk", (2026, 12, 9), NOW).unwrap().at, (2026, 12, 9, 15, 30)); // today: in an hour
        assert_eq!(parse("25:00 x", (2026, 12, 10), NOW).unwrap().text, "25:00 x"); // not a time: all text
        assert!(parse("   ", (2026, 12, 10), NOW).is_none());
        let r = parse("call mum friday 6pm", (2026, 12, 9), NOW).unwrap(); // the words win over the picked day
        assert_eq!((r.at, r.text.as_str()), ((2026, 12, 11, 18, 0), "call mum"));
        assert!(parse("call mum today 9am", (2026, 12, 9), NOW).unwrap().at <= NOW); // over: refused by the caller
        assert_eq!(at_of(minutes(NOW)), NOW);
        assert_eq!(parse("9:05 a|b", (2026, 12, 10), NOW).unwrap().text, "a b");
    }

    #[test]
    fn file_line_round_trip() {
        let r = Rem { at: (2026, 1, 2, 3, 4), text: "x y".into() };
        assert_eq!(line("2026-01-02 03:04|x y"), Some(r));
    }
}
