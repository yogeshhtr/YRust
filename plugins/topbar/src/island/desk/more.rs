//! The widgets that show what the island has no page for: the player, batteries, drives, the time elsewhere, a picture.
use super::*;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use windows_sys::Win32::System::Time::{DYNAMIC_TIME_ZONE_INFORMATION, EnumDynamicTimeZoneInformation, SystemTimeToTzSpecificLocalTimeEx};

pub(super) const LINE: i32 = 30; // a row with a level under it, logical px
const MOST_ROWS: usize = 6;

/// A row: a glyph or nothing, a name, what is said at its right, and a level of 0 to 100.
type Level = (&'static str, String, String, i32);

unsafe fn levels(dc: HDC, w: i32, c: &Colours, fonts: &Fonts, rows: &[Level], low: impl Fn(i32) -> bool) {
    for (i, (glyph, name, value, pct)) in rows.iter().enumerate() {
        let top = sc(HEAD + i as i32 * LINE);
        let row = RECT { left: sc(16), top, right: w - sc(16), bottom: top + sc(18) };
        let mut left = row.left;
        if !glyph.is_empty() {
            SelectObject(dc, fonts.glyph);
            text(dc, glyph, RECT { right: left + sc(18), ..row }, c.dim, DT_LEFT);
            left += sc(24);
        }
        let wide = text_size(dc, fonts.small, value).0;
        text(dc, name, RECT { left, right: row.right - wide - sc(8), ..row }, c.white, DT_LEFT | DT_END_ELLIPSIS);
        text(dc, value, row, c.dim, DT_RIGHT);
        let bar = RECT { top: top + sc(20), bottom: top + sc(24), ..row };
        round_fill(dc, bar, mix(c.bg, c.white, 0.14), sc(4) as f32);
        let full = ((bar.right - bar.left) * pct.clamp(&0, &100) / 100).max(sc(4));
        round_fill(dc, RECT { right: bar.left + full, ..bar }, if low(*pct) { rgb(255, 69, 58) } else { c.accent }, sc(4) as f32);
    }
}

// ---------- the player ----------

/// Asks what plays. Windows tells the island at once; without the island the widget asks every few seconds.
pub(super) fn listen(second: u64) {
    if HWND_ISL.load(Relaxed) == 0 {
        watch_media();
        if second & 3 == 0 {
            poll_media();
        }
    }
}

fn transport(w: i32, h: i32) -> [RECT; 3] {
    std::array::from_fn(|i| {
        let left = w / 2 - sc(57) + i as i32 * sc(40);
        RECT { left, top: h - sc(42), right: left + sc(34), bottom: h - sc(10) }
    })
}

pub(super) fn player_shows(still: bool) -> String {
    media().map_or(String::new(), |m| format!("{}\n{}\n{}{}", m.title, m.artist, m.playing, if still { 0 } else { pos_now(&m) / 1000 }))
}

pub(super) unsafe fn player(dc: HDC, w: i32, h: i32, c: &Colours, fonts: &Fonts) {
    let (l, r) = (sc(16), w - sc(16));
    let Some(m) = media() else {
        SelectObject(dc, fonts.small);
        return text(dc, t!("Ничего не играет", "Nothing is playing"), RECT { left: l, top: 0, right: r, bottom: h }, c.dim, DT_CENTER);
    };
    SelectObject(dc, fonts.title);
    text(dc, &m.title, RECT { left: l, top: sc(10), right: r, bottom: sc(30) }, c.white, DT_LEFT | DT_END_ELLIPSIS);
    SelectObject(dc, fonts.small);
    text(dc, &m.artist, RECT { left: l, top: sc(30), right: r, bottom: sc(48) }, c.dim, DT_LEFT | DT_END_ELLIPSIS);
    if m.len > 0 {
        let bar = RECT { left: l, top: sc(56), right: r, bottom: sc(60) };
        round_fill(dc, bar, mix(c.bg, c.white, 0.14), sc(4) as f32);
        let full = (i64::from(r - l) * pos_now(&m) / m.len) as i32;
        round_fill(dc, RECT { right: l + full.clamp(sc(4), r - l), ..bar }, c.accent, sc(4) as f32);
    }
    SelectObject(dc, fonts.art);
    for (at, g) in transport(w, h).into_iter().zip(["\u{E892}", if m.playing { "\u{E769}" } else { "\u{E768}" }, "\u{E893}"]) {
        text(dc, g, at, c.white, DT_CENTER);
    }
}

pub(super) fn player_click(w: i32, h: i32, x: i32, y: i32) {
    if let Some(i) = transport(w, h).iter().position(|r| hit(r, x, y)) {
        crate::quick::media(i as u8);
    }
}

// ---------- batteries ----------

pub(super) fn batteries() -> Vec<Level> {
    let (own, plugged) = crate::BAT.get();
    let mut v: Vec<Level> = vec![];
    if own >= 0 {
        v.push((if plugged { "\u{E83E}" } else { "\u{E83F}" }, t!("Этот компьютер", "This PC").into(), format!("{own}%"), own));
    }
    v.extend(crate::devbat::list().into_iter().map(|d| (d.glyph, d.name, format!("{}%", d.pct), i32::from(d.pct))));
    v.truncate(MOST_ROWS);
    v
}

pub(super) unsafe fn draw_batteries(dc: HDC, w: i32, c: &Colours, fonts: &Fonts) {
    let v = batteries();
    if v.is_empty() {
        SelectObject(dc, fonts.small);
        text(dc, t!("Ни одного устройства с батареей", "No device with a battery"), RECT { left: sc(16), ..task_at(w, 0) }, c.dim, DT_LEFT);
    }
    levels(dc, w, c, fonts, &v, |p| p <= 20);
}

// ---------- drives ----------

static DRIVES: Mutex<Vec<(char, u64, u64)>> = Mutex::new(Vec::new()); // letter, free, whole
const DRIVES_EVERY: u64 = 60; // seconds

/// Reads the drives of this PC on a thread: one that sleeps takes seconds to answer.
pub(super) fn look_at_drives(second: u64) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    thread_local!(static NEXT: Cell<u64> = const { Cell::new(0) });
    if second < NEXT.get() {
        return;
    }
    NEXT.set(second + DRIVES_EVERY);
    crate::shared::spawn_one(&BUSY, || {
        use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
        const FIXED: u32 = 3;
        let have = unsafe { GetLogicalDrives() };
        let v = ('A'..='Z').enumerate().filter(|(i, _)| have >> i & 1 != 0).filter_map(|(_, letter)| unsafe {
            let root = wide(&format!("{letter}:\\"));
            let (mut free, mut whole) = (0u64, 0u64);
            (GetDriveTypeW(root.as_ptr()) == FIXED && GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut whole, null_mut()) != 0 && whole > 0).then_some((letter, free, whole))
        }).take(MOST_ROWS).collect();
        if let Ok(mut d) = DRIVES.lock() {
            *d = v;
        }
    });
}

