//! Paints every window in the style picked in the bar's menu (common::style), live. One subclass per top-level window,
//! so the tools themselves know nothing about colours. Message boxes and file dialogs are Windows' own and stay so.
use crate::{draw, gui::*};
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*},
    UI::Shell::{DefSubclassProc, SetWindowSubclass},
};
use yrust_common::style::{self, Pal, Style};

thread_local! {
    static BRUSHES: RefCell<Vec<(u32, isize)>> = const { RefCell::new(Vec::new()) };
    static LOOK: Cell<Option<Look>> = const { Cell::new(None) };
    static FONT: Cell<isize> = const { Cell::new(0) };
    static MENU: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) }; // labels of the owner-drawn menu items
}

/// A tool with colours of its own (the calculator) instead of the style's.
#[derive(Clone, Copy)]
pub struct Look {
    pub pal: fn() -> &'static Pal,
    /// behind the text of the fields
    pub field: fn() -> u32,
    /// (kind - KIND_KEY, switched on) of a button: what is behind it, its face, its text
    pub key: fn(usize, bool) -> [u32; 3],
}

/// Before the window's controls are made.
pub fn set_look(look: Look) {
    LOOK.set(Some(look));
}

fn pal() -> &'static Pal {
    LOOK.get().map_or_else(style::pal, |l| (l.pal)())
}

/// The interface face of the current style (for hand-painted text drawn with draw::Font).
pub fn ui_face() -> &'static str {
    face(style::style())
}

/// The interface font of the current style.
pub fn ui_font() -> HFONT {
    FONT.with(|f| {
        if f.get() == 0 {
            f.set(font(face(style::style()), 9) as isize);
        }
        f.get() as HFONT
    })
}

fn face(s: Style) -> &'static str {
    match s {
        Style::Terminal => "Consolas",
        Style::Win98 => "Tahoma",
        _ => "Segoe UI",
    }
}

/// One brush per colour, never deleted: menus keep the handle, and there are only a handful per style.
fn brush(colour: u32) -> HBRUSH {
    BRUSHES.with_borrow_mut(|v| {
        if let Some(b) = v.iter().find(|b| b.0 == colour) {
            return b.1 as HBRUSH;
        }
        let b = unsafe { CreateSolidBrush(colour) };
        v.push((colour, b as isize));
        b
    })
}

/// The darker band behind notepad's tabs; the title bar takes it too.
pub fn strip() -> u32 {
    let p = pal();
    crate::anim::mix(p.bg, 0, if style::style().light() { 0.06 } else { 0.3 })
}

/// Popup menus opened by hand get the window colour behind their items.
pub fn menu_bg(m: HMENU) {
    let mut mi: MENUINFO = unsafe { std::mem::zeroed() };
    mi.cbSize = size_of::<MENUINFO>() as u32;
    mi.fMask = MIM_BACKGROUND | MIM_APPLYTOSUBMENUS;
    mi.hbrBack = brush(pal().bg);
    unsafe { SetMenuInfo(m, &mi) };
}

fn fill(dc: HDC, r: &RECT, colour: u32) {
    unsafe {
        let b = CreateSolidBrush(colour);
        FillRect(dc, r, b);
        DeleteObject(b);
    }
}

fn label(dc: HDC, s: &str, r: RECT, colour: u32, format: u32) {
    unsafe {
        SetBkMode(dc, TRANSPARENT as i32);
        yrust_common::dwrite::draw_text(dc, s, r, colour, format | DT_SINGLELINE | DT_VCENTER);
    }
}

/// Call once the controls exist.
pub fn attach(main: HWND) {
    hook(main);
    apply(main);
}

/// Before a menu is set: Windows measures its items right away.
pub fn hook(main: HWND) {
    unsafe { SetWindowSubclass(main, Some(window_proc), 1, 0) };
}

/// Runs a menu made for one use and forgets its labels afterwards.
pub fn passing_menu<T>(f: impl FnOnce() -> T) -> T {
    let n = MENU.with_borrow(|m| m.len());
    let out = f();
    MENU.with_borrow_mut(|m| m.truncate(n));
    out
}

pub fn add_menu_label(s: &str) -> usize {
    MENU.with_borrow_mut(|m| {
        m.push(s.to_string());
        m.len() - 1
    })
}

