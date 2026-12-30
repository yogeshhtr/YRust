//! topbar: widgets on the desktop: clock, month, what is coming up, weather, to-do, notes, the PC. Small windows right above the
//! desktop's icons and under every program. They show what the island's pages and the calendar hold, and are drawn only when that
//! changes. Which ones there are and where (desk/spots.rs): `%APPDATA%\YRust\widgets.txt`, a line for each. Nothing but the user
//! moves one: not Windows when a screen goes to sleep, not another program.
use super::{*, pages::Colours};
use crate::when::{DAY_MIN, Day};

mod more;
mod spots;
use spots::Spot;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Kind {
    Clock,
    Month,
    Ahead,
    Weather,
    Todo,
    Notes,
    Pc,
    Player,
    Batteries,
    Drives,
    Times, // the time in other cities
    Picture,
    Screen, // screen time
}

pub(crate) const KINDS: [Kind; 13] = [
    Kind::Clock, Kind::Month, Kind::Ahead, Kind::Weather, Kind::Todo, Kind::Notes, Kind::Pc, Kind::Player, Kind::Batteries, Kind::Drives,
    Kind::Times, Kind::Picture, Kind::Screen,
];
const CLASS: &str = "topbar_desk_widget";
const GAP: i32 = 16; // logical px, between widgets and to the screen's edge
const HEAD: i32 = 36; // the title's height
const ROW: i32 = 24;
const TASKS: usize = 6;
const COMING: usize = 5;
const LINES: usize = 7; // of the notes
const DAYS_AHEAD: i64 = 14;
const MOST_TYPED: usize = 200;
const LOCK_LINE: &str = "locked";

struct Widget {
    kind: Kind,
    on: bool,
    at: Option<Spot>, // None: a free place is looked for
    hwnd: HWND,
    drawn: String, // what it showed last
}

struct Press {
    pointer: (i32, i32),
    window: (i32, i32),
    far: bool, // it was a drag, not a click
}

thread_local! {
    static ALL: RefCell<Vec<Widget>> = const { RefCell::new(Vec::new()) }; // empty: not read from the file yet
    static PRESS: RefCell<Option<Press>> = const { RefCell::new(None) };
    static PLACING: Cell<bool> = const { Cell::new(false) }; // the change of place or order under way is our own
    static LOCKED: Cell<bool> = const { Cell::new(false) }; // they cannot be dragged
    static TYPING: Cell<Option<Kind>> = const { Cell::new(None) };
    static TEXT: RefCell<String> = const { RefCell::new(String::new()) };
    static BACK: Cell<HWND> = const { Cell::new(null_mut()) }; // the window that had the keyboard
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Clock => "clock",
            Kind::Month => "month",
            Kind::Ahead => "ahead",
            Kind::Weather => "weather",
            Kind::Todo => "todo",
            Kind::Notes => "notes",
            Kind::Pc => "pc",
            Kind::Player => "player",
            Kind::Batteries => "batteries",
            Kind::Drives => "drives",
            Kind::Times => "times",
            Kind::Picture => "picture",
            Kind::Screen => "screentime",
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Kind::Clock => t!("Часы", "Clock"),
            Kind::Month => t!("Месяц", "Month"),
            Kind::Ahead => t!("Скоро", "Coming up"),
            Kind::Weather => t!("Погода", "Weather"),
            Kind::Todo => t!("Задачи", "To-do"),
            Kind::Notes => t!("Заметки", "Notes"),
            Kind::Pc => t!("Процессор, память, сеть", "Processor, memory, network"),
            Kind::Player => t!("Плеер", "Now playing"),
            Kind::Batteries => t!("Батареи", "Batteries"),
            Kind::Drives => t!("Диски", "Drives"),
            Kind::Times => t!("Время в других городах", "World clocks"),
            Kind::Picture => t!("Фото", "Photos"),
            Kind::Screen => t!("Экранное время", "Screen time"),
        }
    }

    /// Logical px.
    fn size(self) -> (i32, i32) {
        match self {
            Kind::Clock => (240, if crate::opt(Opt::NepaliDate) != 0 { 112 } else { 94 }),
            Kind::Month => (240, HEAD + 20 + 6 * ROW + 8),
            Kind::Ahead => (280, HEAD + COMING as i32 * ROW + 10),
            Kind::Weather => (280, 146),
            Kind::Todo => (280, HEAD + TASKS as i32 * ROW + 42),
            Kind::Notes => (280, HEAD + LINES as i32 * 20 + 42),
            Kind::Pc => (240, 3 * 28 + 16),
            Kind::Player => (280, 112),
            Kind::Batteries => (240, HEAD + more::batteries().len().max(1) as i32 * more::LINE + 6),
            Kind::Drives => (280, HEAD + more::drives().len().max(1) as i32 * more::LINE + 6),
            Kind::Times => (240, HEAD + more::place_count() as i32 * ROW + 44),
            Kind::Picture => (280, 200),
            Kind::Screen => (280, if screentime::on() { 220 } else { 80 }),
        }
    }

    /// The same on the screen.
    fn px(self) -> (i32, i32) {
        let (w, h) = self.size();
        (sc(w), sc(h))
    }

    /// Something can be typed in it.
    fn has_field(self) -> bool {
        match self {
            Kind::Todo | Kind::Notes | Kind::Times => true,
            Kind::Weather => TYPING.get() == Some(self) || weather::state().report.is_none(),
            _ => false,
        }
    }
}

