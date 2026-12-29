//! Reads a calendar file (iCalendar, RFC 5545) as Google Calendar, Outlook and others serve it: its events between two times,
//! repeating ones laid out. Times are minutes of local time since 1970, as in when.rs. No Windows calls: how this PC's clock
//! stands to UTC is passed in, other zones are taken from the file, which has to describe them.
//! After PixelPerch's src/calendar/ics.rs and repeat.rs (https://github.com/Rover1218/PixelPerch), Copyright (c) 2026 Rover1218,
//! MIT licence: NOTICES.md.
use crate::when::{DAY_MIN, Day};
use std::collections::{HashMap, HashSet};

const MOST_TIMES: usize = 1000; // one repeating event is laid out
const MOST_EVENTS: usize = 20_000;
const YEARS: std::ops::RangeInclusive<i32> = 1900..=2200; // others are taken for "never" or a mistake
const LONGEST: i64 = 366 * DAY_MIN;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Event {
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
}

/// The events that touch `from..to`, the first ones first; None when it is no calendar at all (a sign-in page, say).
/// `local` turns minutes of UTC into local ones.
pub(crate) fn read(text: &str, from: i64, to: i64, local: &dyn Fn(i64) -> i64) -> Option<Vec<Event>> {
    let lines = unfold(text);
    if !lines.iter().any(|l| l.trim_start_matches('\u{FEFF}').trim_end().eq_ignore_ascii_case("BEGIN:VCALENDAR")) {
        return None;
    }
    let clocks = Clocks { zones: zones(&lines), local };
    let raws: Vec<Raw> = blocks(&lines, "VEVENT").iter().take(MOST_EVENTS).filter_map(|p| Raw::of(p)).collect();
    // times of repeating events that were moved elsewhere
    let moved: HashSet<(&str, i64)> = raws.iter().filter(|r| !r.uid.is_empty()).filter_map(|r| Some((r.uid.as_str(), clocks.local(r.replaces.as_ref()?)))).collect();
    let mut out = vec![];
    for r in raws.iter().filter(|r| !r.cancelled) {
        let times = r.times(from, to, &clocks).into_iter();
        out.extend(times.filter(|e| (r.replaces.is_some() || !moved.contains(&(r.uid.as_str(), e.start))) && e.start < to && e.end.max(e.start + 1) > from));
    }
    out.truncate(MOST_EVENTS);
    out.sort_by(|a, b| (a.start, &a.title).cmp(&(b.start, &b.title)));
    Some(out)
}

/// The calendar's own name, when it gives one.
pub(crate) fn name(text: &str) -> Option<String> {
    let p = unfold(text).iter().filter_map(|l| Prop::of(l)).find(|p| p.name == "X-WR-CALNAME")?;
    Some(unescape(&p.value).trim().chars().filter(|c| !c.is_control()).take(40).collect::<String>()).filter(|n| !n.is_empty())
}

/// The lines, long ones joined again (a line that goes on starts with a space).
fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for line in text.lines() {
        match (line.strip_prefix([' ', '\t']), out.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => out.push(line.to_string()),
        }
    }
    out
}

/// One line: `NAME;PARAM=x:value`.
struct Prop {
    name: String,
    params: Vec<(String, String)>,
    value: String,
}