/// RichEdit takes its colours through messages of its own.
pub fn colour(edit: HWND) {
    send(edit, crate::richedit::EM_SETBKGNDCOLOR, 0, pal().bg as isize);
    text_colour(edit, pal().text);
}

/// Recolours the text of a RichEdit; that alone does not make it "modified".
pub fn text_colour(edit: HWND, colour: u32) {
    use crate::richedit::*;
    let mut f: CHARFORMATW = unsafe { std::mem::zeroed() };
    f.cbSize = size_of::<CHARFORMATW>() as u32;
    f.dwMask = CFM_COLOR;
    f.crTextColor = colour;
    let dirty = send(edit, EM_GETMODIFY, 0, 0);
    let rich = send(edit, EM_GETTEXTMODE, 0, 0) as u32 & TM_PLAINTEXT == 0;
    for scope in [SCF_DEFAULT, SCF_ALL].into_iter().take(if rich { 1 } else { 2 }) {
        send(edit, EM_SETCHARFORMAT, scope as usize, &f as *const _ as isize);
    }
    send(edit, EM_SETMODIFY, dirty as usize, 0);
}

unsafe extern "system" fn style_child(h: HWND, _: LPARAM) -> i32 {
    let p = pal();
    let mut name = [0u16; 64];
    unsafe { GetClassNameW(h, name.as_mut_ptr(), 64) };
    let class = from_w(&name).to_ascii_lowercase();
    let theme = match (class.as_str(), style::style().light()) {
        ("edit" | "combobox", false) => "DarkMode_CFD",
        (_, false) => "DarkMode_Explorer",
        _ => "Explorer",
    };
    unsafe { SetWindowTheme(h, w(theme).as_ptr(), null()) };
    match class.as_str() {
        "richedit50w" => colour(h),
        "syslistview32" => {
            send(h, LVM_SETBKCOLOR, 0, p.bg as isize);
            send(h, LVM_SETTEXTBKCOLOR, 0, p.bg as isize);
            send(h, LVM_SETTEXTCOLOR, 0, p.text as isize);
            unsafe { SetWindowSubclass(h, Some(header_proc), 2, 0) };
        }
        "systreeview32" => {
            send(h, TVM_SETBKCOLOR, 0, p.bg as isize);
            send(h, TVM_SETTEXTCOLOR, 0, p.text as isize);
        }
        _ => {}
    }
    1
}

struct Fonts {
    old: isize,
    new: isize,
}

unsafe extern "system" fn swap_font(h: HWND, lp: LPARAM) -> i32 {
    let f = unsafe { &*(lp as *const Fonts) };
    if send(h, WM_GETFONT, 0, 0) == f.old {
        send(h, WM_SETFONT, f.new as usize, 1);
    }
    1
}

struct Scale {
    ui_old: isize,
    ui_new: isize,
    old: i32,
    new: i32,
}

/// The window moved to a monitor with another scaling: every control gets its font and measures at the new one.
/// RichEdit is left to its tool (gui::RESCALED).
pub fn rescale(main: HWND, old: i32, new: i32) {
    let ui_old = FONT.replace(0);
    let s = Scale { ui_old, ui_new: ui_font() as isize, old, new };
    unsafe {
        EnumChildWindows(main, Some(scale_child), &s as *const Scale as isize);
        if ui_old != 0 {
            DeleteObject(ui_old as HFONT);
        }
    }
}