fn from_line(l: &str) -> Option<(Kind, bool, Option<Spot>)> {
    let mut w = l.splitn(3, ' ');
    let (word, on) = (w.next()?, w.next()?.trim() == "on");
    let kind = KINDS.into_iter().find(|k| k.word() == word)?;
    Some((kind, on, w.next().and_then(Spot::read)))
}

fn to_line(kind: Kind, on: bool, at: Option<&Spot>) -> String {
    let at = at.map(|s| format!(" {}", s.write())).unwrap_or_default();
    format!("{} {}{at}\n", kind.word(), if on { "on" } else { "off" })
}

fn with<T>(f: impl FnOnce(&mut Vec<Widget>) -> T) -> T {
    ALL.with_borrow_mut(|all| {
        if all.is_empty() {
            let text = std::fs::read_to_string(pages::file("widgets.txt")).unwrap_or_default();
            let kept: Vec<_> = text.lines().filter_map(from_line).collect();
            LOCKED.set(text.lines().any(|l| l == LOCK_LINE));
            *all = KINDS.map(|kind| {
                let (_, on, at) = kept.iter().find(|k| k.0 == kind).cloned().unwrap_or((kind, false, None));
                Widget { kind, on, at, hwnd: null_mut(), drawn: String::new() }
            }).into();
        }
        f(all)
    })
}

fn one<T>(kind: Kind, f: impl FnOnce(&mut Widget) -> T) -> T {
    with(|all| f(&mut all[kind as usize])) // KINDS is in the enum's order
}

fn save() {
    let mut text: String = with(|all| all.iter().map(|w| to_line(w.kind, w.on, w.at.as_ref())).collect());
    if LOCKED.get() {
        text.push_str(LOCK_LINE);
    }
    let f = pages::file("widgets.txt");
    let _ = f.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(f, text);
}

pub(crate) fn is_on(kind: Kind) -> bool {
    one(kind, |w| w.on)
}

/// They stay where they are, whatever is dragged.
pub(crate) fn locked() -> bool {
    with(|_| LOCKED.get())
}

pub(crate) fn lock(on: bool) {
    with(|_| LOCKED.set(on));
    save();
}

pub(crate) unsafe fn set(kind: Kind, on: bool) {
    let gone = one(kind, |w| {
        w.on = on;
        w.drawn.clear();
        if on { null_mut() } else { std::mem::replace(&mut w.hwnd, null_mut()) }
    });
    if !gone.is_null() {
        DestroyWindow(gone);
    }
    if kind == Kind::Picture && !on {
        more::drop_picture();
    }
    save();
    tick();
}

/// Every widget back to a free place at the right of the screen.
pub(crate) unsafe fn arrange() {
    with(|all| all.iter_mut().for_each(|w| (w.at, w.drawn) = (None, String::new())));
    tick();
}

/// All off, their places forgotten.
pub(crate) unsafe fn reset() {
    KINDS.iter().filter(|k| is_on(**k)).for_each(|k| set(*k, false));
    with(|all| all.iter_mut().for_each(|w| w.at = None));
    LOCKED.set(false);
    save();
}

/// Once a second, and after a change here: makes the windows that are missing, puts back the ones that are not in their place or
/// not right above the desktop, draws the ones whose contents changed.
pub(crate) unsafe fn tick() {
    let on: Vec<(Kind, HWND)> = with(|all| all.iter().filter(|w| w.on).map(|w| (w.kind, w.hwnd)).collect());
    if on.iter().any(|w| w.0 == Kind::Screen) {
        screentime::look(now()); // the island does it too, when there is one
    }
    if on.is_empty() || FULLSCREEN.load(Relaxed) {
        return; // a game or a video covers them
    }
    let second = now() / 1000;
    for (kind, _) in &on {
        match kind {
            Kind::Weather => weather::refresh(now()),
            Kind::Player => more::listen(second),
            Kind::Drives => more::look_at_drives(second),
            Kind::Picture => more::turn(second, kind.px()),
            _ => {}
        }
    }
    let (base, places) = (desktop(), places());
    for ((kind, h), at) in on.into_iter().zip(places) {
        let h = if h.is_null() { create(kind) } else { h };
        if h.is_null() || PRESS.with_borrow(|p| p.is_some()) {
            continue; // one is being moved
        }
        refresh(kind, h, at);
        let mut r: RECT = zeroed();
        if GetWindowRect(h, &mut r) != 0 && (r.left, r.top) != at {
            ours(|| SetWindowPos(h, null_mut(), at.0, at.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE)); // Windows or a program moved it
        }
        if misplaced(h, base) {
            lift(h, base);
        }
    }
}

