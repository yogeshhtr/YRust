//! topbar: the pages of the open island beside its own: tasks, notes and the file shelf, with a strip of buttons under them.
//! The idea and the reading of the dates (when.rs) are PixelPerch's. One line is typed at a time: a click in the field gives the
//! island the keyboard, Esc or a click elsewhere gives it back.
use super::*;

pub(super) const STRIP: f32 = 30.0; // logical px, as SIZE
const SIZE: (f32, f32) = (340.0, 250.0); // with the strip
pub(super) const ROWS: usize = 6;
const ROW_H: i32 = 26;
const LINES: usize = 9; // of the notes
const MOST_TYPED: usize = 200;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Page {
    Home,
    Todo,
    Notes,
    Files,
    Weather,
    Time, // screen time
}

const PAGES: [Page; 6] = [Page::Home, Page::Todo, Page::Notes, Page::Files, Page::Weather, Page::Time];
const TAB: i32 = 44;

/// What can be clicked.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Spot {
    Tab(Page),
    Add,
    Field,
    Tick(usize),
    Del(usize),
    Row(usize),
    Open, // the notes, in Notepad
    All,  // the handle that drags every file
    Copy,
    Clear,
    Count, // screen time: begin, or stop and forget
}

thread_local! {
    static PAGE: Cell<Page> = const { Cell::new(Page::Home) };
    static AT: Cell<(i32, i32)> = const { Cell::new((-1, -1)) }; // the pointer on the island, window px
    static FIRST: Cell<usize> = const { Cell::new(0) }; // the row the list starts with
    static TEXT: RefCell<String> = const { RefCell::new(String::new()) };
    static TYPING: Cell<bool> = const { Cell::new(false) };
    static BACK: Cell<HWND> = const { Cell::new(null_mut()) }; // the window that had the keyboard
    static DRAGGING: Cell<bool> = const { Cell::new(false) }; // files of the shelf are being carried out
    static NOTES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) }; // the last lines of the notes
}

/// A file of the pages. Next to YRust's other files of the user.
pub(super) fn file(name: &str) -> PathBuf {
    crate::options::appdata_file("YRust").join(name)
}

pub(super) fn on() -> bool {
    crate::opt(Opt::IslandPlain) == 0
}

/// How much the open island is taller by the strip, logical px.
pub(super) fn strip() -> f32 {
    if on() { STRIP } else { 0.0 }
}

pub(super) fn away() -> bool {
    on() && PAGE.get() != Page::Home
}

/// The size of the open island, whose own page is `home`.
pub(super) fn size(home: (f32, f32)) -> (f32, f32) {
    if away() { SIZE } else { (home.0, home.1 + strip()) }
}

/// It must not close now, wherever the pointer is.
pub(super) fn busy() -> bool {
    TYPING.get() || DRAGGING.get()
}

fn caret_on() -> bool {
    (unsafe { GetTickCount64() } / 530) & 1 == 0
}

/// Where the pointer is, asked on every tick; true: something under it, or the caret, has to be drawn again.
pub(super) unsafe fn pointer(h: HWND, at: Option<(i32, i32)>) -> bool {
    thread_local!(static DRAWN: Cell<(Option<Spot>, bool)> = const { Cell::new((None, false)) });
    AT.set(at.unwrap_or((-1, -1)));
    if !on() {
        return false;
    }
    let mut r: RECT = zeroed();
    GetClientRect(h, &mut r);
    let look = (at.and_then(|at| under(&all_spots(r.right, r.bottom), at)), TYPING.get() && caret_on());
    DRAWN.replace(look) != look
}

/// Files are being dragged somewhere on the screen: the shell draws them on a window of its own. The bar may run elevated, and
/// then it hears nothing of a drag before the drop.
pub(super) unsafe fn files_in_the_air() -> bool {
    !DRAGGING.get() && ["SysDragImage32", "SysDragImage"].iter().any(|c| {
        let w = FindWindowW(wide(c).as_ptr(), null());
        !w.is_null() && IsWindowVisible(w) != 0
    })
}

pub(super) fn show_files() {
    go(Page::Files);
}

