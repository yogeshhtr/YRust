//! Free wallpapers (Personalization > "Browse free wallpapers", also the desktop's right-click menu): a gallery of pictures from
//! open-source projects. The small previews are part of this program, so the gallery opens at once and without a network; a
//! click downloads that one picture from its project on GitHub (a fixed commit) and makes it the wallpaper of this account.
//! `data/wallpapers.txt` has one picture a line, `data/wallpapers.bin` their previews (JPEG, 384x216) one after another;
//! authors and licences are in the list and shown with every picture. Made by `scripts/wallpapers.py`.
use super::{Cmd, Row, Theme, draw, note, ping};
use std::{
    cell::RefCell,
    ops::Range,
    path::PathBuf,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
};
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};

const LIST: &str = include_str!("../data/wallpapers.txt");
const PREVIEWS: &[u8] = include_bytes!("../data/wallpapers.bin");
/// Pictures on a line of the gallery, and the rows it is tall.
const COLS: usize = 3;
pub const LINE_ROWS: u8 = 3;
/// Downloaded pictures kept on the disk.
const KEEP: usize = 20;
const NONE: usize = usize::MAX;

struct Wall {
    topic: &'static str,
    title: &'static str,
    author: &'static str,
    licence: &'static str,
    /// "owner/repository/commit/path", percent-encoded.
    source: &'static str,
    size: usize,
    preview: Range<usize>,
}

/// What a row or a picture does.
#[derive(Clone)]
pub enum Do {
    Open,
    Close,
    Random,
    Set(usize),
}

static OPEN: AtomicBool = AtomicBool::new(false);
/// The picture being downloaded.
static BUSY: AtomicUsize = AtomicUsize::new(NONE);

thread_local! {
    /// Decoded previews: (picture, width, height).
    static SHOWN: RefCell<Vec<((usize, i32, i32), HBITMAP)>> = const { RefCell::new(Vec::new()) };
}

fn walls() -> &'static [Wall] {
    static WALLS: OnceLock<Vec<Wall>> = OnceLock::new();
    WALLS.get_or_init(|| parse(LIST))
}

/// topic, title, author, licence, source, size, size of the preview; tabs between them.
fn parse(list: &'static str) -> Vec<Wall> {
    let mut at = 0;
    let mut v = Vec::new();
    for l in list.lines() {
        let f: Vec<&'static str> = l.split('\t').collect();
        let [topic, title, author, licence, source, size, len] = f[..] else { continue };
        let (Ok(size), Ok(len)) = (size.parse(), len.parse::<usize>()) else { continue };
        v.push(Wall { topic, title, author, licence, source, size, preview: at..at + len });
        at += len;
    }
    v
}

fn topic_title(topic: &str) -> &'static str {
    match topic {
        "nature" => t!("Природа", "Nature"),
        "space" => t!("Космос", "Space"),
        "city" => t!("Город", "City"),
        "animals" => t!("Животные", "Animals"),
        "art" => t!("Рисунки", "Illustrations"),
        _ => t!("Абстракция", "Abstract"),
    }
}

const TOPICS: [&str; 6] = ["nature", "space", "city", "animals", "art", "abstract"];

pub fn is_open() -> bool {
    OPEN.load(Relaxed)
}

/// True when the gallery was open: the page's own rows have to be made again.
pub fn close() -> bool {
    SHOWN.with_borrow_mut(|v| {
        for (_, b) in v.drain(..) {
            unsafe { DeleteObject(b as _) };
        }
    });
    OPEN.swap(false, Relaxed)
}

/// The rows on the Personalization page that lead here.
pub fn entry() -> Row {
    Row::Item(t!("Бесплатные обои…", "Browse free wallpapers…").into(), tf!("картинок: {}", "{} pictures", walls().len()), Cmd::Wall(Do::Open))
}