unsafe fn create(kind: Kind) -> HWND {
    let (hi, class) = (GetModuleHandleW(null()), wide(CLASS));
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: class.as_ptr(), ..zeroed() });
    let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED;
    let h = CreateWindowExW(ex, class.as_ptr(), wide(kind.name()).as_ptr(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), hi, null());
    if !h.is_null() {
        SetWindowLongPtrW(h, GWLP_USERDATA, kind as isize);
        one(kind, |w| (w.hwnd, w.drawn) = (h, String::new()));
    }
    h
}

/// A change of a widget's window that is let through (see WM_WINDOWPOSCHANGING).
unsafe fn ours<T>(f: impl FnOnce() -> T) -> T {
    PLACING.set(true);
    let v = f();
    PLACING.set(false);
    v
}

/// Where each widget that is on goes, in their order. A new one gets its place here.
unsafe fn places() -> Vec<(i32, i32)> {
    let screens = spots::screens();
    let on: Vec<_> = with(|all| all.iter().filter(|w| w.on).map(|w| (w.kind, w.at.clone())).collect());
    let widgets: Vec<_> = on.into_iter().map(|(kind, at)| (kind, kind.px(), at)).collect();
    let mut news = vec![];
    let sized: Vec<_> = widgets.iter().map(|(kind, size, at)| {
        let named = at.as_ref().and_then(|s| s.named(*size, &screens));
        if let Some(s) = &named {
            news.push((*kind, s.clone()));
        }
        (*size, named.or_else(|| at.clone()))
    }).collect();
    // on the bar's screen, clear of a bar at its top or bottom: the work area itself changes too often
    let [left, top, right, bottom] = crate::barmon::rect();
    let spare = RECT { left, top: top + sc(48), right, bottom: bottom - sc(48) };
    let at = spots::layout(&sized, &screens, spare, sc(GAP));
    for ((kind, size, spot), p) in widgets.iter().zip(&at) {
        if spot.is_none() {
            news.extend(Spot::at(*p, *size, &screens).map(|s| (*kind, s)));
        }
    }
    if !news.is_empty() {
        news.into_iter().for_each(|(kind, s)| one(kind, |w| w.at = Some(s)));
        save();
    }
    at
}

/// The window the desktop's icons are on: Explorer's or YRust's own.
unsafe fn desktop() -> HWND {
    let (view, worker) = (wide("SHELLDLL_DefView"), wide("WorkerW"));
    let has_icons = |w: HWND| !FindWindowExW(w, null_mut(), view.as_ptr(), null()).is_null();
    let progman = FindWindowW(wide("Progman").as_ptr(), null());
    if !progman.is_null() && has_icons(progman) {
        return progman;
    }
    let mut w = null_mut();
    for _ in 0..200 {
        w = FindWindowExW(null_mut(), w, worker.as_ptr(), null());
        if w.is_null() {
            break;
        }
        if has_icons(w) {
            return w;
        }
    }
    progman
}

/// Under the desktop, or over a program.
unsafe fn misplaced(h: HWND, base: HWND) -> bool {
    let mut w = h;
    for _ in 0..2000 {
        w = GetWindow(w, GW_HWNDNEXT);
        if w.is_null() {
            return !base.is_null(); // the desktop is not below it
        }
        if w == base {
            return false;
        }
        let program = GetWindowLongW(w, GWL_EXSTYLE) as u32 & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) == 0;
        if program && IsWindowVisible(w) != 0 && IsIconic(w) == 0 {
            return true;
        }
    }
    false
}

unsafe fn lift(h: HWND, base: HWND) {
    let above = if base.is_null() { HWND_BOTTOM } else { GetWindow(base, GW_HWNDPREV) };
    if above == h {
        return;
    }
    let after = if above.is_null() { HWND_TOP } else { above };
    ours(|| SetWindowPos(h, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE));
}

/// The work area of the monitor nearest to a rectangle.
unsafe fn area(r: RECT) -> RECT {
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST), &mut mi);
    mi.rcWork
}

/// The island's colours, whatever its shape.
fn colours() -> Colours {
    let p = pal();
    if crate::mac() { Colours { bg: rgb(6, 6, 8), white: rgb(255, 255, 255), dim: rgb(152, 152, 160), accent: p.accent } } else { Colours { bg: p.bg, white: p.text, dim: p.dim, accent: p.accent } }
}

/// The lines of the notes, read again when the file changed.
fn notes() -> Vec<String> {
    type Read = (Option<std::time::SystemTime>, Vec<String>);
    thread_local!(static LAST: RefCell<Read> = const { RefCell::new((None, Vec::new())) });
    let f = pages::file("notes.md");
    let at = std::fs::metadata(&f).and_then(|m| m.modified()).ok();
    LAST.with_borrow_mut(|l| {
        if l.0 != at {
            *l = (at, pages::last_lines(LINES));
        }
        l.1.clone()
    })
}