/// The island opens: with its own page.
pub(super) fn opened() {
    go(Page::Home);
}

fn go(p: Page) {
    if PAGE.replace(p) != p {
        FIRST.set(0); // what was typed stays: it can go on another page
    }
    if p == Page::Weather {
        weather::refresh(super::now());
    }
    if p == Page::Notes {
        NOTES.set(last_lines(LINES));
    }
}

/// The last lines of the notes.
pub(super) fn last_lines(most: usize) -> Vec<String> {
    let s = std::fs::read(file("notes.md")).unwrap_or_default();
    let s = String::from_utf8_lossy(&s);
    let mut v: Vec<String> = s.lines().rev().filter(|l| !l.trim().is_empty()).take(most).map(|l| l.trim_start_matches('\u{FEFF}').to_string()).collect();
    v.reverse();
    v
}

/// Takes files dropped on the island (its window accepts them as WM_DROPFILES: an elevated one gets no OLE drops).
pub(super) unsafe fn accept_drops(h: HWND) {
    DragAcceptFiles(h, 1);
    for msg in [WM_DROPFILES, 0x49 /* WM_COPYGLOBALDATA */] {
        ChangeWindowMessageFilterEx(h, msg, MSGFLT_ALLOW, null_mut());
    }
}

fn count(p: Page) -> usize {
    match p {
        Page::Todo => todo::list().len(),
        Page::Files => files::with(|l| l.len()),
        Page::Time => screentime::on() as usize,
        _ => 0,
    }
}

/// Everything that can be clicked, in window px; of two that overlap the first counts. `top`: above the content; `rows`: how many
/// the list has; `first`: the one it starts with.
fn spots(w: i32, h: i32, top: i32, page: Page, typed: bool, rows: usize, first: usize) -> Vec<(RECT, Spot)> {
    let mut v = Vec::with_capacity(PAGES.len() + 3 * ROWS);
    let mut put = |left: i32, t: i32, right: i32, b: i32, s: Spot| v.push((RECT { left, top: t, right, bottom: b }, s));
    let (y0, tab) = (h - sc(STRIP as i32), sc(TAB));
    for (i, p) in PAGES.into_iter().enumerate() {
        let x = w / 2 - PAGES.len() as i32 * tab / 2 + i as i32 * tab;
        put(x + sc(3), y0, x + tab - sc(3), y0 + sc(24), Spot::Tab(p));
    }
    let (l, r, y) = (sc(14), w - sc(14), top + sc(12));
    match page {
        Page::Home => return v,
        Page::Files if rows > 0 => {
            put(r - sc(46), y, r, y + sc(28), Spot::Clear);
            put(r - sc(96), y, r - sc(50), y + sc(28), Spot::Copy);
            put(l, y, r - sc(100), y + sc(28), Spot::All);
        }
        Page::Files => {}
        Page::Time => {
            if rows > 0 {
                put(r - sc(50), y - sc(2), r, y + sc(20), Spot::Count);
            } else {
                put(w / 2 - sc(60), y0 - sc(60), w / 2 + sc(60), y0 - sc(32), Spot::Count);
            }
            return v;
        }
        Page::Todo | Page::Notes | Page::Weather => {
            if typed {
                put(r - sc(28), y, r, y + sc(28), Spot::Add);
            }
            put(l, y, r, y + sc(28), Spot::Field);
        }
    }
    let y = y + sc(36);
    if page == Page::Weather {
        return v;
    }
    if page == Page::Notes {
        put(l, y, r, y0 - sc(4), Spot::Open);
        return v;
    }
    for i in first..rows.min(first + ROWS) {
        let y = y + (i - first) as i32 * sc(ROW_H);
        let b = y + sc(ROW_H);
        put(r - sc(24), y, r, b, Spot::Del(i));
        if page == Page::Todo {
            put(l, y, l + sc(26), b, Spot::Tick(i));
        }
        put(l, y, r, b, Spot::Row(i));
    }
    v
}

fn first_row(rows: usize) -> usize {
    FIRST.get().min(rows.saturating_sub(ROWS))
}

