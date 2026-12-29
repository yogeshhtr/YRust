//! topbar: the tasks on the island, kept in `%APPDATA%\YRust\todo.txt` (`[ ] 2026-12-30 18:00|text`, no date: `[ ] |text`).
//! A task with a time is a reminder of the calendar as well (rem.rs) until it is done or gone.
use crate::rem::{self, Rem};
use std::sync::{LazyLock, Mutex};

pub(super) const MOST: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Todo {
    pub text: String,
    pub due: Option<i64>, // minutes of local time since 1970 (when.rs)
    pub done: bool,
}

static LIST: LazyLock<Mutex<Vec<Todo>>> = LazyLock::new(|| Mutex::new(load()));

fn load() -> Vec<Todo> {
    let mut v: Vec<Todo> = std::fs::read_to_string(super::pages::file("todo.txt")).unwrap_or_default().lines().filter_map(from_line).collect();
    order(&mut v);
    v
}

fn from_line(l: &str) -> Option<Todo> {
    let (head, text) = l.split_once('|')?;
    let (done, when) = match head.split_at_checked(3)? {
        ("[x]", w) => (true, w.trim()),
        ("[ ]", w) => (false, w.trim()),
        _ => return None,
    };
    let due = if when.is_empty() { None } else { Some(rem::minutes(rem::line(&format!("{when}|"))?.at)) };
    (!text.trim().is_empty()).then(|| Todo { text: text.trim().to_string(), due, done })
}

fn to_line(t: &Todo) -> String {
    let when = t.due.map(|d| rem::stamp(rem::at_of(d))).unwrap_or_default();
    format!("[{}] {when}|{}\n", if t.done { 'x' } else { ' ' }, t.text)
}

/// Open tasks before done ones, those with a time first, the soonest on top; the rest as they came.
fn order(v: &mut [Todo]) {
    v.sort_by_key(|t| (t.done, !t.done && t.due.is_none(), if t.done { 0 } else { t.due.unwrap_or(0) }));
}

/// What to do and when. A time that is over, or none, leaves the words as they are.
pub(super) fn parse(input: &str, now: i64) -> Option<Todo> {
    let s: String = input.chars().map(|c| if c == '|' || c.is_control() { ' ' } else { c }).collect();
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let today = crate::when::Day::from_number(now.div_euclid(crate::when::DAY_MIN));
    let (text, due) = match crate::when::read(s, today, now) {
        Ok((what, at)) if !what.is_empty() => (what, Some(at)),
        _ => (s.to_string(), None),
    };
    Some(Todo { text, due, done: false })
}

fn reminder(t: &Todo) -> Option<Rem> {
    Some(Rem { at: rem::at_of(t.due?), text: t.text.clone() })
}

fn change(f: impl FnOnce(&mut Vec<Todo>)) {
    let mut v = LIST.lock().unwrap();
    f(&mut v);
    order(&mut v);
    let f = super::pages::file("todo.txt");
    let _ = f.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(f, v.iter().map(to_line).collect::<String>());
}

pub(super) fn list() -> Vec<Todo> {
    LIST.lock().unwrap().clone()
}

/// false: there is nothing to add, or no room for it.
pub(super) fn add(input: &str, now: i64) -> bool {
    let Some(t) = parse(input, now).filter(|_| LIST.lock().unwrap().len() < MOST) else { return false };
    if let Some(r) = reminder(&t) {
        rem::add(r);
    }
    change(|v| v.insert(0, t));
    true
}

pub(super) fn toggle(i: usize, now: i64) {
    change(|v| {
        let Some(t) = v.get_mut(i) else { return };
        t.done = !t.done;
        match reminder(t) {
            Some(r) if t.done => rem::remove(&r),
            Some(r) if t.due.is_some_and(|d| d > now) => rem::add(r),
            _ => {}
        }
    });
}

pub(super) fn remove(i: usize) {
    change(|v| {
        if i < v.len() {
            if let Some(r) = reminder(&v.remove(i)) {
                rem::remove(&r);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: (i32, i32, i32, i32, i32) = (2026, 12, 7, 14, 5); // a Monday

    #[test]
    fn a_task_takes_its_time_from_the_words() {
        let now = rem::minutes(NOW);
        let t = parse("pay rent friday", now).unwrap();
        assert_eq!((t.text.as_str(), t.due.map(rem::at_of)), ("pay rent", Some((2026, 12, 11, 9, 0))));
        assert_eq!(parse(" buy milk ", now), Some(Todo { text: "buy milk".into(), due: None, done: false }));
        assert_eq!(parse("report today 9am", now).unwrap().due, None); // over already
        assert_eq!(parse("6pm", now).unwrap().text, "6pm"); // a time and nothing to do
        assert_eq!(parse("  ", now), None);
    }

    #[test]
    fn the_file_keeps_everything() {
        for t in [
            Todo { text: "pay rent".into(), due: Some(rem::minutes((2027, 1, 2, 3, 4))), done: false },
            Todo { text: "भाडा तिर्ने".into(), due: None, done: true },
        ] {
            assert_eq!(from_line(to_line(&t).trim_end()), Some(t));
        }
        for junk in ["", "[ ]", "x|y", "[ ] tomorrow|y", "[ ] |", "भाडा|x"] {
            assert_eq!(from_line(junk), None, "{junk}");
        }
    }

    #[test]
    fn open_ones_with_a_time_come_first() {
        let t = |text: &str, due, done| Todo { text: text.into(), due, done };
        let mut v = vec![t("done", Some(1), true), t("new", None, false), t("late", Some(9), false), t("old", None, false), t("soon", Some(5), false)];
        order(&mut v);
        assert_eq!(v.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["soon", "late", "new", "old", "done"]);
    }
}
