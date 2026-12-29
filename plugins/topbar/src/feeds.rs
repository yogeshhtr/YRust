//! topbar: calendars from the internet under the month: Google's, Outlook's and others' secret iCal address. The address is
//! the key to the calendar, so it is kept sealed for this Windows user, shown nowhere and written to no log. Asked every half
//! an hour, only after the user has added one. After PixelPerch's calendar subscriptions: NOTICES.md.
use crate::{ics::{self, Event}, net, options::appdata_file, rem, when::{DAY_MIN, Day}};
use std::sync::{Mutex, atomic::{AtomicI64, AtomicUsize, Ordering::Relaxed}};

const MOST: usize = 8;
const FRESH_MS: u64 = 30 * 60_000;
const AGAIN_MS: u64 = 60_000; // after a failure; twice as long after each more
const PAST_DAYS: i64 = 62;
const AHEAD_DAYS: i64 = 400;
const NOTE_MIN: i64 = 10; // an event is told of so long before it

#[derive(Clone)]
struct Feed {
    url: String,
    name: String,
    events: Vec<Event>,
    ask_at: u64, // ms since the PC started; 0: now
    fails: u32,
    busy: bool,
    known: bool, // it has answered
}

static FEEDS: Mutex<Option<Vec<Feed>>> = Mutex::new(None); // None: not read from the file yet
static TOLD: AtomicI64 = AtomicI64::new(0); // the minute events were looked at last
static SETTINGS: AtomicUsize = AtomicUsize::new(0); // the settings window to draw again when an answer came

fn file() -> std::path::PathBuf {
    appdata_file("YRust").join("calendars.txt")
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let digits: Option<Vec<u8>> = s.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect();
    digits.filter(|d| d.len() & 1 == 0).map(|d| d.chunks(2).map(|p| (p[0] << 4) | p[1]).collect())
}

/// Sealed by Windows for this user, or opened again.
fn seal(data: &[u8], open: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData}};
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() };
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let (none, f): (*const CRYPT_INTEGER_BLOB, u32) = (std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN);
    unsafe {
        let ok = if open {
            CryptUnprotectData(&input, std::ptr::null_mut(), none, none.cast(), none.cast(), f, &mut out)
        } else {
            CryptProtectData(&input, std::ptr::null(), none, none.cast(), none.cast(), f, &mut out)
        };
        if ok == 0 || out.pbData.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Some(bytes)
    }
}

fn new_feed(url: String, name: String) -> Feed {
    Feed { url, name, events: vec![], ask_at: 0, fails: 0, busy: false, known: false }
}

fn load() -> Vec<Feed> {
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    let feed = |l: &str| {
        let (sealed, name) = l.split_once('\t')?;
        Some(new_feed(String::from_utf8(seal(&unhex(sealed)?, true)?).ok()?, name.to_string()))
    };
    text.lines().filter_map(feed).take(MOST).collect()
}

/// False when it could not be kept: Windows would not seal an address, or the file could not be written.
fn save(feeds: &[Feed]) -> bool {
    let line = |f: &Feed| Some(format!("{}\t{}\n", hex(&seal(f.url.as_bytes(), false)?), f.name));
    let Some(text) = feeds.iter().map(line).collect::<Option<String>>() else { return false };
    let _ = file().parent().map(std::fs::create_dir_all);
    std::fs::write(file(), text).is_ok()
}

fn with<T>(f: impl FnOnce(&mut Vec<Feed>) -> T) -> T {
    f(FEEDS.lock().unwrap().get_or_insert_with(load))
}

/// The address as copied from the calendar's settings, when it can be one.
fn address(copied: &str) -> Option<String> {
    let s = copied.trim();
    let rest = ["https://", "webcal://", "webcals://"].iter().find_map(|p| s.get(..p.len()).filter(|h| h.eq_ignore_ascii_case(p)).map(|_| &s[p.len()..]))?;
    let host = rest.split(['/', '?']).next().unwrap_or("");
    let fine = host.contains('.') && !host.contains('@') && rest.len() > host.len() + 1 && !rest.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\\'));
    fine.then(|| format!("https://{rest}"))
}

fn host(url: &str) -> String {
    url.trim_start_matches("https://").split(['/', ':', '?']).next().unwrap_or_default().chars().take(40).collect()
}