/// "120 GB", "1.8 TB"
fn room(bytes: u64) -> String {
    let gb = bytes as f64 / f64::from(1 << 30);
    if gb >= 1000.0 { format!("{:.1} TB", gb / 1024.0) } else { format!("{gb:.0} GB") }
}

pub(super) fn drives() -> Vec<Level> {
    let v = DRIVES.lock().map(|d| d.clone()).unwrap_or_default();
    v.into_iter().map(|(letter, free, whole)| {
        ("", format!("{letter}:"), tf!("свободно {0} из {1}", "{0} free of {1}", room(free), room(whole)), (100 - free.min(whole) * 100 / whole.max(1)) as i32)
    }).collect()
}

pub(super) unsafe fn draw_drives(dc: HDC, w: i32, c: &Colours, fonts: &Fonts) {
    levels(dc, w, c, fonts, &drives(), |p| p >= 92);
}

pub(super) unsafe fn drive_click(y: i32) {
    let i = (y - sc(HEAD)).div_euclid(sc(LINE));
    let letter = DRIVES.lock().ok().and_then(|d| d.get(usize::try_from(i).ok()?).map(|d| d.0));
    if let Some(letter) = letter {
        crate::open(&wide(&format!("{letter}:\\")));
    }
}

// ---------- the time elsewhere ----------

