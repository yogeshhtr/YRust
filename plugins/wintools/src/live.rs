//! Markdown that looks like what it says while it is typed: the notepad's RichEdit in rich mode, styled through its text
//! object model. Only the look changes: the text stays the plain Markdown that is saved, and Undo knows nothing of the
//! styling. The signs (`**`, `#`, a link's address) hide on every line but the caret's.
use crate::{
    anim::mix,
    gui::*,
    md::{self, Block, Kind},
    richedit::*,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
};
use windows::{
    Win32::UI::Controls::RichEdit::{ITextDocument, ITextFont, ITextPara, ITextRange},
    core::{BSTR, IUnknown, Interface, Result},
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use yrust_common::style::pal;

/// Posted to the main window when the text or the caret's line changed; wparam = the edit.
pub const REFRESH: u32 = WM_APP + 30;
/// Above this many characters a file stays plain: every key would cost too much.
pub const MAX: usize = 512 << 10;

const ON: i32 = -1;
const OFF: i32 = 0;
const AUTO: i32 = -9_999_997; // tomAutoColor
const SUSPEND: i32 = -9_999_995; // tomSuspend, tomResume
const RESUME: i32 = -9_999_994;

#[derive(Default)]
struct Live {
    lines: Vec<u64>, // what every line was styled for
    all: bool,       // style every line again
    composing: bool, // an input method is in the middle of a word
    eat: bool,       // the character of a key that was handled
    asked: bool,     // REFRESH is on its way
}

thread_local!(static LIVE: RefCell<HashMap<isize, Live>> = RefCell::new(HashMap::new()));

fn with<T: Default>(e: HWND, f: impl FnOnce(&mut Live) -> T) -> T {
    LIVE.with_borrow_mut(|m| m.get_mut(&(e as isize)).map(f).unwrap_or_default())
}

pub fn is(e: HWND) -> bool {
    LIVE.with_borrow(|m| m.contains_key(&(e as isize)))
}

/// Rich mode reads such a text as RTF instead of showing it.
pub fn fits(s: &str) -> bool {
    s.len() <= MAX && !s.starts_with("{\\rtf") && !s.starts_with("{\\urtf")
}

/// Turns the styling on or off. The mode can only change while the edit is empty: the caller puts the text back.
pub fn set(e: HWND, on: bool) {
    if is(e) == on {
        return;
    }
    set_text(e, "");
    send(e, EM_SETTEXTMODE, if on { 2 } else { TM_PLAINTEXT as usize }, 0); // 2: rich text
    if on {
        LIVE.with_borrow_mut(|m| m.insert(e as isize, Live { all: true, ..Default::default() }));
        unsafe { SetWindowSubclass(e, Some(edit_proc), 7, 0) };
    } else {
        forget(e);
    }
}

/// The edit goes away, or back to plain text.
pub fn forget(e: HWND) {
    LIVE.with_borrow_mut(|m| m.remove(&(e as isize)));
    unsafe { RemoveWindowSubclass(e, Some(edit_proc), 7) };
}

/// Asks for a refresh once the edit is done with the key it is handling. `all`: the colours or the text as a whole changed.
pub fn ask(e: HWND, all: bool) {
    let post = with(e, |l| {
        l.all |= all;
        !std::mem::replace(&mut l.asked, true)
    });
    if post {
        unsafe { PostMessageW(GetParent(e), REFRESH, e as usize, 0) };
    }
}

fn document(e: HWND) -> Option<ITextDocument> {
    let mut p: *mut std::ffi::c_void = std::ptr::null_mut();
    send(e, EM_GETOLEINTERFACE, 0, &mut p as *mut _ as isize);
    if p.is_null() {
        return None;
    }
    let ole = unsafe { IUnknown::from_raw(p) };
    ole.cast().ok()
}

fn length(e: HWND) -> usize {
    let q = GETTEXTLENGTHEX { flags: GTL_NUMCHARS | GTL_PRECISE, codepage: 1200 };
    send(e, EM_GETTEXTLENGTHEX, &q as *const _ as usize, 0).max(0) as usize
}

/// The text as RichEdit counts it: one `\r` between lines.
pub fn units(e: HWND) -> Vec<u16> {
    let mut b = vec![0u16; length(e) + 1];
    let q = GETTEXTEX { cb: (b.len() * 2) as u32, flags: 0, codepage: 1200, lpDefaultChar: std::ptr::null(), lpUsedDefChar: std::ptr::null_mut() };
    let n = send(e, EM_GETTEXTEX, &q as *const _ as usize, b.as_mut_ptr() as isize).max(0) as usize;
    b.truncate(n);
    b
}

pub fn selection(e: HWND) -> Range<usize> {
    let mut s = CHARRANGE { cpMin: 0, cpMax: 0 };
    send(e, EM_EXGETSEL, 0, &mut s as *mut _ as isize);
    s.cpMin.max(0) as usize..s.cpMax.max(0) as usize
}

pub fn select(e: HWND, r: Range<usize>) {
    let s = CHARRANGE { cpMin: r.start as i32, cpMax: r.end as i32 };
    send(e, EM_EXSETSEL, 0, &s as *const _ as isize);
}

fn replace(e: HWND, r: Range<usize>, s: &str) {
    select(e, r);
    send(e, EM_REPLACESEL, 1, w(s).as_ptr() as isize);
}

/// Where the line of character `at` starts and ends, without its line end.
fn line_at(t: &[u16], at: usize) -> Range<usize> {
    let at = at.min(t.len());
    let from = t[..at].iter().rposition(|&u| u == 13).map_or(0, |i| i + 1);
    let to = t[at..].iter().position(|&u| u == 13).map_or(t.len(), |i| at + i);
    from..to
}

/// The colours: the style's, or black on white for paper.
struct Ink {
    text: u32,
    dim: u32,
    accent: u32,
    code: u32,
}

impl Ink {
    fn screen() -> Ink {
        let p = pal();
        Ink { text: p.text, dim: p.dim, accent: p.accent, code: mix(p.bg, p.text, 0.08) }
    }

    fn paper() -> Ink {
        Ink { text: 0, dim: 0x60_6060, accent: 0x80_3000, code: 0xF2_F2F2 }
    }
}

/// The looks of whole lines, made once per refresh.
struct Looks {
    size: f32, // points of the plain text
    ink: Ink,
    font: ITextFont,
    para: ITextPara,
    made: HashMap<Block, (ITextFont, ITextPara)>,
}

impl Looks {
    fn new(e: HWND, doc: &ITextDocument, ink: Ink) -> Result<Looks> {
        // the size the notepad set: its default format is the one thing the styling never touches
        let mut f: CHARFORMATW = unsafe { std::mem::zeroed() };
        f.cbSize = size_of::<CHARFORMATW>() as u32;
        send(e, EM_GETCHARFORMAT, SCF_DEFAULT as usize, &mut f as *mut _ as isize);
        let size = (f.yHeight as f32 / 20.0).max(4.0);
        unsafe {
            let any = doc.Range(0, 0)?;
            let font = any.GetFont()?.GetDuplicate()?;
            font.SetName(&BSTR::from(from_w(&f.szFaceName)))?;
            font.SetSize(size)?;
            for off in [font.SetBold(OFF), font.SetItalic(OFF), font.SetStrikeThrough(OFF), font.SetUnderline(OFF), font.SetHidden(OFF)] {
                off?;
            }
            font.SetForeColor(ink.text as i32)?;
            font.SetBackColor(AUTO)?;
            let para = any.GetPara()?.GetDuplicate()?;
            Ok(Looks { size, ink, font, para, made: HashMap::new() })
        }
    }

    fn of(&mut self, b: Block) -> Result<(ITextFont, ITextPara)> {
        if let Some(m) = self.made.get(&b) {
            return Ok(m.clone());
        }
        let s = self.size;
        let (font, para) = unsafe { (self.font.GetDuplicate()?, self.para.GetDuplicate()?) };
        // first line, the rest, above, below, line height
        let (mut first, mut left, mut above, mut below, mut high) = (0.0, 0.0, 0.0, 0.0, 1.2);
        unsafe {
            match b {
                Block::Text => {}
                Block::Heading(n) => {
                    font.SetSize((s * [1.8, 1.5, 1.28, 1.14, 1.05, 1.0][n.clamp(1, 6) as usize - 1]).round())?;
                    font.SetBold(ON)?;
                    (above, below, high) = (s * 0.7, s * 0.3, 1.1);
                }
                Block::Quote => {
                    font.SetForeColor(self.ink.dim as i32)?;
                    font.SetItalic(ON)?;
                    left = s;
                }
                // the text of a long item lines up under itself
                Block::List(n) => (first, left) = (-s * 1.1, s * (1.8 + n as f32 * 0.3)),
                Block::Code | Block::Table => {
                    font.SetName(&BSTR::from("Consolas"))?;
                    font.SetSize((s * 0.95).round())?;
                    font.SetBackColor(if b == Block::Code { self.ink.code as i32 } else { AUTO })?;
                    (left, high) = (s * 0.6, 1.0);
                }
                Block::Rule => (above, below) = (s * 0.3, s * 0.3),
            }
            para.SetIndents(first, left, 0.0)?;
            para.SetSpaceBefore(above)?;
            para.SetSpaceAfter(below)?;
            para.SetLineSpacing(5, high)?; // tomLineSpaceMultiple
        }
        self.made.insert(b, (font.clone(), para.clone()));
        Ok((font, para))
    }

    fn part(&self, r: &ITextRange, kind: Kind, bare: bool) -> Result<()> {
        unsafe {
            let f = r.GetFont()?;
            match kind {
                Kind::Mark if bare => f.SetForeColor(self.ink.dim as i32),
                Kind::Mark => f.SetHidden(ON),
                Kind::Dim => f.SetForeColor(self.ink.dim as i32),
                Kind::Bullet => {
                    f.SetBold(ON)?;
                    f.SetForeColor(self.ink.accent as i32)
                }
                Kind::Bold => f.SetBold(ON),
                Kind::Italic => f.SetItalic(ON),
                Kind::Strike => f.SetStrikeThrough(ON),
                Kind::Code => {
                    f.SetName(&BSTR::from("Consolas"))?;
                    f.SetBackColor(self.ink.code as i32)
                }
                Kind::Link => {
                    f.SetUnderline(ON)?;
                    f.SetForeColor(self.ink.accent as i32)
                }
                Kind::Done => {
                    f.SetStrikeThrough(ON)?;
                    f.SetForeColor(self.ink.dim as i32)
                }
            }
        }
    }
}

/// Which of the lines need styling: those that are not what they were, and the ones next to lines that came or went.
fn stale(old: &[u64], new: &[u64], all: bool) -> Vec<usize> {
    if all {
        return (0..new.len()).collect();
    }
    if old.len() == new.len() {
        return (0..new.len()).filter(|&i| old[i] != new[i]).collect();
    }
    let front = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let back = old[front..].iter().rev().zip(new[front..].iter().rev()).take_while(|(a, b)| a == b).count();
    (front.saturating_sub(1)..(new.len() - back + 1).min(new.len())).collect()
}

/// Styles what changed since the last time. Call it for REFRESH.
pub fn refresh(e: HWND) {
    let (busy, all) = with(e, |l| {
        l.asked = false;
        (l.composing, l.all)
    });
    // while the mouse selects, the lines keep still; letting go asks again
    if !is(e) || busy || unsafe { GetKeyState(VK_LBUTTON as i32) } < 0 {
        return;
    }
    let t = units(e);
    if t.len() != length(e) || t.len() > MAX {
        return; // something in the text is counted in another way: rather no look than one in the wrong place
    }
    // the lines with the ends of the selection show their signs
    let sel = selection(e);
    let mut keys = Vec::new();
    let mut lines = Vec::new();
    let (mut from, mut open) = (0, None);
    for l in t.split(|&u| u == 13) {
        let to = from + l.len();
        let bare = (from..=to).contains(&sel.start) || (from..=to).contains(&sel.end);
        let mut h = DefaultHasher::new();
        (l, open, bare).hash(&mut h);
        keys.push(h.finish());
        lines.push((from..to, open, bare));
        open = md::fence_after(l, open);
        from = to + 1;
    }
    let old = with(e, |l| std::mem::take(&mut l.lines));
    let todo = stale(&old, &keys, all);
    let done = todo.is_empty() || style(e, &t, todo.iter().map(|&i| &lines[i]), Ink::screen()).is_ok();
    with(e, |l| {
        // after a failure everything is tried again
        l.all = !done;
        l.lines = keys;
    });
}

type Styled = (Range<usize>, md::Fence, bool);

fn dress<'a>(doc: &ITextDocument, t: &[u16], lines: impl Iterator<Item = &'a Styled>, mut looks: Looks) -> Result<()> {
    for (r, open, bare) in lines {
        let l = md::line(&t[r.clone()], *open);
        let (font, para) = looks.of(l.block)?;
        unsafe {
            let whole = doc.Range(r.start as i32, r.end as i32 + 1)?;
            whole.SetFont(&font)?;
            whole.SetPara(&para)?;
        }
        for (part, kind) in l.spans.into_iter().filter(|s| !s.0.is_empty()) {
            let range = unsafe { doc.Range((r.start + part.start) as i32, (r.start + part.end) as i32)? };
            looks.part(&range, kind, *bare)?;
        }
    }
    Ok(())
}