/// Adds the calendar whose address was copied; the error is for the user. `window`: the settings, drawn again with the answer.
pub(crate) fn add(copied: &str, window: usize) -> Result<(), &'static str> {
    let url = address(copied).ok_or(t!("Сначала скопируйте секретный адрес iCal", "Copy the calendar's secret iCal address first"))?;
    SETTINGS.store(window, Relaxed);
    with(|v| {
        if v.iter().any(|f| f.url == url) {
            return Err(t!("Этот календарь уже добавлен", "This calendar is there already"));
        }
        if v.len() >= MOST {
            return Err(t!("Больше восьми календарей нельзя", "Eight calendars are the most"));
        }
        v.push(new_feed(url.clone(), host(&url)));
        if save(v) {
            return Ok(());
        }
        v.pop();
        Err(t!("Не удалось сохранить", "It could not be saved"))
    })?;
    refresh();
    Ok(())
}

pub(crate) fn remove(i: usize) {
    with(|v| {
        if i < v.len() {
            v.remove(i);
            save(v);
        }
    });
}

/// The calendars for the settings: name, and how it is with them.
pub(crate) fn all() -> Vec<(String, String)> {
    let state = |f: &Feed| match f {
        Feed { busy: true, known: false, .. } => t!("Загрузка…", "Loading…").to_string(),
        Feed { fails: 1.., .. } => t!("Не отвечает, попробую ещё", "No answer, it will be tried again").to_string(),
        _ => tf!("Событий: {}", "{} events", f.events.len()),
    };
    with(|v| v.iter().map(|f| (f.name.clone(), state(f))).collect())
}

fn touches(e: &Event, from: i64, to: i64) -> bool {
    e.start < to && e.end.max(e.start + 1) > from
}

fn window(d: (i32, i32, i32)) -> (i64, i64) {
    let from = Day { year: d.0, month: d.1 as u8, day: d.2 as u8 }.number() * DAY_MIN;
    (from, from + DAY_MIN)
}

pub(crate) fn any_on(d: (i32, i32, i32)) -> bool {
    let (from, to) = window(d);
    with(|v| v.iter().flat_map(|f| &f.events).any(|e| touches(e, from, to)))
}

/// The events of one day, whole days first: time ("" for the whole day) and title.
pub(crate) fn on_day(d: (i32, i32, i32)) -> Vec<(String, String)> {
    let (from, to) = window(d);
    let mut found: Vec<Event> = with(|v| v.iter().flat_map(|f| &f.events).filter(|e| touches(e, from, to)).cloned().collect());
    let whole = |e: &Event| e.all_day || e.start < from; // one that began earlier has no time here either
    found.sort_by_key(|e| (!whole(e), e.start));
    let time = |e: &Event| if whole(e) { String::new() } else { format!("{:02}:{:02}", (e.start - from) / 60, (e.start - from) % 60) };
    found.iter().map(|e| (time(e), e.title.clone())).collect()
}

/// The events that are not over at `now` and begin before `to`: start, whole day, title.
pub(crate) fn ahead(now: i64, to: i64) -> Vec<(i64, bool, String)> {
    with(|v| v.iter().flat_map(|f| &f.events).filter(|e| touches(e, now, to)).map(|e| (e.start, e.all_day, e.title.clone())).collect())
}

/// Called every second: asks for calendars that are old, and tells of an event ten minutes before it.
pub(crate) fn check() {
    if with(|v| v.is_empty()) {
        return;
    }
    refresh();
    let now = rem::minutes(rem::now());
    let last = TOLD.swap(now, Relaxed);
    if last == now {
        return;
    }
    let last = if last == 0 { now - 1 } else { last };
    let soon: Vec<Event> = with(|v| v.iter().flat_map(|f| &f.events).filter(|e| !e.all_day && due(e.start, last, now)).cloned().collect());
    if soon.is_empty() {
        return;
    }
    let at = |e: &Event| {
        let (_, _, _, h, m) = rem::at_of(e.start);
        format!("{h:02}:{m:02}  {}", e.title)
    };
    let lines: Vec<String> = soon.iter().map(at).collect();
    crate::island::remind(&lines.join(" · "));
    if crate::opt(crate::Opt::Island) == 0 {
        rem::show(lines); // no island to show it
    }
}

/// Whether the time to tell of an event at `start` came after `last` and by `now`, and it has not begun.
fn due(start: i64, last: i64, now: i64) -> bool {
    start > now && start - NOTE_MIN > last && start - NOTE_MIN <= now
}