pub fn rows() -> Vec<Row> {
    let mut rows = vec![
        Row::Item(t!("Назад к персонализации", "Back to Personalization").into(), String::new(), Cmd::Wall(Do::Close)),
        Row::Item(t!("Удивить меня", "Surprise me").into(), t!("случайная картинка", "a random picture").into(), Cmd::Wall(Do::Random)),
        Row::Item(t!("Выбрать картинку…", "Choose a picture…").into(), t!("с этого компьютера", "from this PC").into(), Cmd::Wallpaper),
    ];
    for topic in TOPICS {
        let ids: Vec<usize> = (0..walls().len()).filter(|&i| walls()[i].topic == topic).collect();
        if ids.is_empty() {
            continue;
        }
        rows.push(Row::Header(format!("{} ({})", topic_title(topic), ids.len())));
        for line in ids.chunks(COLS) {
            let mut cells = [NONE; COLS];
            cells[..line.len()].copy_from_slice(line);
            rows.extend((0..LINE_ROWS).map(|k| Row::Walls(cells, k)));
        }
    }
    rows
}

/// The picture of the line `ids` under `x`.
pub fn hit(x: i32, left: i32, right: i32, ids: &[usize; COLS]) -> Option<usize> {
    super::look::column(x, left, right, COLS).map(|c| ids[c]).filter(|&i| i != NONE)
}

/// The picture of the preview `id`, scaled to fill `w`x`h`.
unsafe fn decode(dc: HDC, id: usize, w: i32, h: i32) -> HBITMAP {
    use windows::{Win32::UI::Shell::SHCreateMemStream, core::Interface};
    use windows_sys::Win32::Graphics::GdiPlus::*;
    unsafe {
        let (mem, bmp) = (CreateCompatibleDC(dc), CreateCompatibleBitmap(dc, w, h));
        let old = SelectObject(mem, bmp);
        let data = walls().get(id).and_then(|p| PREVIEWS.get(p.preview.clone()));
        if let Some(stream) = data.and_then(|d| SHCreateMemStream(Some(d))) {
            let (mut img, mut g) = (std::ptr::null_mut(), std::ptr::null_mut());
            if GdipLoadImageFromStream(stream.as_raw(), &mut img) == Ok {
                let (mut iw, mut ih) = (0, 0);
                GdipGetImageWidth(img, &mut iw);
                GdipGetImageHeight(img, &mut ih);
                if GdipCreateFromHDC(mem, &mut g) == Ok {
                    let (x, y, cw, ch) = yrust_common::live_wallpaper::fill_crop(iw as i32, ih as i32, w, h);
                    GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
                    // the edge repeats itself instead of blending with black
                    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
                    GdipDrawImageRectRectI(g, img, 0, 0, w, h, x, y, cw, ch, UnitPixel, std::ptr::null(), 0, std::ptr::null_mut());
                    GdipDeleteGraphics(g);
                }
                GdipDisposeImage(img); // before the stream goes
            }
        }
        SelectObject(mem, old);
        DeleteDC(mem);
        bmp
    }
}

fn preview(dc: HDC, id: usize, w: i32, h: i32) -> HBITMAP {
    SHOWN.with_borrow_mut(|v| {
        if let Some((_, b)) = v.iter().find(|(k, _)| *k == (id, w, h)) {
            return *b;
        }
        if v.len() >= 40 {
            // about three windows full
            unsafe { DeleteObject(v.remove(0).1 as _) };
        }
        let b = unsafe { decode(dc, id, w, h) };
        v.push(((id, w, h), b));
        b
    })
}