unsafe extern "system" fn scale_child(h: HWND, lp: LPARAM) -> i32 {
    let s = unsafe { &*(lp as *const Scale) };
    let to = |v: isize| (v as i64 * s.new as i64 / s.old.max(1) as i64) as isize;
    let mut name = [0u16; 64];
    unsafe { GetClassNameW(h, name.as_mut_ptr(), 64) };
    let class = from_w(&name).to_ascii_lowercase();
    if class == "richedit50w" {
        return 1;
    }
    let font = send(h, WM_GETFONT, 0, 0);
    if font != 0 && font == s.ui_old {
        send(h, WM_SETFONT, s.ui_new as usize, 1);
    } else if font != 0 && font != s.ui_new && class == "edit" && LOOK.get().is_none() {
        // a field with a font of its own; a tool with a look of its own does it itself
        unsafe {
            let mut lf: LOGFONTW = std::mem::zeroed();
            if GetObjectW(font as _, size_of::<LOGFONTW>() as i32, (&mut lf as *mut LOGFONTW).cast()) != 0 {
                lf.lfHeight = to(lf.lfHeight as isize) as i32;
                send(h, WM_SETFONT, CreateFontIndirectW(&lf) as usize, 1);
                DeleteObject(font as HFONT);
            }
        }
    }
    match class.as_str() {
        "systreeview32" => roomy(h, true),
        "syslistview32" => {
            roomy(h, false);
            let header = send(h, LVM_GETHEADER, 0, 0) as HWND;
            for i in 0..send(header, HDM_GETITEMCOUNT, 0, 0).max(0) as usize {
                send(h, LVM_SETCOLUMNWIDTH, i, to(send(h, LVM_GETCOLUMNWIDTH, i, 0)));
            }
        }
        "listbox" => {
            send(h, LB_SETHORIZONTALEXTENT, to(send(h, LB_GETHORIZONTALEXTENT, 0, 0)) as usize, 0);
            // rows of a list the tool draws itself are measured only when they are added
            if unsafe { GetWindowLongW(h, GWL_STYLE) } & LBS_OWNERDRAWVARIABLE != 0 {
                for i in 0..send(h, LB_GETCOUNT, 0, 0).max(0) as usize {
                    send(h, LB_SETITEMHEIGHT, i, to(send(h, LB_GETITEMHEIGHT, i, 0)));
                }
            }
        }
        _ => {}
    }
    1
}

/// (Re)colours the window, its title bar, menu and controls.
fn apply(main: HWND) {
    let p = pal();
    let dark = !style::style().light() as i32;
    unsafe {
        // 20 dark title bar, 35 caption colour, 36 caption text (the last two are Windows 11 only, ignored elsewhere)
        let caption = if GetPropW(main, w("wr-strip").as_ptr()).is_null() { p.bg } else { strip() };
        for (attr, value) in [(20, dark as u32), (35, caption), (36, p.text)] {
            DwmSetWindowAttribute(main, attr, (&value as *const u32).cast(), 4);
        }
        EnumChildWindows(main, Some(style_child), 0);
        let bar = GetMenu(main);
        if !bar.is_null() {
            let mut mi: MENUINFO = std::mem::zeroed();
            mi.cbSize = size_of::<MENUINFO>() as u32;
            mi.fMask = MIM_BACKGROUND | MIM_APPLYTOSUBMENUS;
            mi.hbrBack = brush(pal().bg);
            SetMenuInfo(bar, &mi);
            DrawMenuBar(main);
        }
        RedrawWindow(main, null(), null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME);
    }
}

fn restyle(main: HWND) {
    style::reload();
    let old = FONT.get();
    if old != 0 {
        FONT.set(0);
        let f = Fonts { old, new: ui_font() as isize };
        unsafe {
            EnumChildWindows(main, Some(swap_font), &f as *const Fonts as isize);
            DeleteObject(old as HFONT);
        }
    }
    apply(main);
    crate::gui::apply_icon(main);
    unsafe { PostMessageW(main, RESTYLED, 0, 0) };
}

fn draw_menu(d: &DRAWITEMSTRUCT) {
    let p = pal();
    let text = MENU.with_borrow(|m| m.get(d.itemData).cloned()).unwrap_or_default();
    let hot = d.itemState & (ODS_SELECTED | ODS_HOTLIGHT) != 0;
    fill(d.hDC, &d.rcItem, if hot { p.hover } else { p.bg });
    if text.is_empty() {
        let mid = (d.rcItem.top + d.rcItem.bottom) / 2;
        return fill(d.hDC, &RECT { top: mid, bottom: mid + 1, ..d.rcItem }, p.line);
    }
    let (name, key) = text.split_once('\t').unwrap_or((&text, ""));
    let r = RECT { left: d.rcItem.left + px(8), right: d.rcItem.right - px(8), ..d.rcItem };
    unsafe { SelectObject(d.hDC, ui_font()) };
    label(d.hDC, name, r, p.text, DT_LEFT);
    label(d.hDC, key, r, p.dim, DT_RIGHT);
}