fn all_spots(w: i32, h: i32) -> Vec<(RECT, Spot)> {
    let (p, top) = (PAGE.get(), if notch() { sc(NOTCH_EXTRA as i32) } else { 0 });
    let rows = count(p);
    spots(w, h, top, p, TEXT.with_borrow(|t| !t.is_empty()), rows, first_row(rows))
}

fn under(v: &[(RECT, Spot)], (x, y): (i32, i32)) -> Option<Spot> {
    v.iter().find(|(r, _)| hit(r, x, y)).map(|s| s.1)
}

/// "18:00", "Tomorrow 18:00", "Fri 18:00", "12 Jan".
pub(super) unsafe fn due_text(due: i64, now: i64) -> String {
    let at = crate::rem::at_of(due);
    let day = crate::when::Day::from_number(due.div_euclid(crate::when::DAY_MIN));
    let days = due.div_euclid(crate::when::DAY_MIN) - now.div_euclid(crate::when::DAY_MIN);
    let clock = format!("{:02}:{:02}", at.3, at.4);
    let picture = match days {
        0 => return clock,
        1 => return format!("{} {clock}", t!("Завтра", "Tomorrow")),
        2..=6 => "ddd",
        _ => "d MMM",
    };
    let day = day_text(day, picture);
    if days > 1 && days < 7 { format!("{day} {clock}") } else { day }
}

/// A day as Windows writes it: "ddd", "d MMM".
pub(super) unsafe fn day_text(d: crate::when::Day, picture: &str) -> String {
    let t = SYSTEMTIME { wYear: d.year as u16, wMonth: d.month.into(), wDay: d.day.into(), ..zeroed() };
    let mut b = [0u16; 32];
    let n = GetDateFormatW(0x0400, 0, &t, wide(picture).as_ptr(), b.as_mut_ptr(), 32).max(1) as usize - 1;
    String::from_utf16_lossy(&b[..n])
}

/// The colours the island draws with.
pub(super) struct Colours {
    pub bg: u32,
    pub white: u32,
    pub dim: u32,
    pub accent: u32,
}