fn style<'a>(e: HWND, t: &[u16], lines: impl Iterator<Item = &'a Styled>, ink: Ink) -> Result<()> {
    let Some(doc) = document(e) else { return Ok(()) };
    let dirty = send(e, EM_GETMODIFY, 0, 0);
    let events = send(e, EM_SETEVENTMASK, 0, 0);
    unsafe {
        let _ = doc.Freeze();
        let _ = doc.Undo(SUSPEND);
        let r = Looks::new(e, &doc, ink).and_then(|looks| dress(&doc, t, lines, looks));
        let _ = doc.Undo(RESUME);
        let _ = doc.Unfreeze();
        send(e, EM_SETEVENTMASK, 0, events);
        send(e, EM_SETMODIFY, dirty as usize, 0);
        r
    }
}

/// Styles everything again, now.
pub fn again(e: HWND) {
    with(e, |l| l.all = true);
    refresh(e);
}

/// For a printout: black, no signs. `again` brings the screen's colours back.
pub fn paper(e: HWND) {
    let t = units(e);
    let (mut from, mut open) = (0, None);
    let mut lines = Vec::new();
    for l in t.split(|&u| u == 13) {
        lines.push((from..from + l.len(), open, false));
        open = md::fence_after(l, open);
        from += l.len() + 1;
    }
    let _ = style(e, &t, lines.iter(), Ink::paper());
}

