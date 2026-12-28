//! Nepali typing in a RichEdit: the letters are typed as usual, a strip at the caret shows what they stand for, and Space, Enter or a
//! sign puts the marked word in their place. 1 to 6 or a click takes another one, Up and Down move the mark, Esc keeps the letters.
//! A picked word comes first the next time. nepali.rs knows the words; one edit is typed in at a time.
use crate::{
    draw::{self, Font},
    gui::*,
    live, nepali,
    richedit::*,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ops::Range,
    path::PathBuf,
};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
};
use yrust_common::style::pal;

const SUBCLASS: usize = 8;
const MOST_LEARNED: usize = 2000;
const DANDA: u16 = 0x0964; // the Nepali full stop

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static AT: Cell<Option<(isize, usize)>> = const { Cell::new(None) }; // the edit and where the word being typed starts
    static WORDS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) }; // what it can stand for
    static MARK: Cell<usize> = const { Cell::new(0) };
    static STRIP: Cell<isize> = const { Cell::new(0) };
    static LEARNED: RefCell<BTreeMap<String, String>> = const { RefCell::new(BTreeMap::new()) }; // letters: the word picked for them
}

/// `#on` when it was left on, then a line for each picked word: letters, tab, word.
fn file() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join(r"YRust\nepali.txt"))
}

pub fn load() {
    let text = file().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    ON.set(text.lines().next() == Some("#on"));
    LEARNED.set(text.lines().filter_map(|l| l.split_once('\t')).map(|(k, v)| (k.to_string(), v.to_string())).collect());
}

fn save() {
    let Some(p) = file() else { return };
    let words: String = LEARNED.with_borrow(|m| m.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect());
    let _ = p.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(p, format!("{}\n{words}", if ON.get() { "#on" } else { "#off" }));
}

pub fn on() -> bool {
    ON.get()
}

pub fn switch(on: bool) {
    finish();
    ON.set(on);
    save();
}

/// Call for every edit that can be typed in.
pub fn attach(e: HWND) {
    unsafe { SetWindowSubclass(e, Some(edit_proc), SUBCLASS, 0) };
}

fn between(e: HWND, r: Range<usize>) -> String {
    let mut b = vec![0u16; r.len() + 1];
    let q = TEXTRANGEW { chrg: CHARRANGE { cpMin: r.start as i32, cpMax: r.end as i32 }, lpstrText: b.as_mut_ptr() };
    let n = send(e, EM_GETTEXTRANGE, 0, &q as *const _ as isize).max(0) as usize;
    String::from_utf16_lossy(&b[..n.min(r.len())])
}

/// The word being typed: from where it started to the caret. None when anything else happened to the text or the caret meanwhile.
fn typed(e: HWND) -> Option<(Range<usize>, String)> {
    let (edit, start) = AT.get()?;
    let sel = live::selection(e);
    if edit != e as isize || sel.start != sel.end || sel.end <= start || sel.end - start > 64 {
        return None;
    }
    let s = between(e, start..sel.end);
    s.bytes().all(|b| b.is_ascii_alphabetic()).then_some((start..sel.end, s))
}

/// The word before `at` in its sentence, "" for none.
fn before(e: HWND, at: usize) -> String {
    let s = between(e, at.saturating_sub(40)..at);
    let s = s.trim_end_matches(' ');
    if s.ends_with(['.', '।', '?', '!', '\r', '\n']) {
        return String::new();
    }
    s.rsplit([' ', '\r', '\n', '\t']).next().unwrap_or("").to_string()
}

fn choices(before: &str, roman: &str) -> Vec<String> {
    let mut v = nepali::candidates_after(before, roman);
    let key = roman.to_ascii_lowercase();
    if let Some(w) = LEARNED.with_borrow(|m| m.get(&key).cloned()) {
        let w = if w == key { roman.to_string() } else { w };
        v.retain(|x| *x != w);
        v.insert(0, w);
    }
    v
}

fn show(e: HWND) {
    let Some((r, roman)) = typed(e) else { return forget() };
    WORDS.set(choices(&before(e, r.start), &roman));
    MARK.set(0);
    place_strip(e);
}

/// The letters stay as they are.
fn forget() {
    AT.set(None);
    WORDS.with_borrow_mut(Vec::clear);
    let h = STRIP.get() as HWND;
    if !h.is_null() {
        unsafe { ShowWindow(h, SW_HIDE) };
    }
}