/// The strip, and the page unless it is the island's own. `h`: the whole window.
pub(super) unsafe fn draw(dc: HDC, w: i32, h: i32, c: &Colours, fonts: &Fonts) {
    let v = all_spots(w, h);
    let hot = under(&v, AT.get());
    let page = PAGE.get();
    let wash = |k: f32| mix(c.bg, c.white, k);
    let now = crate::rem::minutes(crate::rem::now());
    let list = if page == Page::Todo { todo::list() } else { vec![] };
    // the strip waits until there is room for it under the content
    let strip = h >= sc(if page == Page::Home { EXPANDED_IDLE.1 + STRIP - 4.0 } else { SIZE.1 - 4.0 } as i32);
    for (r, s) in &v {
        let lit = hot == Some(*s);
        match *s {
            Spot::Tab(p) => {
                if !strip {
                    continue;
                }
                if p == page || lit {
                    round_fill(dc, *r, wash(if p == page { 0.18 } else { 0.10 }), (r.bottom - r.top) as f32);
                }
                let g = match p {
                    Page::Home => "\u{E80F}",
                    Page::Todo => "\u{E9D5}",
                    Page::Notes => "\u{E70B}",
                    Page::Files => "\u{E8B7}",
                    Page::Weather => "\u{E706}",
                    Page::Time => "\u{E823}",
                };
                SelectObject(dc, fonts.glyph);
                text(dc, g, *r, if p == page { c.accent } else { c.white }, DT_CENTER);
            }
            Spot::Field => {
                round_fill(dc, *r, wash(if TYPING.get() { 0.16 } else if lit { 0.13 } else { 0.09 }), sc(14) as f32);
                field(dc, *r, page, now, c, fonts);
            }
            Spot::Add => {} // over the field: below
            Spot::Tick(i) => {
                let done = list.get(i).is_some_and(|t| t.done);
                SelectObject(dc, fonts.glyph);
                text(dc, if done { "\u{E73D}" } else { "\u{E739}" }, *r, if done { c.dim } else if lit { c.accent } else { c.white }, DT_CENTER);
            }
            Spot::Del(i) => {
                // the row's button shows with the pointer on the row
                if matches!(hot, Some(Spot::Del(n) | Spot::Row(n) | Spot::Tick(n)) if n == i) {
                    SelectObject(dc, fonts.glyph);
                    text(dc, "\u{E711}", *r, if lit { c.white } else { c.dim }, DT_CENTER);
                }
            }
            Spot::Row(i) => row(dc, *r, i, &list, matches!(hot, Some(Spot::Del(n) | Spot::Row(n) | Spot::Tick(n)) if n == i), now, c, fonts),
            Spot::Open => {
                SelectObject(dc, fonts.small);
                let lines = NOTES.with_borrow(Clone::clone);
                for (i, l) in lines.iter().enumerate() {
                    let y = r.top + i as i32 * sc(17);
                    text(dc, l, RECT { left: r.left + sc(4), top: y, right: r.right - sc(4), bottom: y + sc(17) }, if lit { c.white } else { c.dim }, DT_LEFT);
                }
                if lines.is_empty() || lit {
                    let y = r.bottom - sc(20);
                    let tip = RECT { left: r.right - sc(120), top: y, right: r.right, bottom: y + sc(20) };
                    round_fill(dc, tip, wash(0.18), sc(12) as f32);
                    text(dc, t!("Открыть в Блокноте", "Open in Notepad"), tip, c.white, DT_CENTER);
                }
            }
            Spot::All => {
                SelectObject(dc, fonts.semi);
                let n = count(Page::Files);
                let what = if n == 1 { t!("1 файл: перетащите", "1 file: drag it out").to_string() } else { tf!("{} файлов: перетащите все", "{} files: drag them all", n) };
                text(dc, &what, RECT { left: r.left + sc(4), ..*r }, if lit { c.accent } else { c.white }, DT_LEFT);
            }
            Spot::Copy | Spot::Clear | Spot::Count => {
                round_fill(dc, *r, wash(if lit { 0.22 } else { 0.11 }), sc(14) as f32);
                SelectObject(dc, fonts.small);
                let what = match *s {
                    Spot::Copy => t!("Копия", "Copy"),
                    Spot::Count if !screentime::on() => t!("Начать считать", "Start counting"),
                    _ => t!("Очистить", "Clear"),
                };
                text(dc, what, *r, c.white, DT_CENTER);
            }
        }
    }
    if let Some((r, _)) = v.iter().find(|s| s.1 == Spot::Add) {
        SelectObject(dc, fonts.glyph);
        text(dc, "\u{E710}", *r, if hot == Some(Spot::Add) { c.white } else { c.accent }, DT_CENTER);
    }
    match page {
        Page::Weather => return weather_page(dc, w, c, fonts),
        Page::Time if screentime::on() => return time_page(dc, w, c, fonts),
        _ => {}
    }
    let empty = match page {
        Page::Time => t!("Сколько времени какая программа впереди. Считается и хранится только здесь", "Counts how long you use each app, on this PC only"),
        Page::Todo if list.is_empty() => t!("Задач нет", "Nothing to do"),
        Page::Files if count(page) == 0 => t!("Перетащите файлы сюда, а потом — куда нужно", "Drop files here, then drag them where you need them"),
        _ => return,
    };
    SelectObject(dc, fonts.small);
    text(dc, empty, RECT { left: sc(14), top: sc(90), right: w - sc(14), bottom: sc(120) }, c.dim, DT_CENTER);
}