/// Does the text use any Markdown? (Saving offers .md then.)
pub fn used(e: HWND) -> bool {
    is(e) && units(e).split(|&u| u == 13).any(|l| {
        let l = md::line(l, None);
        l.block != Block::Text || !l.spans.is_empty()
    })
}

// ---- the format buttons ----
/// `**`, `*`, `~~` or a backtick around the selection, or around the word at the caret.
pub fn wrap(e: HWND, mark: &str) {
    let t = units(e);
    let mut sel = selection(e);
    if sel.is_empty() {
        let part = |u: &u16| char::from_u32(*u as u32).is_some_and(char::is_alphanumeric);
        let back = t[..sel.start].iter().rev().take_while(|u| part(u)).count();
        let on = t[sel.start..].iter().take_while(|u| part(u)).count();
        sel = sel.start - back..sel.start + on;
    }
    // the signs do not reach over a line's end
    sel.end = sel.end.min(line_at(&t, sel.start).end).max(sel.start);
    let (r, s, sel) = md::wrap(&t, sel, mark);
    replace(e, r, &s);
    select(e, sel);
}

/// A line sign (`# `, `- `, `> `) for every selected line.
pub fn prefix(e: HWND, sign: &str) {
    let t = units(e);
    let sel = selection(e);
    let r = line_at(&t, sel.start).start..line_at(&t, sel.end).end;
    let s = md::prefix(&String::from_utf16_lossy(&t[r.clone()]), sign);
    let end = r.start + s.encode_utf16().count();
    let many = t[r.clone()].contains(&13);
    let from = r.start;
    replace(e, r, &s);
    select(e, if many { from..end } else { end..end });
}