/// Cities people type that are in no name of Windows' time zones, and the zone's key.
const CITIES: &[(&str, &str)] = &[
    ("Abu Dhabi", "Arabian Standard Time"), ("Auckland", "New Zealand Standard Time"), ("Bali", "Singapore Standard Time"), ("Barcelona", "Romance Standard Time"),
    ("Boston", "Eastern Standard Time"), ("Cairo", "Egypt Standard Time"), ("Chicago", "Central Standard Time"), ("Dallas", "Central Standard Time"),
    ("Delhi", "India Standard Time"), ("Denver", "Mountain Standard Time"), ("Doha", "Arab Standard Time"), ("Dubai", "Arabian Standard Time"),
    ("Frankfurt", "W. Europe Standard Time"), ("Geneva", "W. Europe Standard Time"), ("Hanoi", "SE Asia Standard Time"), ("Houston", "Central Standard Time"),
    ("Istanbul", "Turkey Standard Time"), ("Jeddah", "Arab Standard Time"), ("Karachi", "Pakistan Standard Time"), ("Kathmandu", "Nepal Standard Time"),
    ("Kuala Lumpur", "Singapore Standard Time"), ("Lagos", "W. Central Africa Standard Time"), ("Las Vegas", "Pacific Standard Time"), ("London", "GMT Standard Time"),
    ("Los Angeles", "Pacific Standard Time"), ("Manila", "Singapore Standard Time"), ("Melbourne", "AUS Eastern Standard Time"), ("Miami", "Eastern Standard Time"),
    ("Milan", "W. Europe Standard Time"), ("Montreal", "Eastern Standard Time"), ("Munich", "W. Europe Standard Time"), ("New York", "Eastern Standard Time"),
    ("Pokhara", "Nepal Standard Time"), ("San Francisco", "Pacific Standard Time"), ("Seattle", "Pacific Standard Time"), ("Shanghai", "China Standard Time"),
    ("Thimphu", "Bangladesh Standard Time"), ("Toronto", "Eastern Standard Time"), ("Vancouver", "Pacific Standard Time"), ("Washington", "Eastern Standard Time"),
    ("Zurich", "W. Europe Standard Time"),
];

struct Place {
    city: String,
    key: String,
    zone: DYNAMIC_TIME_ZONE_INFORMATION,
}

thread_local! {
    static PLACES: RefCell<Option<Vec<Place>>> = const { RefCell::new(None) };
    static MISSED: Cell<bool> = const { Cell::new(false) }; // the last city typed is in no list
}

unsafe fn zone(key: &str) -> Option<DYNAMIC_TIME_ZONE_INFORMATION> {
    (0..1000).map_while(|i| {
        let mut z: DYNAMIC_TIME_ZONE_INFORMATION = zeroed();
        (EnumDynamicTimeZoneInformation(i, &mut z) == 0).then_some(z)
    }).find(|z| key.encode_utf16().eq(z.TimeZoneKeyName.iter().copied().take_while(|c| *c != 0)))
}

/// The city that starts with what was typed, among a zone's name "(UTC+01:00) Amsterdam, Berlin, Bern".
fn city_in(name: &str, typed: &str) -> Option<String> {
    let cities = name.split_once(") ").map_or(name, |n| n.1);
    cities.split(", ").find(|c| c.to_lowercase().starts_with(typed)).map(str::to_string)
}

/// The city's name and its zone's key.
fn look_up(typed: &str) -> Option<(String, String)> {
    let typed = typed.trim().to_lowercase();
    if typed.chars().count() < 3 {
        return None;
    }
    if let Some((city, key)) = CITIES.iter().find(|c| c.0.to_lowercase().starts_with(&typed)) {
        return Some((city.to_string(), key.to_string()));
    }
    const ZONES: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Time Zones";
    yrust_common::reg::subkeys(ZONES).into_iter().find_map(|key| {
        let name = yrust_common::reg::get_text(&format!(r"{ZONES}\{key}"), "Display")?;
        Some((city_in(&name, &typed)?, key))
    })
}