impl Prop {
    fn of(line: &str) -> Option<Prop> {
        let mut quoted = false; // the value starts at the first colon outside quotes
        let (colon, _) = line.char_indices().find(|&(_, c)| {
            quoted ^= c == '"';
            c == ':' && !quoted
        })?;
        let mut head = line[..colon].split(';');
        let name = head.next()?.to_ascii_uppercase();
        let params = head.filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_ascii_uppercase(), v.trim_matches('"').to_string())).collect();
        Some(Prop { name, params, value: line[colon + 1..].to_string() })
    }

    fn param(&self, key: &str) -> Option<&str> {
        self.params.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// Its value as times (EXDATE may hold several).
    fn times(&self) -> Vec<When> {
        self.value.split(',').filter_map(|v| self.time(v.trim())).collect()
    }

    fn time(&self, v: &str) -> Option<When> {
        let date = self.param("VALUE").is_some_and(|t| t.eq_ignore_ascii_case("DATE")) || v.len() == 8;
        let (v, utc) = v.strip_suffix(['Z', 'z']).map_or((v, false), |v| (v, true));
        let zone = match self.param("TZID") {
            _ if date => Zone::Local,
            _ if utc => Zone::Utc,
            Some(z) => Zone::Named(z.to_string()),
            None => Zone::Local,
        };
        Some(When { at: minutes(v)?, zone, date })
    }
}

/// The lines of every block of that kind; blocks inside it (alarms) are left out.
fn blocks(lines: &[String], kind: &str) -> Vec<Vec<Prop>> {
    let (begin, end) = (format!("BEGIN:{kind}"), format!("END:{kind}"));
    let mut out = vec![];
    let mut open: Option<Vec<Prop>> = None;
    let mut inner = 0;
    for line in lines {
        let upper = line.trim_end().to_ascii_uppercase();
        if upper == begin {
            (open, inner) = (Some(vec![]), 0);
        } else if upper == end {
            out.extend(open.take());
        } else if let Some(list) = &mut open {
            if upper.starts_with("BEGIN:") {
                inner += 1;
            } else if upper.starts_with("END:") {
                inner -= 1;
            } else if inner == 0 {
                list.extend(Prop::of(line));
            }
        }
    }
    out
}

/// "20261207" or "20261207T093000"
fn minutes(v: &str) -> Option<i64> {
    let n = |s: Option<&str>| s.filter(|s| s.bytes().all(|b| b.is_ascii_digit())).and_then(|s| s.parse::<i64>().ok());
    let (year, month, day) = (n(v.get(..4))? as i32, n(v.get(4..6))? as u8, n(v.get(6..8))? as u8);
    let d = Day { year, month, day };
    if !YEARS.contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) || Day::from_number(d.number()) != d {
        return None;
    }
    let (hour, minute) = match v.get(8..) {
        Some("") => (0, 0),
        Some(t) if t.starts_with('T') => (n(t.get(1..3))?, n(t.get(3..5))?),
        _ => return None,
    };
    (hour < 24 && minute < 60).then(|| d.number() * DAY_MIN + hour * 60 + minute)
}

#[derive(Clone, Debug, PartialEq)]
enum Zone {
    Utc,
    Named(String),
    Local, // as written
}

/// A time as the file gives it: what the clocks of its zone show.
#[derive(Clone, Debug)]
struct When {
    at: i64,
    zone: Zone,
    date: bool, // a whole day
}

/// When a zone's clocks were set to so many minutes from UTC.
struct Onset {
    from: i64,
    offset: i64,
    rule: Option<Rule>,
}

fn offset(v: &str) -> Option<i64> {
    let (sign, d) = match v.trim().split_at_checked(1)? {
        ("-", d) => (-1, d),
        ("+", d) => (1, d),
        _ => return None,
    };
    let n = |r: std::ops::Range<usize>| d.get(r)?.parse::<i64>().ok();
    Some(sign * (n(0..2)? * 60 + n(2..4)?))
}