/// What is coming up: reminders and the events of the calendars, the soonest first: when, and what.
unsafe fn coming(minute: i64) -> Vec<(String, String)> {
    let mut v = crate::feeds::ahead(minute, minute + DAYS_AHEAD * DAY_MIN);
    v.extend(crate::rem::ahead(minute).into_iter().map(|(at, text)| (at, false, text)));
    v.sort();
    v.truncate(COMING);
    let today = minute.div_euclid(DAY_MIN);
    v.into_iter().map(|(at, whole, text)| {
        let day = at.div_euclid(DAY_MIN);
        let when = match day - today {
            _ if !whole && at <= minute => t!("Сейчас", "Now").to_string(),
            _ if !whole => pages::due_text(at, minute),
            ..=0 => t!("Сегодня", "Today").to_string(),
            1 => t!("Завтра", "Tomorrow").to_string(),
            2..=6 => pages::day_text(Day::from_number(day), "ddd"),
            _ => pages::day_text(Day::from_number(day), "d MMM"),
        };
        (when, text)
    }).collect()
}

/// A maximized window covers the screen the widget is on: nobody sees its numbers change.
unsafe fn under_a_window(h: HWND) -> bool {
    let fg = GetForegroundWindow();
    !fg.is_null() && IsZoomed(fg) != 0 && MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) == MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)
}

/// Draws the widget when what it shows is not what it showed.
unsafe fn refresh(kind: Kind, h: HWND, at: (i32, i32)) {
    let c = colours();
    let typed = if TYPING.get() == Some(kind) { TEXT.with_borrow(|t| format!("{t}|")) } else { String::new() };
    let minute = crate::rem::minutes(crate::rem::now());
    let today = Day::from_number(minute.div_euclid(DAY_MIN));
    let shows = match kind {
        Kind::Clock => format!("{:?}{:?}", clock_texts(), nepali()),
        Kind::Month => format!("{today:?}{:?}", busy_days(today)),
        Kind::Ahead => format!("{:?}", coming(minute)),
        Kind::Weather => {
            let s = weather::state();
            format!("{:?}{:?}{}", s.report, s.trouble, s.busy)
        }
        Kind::Todo => format!("{:?}{}", todo::list(), minute.div_euclid(5)), // a task that is late turns red
        Kind::Notes => format!("{:?}", notes()),
        Kind::Pc if under_a_window(h) => return,
        Kind::Pc => crate::widgets::island_stats(),
        Kind::Player => more::player_shows(under_a_window(h)),
        Kind::Batteries => format!("{:?}", more::batteries()),
        Kind::Drives => format!("{:?}", more::drives()),
        Kind::Times => format!("{:?}{}", more::times(), more::missed()),
        Kind::Picture => more::picture_shows(),
        Kind::Screen => {
            let (days, apps) = screentime::week();
            format!("{}{:?}{:?}", screentime::on(), days.map(|s| s / 60), apps.iter().take(5).map(|a| (&a.0, a.1 / 60)).collect::<Vec<_>>())
        }
    };
    let look = (c.bg, c.white, c.dim, c.accent, i18n::style::bar_opacity(), crate::style().square());
    let shows = format!("{look:?} {} {typed} {shows}", SCALE.get());
    if one(kind, |w| w.drawn == shows) {
        return;
    }
    let (w, hh) = kind.px();
    let see = if kind == Kind::Picture { 100 } else if crate::mac() { 90 } else { i18n::style::bar_opacity().max(60) } as u32;
    if ours(|| paint(h, at, (w, hh), (&c, see), |dc, fonts| draw(kind, dc, (w, hh), &c, fonts, minute, &typed))) {
        one(kind, |w| w.drawn = shows);
        ShowWindow(h, SW_SHOWNOACTIVATE);
    }
}

/// A rounded card in the island's colours, `see` % solid, with what `f` draws on it.
unsafe fn paint(hwnd: HWND, (x, y): (i32, i32), (w, h): (i32, i32), (c, see): (&Colours, u32), f: impl FnOnce(HDC, &Fonts)) -> bool {
    let screen = GetDC(null_mut());
    let dc = CreateCompatibleDC(screen);
    let mut bi: BITMAPINFO = zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..zeroed() };
    let mut bits: *mut std::ffi::c_void = null_mut();
    let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bmp.is_null() || bits.is_null() {
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        return false;
    }
    let old = SelectObject(dc, bmp);
    let px = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
    px.fill(0);
    pill_mask(dc, w, h, sc(32) as f32, false);
    let mask: Vec<u8> = px.iter().map(|p| ((p >> 8) & 0xFF) as u8).collect(); // green channel = coverage
    px.fill(((c.bg & 255) << 16) | (c.bg & 0xFF00) | ((c.bg >> 16) & 255)); // COLORREF -> DIB pixel
    SetBkMode(dc, TRANSPARENT as i32);
    f(dc, &island_fonts());
    GdiFlush();
    for (p, &m) in px.iter_mut().zip(&mask) {
        let a = u32::from(m) * see / 100;
        let part = |shift: u32| ((*p >> shift) & 255) * a / 255;
        *p = (a << 24) | (part(16) << 16) | (part(8) << 8) | part(0);
    }
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    let ok = UpdateLayeredWindow(hwnd, screen, &POINT { x, y }, &SIZE { cx: w, cy: h }, dc, &POINT { x: 0, y: 0 }, 0, &blend, ULW_ALPHA) != 0;
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    ReleaseDC(null_mut(), screen);
    ok
}