/// One line of the gallery in `r`, `LINE_ROWS` rows tall.
pub unsafe fn line(dc: HDC, r: RECT, ids: &[usize; COLS], font: isize, t: &Theme, dpi: i32) {
    let p = |v: i32| (v as f64 * (dpi as f64 / 96.0)) as i32;
    let cell = (r.right - r.left) / COLS as i32;
    let w = cell - p(16);
    let h = (w * 9 / 16).min(p(122));
    if w <= 0 || h <= 0 {
        return;
    }
    let (used, busy) = (current(), BUSY.load(Relaxed));
    let corner = if t.square { 0 } else { p(18) };
    for (c, &id) in ids.iter().enumerate() {
        let Some(wall) = walls().get(id) else { continue };
        let left = r.left + cell * c as i32 + p(8);
        let view = RECT { left, top: r.top + p(8), right: left + w, bottom: r.top + p(8) + h };
        unsafe {
            if used == Some(id) {
                let ring = |d: i32| RECT { left: view.left - p(d), top: view.top - p(d), right: view.right + p(d), bottom: view.bottom + p(d) };
                draw::shape(dc, ring(3), t.accent, if t.square { 0 } else { p(24) });
                draw::shape(dc, ring(1), t.card, if t.square { 0 } else { p(20) });
            }
            let bmp = preview(dc, id, w, h);
            let mem = CreateCompatibleDC(dc);
            let old = SelectObject(mem, bmp as _);
            let saved = SaveDC(dc);
            let rgn = CreateRoundRectRgn(view.left, view.top, view.right + 1, view.bottom + 1, corner, corner);
            ExtSelectClipRgn(dc, rgn, RGN_AND);
            BitBlt(dc, view.left, view.top, w, h, mem, 0, 0, SRCCOPY);
            RestoreDC(dc, saved);
            DeleteObject(rgn as _);
            SelectObject(mem, old);
            DeleteDC(mem);
            let label = RECT { left: view.left + p(2), top: view.bottom + p(3), right: view.right - p(2), bottom: view.bottom + p(23) };
            if busy == id {
                draw::text(dc, font, t!("Загрузка…", "Downloading…"), label, t.accent, DT_LEFT);
            } else {
                draw::text(dc, font, &format!("{} · {}", wall.title, wall.author), label, if used == Some(id) { t.fg } else { t.dim }, DT_LEFT);
            }
        }
    }
}

fn folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"YRust\Wallpapers"))
}

/// The name of the downloaded picture: its title in plain letters and its own ending.
fn file_name(w: &Wall) -> String {
    let slug: String = w.title.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    format!("{slug}.{}", if w.source.ends_with(".png") { "png" } else { "jpg" })
}

/// The picture of the list this account's desktop shows.
fn current() -> Option<usize> {
    let path = PathBuf::from(yrust_common::wallpaper::current()?);
    if path.parent() != folder().as_deref() {
        return None;
    }
    let name = path.file_name()?.to_str()?.to_string();
    walls().iter().position(|w| file_name(w) == name)
}

pub fn run(what: Do) {
    match what {
        Do::Open => OPEN.store(true, Relaxed),
        Do::Close => _ = close(),
        Do::Random => {
            let (n, now) = (walls().len(), current());
            let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as usize / 100);
            if n > 1 {
                let i = seed % n;
                set(if now == Some(i) { (i + 1) % n } else { i });
            }
        }
        Do::Set(id) => set(id),
    }
}

fn set(id: usize) {
    if id >= walls().len() || BUSY.compare_exchange(NONE, id, Relaxed, Relaxed).is_err() {
        return; // one at a time
    }
    std::thread::spawn(move || {
        let w = &walls()[id];
        let done = fetch(w).and_then(|f| {
            if !yrust_common::wallpaper::set(&f.to_string_lossy()) {
                return Err(t!("Windows не приняла картинку", "Windows refused the picture").to_string());
            }
            yrust_common::live_wallpaper::off();
            prune(&f);
            Ok(())
        });
        BUSY.store(NONE, Relaxed);
        match done {
            Ok(()) => note(tf!("Обои: «{0}», {1} ({2})", "Wallpaper: {0}, by {1} ({2})", w.title, w.author, w.licence)),
            Err(e) => note(e),
        }
        ping();
    });
}