/// The zones the file describes. Their blocks hold blocks, one for summer and one for winter time.
fn zones(lines: &[String]) -> HashMap<String, Vec<Onset>> {
    let mut out: HashMap<String, Vec<Onset>> = HashMap::new();
    let mut rest = lines;
    let is = |l: &String, s: &str| l.trim_end().eq_ignore_ascii_case(s);
    while let Some(a) = rest.iter().position(|l| is(l, "BEGIN:VTIMEZONE")) {
        let end = rest[a..].iter().position(|l| is(l, "END:VTIMEZONE")).map_or(rest.len(), |n| a + n);
        let part = &rest[a..end];
        let onsets = ["STANDARD", "DAYLIGHT"].iter().flat_map(|k| blocks(part, k)).filter_map(|p| {
            let find = |name: &str| p.iter().find(|p| p.name == name).map(|p| p.value.trim());
            Some(Onset { from: minutes(find("DTSTART")?)?, offset: offset(find("TZOFFSETTO")?)?, rule: find("RRULE").and_then(Rule::of) })
        });
        let onsets: Vec<Onset> = onsets.collect();
        if let Some(id) = part.iter().filter_map(|l| Prop::of(l)).find(|p| p.name == "TZID") {
            out.insert(id.value.trim().to_string(), onsets);
        }
        rest = &rest[end..];
    }
    out
}

struct Clocks<'a> {
    zones: HashMap<String, Vec<Onset>>,
    local: &'a dyn Fn(i64) -> i64,
}

impl Clocks<'_> {
    /// Minutes from UTC of the zone when its clocks show `at`; None: the file does not describe it.
    fn offset(&self, zone: &str, at: i64) -> Option<i64> {
        let onsets = self.zones.get(zone)?;
        let last = |o: &Onset| match &o.rule {
            Some(r) if o.from <= at => r.times(o.from, at - 2 * LONGEST, at, MOST_TIMES, &|t| t).last().copied(),
            _ => Some(o.from).filter(|f| *f <= at),
        };
        let now = onsets.iter().filter_map(|o| Some((last(o)?, o.offset))).max();
        now.map(|o| o.1).or_else(|| onsets.iter().min_by_key(|o| o.from).map(|o| o.offset))
    }

    fn utc(&self, w: &When) -> Option<i64> {
        match &w.zone {
            Zone::Utc => Some(w.at),
            Zone::Named(z) => Some(w.at - self.offset(z, w.at)?),
            Zone::Local => None,
        }
    }

    fn local(&self, w: &When) -> i64 {
        self.utc(w).map_or(w.at, |t| (self.local)(t))
    }
}

/// An event as written in the file.
struct Raw {
    uid: String,
    title: String,
    start: When,
    end: Option<When>,
    duration: Option<i64>,
    rule: Option<Rule>,
    skipped: Vec<When>,
    replaces: Option<When>, // the planned time of a repeating event this one stands for
    cancelled: bool,
}

impl Raw {
    fn of(props: &[Prop]) -> Option<Raw> {
        let find = |name: &str| props.iter().find(|p| p.name == name);
        let first = |name: &str| find(name).and_then(|p| p.times().into_iter().next());
        let title = find("SUMMARY").map(|p| unescape(&p.value).trim().to_string()).filter(|t| !t.is_empty());
        Some(Raw {
            uid: find("UID").map(|p| p.value.clone()).unwrap_or_default(),
            title: title.unwrap_or_else(|| t!("Занято", "Busy").to_string()),
            start: first("DTSTART")?,
            end: first("DTEND"),
            duration: find("DURATION").and_then(|p| duration(&p.value)),
            rule: find("RRULE").and_then(|p| Rule::of(&p.value)),
            skipped: props.iter().filter(|p| p.name == "EXDATE").flat_map(Prop::times).collect(),
            replaces: first("RECURRENCE-ID"),
            cancelled: find("STATUS").is_some_and(|p| p.value.trim().eq_ignore_ascii_case("CANCELLED")),
        })
    }