fn nepali() -> Option<String> {
    let setting = crate::opt(Opt::NepaliDate);
    if setting == 0 { None } else { crate::clock::nepali_text(&unsafe { display_now() }, setting) }
}

/// The days of the month that hold something.
fn busy_days(today: Day) -> Vec<u8> {
    let day = |d: u8| (today.year, i32::from(today.month), i32::from(d));
    (1..=31).filter(|&d| !crate::rem::on_day(day(d)).is_empty() || crate::feeds::any_on(day(d))).collect()
}

/// The line that is typed in, at the widget's bottom.
fn field_at(w: i32, h: i32) -> RECT {
    RECT { left: sc(12), top: h - sc(36), right: w - sc(12), bottom: h - sc(10) }
}

fn task_at(w: i32, i: usize) -> RECT {
    let top = sc(HEAD + i as i32 * ROW);
    RECT { left: sc(14), top, right: w - sc(14), bottom: top + sc(ROW) }
}

unsafe fn draw(kind: Kind, dc: HDC, (w, h): (i32, i32), c: &Colours, fonts: &Fonts, minute: i64, typed: &str) {
    let (l, r) = (sc(16), w - sc(16));
    if !matches!(kind, Kind::Clock | Kind::Weather | Kind::Pc | Kind::Player | Kind::Picture) && (kind != Kind::Screen || !screentime::on()) {
        let title = if kind == Kind::Month { pages::day_text(Day::from_number(minute.div_euclid(DAY_MIN)), "MMMM yyyy") } else { kind.name().to_string() };
        SelectObject(dc, fonts.semi);
        text(dc, &title, RECT { left: l, top: sc(8), right: r, bottom: sc(HEAD - 4) }, c.white, DT_LEFT);
    }
    match kind {
        Kind::Clock => clock(dc, l, r, c, fonts),
        Kind::Month => month(dc, w, c, fonts, Day::from_number(minute.div_euclid(DAY_MIN))),
        Kind::Ahead => {
            let v = coming(minute);
            SelectObject(dc, fonts.small);
            if v.is_empty() {
                text(dc, t!("Ничего не запланировано", "Nothing is planned"), RECT { left: l, top: sc(HEAD), right: r, bottom: sc(HEAD + ROW) }, c.dim, DT_LEFT);
            }
            for (i, (when, what)) in v.iter().enumerate() {
                let row = task_at(w, i);
                text(dc, when, RECT { left: l, right: l + sc(94), ..row }, c.accent, DT_LEFT | DT_END_ELLIPSIS);
                text(dc, what, RECT { left: l + sc(98), right: r, ..row }, c.white, DT_LEFT | DT_END_ELLIPSIS);
            }
        }
        Kind::Weather => {
            // the island's page without its line for the town
            let mut was = POINT { x: 0, y: 0 };
            SetViewportOrgEx(dc, 0, -sc(40), &mut was);
            if TYPING.get() != Some(kind) || weather::state().report.is_none() {
                pages::weather_page(dc, w, c, fonts);
            }
            SetViewportOrgEx(dc, was.x, was.y, null_mut());
        }
        Kind::Todo => tasks(dc, w, c, fonts, minute),
        Kind::Notes => {
            SelectObject(dc, fonts.small);
            for (i, line) in notes().iter().enumerate() {
                let top = sc(HEAD + i as i32 * 20);
                text(dc, line, RECT { left: l, top, right: r, bottom: top + sc(20) }, c.white, DT_LEFT | DT_END_ELLIPSIS);
            }
        }
        Kind::Pc => {
            for (i, part) in crate::widgets::island_stats().split("   ").enumerate() {
                let top = sc(10 + i as i32 * 28);
                let row = RECT { left: l, top, right: r, bottom: top + sc(18) };
                let (name, value) = part.split_once(' ').filter(|p| p.1.ends_with(['%', '–'])).unwrap_or((t!("Сеть", "Net"), part));
                SelectObject(dc, fonts.small);
                text(dc, name, row, c.dim, DT_LEFT);
                text(dc, value, row, c.white, DT_RIGHT);
                if let Some(pct) = value.strip_suffix('%').and_then(|v| v.parse::<i32>().ok()) {
                    let bar = RECT { top: top + sc(20), bottom: top + sc(24), ..row };
                    round_fill(dc, bar, mix(c.bg, c.white, 0.14), sc(4) as f32);
                    round_fill(dc, RECT { right: l + ((r - l) * pct.clamp(0, 100) / 100).max(sc(4)), ..bar }, c.accent, sc(4) as f32);
                }
            }
        }
        Kind::Player => more::player(dc, w, h, c, fonts),
        Kind::Batteries => more::draw_batteries(dc, w, c, fonts),
        Kind::Drives => more::draw_drives(dc, w, c, fonts),
        Kind::Times => more::draw_times(dc, w, c, fonts),
        Kind::Picture => more::picture(dc, w, h, c, fonts),
        Kind::Screen if screentime::on() => pages::time_page(dc, w, c, fonts),
        Kind::Screen => {
            SelectObject(dc, fonts.small);
            text(dc, t!("Нажмите, чтобы начать считать", "Click to start counting"), RECT { left: l, right: r, ..task_at(w, 0) }, c.dim, DT_LEFT);
        }
    }
    if kind.has_field() {
        SelectObject(dc, fonts.small);
        let f = field_at(w, h);
        round_fill(dc, f, mix(c.bg, c.white, 0.08), sc(12) as f32);
        SelectObject(dc, fonts.small);
        let inner = RECT { left: f.left + sc(10), right: f.right - sc(10), ..f };
        if typed.is_empty() {
            let hint = match kind {
                Kind::Todo => t!("Новая задача", "Add a task: pay rent friday 6pm"),
                Kind::Weather => t!("Ваш город", "Click and type your town"),
                Kind::Times if more::missed() => t!("Не найден. Большой город рядом?", "Not found. A bigger city nearby?"),
                Kind::Times => t!("Добавить город", "Add a city"),
                _ => t!("Новая строка", "Add a line"),
            };
            text(dc, hint, inner, c.dim, DT_LEFT | DT_END_ELLIPSIS);
        } else {
            let mut tail = typed; // its end, when it is longer than the field
            while text_size(dc, fonts.small, tail).0 > inner.right - inner.left && tail.chars().count() > 1 {
                tail = &tail[tail.chars().next().map_or(0, char::len_utf8)..];
            }
            text(dc, tail, inner, c.white, DT_LEFT);
        }
    }
}