fn wait(fails: u32) -> u64 {
    if fails == 0 { FRESH_MS } else { (AGAIN_MS << (fails - 1).min(5)).min(FRESH_MS) }
}

fn refresh() {
    let now = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() };
    let urls: Vec<String> = with(|v| {
        let old = v.iter_mut().filter(|f| !f.busy && now >= f.ask_at);
        old.map(|f| {
            f.busy = true;
            f.url.clone()
        }).collect()
    });
    for url in urls {
        let mine = url.clone();
        let started = crate::shared::spawn(move || {
            let got = fetch(&url);
            with(|v| {
                let Some(i) = v.iter().position(|f| f.url == url) else { return }; // removed meanwhile
                let f = &mut v[i];
                f.busy = false;
                f.fails = if got.is_some() { 0 } else { f.fails.saturating_add(1) };
                f.ask_at = now + wait(f.fails);
                let Some((name, events)) = got else { return }; // the older ones stay
                (f.events, f.known) = (events, true);
                if let Some(name) = name.filter(|n| *n != f.name) {
                    f.name = name;
                    save(v);
                }
            });
            let settings = SETTINGS.load(Relaxed);
            if settings != 0 {
                unsafe { windows_sys::Win32::Graphics::Gdi::InvalidateRect(settings as _, std::ptr::null(), 0) };
            }
        });
        if !started {
            with(|v| v.iter_mut().filter(|f| f.url == mine).for_each(|f| (f.busy, f.ask_at) = (false, now + AGAIN_MS)));
        }
    }
}

fn fetch(url: &str) -> Option<(Option<String>, Vec<Event>)> {
    let text = String::from_utf8_lossy(&net::get(url)?).into_owned();
    let now = rem::minutes(rem::now());
    let events = ics::read(&text, now - PAST_DAYS * DAY_MIN, now + AHEAD_DAYS * DAY_MIN, &local)?;
    Some((ics::name(&text).map(|n| n.replace('\t', " ")), events))
}

/// Minutes of UTC as this PC's clock shows them, by the rules of that year.
fn local(utc: i64) -> i64 {
    use windows_sys::Win32::{Foundation::SYSTEMTIME, System::Time::SystemTimeToTzSpecificLocalTime};
    let (y, mo, d, h, mi) = rem::at_of(utc);
    let at = SYSTEMTIME { wYear: y as u16, wMonth: mo as u16, wDayOfWeek: 0, wDay: d as u16, wHour: h as u16, wMinute: mi as u16, wSecond: 0, wMilliseconds: 0 };
    let mut out: SYSTEMTIME = unsafe { std::mem::zeroed() };
    if unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &at, &mut out) } == 0 {
        return utc;
    }
    rem::minutes((out.wYear.into(), out.wMonth.into(), out.wDay.into(), out.wHour.into(), out.wMinute.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_calendar_address_is_taken() {
        assert_eq!(address(" webcal://p01.example.com/x/basic.ics\r\n").as_deref(), Some("https://p01.example.com/x/basic.ics"));
        assert_eq!(address("HTTPS://example.com/a?b=c").as_deref(), Some("https://example.com/a?b=c"));
        for bad in ["", "hello", "http://example.com/a", "https://example.com", "https://localhost/a", "https://me:pw@example.com/a", "https://example.com/a b", "https://example.com/\"a"] {
            assert_eq!(address(bad), None, "{bad}");
        }
        assert_eq!(host("https://example.com/secret"), "example.com");
    }

    #[test]
    fn an_address_is_sealed_and_opened_again() {
        let sealed = seal(b"https://example.com/a", false).unwrap();
        assert!(!sealed.windows(7).any(|w| w == b"example"));
        assert_eq!(unhex(&hex(&sealed)).and_then(|s| seal(&s, true)).as_deref(), Some(&b"https://example.com/a"[..]));
        assert_eq!((unhex("0g"), unhex("abc")), (None, None));
    }

    #[test]
    fn an_event_is_told_of_once_before_it_begins() {
        assert!(due(100, 89, 90) && !due(100, 90, 91)); // ten minutes before, once
        assert!(due(100, 50, 95) && !due(100, 50, 100)); // the PC slept: late, but not once it has begun
        assert_eq!((wait(0), wait(1), wait(2), wait(40)), (FRESH_MS, AGAIN_MS, 2 * AGAIN_MS, FRESH_MS));
    }
}
