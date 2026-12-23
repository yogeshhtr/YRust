//! Quick look: Space shows the selected file in a window of its own without starting its program, the arrow keys go on to
//! the next file, Space or Esc closes it. Pictures, video frames, text and code, PDF and Office text, ZIP and folder contents.
//!
//! Memory: nothing exists until Space is pressed. One picture or `TEXT_MAX` of text is held at a time, there is no resident
//! thread (one per file shown, gone when it is read), and closing the window frees all of it.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::{Cell, RefCell}, os::windows::fs::MetadataExt, path::{Path, PathBuf}, ptr, sync::{Mutex, atomic::{AtomicUsize, Ordering::Relaxed}}};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
use yrust_common::{style::pal, t};

use crate::{ui::{self, sc}, w, wm::WM_LOOKED};

const TEXT_MAX: usize = 256 << 10; // bytes read of a text file, characters shown of a document
const LIST_MAX: usize = 500; // names shown of a folder or an archive
const PIC_MAX: i32 = 1400; // longest side of a picture: 1400 x 1050 is 6 MB
const FOLLOW: usize = 1; // timer: the selection moved
const FOLLOW_MS: u32 = 120; // a held arrow key reads only the file it stops on

/// A bitmap that frees itself.
struct Pic(isize);
impl Drop for Pic {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.0 as _) };
    }
}

enum Shown {
    Pic(Pic),
    Text { text: String, code: bool },
    Note(String),
}

#[derive(Debug, PartialEq)]
enum Kind { Picture, Document, Zip, Text }

/// `Text` also stands for every unknown type: a file that turns out to be binary shows its picture or icon.
fn kind(p: &Path) -> Kind {
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // .ts is a video for the hover preview, but far more often TypeScript; a real video falls back to its picture
    if ext != "ts" && super::preview::is_media(p) {
        return Kind::Picture;
    }
    match ext.as_str() {
        "docx" | "xlsx" | "pptx" | "doc" | "xls" | "ppt" | "pdf" => Kind::Document,
        "zip" => Kind::Zip,
        _ => Kind::Text,
    }
}

/// Folders first, by name, one a line.
fn listing(mut items: Vec<(bool, String)>, more: bool) -> Shown {
    if items.is_empty() {
        return Shown::Note(t!("Пусто", "Empty").into());
    }
    items.sort_by_cached_key(|(dir, name)| (!dir, name.to_lowercase()));
    let more = more || items.len() > LIST_MAX;
    items.truncate(LIST_MAX);
    let mut text: String = items.iter().map(|(dir, name)| if *dir { format!("{name}\\\n") } else { format!("{name}\n") }).collect();
    if more { text.push('…'); }
    Shown::Text { text, code: false }
}

/// Blocks: for the thread of one request.
fn read(p: &PathBuf, px: i32) -> Shown {
    if p.is_dir() {
        let Ok(dir) = std::fs::read_dir(p) else { return Shown::Note(t!("Папка недоступна", "The folder cannot be read").into()) };
        let mut names: Vec<_> = dir.flatten().take(LIST_MAX + 1).map(|e| (e.file_type().is_ok_and(|t| t.is_dir()), e.file_name().to_string_lossy().into_owned())).collect();
        let more = names.len() > LIST_MAX;
        names.truncate(LIST_MAX);
        return listing(names, more);
    }
    if !super::preview::local_file(p) {
        return Shown::Note(t!("Файл хранится только в облаке", "This file is only in the cloud").into());
    }
    let picture = || super::sh::image(p, px).map_or_else(|| Shown::Note(t!("Нет предпросмотра", "No preview for this file").into()), |b| Shown::Pic(Pic(b)));
    let kind = kind(p);
    match kind {
        Kind::Picture => picture(),
        Kind::Zip => match super::zipx::list_dir(p, "") {
            Ok(items) => listing(items.into_iter().map(|i| (i.dir, i.name)).collect(), false),
            Err(e) => Shown::Note(e),
        },
        Kind::Document | Kind::Text => match yrust_common::extract::head(&p.to_string_lossy(), TEXT_MAX) {
            Some(text) if !text.trim().is_empty() => Shown::Text { text, code: kind == Kind::Text },
            Some(_) if std::fs::metadata(p).is_ok_and(|m| m.file_size() == 0) => Shown::Note(t!("Пустой файл", "Empty file").into()),
            _ => picture(),
        },
    }
}

/// The edit control wants CR LF, and stops at a NUL.
fn for_edit(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n").replace('\0', " ").replace('\n', "\r\n")
}