unsafe fn clock(dc: HDC, l: i32, r: i32, c: &Colours, fonts: &Fonts) {
    let large = CreateFontW(-sc(38), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, wide(yrust_common::style::sans_face()).as_ptr());
    let old = SelectObject(dc, large);
    text(dc, &clock_texts().0, RECT { left: l, top: sc(10), right: r, bottom: sc(60) }, c.white, DT_LEFT);
    SelectObject(dc, fonts.title);
    let line = RECT { left: l, top: sc(62), right: r, bottom: sc(82) };
    text(dc, &long_date(), line, c.dim, DT_LEFT);
    if let Some(n) = nepali() {
        text(dc, &n, RECT { top: sc(82), bottom: sc(102), ..line }, c.accent, DT_LEFT);
    }
    SelectObject(dc, old);
    DeleteObject(large);
}

unsafe fn month(dc: HDC, w: i32, c: &Colours, fonts: &Fonts, today: Day) {
    let first = Day { day: 1, ..today }.number();
    let next = if today.month == 12 { Day { year: today.year + 1, month: 1, day: 1 } } else { Day { month: today.month + 1, day: 1, ..today } };
    let (skip, busy) = (i64::from(Day::from_number(first).weekday()), busy_days(today));
    let each = (w - sc(24)) / 7;
    let cell = |i: i64, top: i32, high: i32| RECT { left: sc(12) + i as i32 % 7 * each, top, right: sc(12) + (i as i32 % 7 + 1) * each, bottom: top + high };
    SelectObject(dc, fonts.small);
    for i in 0..7 {
        let name: String = pages::day_text(Day::from_number(first - skip + i), "ddd").chars().take(2).collect();
        text(dc, &name, cell(i, sc(HEAD), sc(20)), c.dim, DT_CENTER);
    }
    for d in 0..next.number() - first {
        let at = cell(skip + d, sc(HEAD + 20) + ((skip + d) / 7) as i32 * sc(ROW), sc(ROW));
        let is_today = d + 1 == i64::from(today.day);
        if is_today {
            let (x, y, half) = ((at.left + at.right) / 2, (at.top + at.bottom) / 2, sc(11));
            round_fill(dc, RECT { left: x - half, top: y - half, right: x + half, bottom: y + half }, c.accent, (2 * half) as f32);
        }
        text(dc, &(d + 1).to_string(), at, if is_today { c.bg } else { c.white }, DT_CENTER);
        if busy.contains(&(d as u8 + 1)) {
            let (x, dot) = ((at.left + at.right) / 2, sc(3).max(2));
            round_fill(dc, RECT { left: x - dot / 2, top: at.bottom - dot - sc(1), right: x - dot / 2 + dot, bottom: at.bottom - sc(1) }, if is_today { c.bg } else { c.accent }, dot as f32);
        }
    }
}