    /// Its times that may touch `from..to`.
    fn times(&self, from: i64, to: i64, clocks: &Clocks) -> Vec<Event> {
        let measured = self.end.as_ref().map(|e| clocks.local(e) - clocks.local(&self.start)).filter(|m| *m > 0);
        let length = measured.or(self.duration).unwrap_or(if self.start.date { DAY_MIN } else { 0 }).clamp(0, LONGEST);
        let starts = match &self.rule {
            Some(r) if self.replaces.is_none() => {
                let utc = |at: i64| clocks.utc(&When { at, ..self.start.clone() }).unwrap_or(at);
                // wide of the window: clocks differ by a day at most
                r.times(self.start.at, from - length - DAY_MIN, to + DAY_MIN, MOST_TIMES, &utc)
            }
            _ => vec![self.start.at],
        };
        let skipped: HashSet<i64> = self.skipped.iter().map(|w| clocks.local(w)).collect();
        let event = |at: i64| {
            let start = clocks.local(&When { at, ..self.start.clone() });
            Event { title: self.title.clone(), start, end: start + length, all_day: self.start.date }
        };
        starts.into_iter().map(event).filter(|e| !skipped.contains(&e.start)).collect()
    }
}

/// Minutes in a DURATION such as `PT1H30M` or `P1D`.
fn duration(v: &str) -> Option<i64> {
    let v = v.trim().trim_start_matches('+').strip_prefix('P')?;
    let (mut total, mut n, mut time) = (0i64, 0i64, false);
    for c in v.chars() {
        let unit = match c {
            '0'..='9' => {
                n = n.checked_mul(10)?.checked_add(i64::from(c as u8 - b'0'))?;
                continue;
            }
            'T' => {
                time = true;
                continue;
            }
            'W' => 7 * DAY_MIN,
            'D' => DAY_MIN,
            'H' => 60,
            'M' if time => 1,
            'S' => 0,
            _ => return None,
        };
        total = total.checked_add(n.checked_mul(unit)?)?;
        n = 0;
    }
    Some(total)
}

/// Text with its `\,`, `\;`, `\\` and line breaks undone, on one line.
fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n' | 'N') => out.push(' '),
                Some(other) => out.push(other),
                None => {}
            },
            c => out.push(c),
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Every {
    Day,
    Week,
    Month,
    Year,
}

/// The days a repeating event falls on: RRULE, for events that repeat daily or less often.
#[derive(Debug)]
struct Rule {
    every: Every,
    interval: i64,
    count: Option<u32>,
    until: Option<(i64, bool)>, // the last time it may be; told in UTC?
    week_start: u8,             // 0 = Monday
    days: Vec<(i32, u8)>,       // weekdays; with a number, the first, second or last of them
    month_days: Vec<i32>,
    year_days: Vec<i32>,
    months: Vec<i32>,
    places: Vec<i32>,
}

fn weekday(s: &str) -> Option<u8> {
    ["MO", "TU", "WE", "TH", "FR", "SA", "SU"].iter().position(|d| *d == s).map(|i| i as u8)
}

/// Whole numbers from 1 (or -1) to `most`, by commas.
fn numbers(v: &str, most: i32) -> Option<Vec<i32>> {
    v.split(',').map(|n| n.trim().parse().ok().filter(|n: &i32| *n != 0 && (-most..=most).contains(n))).collect()
}

fn first_of(year: i32, month: u8) -> i64 {
    Day { year, month, day: 1 }.number()
}

fn month_length(year: i32, month: u8) -> i32 {
    let next = if month == 12 { first_of(year + 1, 1) } else { first_of(year, month + 1) };
    (next - first_of(year, month)) as i32
}