static ASKED: AtomicUsize = AtomicUsize::new(0); // counts requests: a late answer to an earlier one is dropped
static DONE: Mutex<Option<(usize, Shown)>> = Mutex::new(None);

thread_local! {
    static WND: Cell<isize> = const { Cell::new(0) };
    static EDIT: Cell<isize> = const { Cell::new(0) };
    static BRUSH: Cell<isize> = const { Cell::new(0) };
    static FONTS: Cell<(isize, isize)> = const { Cell::new((0, 0)) }; // code, text
    static PATH: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) }; // a picture or a note; text lives in the edit control
    /// The key press being handled is an auto-repeat (set by the message loop): a held Space must not flicker the window.
    pub(super) static REPEAT: Cell<bool> = const { Cell::new(false) };
}

/// Space in the file list.
pub(super) unsafe fn toggle(owner: HWND, path: &Path) {
    if REPEAT.get() || close() {
        return;
    }
    let inst = GetModuleHandleW(ptr::null());
    let class = w("RxQuickLook");
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW), lpszClassName: class.as_ptr(), ..std::mem::zeroed() });
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST), &mut mi);
    let a = mi.rcWork;
    let (cw, ch) = ((a.right - a.left) * 6 / 10, (a.bottom - a.top) * 3 / 4);
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MAXIMIZEBOX | WS_CLIPCHILDREN;
    let h = CreateWindowExW(0, class.as_ptr(), ptr::null(), style, a.left + (a.right - a.left - cw) / 2, a.top + (a.bottom - a.top - ch) / 2, cw, ch, owner, ptr::null_mut(), inst, ptr::null());
    if h.is_null() {
        return;
    }
    let edit = CreateWindowExW(0, w("EDIT").as_ptr(), ptr::null(), WS_CHILD | WS_VSCROLL | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32, 0, 0, 0, 0, h, ptr::null_mut(), inst, ptr::null());
    SetWindowSubclass(edit, Some(edit_proc), 1, 0);
    SetWindowTheme(edit, w(if yrust_common::style::style().light() { "Explorer" } else { "DarkMode_Explorer" }).as_ptr(), ptr::null());
    WND.set(h as isize);
    EDIT.set(edit as isize);
    BRUSH.set(CreateSolidBrush(pal().bg) as isize);
    FONTS.set((ui::font(13, 400, "Consolas"), ui::font(14, 400, yrust_common::style::ui_face())));
    ui::dark_title(h);
    fit_edit(h);
    ask(path.to_path_buf());
    ShowWindow(h, SW_SHOWNOACTIVATE); // the list keeps the keyboard: arrows and Space go on working there
}

/// True when a window was open.
pub(super) unsafe fn close() -> bool {
    let h = WND.get() as HWND;
    !h.is_null() && DestroyWindow(h) != 0
}

/// The selection changed. Called from inside the list's notifications: only starts a timer.
pub(super) unsafe fn follow() {
    if WND.get() != 0 {
        SetTimer(WND.get() as HWND, FOLLOW, FOLLOW_MS, None);
    }
}