unsafe fn tasks(dc: HDC, w: i32, c: &Colours, fonts: &Fonts, minute: i64) {
    let list = todo::list();
    SelectObject(dc, fonts.small);
    if list.is_empty() {
        return text(dc, t!("Задач нет", "Nothing to do"), RECT { left: sc(16), ..task_at(w, 0) }, c.dim, DT_LEFT);
    }
    for (i, task) in list.iter().take(TASKS).enumerate() {
        let row = task_at(w, i);
        let (d, mid) = (sc(14), (row.top + row.bottom) / 2);
        let ring = RECT { left: row.left + sc(2), top: mid - d / 2, right: row.left + sc(2) + d, bottom: mid - d / 2 + d };
        round_fill(dc, ring, if task.done { c.accent } else { c.dim }, d as f32);
        if !task.done {
            let line = sc(2).max(1);
            round_fill(dc, RECT { left: ring.left + line, top: ring.top + line, right: ring.right - line, bottom: ring.bottom - line }, c.bg, d as f32);
        }
        let mut words = RECT { left: row.left + sc(24), ..row };
        if let Some(due) = task.due.filter(|_| !task.done) {
            let when = pages::due_text(due, minute);
            let wide = text_size(dc, fonts.small, &when).0;
            text(dc, &when, RECT { left: words.right - wide - sc(2), ..words }, if due < minute { rgb(255, 69, 58) } else { c.accent }, DT_RIGHT);
            words.right -= wide + sc(10);
        }
        text(dc, &task.text, words, if task.done { c.dim } else { c.white }, DT_LEFT | DT_END_ELLIPSIS);
    }
}

unsafe fn start_typing(kind: Kind, h: HWND) {
    if TYPING.replace(Some(kind)).is_none() {
        BACK.set(GetForegroundWindow());
    }
    TEXT.take();
    SetWindowLongW(h, GWL_EXSTYLE, (GetWindowLongW(h, GWL_EXSTYLE) as u32 & !WS_EX_NOACTIVATE) as i32);
    SetForegroundWindow(h);
    SetFocus(h);
}

unsafe fn stop_typing(kind: Kind, h: HWND) {
    if TYPING.get() != Some(kind) {
        return;
    }
    TYPING.set(None);
    SetWindowLongW(h, GWL_EXSTYLE, (GetWindowLongW(h, GWL_EXSTYLE) as u32 | WS_EX_NOACTIVATE) as i32);
    if GetForegroundWindow() == h && IsWindow(BACK.get()) != 0 {
        SetForegroundWindow(BACK.get());
    }
}

/// Takes the typed line.
unsafe fn commit(kind: Kind, h: HWND) {
    let s = TEXT.take();
    let line = s.trim();
    if line.is_empty() {
        return stop_typing(kind, h);
    }
    let ok = match kind {
        Kind::Todo => todo::add(line, crate::rem::minutes(crate::rem::now())),
        Kind::Notes => pages::add_note(line).is_ok(),
        Kind::Times => {
            more::add_place(line);
            true
        }
        _ => {
            weather::set_place(line, now());
            stop_typing(kind, h);
            true
        }
    };
    if !ok {
        TEXT.set(s); // not lost
    }
}

/// A click that did not move the widget.
unsafe fn click(kind: Kind, h: HWND, x: i32, y: i32) {
    let mut r: RECT = zeroed();
    GetClientRect(h, &mut r);
    if kind.has_field() && hit(&field_at(r.right, r.bottom), x, y) {
        return start_typing(kind, h);
    }
    stop_typing(kind, h);
    match kind {
        Kind::Clock | Kind::Month | Kind::Ahead => crate::fly::toggle(crate::fly::Kind::Cal),
        Kind::Weather => start_typing(kind, h), // another town
        Kind::Todo => {
            let i = (0..TASKS.min(todo::list().len())).find(|&i| hit(&task_at(r.right, i), x, y));
            if let Some(i) = i {
                todo::toggle(i, crate::rem::minutes(crate::rem::now()));
            }
        }
        Kind::Notes => pages::open_notes(),
        Kind::Pc | Kind::Batteries | Kind::Times => {}
        Kind::Player => more::player_click(r.right, r.bottom, x, y),
        Kind::Drives => more::drive_click(y),
        Kind::Picture => more::next_picture(),
        Kind::Screen if !screentime::on() => screentime::set(true),
        Kind::Screen => {}
    }
}