impl Rule {
    /// None for a rule that is wrong, or that this can't follow: more often than daily, or by the week's number or the hour.
    fn of(text: &str) -> Option<Rule> {
        let text = text.trim().to_ascii_uppercase();
        let parts = text.split(';').filter(|p| !p.is_empty()).map(|p| p.split_once('=')).collect::<Option<Vec<_>>>()?;
        let every = match parts.iter().find(|(k, _)| *k == "FREQ")?.1 {
            "DAILY" => Every::Day,
            "WEEKLY" => Every::Week,
            "MONTHLY" => Every::Month,
            "YEARLY" => Every::Year,
            _ => return None,
        };
        let mut r = Rule { every, interval: 1, count: None, until: None, week_start: 0, days: vec![], month_days: vec![], year_days: vec![], months: vec![], places: vec![] };
        for (k, v) in parts {
            match k {
                "INTERVAL" => r.interval = v.parse::<u16>().ok().filter(|n| *n > 0)?.into(),
                "COUNT" => r.count = Some(v.parse().ok()?),
                "UNTIL" => {
                    let (t, utc) = v.strip_suffix('Z').map_or((v, false), |v| (v, true));
                    r.until = Some((minutes(t)? + if t.len() == 8 { DAY_MIN - 1 } else { 0 }, utc));
                }
                "WKST" => r.week_start = weekday(v)?,
                "BYDAY" => {
                    let day = |d: &str| {
                        let d = d.trim();
                        let (n, name) = d.split_at_checked(d.len().checked_sub(2)?)?;
                        Some((if n.is_empty() { 0 } else { *numbers(n, 53)?.first()? }, weekday(name)?))
                    };
                    r.days = v.split(',').map(day).collect::<Option<_>>()?;
                }
                "BYMONTHDAY" => r.month_days = numbers(v, 31)?,
                "BYYEARDAY" => r.year_days = numbers(v, 366)?,
                "BYMONTH" => r.months = numbers(v, 12)?,
                "BYSETPOS" => r.places = numbers(v, 366)?,
                k if k.starts_with("BY") => return None,
                _ => {}
            }
        }
        Some(r)
    }

    /// The `k`th day, week, month or year from the one `first` is in: its first day, and the day after it.
    fn period(&self, first: i64, k: i64) -> (i64, i64) {
        let k = k * self.interval;
        let d = Day::from_number(first);
        let month = |n: i64| first_of(n.div_euclid(12) as i32, n.rem_euclid(12) as u8 + 1);
        match self.every {
            Every::Day => (first + k, first + k + 1),
            Every::Week => {
                let start = first - i64::from((d.weekday() + 7 - self.week_start) % 7) + 7 * k;
                (start, start + 7)
            }
            Every::Month => {
                let n = i64::from(d.year) * 12 + i64::from(d.month) - 1 + k;
                (month(n), month(n + 1))
            }
            Every::Year => (first_of(d.year + k as i32, 1), first_of(d.year + k as i32 + 1, 1)),
        }
    }

    /// Whether the rule takes the day. What it does not say goes by the first time.
    fn takes(&self, day: i64, first: Day) -> bool {
        let d = Day::from_number(day);
        let said = !(self.days.is_empty() && self.month_days.is_empty() && self.year_days.is_empty());
        let (of_month, of_year) = (month_length(d.year, d.month), (first_of(d.year + 1, 1) - first_of(d.year, 1)) as i32);
        let in_year = (day - first_of(d.year, 1)) as i32;
        let is = |list: &[i32], n: i32, length: i32| list.is_empty() || list.contains(&n) || list.contains(&(n - length - 1));
        let by_first = said
            || match self.every {
                Every::Day => true,
                Every::Week => d.weekday() == first.weekday(),
                Every::Month => d.day == first.day,
                Every::Year => d.day == first.day && (!self.months.is_empty() || d.month == first.month),
            };
        // the first, second or last of its weekday: in the month, or in the year for a yearly rule that names no month
        let nth = |n: i32| {
            if n == 0 || matches!(self.every, Every::Day | Every::Week) {
                return true;
            }
            let (at, length) = if self.every == Every::Year && self.months.is_empty() { (in_year, of_year) } else { (i32::from(d.day) - 1, of_month) };
            if n > 0 { at / 7 + 1 == n } else { (length - 1 - at) / 7 + 1 == -n }
        };
        by_first
            && (self.months.is_empty() || self.months.contains(&d.month.into()))
            && is(&self.month_days, d.day.into(), of_month)
            && is(&self.year_days, in_year + 1, of_year)
            && (self.days.is_empty() || self.days.iter().any(|(n, w)| *w == d.weekday() && nth(*n)))
    }