fn places<T>(f: impl FnOnce(&mut Vec<Place>) -> T) -> T {
    PLACES.with_borrow_mut(|p| f(p.get_or_insert_with(|| {
        let text = std::fs::read_to_string(pages::file("clocks.txt")).unwrap_or_else(|_| "London\tGMT Standard Time\nNew York\tEastern Standard Time\n".into());
        text.lines().filter_map(|l| l.split_once('\t')).filter_map(|(city, key)| Some(Place { city: city.into(), key: key.into(), zone: unsafe { zone(key) }? })).take(MOST_ROWS).collect()
    })))
}

fn save_places() {
    let text: String = places(|p| p.iter().map(|p| format!("{}\t{}\n", p.city, p.key)).collect());
    let f = pages::file("clocks.txt");
    let _ = f.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(f, text);
}

pub(super) fn place_count() -> usize {
    places(|p| p.len())
}

pub(super) fn missed() -> bool {
    MISSED.get()
}

/// Adds the typed city. What cannot be found is said in the field.
pub(super) fn add_place(typed: &str) {
    let found = look_up(typed).and_then(|(city, key)| Some(Place { zone: unsafe { zone(&key) }?, city, key }));
    MISSED.set(found.is_none());
    if let Some(new) = found {
        places(|p| {
            p.retain(|q| q.city != new.city);
            p.truncate(MOST_ROWS - 1);
            p.push(new);
        });
        save_places();
    }
}

fn row_of(y: i32) -> Option<usize> {
    usize::try_from((y - sc(HEAD)).div_euclid(sc(ROW))).ok()
}

/// The city of the row at `y`.
pub(super) fn place_at(y: i32) -> Option<String> {
    let i = row_of(y)?;
    places(|p| p.get(i).map(|p| p.city.clone()))
}

pub(super) fn remove_place(city: &str) {
    places(|p| p.retain(|q| q.city != city));
    save_places();
}

/// City, time there, and "Tomorrow" when it is another day.
pub(super) unsafe fn times() -> Vec<(String, String, &'static str)> {
    let (mut utc, mut here): (SYSTEMTIME, SYSTEMTIME) = (zeroed(), zeroed());
    GetSystemTime(&mut utc);
    GetLocalTime(&mut here);
    let day = |t: &SYSTEMTIME| Day { year: t.wYear.into(), month: t.wMonth as u8, day: t.wDay as u8 }.number();
    places(|p| p.iter().map(|p| {
        let mut t: SYSTEMTIME = zeroed();
        if SystemTimeToTzSpecificLocalTimeEx(&p.zone, &utc, &mut t) == 0 {
            return (p.city.clone(), "–".into(), "");
        }
        let other = match day(&t) - day(&here) {
            0 => "",
            1.. => t!("Завтра", "Tomorrow"),
            _ => t!("Вчера", "Yesterday"),
        };
        (p.city.clone(), crate::clock::time_of(&t), other)
    }).collect())
}

pub(super) unsafe fn draw_times(dc: HDC, w: i32, c: &Colours, fonts: &Fonts) {
    for (i, (city, time, day)) in times().iter().enumerate() {
        let row = RECT { left: sc(16), right: w - sc(16), ..task_at(w, i) };
        let wide = text_size(dc, fonts.title, time).0;
        text(dc, time, row, c.white, DT_RIGHT);
        SelectObject(dc, fonts.small);
        let day_wide = if day.is_empty() { 0 } else { text_size(dc, fonts.small, day).0 + sc(10) };
        text(dc, day, RECT { right: row.right - wide - sc(10), ..row }, c.accent, DT_RIGHT);
        text(dc, city, RECT { right: row.right - wide - sc(10) - day_wide, ..row }, c.dim, DT_LEFT | DT_END_ELLIPSIS);
    }
}

// ---------- a picture ----------