fn measure_menu(h: HWND, m: &mut MEASUREITEMSTRUCT) {
    let text = MENU.with_borrow(|v| v.get(m.itemData).cloned()).unwrap_or_default();
    let expanded = text.replace('\t', "    ");
    let (cx, cy) = unsafe {
        let dc = GetDC(h);
        let old = SelectObject(dc, ui_font());
        let sz = yrust_common::dwrite::measure_text(dc, &expanded, 0, DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(dc, old);
        ReleaseDC(h, dc);
        sz
    };
    m.itemWidth = (cx + px(16)) as u32;
    m.itemHeight = if text.is_empty() { px(9) } else { cy + px(8) } as u32;
}

/// Push buttons are drawn whole; other custom-draw notifications are left to the control.
fn draw_button(c: &NMCUSTOMDRAW) -> Option<LRESULT> {
    let mut name = [0u16; 16];
    unsafe { GetClassNameW(c.hdr.hwndFrom, name.as_mut_ptr(), 16) };
    if !from_w(&name).eq_ignore_ascii_case("button") || c.dwDrawStage != CDDS_PREPAINT {
        return None;
    }
    let p = pal();
    let h = c.hdr.hwndFrom;
    let kind = unsafe { GetPropW(h, w("wr-kind").as_ptr()) } as usize;
    let pressed = c.uItemState & CDIS_SELECTED != 0;
    let level = crate::anim::hover(h, c.uItemState & CDIS_HOT != 0);
    let active = !unsafe { GetPropW(h, w("wr-active").as_ptr()) }.is_null();
    let radius = if style::style().square() { 0 } else { px(12) };
    let mix = crate::anim::mix;
    let caption = text(h);
    unsafe { SelectObject(c.hdc, send(h, WM_GETFONT, 0, 0) as HFONT) };
    match kind {
        KIND_TAB => {
            let s = strip();
            fill(c.hdc, &c.rc, s);
            // the active tab runs on into the window below it
            if active {
                draw::round(c.hdc, &RECT { bottom: c.rc.bottom + radius, ..c.rc }, radius, p.bg, None);
            } else if level > 0.0 {
                draw::round(c.hdc, &RECT { bottom: c.rc.bottom - px(4), ..c.rc }, radius, mix(s, p.bg, level * 0.8), None);
            }
            let ink = if active { p.text } else { mix(p.dim, p.text, level) };
            label(c.hdc, &caption, RECT { left: c.rc.left + px(12), right: c.rc.right - px(30), ..c.rc }, ink, DT_LEFT | DT_NOPREFIX | DT_END_ELLIPSIS);
            if active || level > 0.0 {
                draw::glyph(c.hdc, "\u{E8BB}", RECT { left: c.rc.right - px(30), right: c.rc.right - px(8), ..c.rc }, p.dim, 7);
            }
        }
        KIND_FLAT | KIND_FLAT_STRIP => {
            let base = if kind == KIND_FLAT_STRIP { strip() } else { p.bg };
            fill(c.hdc, &c.rc, base);
            let t = if pressed { 1.0 } else { level };
            if t > 0.0 {
                draw::round(c.hdc, &c.rc, radius, mix(base, p.hover, t), None);
            }
            label(c.hdc, &caption, c.rc, if active { p.accent } else { p.text }, DT_CENTER | DT_NOPREFIX);
        }
        KIND_ACCENT => {
            fill(c.hdc, &c.rc, p.bg);
            let ink = draw::on(p.accent);
            draw::round(c.hdc, &c.rc, radius, mix(p.accent, ink, if pressed { 0.25 } else { level * 0.14 }), None);
            label(c.hdc, &caption, c.rc, ink, DT_CENTER | DT_NOPREFIX);
        }
        k if k >= KIND_KEY => {
            let [behind, back, ink] = LOOK.get().map_or([p.bg, p.active, p.text], |l| (l.key)(k - KIND_KEY, active));
            fill(c.hdc, &c.rc, behind);
            draw::round(c.hdc, &c.rc, px(16), mix(back, ink, if pressed { 0.28 } else { level * 0.12 }), None);
            label(c.hdc, &caption, c.rc, ink, DT_CENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
        }
        _ => {
            let border = if c.uItemState & CDIS_FOCUS != 0 { p.accent } else { p.line };
            let back = if pressed { p.active } else { mix(p.bg, p.active, level) };
            let border = if level > 0.0 { mix(border, p.accent, level * 0.6) } else { border };
            fill(c.hdc, &c.rc, p.bg);
            draw::round(c.hdc, &c.rc, radius, back, Some(border));
            label(c.hdc, &caption, c.rc, p.text, DT_CENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
            if active {
                fill(c.hdc, &RECT { left: c.rc.left + px(8), right: c.rc.right - px(8), top: c.rc.bottom - px(3), bottom: c.rc.bottom - px(1) }, p.accent);
            }
        }
    }
    Some(CDRF_SKIPDEFAULT as LRESULT)
}

/// On the list view: its header reports custom draw to the list, not to the main window.
unsafe extern "system" fn header_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    if msg == WM_NOTIFY && unsafe { (*(lp as *const NMHDR)).code } == NM_CUSTOMDRAW {
        let c = unsafe { &*(lp as *const NMCUSTOMDRAW) };
        match c.dwDrawStage {
            CDDS_PREPAINT => {
                return (CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as LRESULT;
            }
            // the header paints its own background right of the last column: cover it afterwards
            CDDS_POSTPAINT => {
                let mut r = c.rc;
                unsafe { GetClientRect(c.hdr.hwndFrom, &mut r) };
                for i in 0..send(c.hdr.hwndFrom, HDM_GETITEMCOUNT, 0, 0) {
                    let mut item: RECT = unsafe { std::mem::zeroed() };
                    send(c.hdr.hwndFrom, HDM_GETITEMRECT, i as usize, &mut item as *mut _ as isize);
                    r.left = r.left.max(item.right);
                }
                if r.left < r.right {
                    fill(c.hdc, &r, pal().bg);
                }
            }
            CDDS_ITEMPREPAINT => {
                let p = pal();
                let mut b = [0u16; 128];
                let mut it: HDITEMW = unsafe { std::mem::zeroed() };
                it.mask = HDI_TEXT;
                it.pszText = b.as_mut_ptr();
                it.cchTextMax = 128;
                send(c.hdr.hwndFrom, HDM_GETITEMW, c.dwItemSpec, &mut it as *mut _ as isize);
                fill(c.hdc, &c.rc, p.bg);
                fill(c.hdc, &RECT { left: c.rc.right - 1, ..c.rc }, p.line);
                fill(c.hdc, &RECT { top: c.rc.bottom - 1, ..c.rc }, p.line);
                label(c.hdc, &from_w(&b), RECT { left: c.rc.left + px(6), ..c.rc }, p.dim, DT_LEFT | DT_END_ELLIPSIS);
                return CDRF_SKIPDEFAULT as LRESULT;
            }
            _ => {}
        }
    }
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

unsafe extern "system" fn window_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    if msg == style::msg() {
        restyle(h);
        return 0;
    }
    unsafe {
        match msg {
            WM_DPICHANGED => {
                dpi_changed(h, (wp & 0xffff) as i32, &*(lp as *const RECT));
                return 0;
            }
            WM_ERASEBKGND => {
                let mut r: RECT = std::mem::zeroed();
                GetClientRect(h, &mut r);
                FillRect(wp as HDC, &r, brush(pal().bg));
                return 1;
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN => {
                SetTextColor(wp as HDC, pal().text);
                let back = LOOK.get().filter(|_| msg == WM_CTLCOLOREDIT).map_or(pal().bg, |l| (l.field)());
                SetBkColor(wp as HDC, back);
                return brush(back) as LRESULT;
            }
            WM_MEASUREITEM if (*(lp as *const MEASUREITEMSTRUCT)).CtlType == ODT_MENU => {
                measure_menu(h, &mut *(lp as *mut MEASUREITEMSTRUCT));
                return 1;
            }
            WM_DRAWITEM if (*(lp as *const DRAWITEMSTRUCT)).CtlType == ODT_MENU => {
                draw_menu(&*(lp as *const DRAWITEMSTRUCT));
                return 1;
            }
            WM_NOTIFY if (*(lp as *const NMHDR)).code == NM_CUSTOMDRAW => {
                if let Some(r) = draw_button(&*(lp as *const NMCUSTOMDRAW)) {
                    return r;
                }
            }
            _ => {}
        }
        DefSubclassProc(h, msg, wp, lp)
    }
}