unsafe fn ask(path: PathBuf) {
    let h = WND.get() as HWND;
    let name = path.file_name().map_or_else(|| path.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
    let size = std::fs::metadata(&path).ok().filter(|m| m.is_file()).map(|m| super::listing::size_text(m.file_size()));
    SetWindowTextW(h, w(&size.map_or_else(|| name.clone(), |s| format!("{name}  ·  {s}"))).as_ptr());
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(h, &mut r);
    let px = r.right.max(r.bottom).clamp(256, PIC_MAX);
    let n = ASKED.fetch_add(1, Relaxed).wrapping_add(1);
    PATH.replace(Some(path.clone()));
    let to = h as usize; // HWND is not Send
    std::thread::spawn(move || {
        let shown = read(&path, px);
        if ASKED.load(Relaxed) != n {
            return;
        }
        if let Ok(mut done) = DONE.lock() {
            *done = Some((n, shown));
        }
        unsafe { PostMessageW(to as HWND, WM_LOOKED, n, 0) };
    });
}

unsafe fn show(h: HWND, shown: Shown) {
    let edit = EDIT.get() as HWND;
    if let Shown::Text { text, code } = &shown {
        let (mono, sans) = FONTS.get();
        SendMessageW(edit, WM_SETFONT, if *code { mono } else { sans } as usize, 0);
        SendMessageW(edit, EM_SETLIMITTEXT, 0, 0);
        SetWindowTextW(edit, w(&for_edit(text)).as_ptr());
        ShowWindow(edit, SW_SHOWNA);
        SHOWN.replace(None);
    } else {
        ShowWindow(edit, SW_HIDE);
        SetWindowTextW(edit, w("").as_ptr());
        SHOWN.replace(Some(shown));
    }
    InvalidateRect(h, ptr::null(), 0);
}

unsafe fn fit_edit(h: HWND) {
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(h, &mut r);
    let m = sc(12);
    MoveWindow(EDIT.get() as HWND, m, m, (r.right - m).max(1), (r.bottom - 2 * m).max(1), 1);
}

unsafe fn paint(h: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(h, &mut ps);
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(h, &mut r);
    FillRect(dc, &r, BRUSH.get() as HBRUSH);
    SHOWN.with_borrow(|s| match s {
        Some(Shown::Pic(p)) => super::details::paint_image(dc, p.0 as HBITMAP, 0, 0, r.right, r.bottom),
        Some(Shown::Note(note)) => {
            let old = SelectObject(dc, FONTS.get().1 as HGDIOBJ);
            SetBkMode(dc, TRANSPARENT as _);
            ui::text(dc, note, r, pal().dim, DT_CENTER);
            SelectObject(dc, old);
        }
        _ => {}
    });
    EndPaint(h, &ps);
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint(h);
            return 0;
        }
        WM_SIZE => {
            if EDIT.get() != 0 { fit_edit(h); }
            InvalidateRect(h, ptr::null(), 0);
        }
        WM_CTLCOLORSTATIC => { // what a read-only edit asks with
            SetTextColor(wp as HDC, pal().text);
            SetBkColor(wp as HDC, pal().bg);
            return BRUSH.get();
        }
        WM_KEYDOWN if wp == VK_ESCAPE as usize || wp == VK_SPACE as usize => {
            DestroyWindow(h);
            return 0;
        }
        WM_TIMER if wp == FOLLOW => {
            KillTimer(h, FOLLOW);
            let next = super::listing::selected().2.into_iter().next();
            if let Some(p) = next.filter(|p| PATH.with_borrow(|now| now.as_ref() != Some(p)) && p.exists()) {
                ask(p);
            }
            return 0;
        }
        WM_LOOKED => {
            let done = DONE.lock().ok().and_then(|mut d| d.take());
            if let Some((_, shown)) = done.filter(|(n, _)| *n == ASKED.load(Relaxed)) {
                show(h, shown);
            }
            return 0;
        }
        WM_DESTROY => {
            ASKED.fetch_add(1, Relaxed);
            WND.set(0);
            EDIT.set(0);
            SHOWN.replace(None);
            if let Ok(mut d) = DONE.lock() { *d = None; }
        }
        WM_NCDESTROY => {
            // after the edit control is gone, which used them
            let (a, b) = FONTS.replace((0, 0));
            for o in [a, b, BRUSH.replace(0)] { DeleteObject(o as HGDIOBJ); }
        }
        _ => {}
    }
    DefWindowProcW(h, m, wp, lp)
}

unsafe extern "system" fn edit_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    if m == WM_KEYDOWN && (wp == VK_ESCAPE as usize || wp == VK_SPACE as usize) {
        close();
        return 0;
    }
    DefSubclassProc(h, m, wp, lp)
}

/// Not for what is only inside an archive or on a phone.
pub(super) fn can_show(p: &Path) -> bool {
    p.is_file() || p.is_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_by_extension() {
        assert_eq!(kind(Path::new("a.JPG")), Kind::Picture);
        assert_eq!(kind(Path::new("a.mp4")), Kind::Picture);
        assert_eq!(kind(Path::new("a.ts")), Kind::Text, "TypeScript");
        assert_eq!(kind(Path::new("a.PDF")), Kind::Document);
        assert_eq!(kind(Path::new("a.zip")), Kind::Zip);
        assert_eq!(kind(Path::new("Makefile")), Kind::Text);
    }

    #[test]
    fn line_ends_for_the_edit_control() {
        assert_eq!(for_edit("a\nb\r\nc\rd\0e"), "a\r\nb\r\nc\r\nd e");
    }

    #[test]
    fn folders_come_first_and_long_lists_are_cut() {
        let Shown::Text { text, code } = listing(vec![(false, "b".into()), (true, "z".into()), (false, "A".into())], false) else { panic!() };
        assert_eq!((text.as_str(), code), ("z\\\nA\nb\n", false));
        let Shown::Text { text, .. } = listing((0..LIST_MAX + 5).map(|i| (false, i.to_string())).collect(), false) else { panic!() };
        assert_eq!(text.lines().count(), LIST_MAX + 1);
        assert!(matches!(listing(vec![], false), Shown::Note(_)));
    }
}