/// `[the selection](https://)` with the address selected.
pub fn link(e: HWND) {
    let t = units(e);
    let sel = selection(e);
    let s = String::from_utf16_lossy(&t[sel.clone()]).replace('\r', " ");
    let s = if s.is_empty() { "text".to_string() } else { s };
    let at = sel.start + s.encode_utf16().count() + 3;
    replace(e, sel, &format!("[{s}](https://)"));
    select(e, at..at + 8);
}

/// Enter in a list starts the next item; in an empty item it ends the list. false: an ordinary Enter.
fn enter(e: HWND) -> bool {
    let sel = selection(e);
    if !sel.is_empty() {
        return false;
    }
    let t = units(e);
    let from = line_at(&t, sel.start).start;
    if t[..from].split(|&u| u == 13).fold(None, |open, l| md::fence_after(l, open)).is_some() {
        return false; // code
    }
    match md::next_item(&t[from..sel.start]) {
        Some(s) if s.is_empty() => replace(e, from..sel.start, ""),
        Some(s) => replace(e, sel, &format!("\r{s}")),
        None => return false,
    }
    send(e, EM_SCROLLCARET, 0, 0);
    true
}

/// The selected Markdown as plain text, its hidden signs too.
fn copy(e: HWND) -> bool {
    let sel = selection(e);
    let t = units(e);
    let Some(part) = t.get(sel).filter(|p| !p.is_empty()) else { return false };
    copy_text(unsafe { GetParent(e) }, &String::from_utf16_lossy(part).replace('\r', "\r\n"));
    true
}