const PICTURE_SECS: u64 = 10 * 60;
const MOST_PICTURES: usize = 5000;

struct Picture {
    path: PathBuf,
    bmp: isize, // HBITMAP
    size: (i32, i32),
}

struct Album {
    now: Option<Picture>,
    turn: u64, // changes with the picture
    empty: bool, // no picture was found
}

static ALBUM: Mutex<Album> = Mutex::new(Album { now: None, turn: 0, empty: false });
thread_local!(static NEXT_PICTURE: Cell<u64> = const { Cell::new(0) });

fn picture_folder() -> Option<PathBuf> {
    let chosen = std::fs::read_to_string(pages::file("photo.txt")).unwrap_or_default();
    if !chosen.trim().is_empty() {
        return Some(chosen.trim().into());
    }
    use windows::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_Pictures, KF_FLAG_DEFAULT, SHGetKnownFolderPath}};
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

fn is_picture(p: &std::path::Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["jpg", "jpeg", "png", "bmp", "webp", "heic"].iter().any(|k| e.eq_ignore_ascii_case(k)))
}

/// The pictures of a folder and of the folders in it. A file that is only in the cloud is left there.
fn pictures(dir: &std::path::Path, deep: bool, v: &mut Vec<PathBuf>) {
    use std::os::windows::fs::MetadataExt;
    const NOT_HERE: u32 = 0x0040_0000 | 0x0000_1000; // RECALL_ON_DATA_ACCESS, OFFLINE
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if v.len() >= MOST_PICTURES {
            return;
        }
        let Ok(m) = e.metadata() else { continue };
        if m.is_dir() && deep {
            pictures(&e.path(), false, v);
        } else if m.is_file() && m.file_attributes() & NOT_HERE == 0 && is_picture(&e.path()) {
            v.push(e.path());
        }
    }
}

/// The picture small, as the shell makes it: it reads every format Windows knows and keeps what it made.
unsafe fn load(path: PathBuf, px: i32) -> Option<Picture> {
    use windows::{Win32::{Foundation::SIZE as Px, UI::Shell::{IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_THUMBNAILONLY}}, core::{HSTRING, Interface}};
    let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None).ok()?;
    let bmp = item.cast::<IShellItemImageFactory>().ok()?.GetImage(Px { cx: px, cy: px }, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK).ok()?;
    let mut b: BITMAP = zeroed();
    if GetObjectW(bmp.0 as _, size_of::<BITMAP>() as i32, &mut b as *mut _ as *mut _) == 0 || b.bmWidth <= 0 || b.bmHeight == 0 {
        DeleteObject(bmp.0 as _);
        return None;
    }
    Some(Picture { path, bmp: bmp.0 as isize, size: (b.bmWidth, b.bmHeight.abs()) })
}

/// Another picture when it is time. Found and made small on a thread.
pub(super) fn turn(second: u64, size: (i32, i32)) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if second < NEXT_PICTURE.get() || BUSY.load(Relaxed) {
        return;
    }
    NEXT_PICTURE.set(second + PICTURE_SECS);
    let (px, seed) = (size.0 * 3 / 2, crate::quick::wall_ms() as usize);
    crate::shared::spawn_one(&BUSY, move || {
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); }
        let mut all = vec![];
        if let Some(d) = picture_folder() {
            pictures(&d, true, &mut all);
        }
        let shown = ALBUM.lock().ok().and_then(|a| a.now.as_ref().map(|n| n.path.clone()));
        if all.len() > 1 {
            all.retain(|p| Some(p) != shown.as_ref());
        }
        // a few tries: some files are no pictures, whatever their name says
        let new = (0..4usize).filter(|_| !all.is_empty()).find_map(|i| unsafe { load(all[(seed / 7 + i * 31) % all.len()].clone(), px) });
        if let Ok(mut a) = ALBUM.lock() {
            a.empty = new.is_none() && all.is_empty();
            if new.is_some() || all.is_empty() {
                a.turn += 1;
                if let Some(old) = std::mem::replace(&mut a.now, new) {
                    unsafe { DeleteObject(old.bmp as _) };
                }
            }
        }
    });
}