unsafe fn menu(kind: Kind, h: HWND) {
    let m = CreatePopupMenu();
    if m.is_null() {
        return;
    }
    let (mut pt, mut r): (POINT, RECT) = (zeroed(), zeroed());
    GetCursorPos(&mut pt);
    GetWindowRect(h, &mut r);
    let done = kind == Kind::Todo && todo::list().iter().any(|t| t.done);
    let city = Some(kind).filter(|k| *k == Kind::Times).and_then(|_| more::place_at(pt.y - r.top));
    let remove = city.as_ref().map(|c| tf!("Убрать: {c}", "Remove {c}")).unwrap_or_default();
    let picture = kind == Kind::Picture;
    for (id, label, shown) in [
        (1, t!("Убрать выполненные", "Remove the done ones"), done),
        (4, remove.as_str(), city.is_some()),
        (5, t!("Открыть фото", "Open this picture"), picture),
        (6, t!("Следующее фото", "Next picture"), picture),
        (7, t!("Папка с фото…", "Choose the folder…"), picture),
        (8, t!("Не считать и забыть", "Stop counting and forget"), kind == Kind::Screen && screentime::on()),
        (9, t!("Закрепить виджеты", "Lock the widgets in place"), true),
        (2, t!("Скрыть этот виджет", "Hide this widget"), true),
        (3, t!("Настройки панели", "Bar settings"), true),
    ] {
        if shown {
            AppendMenuW(m, if id == 9 && locked() { MF_STRING | MF_CHECKED } else { MF_STRING }, id, wide(label).as_ptr());
        }
    }
    SetForegroundWindow(h); // so that a click elsewhere closes the menu
    let picked = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, h, null());
    DestroyMenu(m);
    match picked {
        1 => (0..todo::list().len()).rev().filter(|&i| todo::list().get(i).is_some_and(|t| t.done)).for_each(todo::remove),
        2 => set(kind, false),
        3 => crate::settings::bar_settings(),
        4 => city.iter().for_each(|c| more::remove_place(c)),
        5 => more::open_picture(),
        6 => more::next_picture(),
        7 => more::choose_pictures(h),
        8 => screentime::set(false),
        9 => lock(!locked()),
        _ => {}
    }
}

/// The press is over: the widget stays where it was moved to. True when it had not moved.
unsafe fn release(kind: Kind, h: HWND) -> bool {
    let Some(p) = PRESS.take() else { return false };
    if p.far && !locked() {
        let mut r: RECT = zeroed();
        GetWindowRect(h, &mut r);
        let size = (r.right - r.left, r.bottom - r.top);
        let at = spots::inside(area(r), (r.left, r.top), size); // whole on its screen
        if let Some(s) = Spot::at(at, size, &spots::screens()) {
            one(kind, |w| w.at = Some(s));
            save();
        }
    }
    !p.far
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(&kind) = KINDS.get(GetWindowLongPtrW(h, GWLP_USERDATA) as usize) else { return DefWindowProcW(h, msg, wp, lp) };
    match msg {
        WM_WINDOWPOSCHANGING if !PLACING.get() => {
            (*(lp as *mut WINDOWPOS)).flags |= SWP_NOZORDER | SWP_NOMOVE | SWP_NOSIZE; // a click does not bring it up, and nobody else moves it
            0
        }
        WM_DPICHANGED => 0, // its size is the bar's
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_LBUTTONDOWN => {
            let (mut pt, mut r): (POINT, RECT) = (zeroed(), zeroed());
            GetCursorPos(&mut pt);
            GetWindowRect(h, &mut r);
            PRESS.set(Some(Press { pointer: (pt.x, pt.y), window: (r.left, r.top), far: false }));
            SetCapture(h);
            0
        }
        WM_MOUSEMOVE => {
            let mut pt: POINT = zeroed();
            GetCursorPos(&mut pt);
            let to = PRESS.with_borrow_mut(|p| p.as_mut().and_then(|p| {
                let (dx, dy) = (pt.x - p.pointer.0, pt.y - p.pointer.1);
                p.far |= dx.abs().max(dy.abs()) > sc(8);
                p.far.then_some((p.window.0 + dx, p.window.1 + dy))
            }));
            if let Some((x, y)) = to.filter(|_| !locked()) {
                ours(|| SetWindowPos(h, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE));
            }
            0
        }
        WM_LBUTTONUP => {
            let still = release(kind, h);
            ReleaseCapture();
            if still {
                click(kind, h, (lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            }
            tick();
            0
        }
        WM_CAPTURECHANGED => {
            release(kind, h);
            0
        }
        WM_RBUTTONUP => {
            menu(kind, h);
            tick();
            0
        }
        WM_CHAR if TYPING.get() == Some(kind) => {
            match char::from_u32(wp as u32) {
                Some('\r') => commit(kind, h),
                Some('\u{8}') => _ = TEXT.with_borrow_mut(String::pop),
                Some(c) if !c.is_control() => TEXT.with_borrow_mut(|t| if t.chars().count() < MOST_TYPED { t.push(c) }),
                _ => {}
            }
            tick();
            0
        }
        WM_KEYDOWN if wp as u16 == VK_ESCAPE => {
            stop_typing(kind, h);
            tick();
            0
        }
        WM_KILLFOCUS => {
            stop_typing(kind, h);
            0
        }
        WM_DISPLAYCHANGE => {
            spots::forget(); // the next tick puts it where it belongs now
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_widget_keeps_its_place_in_the_file() {
        for l in ["clock on 1200 -40\n", "todo off\n", "pc on 10 20 1920 1080 \\\\?\\DISPLAY#A&0\n"] {
            let (kind, on, at) = from_line(l.trim_end()).unwrap();
            assert_eq!(to_line(kind, on, at.as_ref()), l);
        }
        assert_eq!(from_line("clock on 12"), Some((Kind::Clock, true, None)));
        assert_eq!((from_line("other on"), from_line(""), from_line(LOCK_LINE)), (None, None, None));
        assert!(KINDS.iter().enumerate().all(|(i, k)| *k as usize == i));
    }
}