pub(super) unsafe fn weather_page(dc: HDC, w: i32, c: &Colours, fonts: &Fonts) {
    let (l, r) = (sc(18), w - sc(18));
    let s = weather::state();
    let Some(now) = s.report else {
        SelectObject(dc, fonts.small);
        let what = match s.trouble {
            _ if s.busy => t!("Узнаю погоду…", "Asking for the weather…"),
            Some(weather::Trouble::NoSuchPlace) => t!("Такого места не нашлось", "No such place was found"),
            Some(weather::Trouble::Offline) => t!("Нет ответа от Open-Meteo", "Open-Meteo does not answer"),
            None => t!("Название места отправляется на open-meteo.com, больше ничего", "The place is sent to open-meteo.com, nothing else is"),
        };
        return text(dc, what, RECT { left: l, top: sc(90), right: r, bottom: sc(120) }, c.dim, DT_CENTER);
    };
    let emoji = |px: i32| CreateFontW(-sc(px), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI Emoji").as_ptr());
    let (large, small) = (emoji(28), emoji(17));
    let (glyph, words) = weather::describe(now.code, now.is_day);
    let old = SelectObject(dc, large);
    text(dc, glyph, RECT { left: l, top: sc(50), right: l + sc(44), bottom: sc(92) }, c.accent, DT_CENTER);
    SelectObject(dc, fonts.big);
    let deg = |t: f64| weather::degrees(t, now.fahrenheit);
    text(dc, &format!("{}{}", deg(now.now), if now.fahrenheit { "F" } else { "C" }), RECT { left: l + sc(52), top: sc(50), right: l + sc(134), bottom: sc(92) }, c.white, DT_LEFT);
    let right = RECT { left: l + sc(138), top: sc(52), right: r, bottom: sc(71) };
    SelectObject(dc, fonts.semi);
    text(dc, &now.place, right, c.white, DT_LEFT);
    SelectObject(dc, fonts.small);
    text(dc, &tf!("{words}, ощущается {}", "{words}, feels {}", deg(now.feels)), RECT { top: sc(71), bottom: sc(90), ..right }, c.dim, DT_LEFT);
    let each = (r - l) / now.days.len().max(1) as i32;
    for (i, d) in now.days.iter().enumerate() {
        let x = l + i as i32 * each;
        let at = |top: i32, bottom: i32| RECT { left: x, top: sc(top), right: x + each, bottom: sc(bottom) };
        SelectObject(dc, fonts.small);
        text(dc, &day_text(d.day, "ddd"), at(106, 124), c.dim, DT_CENTER);
        text(dc, &format!("{}  {}", deg(d.high), deg(d.low)), at(156, 174), c.white, DT_CENTER);
        SelectObject(dc, small);
        text(dc, weather::describe(d.code, true).0, at(126, 154), c.accent, DT_CENTER);
    }
    SelectObject(dc, old);
    DeleteObject(large);
    DeleteObject(small);
}

/// Today's hours, a bar for each of the last seven days, and the apps used most today.
pub(super) unsafe fn time_page(dc: HDC, w: i32, c: &Colours, fonts: &Fonts) {
    let (l, r) = (sc(18), w - sc(18));
    let (days, apps) = screentime::week();
    let today = days[days.len() - 1];
    SelectObject(dc, fonts.semi);
    text(dc, &tf!("Сегодня: {}", "Today: {}", screentime::text(today)), RECT { left: l, top: sc(10), right: r - sc(60), bottom: sc(32) }, c.white, DT_LEFT);
    let most = days.iter().copied().max().unwrap_or(0).max(1);
    let (each, base, tall) = ((r - l) / days.len() as i32, sc(80), sc(42));
    let number = crate::rem::minutes(crate::rem::now()).div_euclid(crate::when::DAY_MIN) - screentime::WEEK + 1;
    SelectObject(dc, fonts.small);
    for (i, secs) in days.iter().enumerate() {
        let x = l + i as i32 * each;
        let high = ((tall as i64 * i64::from(*secs) / i64::from(most)) as i32).max(sc(2));
        let last = i == days.len() - 1;
        round_fill(dc, RECT { left: x + sc(8), top: base - high, right: x + each - sc(8), bottom: base }, if last { c.accent } else { mix(c.bg, c.white, 0.25) }, sc(5) as f32);
        text(dc, &day_text(crate::when::Day::from_number(number + i as i64), "ddd"), RECT { left: x, top: base + sc(2), right: x + each, bottom: base + sc(18) }, c.dim, DT_CENTER);
    }
    for (i, (app, secs)) in apps.iter().take(5).enumerate() {
        let y = sc(106) + i as i32 * sc(21);
        let row = RECT { left: l, top: y, right: r, bottom: y + sc(19) };
        let full = i64::from(r - l) * i64::from(*secs) / i64::from(apps[0].1.max(1));
        round_fill(dc, RECT { left: l - sc(4), right: l - sc(4) + (full as i32).max(sc(10)), ..row }, mix(c.bg, c.accent, 0.2), sc(8) as f32);
        text(dc, app, RECT { left: l + sc(4), right: r - sc(84), ..row }, c.white, DT_LEFT);
        text(dc, &screentime::text(*secs), RECT { left: r - sc(80), ..row }, c.dim, DT_RIGHT);
    }
}

/// The typed line, its end when it is longer than the field, and the time read from it.
unsafe fn field(dc: HDC, r: RECT, page: Page, now: i64, c: &Colours, fonts: &Fonts) {
    let s = TEXT.with_borrow(Clone::clone);
    let mut inner = RECT { left: r.left + sc(10), right: r.right - sc(if s.is_empty() { 8 } else { 30 }), ..r };
    if s.is_empty() && !TYPING.get() {
        SelectObject(dc, fonts.small);
        let hint = match page {
            Page::Todo => t!("Новая задача: оплатить счёт friday 6pm", "Add a task: pay rent friday 6pm"),
            Page::Weather if weather::state().report.is_some() => t!("Другое место", "Another place"),
            Page::Weather => t!("Ваш город: Kathmandu", "Your town: Kathmandu"),
            _ => t!("Новая строка заметок", "Add a line to your notes"),
        };
        return text(dc, hint, inner, c.dim, DT_LEFT);
    }
    if let Some(due) = Some(page).filter(|p| *p == Page::Todo).and_then(|_| todo::parse(&s, now)).and_then(|t| t.due) {
        let when = due_text(due, now);
        let ww = text_size(dc, fonts.small, &when).0;
        text(dc, &when, RECT { left: inner.right - ww - sc(4), ..inner }, c.accent, DT_RIGHT);
        inner.right -= ww + sc(12);
    }
    let caret = if TYPING.get() && caret_on() { "|" } else { "" };
    let mut tail: &str = s.char_indices().rev().nth(59).map_or(s.as_str(), |(i, _)| &s[i..]);
    while text_size(dc, fonts.small, &format!("{tail}|")).0 > inner.right - inner.left && !tail.is_empty() {
        tail = &tail[tail.chars().next().map_or(0, char::len_utf8)..];
    }
    SelectObject(dc, fonts.small);
    text(dc, &format!("{tail}{caret}"), inner, c.white, DT_LEFT);
}

unsafe fn row(dc: HDC, r: RECT, i: usize, list: &[todo::Todo], lit: bool, now: i64, c: &Colours, fonts: &Fonts) {
    let mut inner = RECT { left: r.left + sc(28), right: r.right - sc(if lit { 28 } else { 4 }), ..r };
    if PAGE.get() == Page::Todo {
        let Some(t) = list.get(i) else { return };
        if let Some(d) = t.due.filter(|_| !t.done) {
            let when = due_text(d, now);
            let ww = text_size(dc, fonts.small, &when).0;
            text(dc, &when, RECT { left: inner.right - ww - sc(2), ..inner }, if d < now { rgb(255, 69, 58) } else { c.accent }, DT_RIGHT);
            inner.right -= ww + sc(10);
        }
        SelectObject(dc, fonts.small);
        return text(dc, &t.text, inner, if t.done { c.dim } else { c.white }, DT_LEFT);
    }
    files::with(|l| {
        let Some(k) = l.get(i) else { return };
        let d = sc(16);
        DrawIconEx(dc, r.left + sc(5), (r.top + r.bottom - d) / 2, k.icon, d, d, 0, null_mut(), DI_NORMAL);
        SelectObject(dc, fonts.small);
        text(dc, k.name(), inner, if lit { c.accent } else { c.white }, DT_LEFT);
    });
}

unsafe fn start_typing(h: HWND) {
    if !TYPING.replace(true) {
        BACK.set(GetForegroundWindow());
        SetWindowLongW(h, GWL_EXSTYLE, (GetWindowLongW(h, GWL_EXSTYLE) as u32 & !WS_EX_NOACTIVATE) as i32);
    }
    SetForegroundWindow(h);
    SetFocus(h);
}

/// The keyboard goes back to the window that had it, unless another one has taken it.
pub(super) unsafe fn stop_typing(h: HWND) {
    if TYPING.replace(false) {
        SetWindowLongW(h, GWL_EXSTYLE, (GetWindowLongW(h, GWL_EXSTYLE) as u32 | WS_EX_NOACTIVATE) as i32);
        if GetForegroundWindow() == h && IsWindow(BACK.get()) != 0 {
            SetForegroundWindow(BACK.get());
        }
    }
}

/// Takes the typed line: a task, or a line at the end of the notes.
fn commit() {
    let s = TEXT.take();
    let ok = match PAGE.get() {
        Page::Todo => todo::add(&s, crate::rem::minutes(crate::rem::now())),
        Page::Notes => s.trim().is_empty() || add_note(s.trim()).is_ok(),
        Page::Weather => {
            if !s.trim().is_empty() {
                weather::set_place(s.trim(), super::now());
            }
            true
        }
        _ => true,
    };
    if !ok {
        TEXT.set(s); // not lost
    }
    if PAGE.get() == Page::Notes {
        go(Page::Notes);
    }
}

pub(super) fn add_note(s: &str) -> std::io::Result<()> {
    use std::io::Write;
    let f = file("notes.md");
    let _ = f.parent().map(std::fs::create_dir_all);
    let old = std::fs::read(&f).unwrap_or_default();
    let gap = if old.is_empty() || old.ends_with(b"\n") { "" } else { "\r\n" };
    std::fs::OpenOptions::new().create(true).append(true).open(f)?.write_all(format!("{gap}{s}\r\n").as_bytes())
}

/// The notes in YRust's Notepad, else in Windows' own. Never with the bar's own rights.
pub(super) fn open_notes() {
    let f = file("notes.md");
    if !f.exists() {
        let _ = f.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(&f, "");
    }
    let dir = |v: &str| PathBuf::from(std::env::var_os(v).unwrap_or_default());
    let (own, path) = (dir("ProgramFiles").join(r"wintools\wintools.exe"), f.to_string_lossy());
    unsafe { AllowSetForegroundWindow(u32::MAX) }; // ASFW_ANY
    if own.is_file() {
        yrust_common::launch::executable_args(&own, &["notepad", &path]);
    } else {
        yrust_common::launch::executable_args(&dir("SystemRoot").join(r"System32\notepad.exe"), &[&path]);
    }
}

unsafe fn carry(h: HWND, what: Vec<String>) {
    DRAGGING.set(true);
    files::drag(h, &what);
    DRAGGING.set(false);
}

/// A click on the pages. false: it is not theirs.
unsafe fn click(h: HWND, x: i32, y: i32) -> bool {
    let mut r: RECT = zeroed();
    GetClientRect(h, &mut r);
    let s = under(&all_spots(r.right, r.bottom), (x, y));
    let now = crate::rem::minutes(crate::rem::now());
    if !matches!(s, Some(Spot::Field | Spot::Add)) {
        stop_typing(h);
    }
    match s {
        None => return away(),
        Some(Spot::Tab(p)) => go(p),
        Some(Spot::Field) => start_typing(h),
        Some(Spot::Add) => commit(),
        Some(Spot::Tick(i)) => todo::toggle(i, now),
        Some(Spot::Del(i)) if PAGE.get() == Page::Todo => todo::remove(i),
        Some(Spot::Del(i)) => files::remove(i),
        Some(Spot::Open) => open_notes(),
        Some(Spot::Copy) => {
            if files::copy() {
                ST.with_borrow_mut(|s| (s.hover, s.pinned, s.block) = (false, false, true)); // out of the way of the paste
            }
        }
        Some(Spot::Clear) => files::clear(),
        Some(Spot::Count) => screentime::set(!screentime::on()),
        Some(s @ (Spot::Row(_) | Spot::All)) if PAGE.get() == Page::Files => {
            let mut p = POINT { x, y };
            ClientToScreen(h, &mut p);
            let all = files::paths();
            let one = if let Spot::Row(i) = s { all.get(i).cloned() } else { None };
            if DragDetect(h, p) != 0 {
                carry(h, one.map_or(all, |p| vec![p]));
            } else if let Some(p) = one {
                crate::activate::open(&wide(&p));
            }
        }
        Some(Spot::Row(_) | Spot::All) => {}
    }
    true
}

/// The island's window messages that are the pages' business; None: they are not. The island is drawn again after one.
pub(super) unsafe fn message(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if !on() {
        return None;
    }
    match msg {
        WM_LBUTTONDOWN if click(h, (lp & 0xFFFF) as i16 as i32, (lp >> 16 & 0xFFFF) as i16 as i32) => {}
        WM_CHAR if TYPING.get() => match char::from_u32(wp as u32) {
            Some('\r') => commit(),
            Some('\u{8}') => _ = TEXT.with_borrow_mut(String::pop),
            Some(c) if !c.is_control() => TEXT.with_borrow_mut(|t| if t.chars().count() < MOST_TYPED { t.push(c) }),
            _ => {}
        },
        WM_KEYDOWN if TYPING.get() && wp as u16 == VK_ESCAPE => stop_typing(h),
        WM_KILLFOCUS => stop_typing(h),
        WM_MOUSEWHEEL if away() => {
            let rows = count(PAGE.get());
            let step = if (wp >> 16) as i16 > 0 { -1 } else { 1 };
            FIRST.set(first_row(rows).saturating_add_signed(step).min(rows.saturating_sub(ROWS)));
        }
        WM_DROPFILES => {
            let dropped = crate::pins::dropped_files(wp as HDROP);
            DragFinish(wp as HDROP);
            show_files();
            files::add(dropped);
        }
        _ => return None,
    }
    ST.with_borrow_mut(|s| (s.dirty, s.moved) = (true, super::now()));
    SetTimer(h, TIMER, FRAME_MS, None);
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_on_the_island_and_a_click_finds_it() {
        let (w, h) = (sc(SIZE.0 as i32), sc(SIZE.1 as i32));
        for page in PAGES {
            for (rows, first) in [(0, 0), (3, 0), (40, 34)] {
                let v = spots(w, h, 0, page, true, rows, first);
                for (r, s) in &v {
                    assert!(r.left >= 0 && r.right <= w && r.top >= 0 && r.bottom <= h && r.left < r.right && r.top < r.bottom, "{s:?}");
                    // each has a place of its own, whatever lies under it
                    assert!((r.left..r.right).any(|x| under(&v, (x, (r.top + r.bottom) / 2)) == Some(*s)), "{s:?}");
                }
                let last = v.iter().filter(|s| matches!(s.1, Spot::Row(_))).map(|s| s.0.bottom).max().unwrap_or(0);
                assert!(last <= h - sc(STRIP as i32), "the rows end above the strip");
            }
        }
    }

    #[test]
    fn the_strip_fits_the_islands_own_page() {
        for home in [EXPANDED, EXPANDED_IDLE] {
            let v = spots(sc(home.0 as i32), sc((home.1 + STRIP) as i32), 0, Page::Home, false, 0, 0);
            assert_eq!(v.len(), PAGES.len());
            assert!(v.iter().all(|(r, _)| r.left > 0 && r.right < sc(home.0 as i32) && r.top >= sc(home.1 as i32)));
        }
    }

    #[test]
    fn times_are_short() {
        let now = crate::rem::minutes((2026, 12, 7, 14, 5));
        assert_eq!(unsafe { due_text(crate::rem::minutes((2026, 12, 7, 18, 0)), now) }, "18:00");
        assert_eq!(unsafe { due_text(crate::rem::minutes((2026, 12, 8, 9, 5)), now) }, "Завтра 09:05");
    }
}