pub(super) fn next_picture() {
    NEXT_PICTURE.set(0);
}

/// The widget is off: its picture goes too.
pub(super) fn drop_picture() {
    next_picture();
    if let Some(old) = ALBUM.lock().ok().and_then(|mut a| a.now.take()) {
        unsafe { DeleteObject(old.bmp as _) };
    }
}

pub(super) fn picture_shows() -> String {
    ALBUM.lock().map(|a| format!("{} {}", a.turn, a.empty)).unwrap_or_default()
}

pub(super) unsafe fn open_picture() {
    let path = ALBUM.lock().ok().and_then(|a| a.now.as_ref().map(|n| n.path.clone()));
    if let Some(p) = path {
        crate::open(&wide(&p.to_string_lossy()));
    }
}

pub(super) unsafe fn choose_pictures(h: HWND) {
    if let Some(p) = crate::settings::pick_folder(h) {
        let f = pages::file("photo.txt");
        let _ = f.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(f, p);
        next_picture();
    }
}

/// The part of a picture that fills `to` without a change of its shape: left, top, width, height.
fn cut((w, h): (i32, i32), to: (i32, i32)) -> (i32, i32, i32, i32) {
    let (cw, ch) = if i64::from(w) * i64::from(to.1) > i64::from(h) * i64::from(to.0) {
        ((i64::from(h) * i64::from(to.0) / i64::from(to.1.max(1))) as i32, h)
    } else {
        (w, (i64::from(w) * i64::from(to.1) / i64::from(to.0.max(1))) as i32)
    };
    ((w - cw) / 2, (h - ch) / 2, cw.max(1), ch.max(1))
}

pub(super) unsafe fn picture(dc: HDC, w: i32, h: i32, c: &Colours, fonts: &Fonts) {
    let Ok(a) = ALBUM.lock() else { return };
    let Some(p) = &a.now else {
        SelectObject(dc, fonts.small);
        let say = if a.empty { t!("Правый клик: выбрать папку с фото", "Right-click to choose a folder with pictures") } else { "…" };
        return text(dc, say, RECT { left: sc(12), top: 0, right: w - sc(12), bottom: h }, c.dim, DT_CENTER);
    };
    let from = CreateCompatibleDC(dc);
    let old = SelectObject(from, p.bmp as _);
    let (x, y, cw, ch) = cut(p.size, (w, h));
    SetStretchBltMode(dc, HALFTONE);
    SetBrushOrgEx(dc, 0, 0, null_mut());
    StretchBlt(dc, 0, 0, w, h, from, x, y, cw, ch, SRCCOPY);
    SelectObject(from, old);
    DeleteDC(from);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_fills_the_widget_and_keeps_its_shape() {
        assert_eq!(cut((400, 300), (280, 210)), (0, 0, 400, 300));
        assert_eq!(cut((1000, 300), (200, 100)), (200, 0, 600, 300)); // a panorama loses its ends
        assert_eq!(cut((300, 600), (200, 100)), (0, 225, 300, 150));
        assert!(is_picture(std::path::Path::new("a.JPG")) && !is_picture(std::path::Path::new("a.txt")) && !is_picture(std::path::Path::new("jpg")));
    }

    #[test]
    fn cities_are_found_by_their_first_letters() {
        assert_eq!(look_up("dub"), Some(("Dubai".into(), "Arabian Standard Time".into())));
        assert_eq!(city_in("(UTC+01:00) Amsterdam, Berlin, Bern", "ber"), Some("Berlin".into()));
        assert_eq!(city_in("(UTC+01:00) Amsterdam, Berlin, Bern", "erlin"), None);
        assert_eq!(look_up("lo"), None); // too short to mean one
        assert_eq!((room(120 << 30), room(1800 << 30)), ("120 GB".into(), "1.8 TB".into()));
    }

    #[test]
    fn every_listed_city_has_a_zone_windows_knows() {
        for (city, key) in CITIES {
            assert!(unsafe { zone(key) }.is_some(), "{city}: {key}");
        }
    }
}