    /// The times from `from` to `to` the rule gives to an event that is first at `first`, at most `most`. `utc` tells one in UTC.
    fn times(&self, first: i64, from: i64, to: i64, most: usize, utc: &dyn Fn(i64) -> i64) -> Vec<i64> {
        let (day, clock) = (first.div_euclid(DAY_MIN), first.rem_euclid(DAY_MIN));
        let as_day = Day::from_number(day);
        let mut left = self.count;
        let mut out = vec![];
        let length = match self.every {
            Every::Day => 1,
            Every::Week => 7,
            Every::Month => 31,
            Every::Year => 366,
        };
        // counted ones must be counted from the first; others can start near
        let skipped = if left.is_some() { 0 } else { ((from.div_euclid(DAY_MIN) - day) / (length * self.interval) - 1).max(0) };
        for k in skipped.. {
            let (start, end) = self.period(day, k);
            if start * DAY_MIN > to {
                break;
            }
            // the first week begins with the event: BYSETPOS counts from there
            let start = if self.every == Every::Week { start.max(day) } else { start };
            let days: Vec<i64> = (start..end).filter(|d| self.takes(*d, as_day)).collect();
            let n = days.len() as i32;
            let placed = |i: i32| self.places.is_empty() || self.places.contains(&(i + 1)) || self.places.contains(&(i - n));
            for (_, d) in days.iter().enumerate().filter(|(i, _)| placed(*i as i32)) {
                let at = d * DAY_MIN + clock;
                if at < first {
                    continue;
                }
                let over = self.until.is_some_and(|(last, in_utc)| if in_utc { utc(at) > last } else { at > last });
                if over || at > to || left == Some(0) || out.len() >= most {
                    return out;
                }
                left = left.map(|n| n - 1);
                if at >= from {
                    out.push(at);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> i64 {
        minutes(s).unwrap()
    }

    /// The events of 2026 and 2027, on a PC in Kathmandu (UTC+5:45).
    fn events(body: &str) -> Vec<Event> {
        let text = format!("BEGIN:VCALENDAR\r\n{}\r\nEND:VCALENDAR\r\n", body.trim().replace('\n', "\r\n"));
        read(&text, at("20260101"), at("20280101"), &|t| t + 345).unwrap()
    }

    fn starts(rule: &str, first: &str) -> Vec<String> {
        let e = events(&format!("BEGIN:VEVENT\nDTSTART:{first}\nRRULE:{rule}\nSUMMARY:x\nEND:VEVENT"));
        e.iter().map(|e| Day::from_number(e.start.div_euclid(DAY_MIN))).map(|d| format!("{:02}{:02}", d.month, d.day)).collect()
    }

    const NEW_YORK: &str = "BEGIN:VTIMEZONE\nTZID:America/New_York\nBEGIN:DAYLIGHT\nDTSTART:20070311T020000\nTZOFFSETFROM:-0500\nTZOFFSETTO:-0400\n\
        RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU\nEND:DAYLIGHT\nBEGIN:STANDARD\nDTSTART:20071104T020000\nTZOFFSETFROM:-0400\nTZOFFSETTO:-0500\n\
        RRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU\nEND:STANDARD\nEND:VTIMEZONE\n";

    #[test]
    fn one_event_in_utc_and_a_whole_day() {
        let e = events("BEGIN:VEVENT\nDTSTART:20261207T090000Z\nDTEND:20261207T100000Z\nSUMMARY:Tea\\, biscuits \n  and talk\nBEGIN:VALARM\nSUMMARY:no\nEND:VALARM\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART;VALUE=DATE:20261208\nEND:VEVENT");
        assert_eq!(e[0], Event { title: "Tea, biscuits  and talk".into(), start: at("20261207T144500"), end: at("20261207T154500"), all_day: false });
        assert_eq!((e[1].title.as_str(), e[1].start, e[1].end, e[1].all_day), ("Занято", at("20261208"), at("20261209"), true));
    }

    #[test]
    fn a_zone_of_the_file_with_its_summer_time() {
        let one = |t: &str| events(&format!("{NEW_YORK}BEGIN:VEVENT\nDTSTART;TZID=America/New_York:{t}\nEND:VEVENT"))[0].start;
        assert_eq!(one("20260115T090000"), at("20260115T194500")); // UTC-5
        assert_eq!(one("20260715T090000"), at("20260715T184500")); // UTC-4
        assert_eq!(one("20260308T010000"), at("20260308T114500")); // the night the clocks change, before and after
        assert_eq!(one("20260308T040000"), at("20260308T134500"));
        assert_eq!(one("20261101T040000"), at("20261101T144500"));
        // one the file does not describe is taken as written
        assert_eq!(events("BEGIN:VEVENT\nDTSTART;TZID=Mars/Base:20260115T090000\nEND:VEVENT")[0].start, at("20260115T090000"));
    }

    #[test]
    fn repeating_ones() {
        assert_eq!(starts("FREQ=WEEKLY;COUNT=4;BYDAY=MO,WE", "20261207T100000"), ["1207", "1209", "1214", "1216"]);
        assert_eq!(starts("FREQ=WEEKLY;INTERVAL=2;UNTIL=20270110", "20261208T100000"), ["1208", "1222", "0105"]);
        assert_eq!(starts("FREQ=MONTHLY;BYDAY=-1FR;COUNT=3", "20261030T100000"), ["1030", "1127", "1225"]);
        assert_eq!(starts("FREQ=MONTHLY;COUNT=3", "20261031T100000"), ["1031", "1231", "0131"]); // months without a 31st are left out
        assert_eq!(starts("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1;COUNT=2", "20261130T100000"), ["1130", "1231"]);
        assert_eq!(starts("FREQ=YEARLY", "19900229T100000"), Vec::<String>::new()); // no such day: left out
        assert_eq!(starts("FREQ=YEARLY", "19881231T100000"), ["1231", "1231"]);
        assert_eq!(starts("FREQ=DAILY;INTERVAL=300", "20200101T000000"), ["0728", "0524"]);
        assert_eq!(starts("FREQ=HOURLY", "20261207T100000"), ["1207"]); // not followed: the once it says
    }

    #[test]
    fn skipped_moved_and_cancelled_times() {
        let e = events(
            "BEGIN:VEVENT\nUID:a\nDTSTART:20261207T100000Z\nRRULE:FREQ=DAILY;UNTIL=20261211T100000Z\nEXDATE:20261208T100000Z\nSUMMARY:x\nEND:VEVENT\n\
             BEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20261209T100000Z\nDTSTART:20261209T120000Z\nSUMMARY:later\nEND:VEVENT\n\
             BEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20261210T100000Z\nDTSTART:20261210T100000Z\nSTATUS:CANCELLED\nEND:VEVENT",
        );
        let v: Vec<(&str, i64)> = e.iter().map(|e| (e.title.as_str(), e.start)).collect();
        assert_eq!(v, [("x", at("20261207T154500")), ("later", at("20261209T174500")), ("x", at("20261211T154500"))]);
    }

    #[test]
    fn a_web_page_is_no_calendar_and_junk_does_no_harm() {
        assert_eq!(read("<html>", 0, 1, &|t| t), None);
        for bad in ["DTSTART:", "DTSTART:99999999", "DTSTART:20261301", "DTSTART:2026é207", "SUMMARY:x", "DTSTART:20261207Tab0000"] {
            assert!(events(&format!("BEGIN:VEVENT\n{bad}\nEND:VEVENT")).is_empty(), "{bad}");
        }
        assert_eq!(name("BEGIN:VCALENDAR\nX-WR-CALNAME:Work\\, home\n"), Some("Work, home".into()));
        assert_eq!((duration("PT1H30M"), duration("P1D"), duration("P99999999999999999999D"), duration("1H")), (Some(90), Some(1440), None, None));
    }
}