/// Puts the marked word in the place of the letters. true: it is a Nepali one.
pub fn finish() -> bool {
    let Some((e, _)) = AT.get() else { return false };
    let e = e as HWND;
    let (now, mark) = (typed(e), MARK.get());
    let word = WORDS.with_borrow(|v| v.get(mark).cloned());
    forget();
    let (Some((r, roman)), Some(word)) = (now, word) else { return false };
    if mark > 0 {
        LEARNED.with_borrow_mut(|m| {
            if m.len() < MOST_LEARNED {
                m.insert(roman.to_ascii_lowercase(), if word == roman { word.to_ascii_lowercase() } else { word.clone() });
            }
        });
        save();
    }
    if word != roman {
        let put = |r: Range<usize>, s: &str| {
            live::select(e, r);
            send(e, EM_REPLACESEL, 1, w(s).as_ptr() as isize);
        };
        if word.is_ascii() || live::units(e).iter().any(|c| (0x0900..0x0980).contains(c)) {
            put(r, &word);
        } else {
            // the first Nepali in a text makes RichEdit forget its undo steps: with the letters removed after it, undo still has them
            put(r.end..r.end, &word);
            put(r.clone(), "");
            let end = r.start + word.encode_utf16().count();
            live::select(e, end..end);
        }
    }
    !word.is_ascii()
}

fn take(i: usize) {
    MARK.set(i);
    finish();
}

unsafe extern "system" fn edit_proc(e: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    let pass = |wp: WPARAM| unsafe { DefSubclassProc(e, msg, wp, lp) };
    let busy = AT.get().is_some_and(|a| a.0 == e as isize);
    match msg {
        WM_NCDESTROY => {
            if busy {
                forget();
            }
            unsafe { RemoveWindowSubclass(e, Some(edit_proc), SUBCLASS) };
        }
        _ if !ON.get() => {}
        WM_KEYDOWN if busy => {
            let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
            match wp as u16 {
                VK_UP | VK_DOWN => {
                    let n = WORDS.with_borrow(Vec::len).max(1);
                    MARK.set((MARK.get() + if wp as u16 == VK_DOWN { 1 } else { n - 1 }) % n);
                    unsafe { InvalidateRect(STRIP.get() as HWND, std::ptr::null(), 0) };
                    return 0;
                }
                VK_ESCAPE => {
                    forget();
                    return 0;
                }
                VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_DELETE => forget(),
                // before RichEdit acts on them: it takes Enter as a key, not as a character
                VK_RETURN | VK_TAB => {
                    finish();
                }
                k if ctrl && (k == b'Z' as u16 || k == b'Y' as u16) => forget(),
                _ => {}
            }
        }
        WM_CHAR => {
            let c = char::from_u32(wp as u32).unwrap_or('\0');
            if c.is_ascii_alphabetic() {
                if !busy {
                    let at = live::selection(e).start;
                    // letters added to a word that was there before are not ours to change
                    let joins = at > 0 && between(e, at - 1..at).ends_with(|c: char| c.is_ascii_alphanumeric());
                    AT.set((!joins).then_some((e as isize, at)));
                }
                let r = pass(wp);
                if AT.get().is_some() {
                    show(e);
                }
                return r;
            }
            if !busy {
                return pass(wp);
            }
            if c == '\u{8}' {
                let r = pass(wp);
                show(e);
                return r;
            }
            if let Some(i) = c.to_digit(10).map(|d| d as usize).filter(|&d| d > 0 && d <= WORDS.with_borrow(Vec::len)) {
                take(i - 1);
                return 0;
            }
            let nepali = finish();
            return pass(if c == '.' && nepali { DANDA as WPARAM } else { wp });
        }
        // the text changes under the word
        WM_SETTEXT | WM_PASTE | WM_CUT | EM_UNDO | EM_REDO if busy => forget(),
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_KILLFOCUS | WM_VSCROLL | WM_MOUSEWHEEL if busy => {
            finish();
        }
        _ => {}
    }
    pass(wp)
}

// ---- the strip ----

fn cells(dc: HDC) -> Vec<(RECT, String)> {
    let (f, n) = (Font::new("Nirmala UI", 12, 400), Font::new("Segoe UI", 9, 400));
    let mut x = px(4);
    WORDS.with_borrow(Clone::clone).into_iter().enumerate().map(|(i, s)| {
        let w = px(8) + draw::width(dc, &(i + 1).to_string(), &n) + px(5) + draw::width(dc, &s, &f) + px(9);
        let r = RECT { left: x, top: px(4), right: x + w, bottom: px(34) };
        x += w;
        (r, s)
    }).collect()
}

fn place_strip(e: HWND) {
    unsafe {
        if IsWindowVisible(e) == 0 {
            return;
        }
        let mut h = STRIP.get() as HWND;
        if h.is_null() {
            let class = w("wintools-nepali");
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(strip_proc);
            wc.hInstance = GetModuleHandleW(std::ptr::null());
            wc.lpszClassName = class.as_ptr();
            wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
            RegisterClassW(&wc);
            h = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, class.as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 0, 0, GetAncestor(e, GA_ROOT), std::ptr::null_mut(), wc.hInstance, std::ptr::null());
            STRIP.set(h as isize);
        }
        let dc = GetDC(h);
        let (cx, cy) = (cells(dc).last().map_or(0, |c| c.0.right) + px(4), px(38));
        ReleaseDC(h, dc);
        // under the caret, above it at the bottom of the screen
        let mut g: GUITHREADINFO = std::mem::zeroed();
        g.cbSize = size_of::<GUITHREADINFO>() as u32;
        GetGUIThreadInfo(GetCurrentThreadId(), &mut g);
        let (mut top, mut bottom) = (POINT { x: g.rcCaret.left, y: g.rcCaret.top }, POINT { x: g.rcCaret.left, y: g.rcCaret.bottom });
        ClientToScreen(e, &mut top);
        ClientToScreen(e, &mut bottom);
        let mut m: MONITORINFO = std::mem::zeroed();
        m.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromPoint(bottom, MONITOR_DEFAULTTONEAREST), &mut m);
        let x = bottom.x.min(m.rcWork.right - cx).max(m.rcWork.left);
        let y = if bottom.y + px(4) + cy > m.rcWork.bottom { top.y - px(4) - cy } else { bottom.y + px(4) };
        SetWindowPos(h, HWND_TOPMOST, x, y, cx, cy, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        InvalidateRect(h, std::ptr::null(), 0);
    }
}