fn paste(e: HWND) {
    send(e, EM_PASTESPECIAL, 13, 0); // CF_UNICODETEXT: never another program's fonts and colours
    ask(e, true);
}

unsafe extern "system" fn edit_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    match msg {
        WM_COPY => {
            copy(h);
            return 0;
        }
        WM_CUT => {
            if copy(h) {
                send(h, EM_REPLACESEL, 1, w("").as_ptr() as isize);
            }
            return 0;
        }
        WM_PASTE => {
            paste(h);
            return 0;
        }
        WM_KEYDOWN => {
            let down = |k: u16| unsafe { GetKeyState(k as i32) } < 0;
            let (ctrl, shift, alt) = (down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU));
            let act = match wp as u16 {
                VK_RETURN if !ctrl && !shift && !alt => enter(h),
                VK_INSERT if shift && !ctrl => send(h, WM_PASTE, 0, 0) == 0,
                VK_INSERT if ctrl && !shift => send(h, WM_COPY, 0, 0) == 0,
                VK_DELETE if shift && !ctrl => send(h, WM_CUT, 0, 0) == 0,
                VK_V if ctrl && !alt => send(h, WM_PASTE, 0, 0) == 0,
                VK_C if ctrl && !alt => send(h, WM_COPY, 0, 0) == 0,
                VK_X if ctrl && !alt => send(h, WM_CUT, 0, 0) == 0,
                VK_A | VK_Y | VK_Z => false,
                // RichEdit's own formatting keys (Ctrl+E centres, Ctrl+1 sets the line height, ...)
                k => ctrl && !alt && ((VK_0..=VK_Z).contains(&k) || [VK_OEM_PLUS, VK_OEM_COMMA, VK_OEM_PERIOD, VK_OEM_MINUS].contains(&k)),
            };
            with(h, |l| l.eat = act);
            if act {
                return 0;
            }
        }
        // the character that goes with a key handled above
        WM_CHAR if with(h, |l| std::mem::take(&mut l.eat)) => return 0,
        WM_KEYUP => with(h, |l| l.eat = false),
        WM_IME_STARTCOMPOSITION => with(h, |l| l.composing = true),
        WM_IME_ENDCOMPOSITION => {
            with(h, |l| l.composing = false);
            ask(h, false);
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => ask(h, false),
        _ => {}
    }
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changed_lines_are_styled() {
        assert_eq!(stale(&[1, 2, 3], &[1, 9, 3], false), [1]);
        assert_eq!(stale(&[1, 2, 3], &[1, 2, 3], false), [0usize; 0]);
        assert_eq!(stale(&[1, 2, 3, 4], &[1, 2, 8, 3, 4], false), [1, 2, 3]); // a new line, and its neighbours
        assert_eq!(stale(&[1, 2, 3], &[1, 3], false), [0, 1]);
        assert_eq!(stale(&[], &[1, 2], false), [0, 1]);
        assert_eq!(stale(&[1], &[1], true), [0]);
    }

    /// A real edit nobody sees: the text and Undo survive the styling, the signs hide on the other lines.
    #[test]
    fn styling_leaves_the_text_and_undo_alone() {
        unsafe {
            windows_sys::Win32::System::LibraryLoader::LoadLibraryW(w("Msftedit.dll").as_ptr());
            let e = CreateWindowExW(0, w("RICHEDIT50W").as_ptr(), std::ptr::null(), WS_POPUP | (ES_MULTILINE | ES_AUTOVSCROLL) as u32, 0, 0, 400, 300, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            assert!(!e.is_null());
            set(e, true);
            let md = "first\r\n# Title 😀\r\na **bold** word\r\n```\r\n**code**\r\n```\r\n- [x] done";
            set_text(e, md);
            send(e, EM_EMPTYUNDOBUFFER, 0, 0);
            send(e, EM_SETMODIFY, 0, 0);
            select(e, 0..0);
            refresh(e);
            assert_eq!(text(e), md);
            assert_eq!(send(e, EM_GETMODIFY, 0, 0), 0);
            assert_eq!(send(e, EM_CANUNDO, 0, 0), 0);
            let t = units(e);
            let find = |s: &str| {
                let s: Vec<u16> = s.encode_utf16().collect();
                t.windows(s.len()).position(|p| p == s).unwrap() as i32
            };
            let doc = document(e).unwrap();
            let font = |at: i32| doc.Range(at, at + 1).unwrap().GetFont().unwrap();
            let bold = find("bold");
            assert_eq!(font(bold).GetBold().unwrap(), ON);
            assert_eq!(font(bold - 1).GetHidden().unwrap(), ON);
            assert_eq!(font(find("code")).GetBold().unwrap(), OFF);
            assert_eq!(font(find("**code")).GetHidden().unwrap(), OFF);
            // the caret's line shows its signs
            select(e, bold as usize..bold as usize);
            refresh(e);
            assert_eq!(font(bold - 1).GetHidden().unwrap(), OFF);
            wrap(e, "**");
            refresh(e);
            assert!(text(e).contains("a bold word"));
            send(e, EM_UNDO, 0, 0);
            assert_eq!(text(e), md);
            forget(e);
            DestroyWindow(e);
        }
    }
}