/// The downloaded picture, from the disk when it is there already.
fn fetch(w: &Wall) -> Result<PathBuf, String> {
    let file = folder().ok_or("LOCALAPPDATA")?.join(file_name(w));
    if file.metadata().is_ok_and(|m| m.len() == w.size as u64) {
        return Ok(file);
    }
    let bytes = yrust_common::store::fetch_bytes(&url(w)).ok_or_else(|| t!("Не удалось скачать: проверьте интернет", "Could not download it: check the internet connection").to_string())?;
    if !is_picture(&bytes, w.size) {
        return Err(t!("Скачалась не та картинка", "The download is not the expected picture").into());
    }
    yrust_common::style::write_atomic_bytes(&file, &bytes).map_err(|e| e.to_string())?;
    Ok(file)
}

fn url(w: &Wall) -> String {
    format!("https://raw.githubusercontent.com/{}", w.source)
}

/// Exactly the listed size, and a JPEG or a PNG.
fn is_picture(bytes: &[u8], size: usize) -> bool {
    bytes.len() == size && (bytes.starts_with(&[0xFF, 0xD8, 0xFF]) || bytes.starts_with(b"\x89PNG"))
}

/// Keeps the newest `KEEP` downloads and the one in use.
fn prune(used: &std::path::Path) {
    let Some(dir) = used.parent().and_then(|d| std::fs::read_dir(d).ok()) else { return };
    let mut all: Vec<_> = dir.flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).filter(|(_, p)| p != used).collect();
    all.sort_by_key(|x| std::cmp::Reverse(x.0));
    for (_, p) in all.into_iter().skip(KEEP - 1) {
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_has_its_preview_author_and_licence() {
        let all = walls();
        assert_eq!(all.len(), LIST.lines().count(), "a line that does not parse");
        assert!(all.len() >= 60);
        assert_eq!(all.last().unwrap().preview.end, PREVIEWS.len());
        let mut names = std::collections::HashSet::new();
        for w in all {
            assert!(PREVIEWS[w.preview.clone()].starts_with(&[0xFF, 0xD8, 0xFF]), "{}", w.title);
            assert!(TOPICS.contains(&w.topic) && !w.title.is_empty() && !w.author.is_empty() && !w.licence.is_empty(), "{}", w.title);
            assert!(names.insert(file_name(w)), "{} twice", w.title);
            // a fixed commit: what the address gives can never change
            let parts: Vec<&str> = w.source.splitn(4, '/').collect();
            assert!(parts.len() == 4 && parts[2].len() == 40 && parts[2].bytes().all(|c| c.is_ascii_hexdigit()), "{}", w.source);
            assert!(w.source.bytes().all(|c| c.is_ascii_graphic()) && !w.source.contains("..") && !w.source.contains(['?', '#', '"']), "{}", w.source);
            assert!(w.size > 20_000 && w.size < 20_000_000, "{}", w.title);
        }
    }

    #[test]
    fn a_line_knows_the_picture_under_the_pointer() {
        let ids = [4, 5, NONE];
        assert_eq!((hit(10, 0, 300, &ids), hit(150, 0, 300, &ids), hit(250, 0, 300, &ids), hit(301, 0, 300, &ids)), (Some(4), Some(5), None, None));
        let lines = rows().iter().filter(|r| matches!(r, Row::Walls(..))).count();
        assert_eq!(lines % LINE_ROWS as usize, 0);
        let shown: usize = rows().iter().map(|r| if let Row::Walls(ids, 0) = r { ids.iter().filter(|&&i| i != NONE).count() } else { 0 }).sum();
        assert_eq!(shown, walls().len());
    }

    #[test]
    fn only_the_listed_picture_is_taken() {
        assert!(is_picture(&[0xFF, 0xD8, 0xFF, 0], 4) && is_picture(b"\x89PNG", 4));
        assert!(!is_picture(&[0xFF, 0xD8, 0xFF, 0], 5) && !is_picture(b"<htm", 4));
    }
}