unsafe extern "system" fn strip_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT, // the edit keeps the focus
        WM_PAINT => draw::paint(h, |dc, r| {
            let p = pal();
            draw::fill(dc, &r, p.line);
            draw::fill(dc, &RECT { left: 1, top: 1, right: r.right - 1, bottom: r.bottom - 1 }, p.bg);
            let (f, n) = (Font::new("Nirmala UI", 12, 400), Font::new("Segoe UI", 9, 400));
            let one = DT_SINGLELINE | DT_VCENTER;
            for (i, (c, s)) in cells(dc).into_iter().enumerate() {
                if i == MARK.get() {
                    draw::fill(dc, &c, p.active);
                    draw::fill(dc, &RECT { top: c.bottom - px(2), ..c }, p.accent);
                }
                draw::text(dc, &(i + 1).to_string(), RECT { left: c.left + px(8), ..c }, p.dim, &n, DT_LEFT | one);
                draw::text(dc, &s, RECT { right: c.right - px(9), ..c }, p.text, &f, DT_RIGHT | one);
            }
        }),
        WM_LBUTTONDOWN => {
            let dc = unsafe { GetDC(h) };
            let hit = cells(dc).iter().position(|c| draw::inside(&c.0, draw::point(lp)));
            unsafe { ReleaseDC(h, dc) };
            if let Some(i) = hit {
                take(i);
            }
        }
        WM_NCDESTROY => STRIP.set(0),
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(e: HWND, s: &str) {
        for c in s.encode_utf16() {
            // RichEdit acts on these two as keys
            if c == b'\r' as u16 || c == 8 {
                send(e, WM_KEYDOWN, c as usize, 0);
            }
            send(e, WM_CHAR, c as usize, 0);
        }
    }

    /// A real edit nobody sees.
    #[test]
    fn letters_become_nepali_words() {
        unsafe {
            windows_sys::Win32::System::LibraryLoader::LoadLibraryW(w("Msftedit.dll").as_ptr());
            let e = CreateWindowExW(0, w("RICHEDIT50W").as_ptr(), std::ptr::null(), WS_POPUP | (ES_MULTILINE | ES_AUTOVSCROLL) as u32, 0, 0, 400, 300, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            assert!(!e.is_null());
            attach(e);
            let after = |s: &str| {
                set_text(e, "");
                keys(e, s);
                text(e).replace("\r\n", "|").replace('\r', "|")
            };
            assert_eq!(after("ma janchu. "), "ma janchu. ");
            ON.set(true);
            assert_eq!(after("ma office janchu. 3.5 "), "म office जान्छु। 3.5 ");
            assert_eq!(after("ghar\u{8}\u{8}ar, "), "घर, ");
            // undo gives the letters back
            set_text(e, "");
            keys(e, "nepal mero ");
            assert_eq!(text(e), "नेपाल मेरो ");
            let undo = |n: usize| {
                (0..n).for_each(|_| _ = send(e, EM_UNDO, 0, 0));
                text(e)
            };
            assert_eq!(undo(2), "नेपाल mero");
            assert_eq!(undo(3), "nepal");
            // Esc keeps the letters; so does adding to a word that was there
            set_text(e, "");
            keys(e, "nepal");
            send(e, WM_KEYDOWN, VK_ESCAPE as usize, 0);
            keys(e, " ");
            assert_eq!(text(e), "nepal ");
            set_text(e, "ghar");
            live::select(e, 4..4);
            keys(e, "ma ");
            assert_eq!(text(e), "gharma ");
            // another word is picked by its number, and comes first after that
            let second = nepali::candidates("pani")[1].clone();
            assert_eq!(after("pani2"), second);
            assert_eq!(after("pani "), second + " ");
            // Up goes round to the letters themselves
            set_text(e, "");
            keys(e, "nepal");
            send(e, WM_KEYDOWN, VK_UP as usize, 0);
            assert!(!finish());
            assert_eq!(text(e), "nepal");
            LEARNED.with_borrow_mut(BTreeMap::clear);
            assert!(after("nepal\r").starts_with("नेपाल"));
            DestroyWindow(e);
            assert!(AT.get().is_none());
        }
    }
}
