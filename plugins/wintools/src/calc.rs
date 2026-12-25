//! The calculator, after Yogi Calc: a card with the sum and its answer over a scientific keypad, a unit converter, a
//! programmer page and a history. The maths is in `calc/`; this file is the window.
mod calculus;
mod engine;
mod prog;
mod units;

use crate::{anim::mix, draw, gui::*, smooth, theme};
use engine::{Engine, Out, eng, exact, grouped, num};
use std::cell::RefCell;
use std::path::PathBuf;
use std::ptr::null;
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::Shell::{DefSubclassProc, SetWindowSubclass},
};
use yrust_common::{
    style::{Pal, rgb, style},
    t,
};

const DARK: Pal = Pal { bg: rgb(13, 19, 33), line: rgb(44, 61, 92), hover: rgb(34, 48, 74), active: rgb(44, 61, 92), accent: rgb(255, 179, 71), text: rgb(243, 241, 255), dim: rgb(163, 174, 194) };
const LIGHT: Pal = Pal { bg: rgb(238, 241, 248), line: rgb(208, 215, 230), hover: rgb(226, 232, 244), active: rgb(214, 222, 240), accent: rgb(184, 104, 0), text: rgb(23, 33, 58), dim: rgb(91, 104, 128) };

fn colours() -> &'static Pal {
    if style().light() { &LIGHT } else { &DARK }
}

fn card() -> u32 {
    if style().light() { rgb(255, 255, 255) } else { rgb(29, 45, 68) }
}

/// Kinds of key: how it looks says what it does.
const NUM: usize = 0;
const FN: usize = 1;
const OP: usize = 2;
const EQ: usize = 3;
const CLR: usize = 4;
const EASY: usize = 5;
const CHIP: usize = 6; // on the card
const TAB: usize = 7;

fn key_look(kind: usize, on: bool) -> [u32; 3] {
    let (p, light) = (colours(), style().light());
    let pick = |dark, bright| if light { bright } else { dark };
    let amber = rgb(255, 179, 71);
    let teal = pick(rgb(61, 219, 217), rgb(8, 98, 96));
    match kind {
        NUM => [p.bg, pick(rgb(34, 48, 74), rgb(255, 255, 255)), p.text],
        FN => [p.bg, pick(rgb(44, 61, 92), rgb(224, 230, 243)), p.text],
        OP => [p.bg, pick(rgb(58, 75, 110), rgb(210, 220, 241)), p.accent],
        EQ => [p.bg, amber, rgb(13, 19, 33)],
        CLR => [p.bg, pick(rgb(90, 42, 56), rgb(250, 216, 222)), pick(rgb(255, 194, 194), rgb(150, 25, 45))],
        EASY => [p.bg, pick(rgb(31, 74, 79), rgb(205, 238, 236)), teal],
        CHIP if on => [card(), amber, rgb(13, 19, 33)],
        CHIP => [card(), pick(rgb(41, 60, 90), rgb(233, 238, 248)), p.text],
        _ if on => [p.bg, card(), p.accent],
        _ => [p.bg, p.bg, p.dim],
    }
}

// (label, what it types, kind); an empty text is done by `special`
type Key = (&'static str, &'static str, usize);
const SCI: [Key; 30] = [
    ("∫dx", "", EASY), ("d/dx", "", EASY), ("Σ", "", EASY), ("lim", "", EASY), ("x = ?", "", EASY), ("ƒ…", "", EASY),
    ("sin", "sin(", FN), ("cos", "cos(", FN), ("tan", "tan(", FN), ("ln", "ln(", FN), ("log", "log(", FN), ("√", "√(", FN),
    ("sin⁻¹", "asin(", FN), ("cos⁻¹", "acos(", FN), ("tan⁻¹", "atan(", FN), ("eˣ", "e^(", FN), ("10ˣ", "10^(", FN), ("∛", "cbrt(", FN),
    ("x²", "²", FN), ("xʸ", "^", FN), ("x⁻¹", "⁻¹", FN), ("n!", "!", FN), ("nCr", "nCr(", FN), ("|x|", "abs(", FN),
    ("π", "π", FN), ("e", "e", FN), ("×10ˣ", "×10^(", FN), ("x", "x", FN), (",", ", ", FN), ("＝", "=", FN),
];
const BASIC: [Key; 24] = [
    ("(", "(", FN), (")", ")", FN), ("%", "%", FN), ("Ans", "Ans", FN), ("⌫", "", CLR),
    ("7", "7", NUM), ("8", "8", NUM), ("9", "9", NUM), ("÷", "÷", OP), ("AC", "", CLR),
    ("4", "4", NUM), ("5", "5", NUM), ("6", "6", NUM), ("×", "×", OP), ("^", "^", OP),
    ("1", "1", NUM), ("2", "2", NUM), ("3", "3", NUM), ("−", "−", OP), ("√", "√(", OP),
    ("0", "0", NUM), (".", ".", NUM), ("+", "+", OP), ("=", "", EQ),
];
const PROG: [Key; 36] = [
    ("A", "a", FN), ("B", "b", FN), ("C", "c", FN), ("D", "d", FN), ("E", "e", FN), ("F", "f", FN),
    ("and", " and ", OP), ("or", " or ", OP), ("xor", " xor ", OP), ("~", "~", OP), ("<<", "<<", OP), (">>", ">>", OP),
    ("7", "7", NUM), ("8", "8", NUM), ("9", "9", NUM), ("(", "(", FN), (")", ")", FN), ("⌫", "", CLR),
    ("4", "4", NUM), ("5", "5", NUM), ("6", "6", NUM), ("×", "×", OP), ("÷", "÷", OP), ("AC", "", CLR),
    ("1", "1", NUM), ("2", "2", NUM), ("3", "3", NUM), ("+", "+", OP), ("−", "−", OP), ("mod", " mod ", OP),
    ("0", "0", NUM), ("0x", "0x", FN), ("0b", "0b", FN), ("0o", "0o", FN), ("^", "^", OP), ("=", "", EQ),
];
const CHIPS: [&str; 9] = ["DEG", "SCI", "MC", "MR", "M+", "M−", "S⇔D", "ENG", "Copy"];
const BASES: [&str; 4] = ["HEX", "DEC", "OCT", "BIN"];

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Calc,
    Convert,
    Prog,
    History,
}

// control ids
const FIELD: usize = 1;
const VALUE: usize = 2; // the converter's
const CODE: usize = 3; // the programmer's
const HIST: usize = 4;
const CATS: usize = 5;
const UNITS: usize = 6;
const WIPE: usize = 7;
const ENTER: usize = 8;
const ESCAPE: usize = 9;
const TABS: usize = 10; // Ctrl+1..4 too
const CHIP0: usize = 20;
const BASE0: usize = 40;
const SCI0: usize = 100;
const BASIC0: usize = 200;
const PROG0: usize = 300;

/// How the answer is written.
#[derive(Clone, Copy, PartialEq)]
enum Form {
    Decimal,
    Exact,
    Eng,
}

struct State {
    engine: Engine,
    page: Page,
    sci: bool,
    history: Vec<(String, String)>, // newest first
    live: Option<f64>,
    answer: Option<Out>,
    error: String,
    form: Form,
    fresh: bool, // the answer was just worked out: what is typed next starts a new sum
    memory: f64,
    category: usize,
    unit: usize,
    amounts: Vec<Option<f64>>, // of every unit in the category
    fonts: [isize; 5],
    main: isize,
}

thread_local!(static S: RefCell<State> = RefCell::new(State {
    engine: Engine::default(), page: Page::Calc, sci: true, history: Vec::new(), live: None, answer: None, error: String::new(), form: Form::Decimal,
    fresh: false, memory: 0.0, category: 0, unit: 2, amounts: Vec::new(), fonts: [0; 5], main: 0,
}));

/// Never call into a window from inside.
fn st<T>(f: impl FnOnce(&mut State) -> T) -> T {
    S.with_borrow_mut(f)
}

fn main_h() -> HWND {
    st(|s| s.main) as HWND
}

fn item(id: usize) -> HWND {
    unsafe { GetDlgItem(main_h(), id as i32) }
}

fn repaint(h: HWND) {
    unsafe { InvalidateRect(h, null(), 0) };
}

// ---- what is remembered between runs ----
fn file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join(r"YRust\calculator.tsv"))
}

fn save() {
    let text = st(|s| {
        let mut o = format!("deg\t{}\nsci\t{}\nmemory\t{}\n", s.engine.deg as u8, s.sci as u8, s.memory);
        s.engine.vars.iter().for_each(|(n, v)| o.push_str(&format!("value\t{n}\t{v}\n")));
        s.engine.functions().iter().for_each(|f| o.push_str(&format!("function\t{f}\n")));
        s.history.iter().for_each(|(a, b)| o.push_str(&format!("sum\t{a}\t{b}\n")));
        o
    });
    if let Some(p) = file() {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, text);
    }
}

fn load() {
    let Some(text) = file().and_then(|p| std::fs::read_to_string(p).ok()) else { return };
    st(|s| {
        for line in text.lines() {
            match line.split('\t').collect::<Vec<_>>()[..] {
                ["deg", v] => s.engine.deg = v != "0",
                ["sci", v] => s.sci = v != "0",
                ["memory", v] => s.memory = v.parse().unwrap_or(0.0),
                ["value", n, v] => {
                    if let Ok(v) = v.parse() {
                        s.engine.vars.insert(n.to_string(), v);
                    }
                }
                ["function", f] => {
                    let _ = s.engine.define(f);
                }
                ["sum", a, b] if s.history.len() < 100 => s.history.push((a.to_string(), b.to_string())),
                _ => {}
            }
        }
    });
}

// ---- the sum ----
fn field_text(id: usize, s: &str) {
    let f = item(id);
    set_text(f, s);
    let n = s.encode_utf16().count();
    send(f, EM_SETSEL, n, n as isize);
}

fn shown() -> Option<String> {
    st(|s| {
        let v = s.answer.as_ref().map_or(s.live, |a| a.value)?;
        Some(num(v))
    })
}

/// The answer (or the running value) as the card shows it, and the line under it.
fn display() -> (String, String, bool) {
    st(|s| {
        if let Some(a) = &s.answer {
            let text = match (s.form, a.value) {
                (Form::Exact, Some(v)) => exact(v).unwrap_or_else(|| a.text.clone()),
                (Form::Eng, Some(v)) => eng(v),
                _ => a.text.clone(),
            };
            let hint = a.value.and_then(exact).filter(|_| s.form == Form::Decimal && a.note.is_empty());
            let note = hint.map_or_else(|| a.note.clone(), |e| format!("= {e}"));
            return (text, note, true);
        }
        (s.live.map(grouped).unwrap_or_default(), s.error.clone(), false)
    })
}

fn changed() {
    let s = text(item(FIELD));
    st(|x| {
        x.answer = None;
        x.fresh = false;
        x.error.clear();
        x.form = Form::Decimal;
        x.live = x.engine.live(&s);
    });
    repaint(main_h());
}

fn equals() {
    let s = text(item(FIELD)).trim().replace('\t', " ");
    if s.is_empty() {
        return;
    }
    let ok = st(|x| match x.engine.run(&s) {
        Ok(out) => {
            let entry = (s, out.text.clone());
            if x.history.first() != Some(&entry) {
                x.history.insert(0, entry);
                x.history.truncate(100);
            }
            (x.answer, x.fresh, x.form) = (Some(out), true, Form::Decimal);
            x.error.clear();
            true
        }
        Err(e) => {
            x.answer = None;
            x.error = e;
            false
        }
    });
    if ok {
        fill_history();
        save();
    }
    repaint(main_h());
}

/// Types into the sum. After an answer a new sum starts; an operator goes on with the answer.
fn type_in(s: &str) {
    if st(|x| std::mem::take(&mut x.fresh)) {
        let goes_on = s.starts_with(['+', '-', '−', '×', '÷', '*', '/', '^', '%', '!', '²', '⁻']);
        field_text(FIELD, if goes_on { "Ans" } else { "" });
    }
    insert(FIELD, s);
}

fn insert(id: usize, s: &str) {
    send(item(id), EM_REPLACESEL, 1, w(s).as_ptr() as isize);
}

/// The text before the caret of a field.
fn before(id: usize) -> String {
    let mut from = 0u32;
    send(item(id), EM_GETSEL, &mut from as *mut u32 as usize, 0);
    let t: Vec<u16> = text(item(id)).encode_utf16().take(from as usize).collect();
    String::from_utf16_lossy(&t)
}

/// ⌫: the selection, else what one key typed: `sin(` goes as a whole.
fn backspace(id: usize) {
    st(|x| x.fresh = false);
    let (mut a, mut b) = (0u32, 0u32);
    send(item(id), EM_GETSEL, &mut a as *mut u32 as usize, &mut b as *mut u32 as isize);
    if a == b {
        let t = before(id);
        let name = t.strip_suffix('(').map_or("", |t| &t[t.trim_end_matches(|c: char| c.is_ascii_alphanumeric()).len()..]);
        let word = if t.ends_with("Ans") { 3 } else if name.starts_with(|c: char| c.is_ascii_alphabetic()) { name.len() + 1 } else { 1 };
        send(item(id), EM_SETSEL, (b as usize).saturating_sub(word), b as isize);
    }
    insert(id, "");
}

/// The keys that ask for more than one value.
fn ask(which: usize) {
    let h = main_h();
    let (formula, var) = (t!("Формула", "Formula"), t!("Переменная", "Variable"));
    let (from, to) = (t!("От", "From"), t!("До", "To"));
    let made = match which {
        0 => form(h, t!("Интеграл", "Integral"), &[(formula, "x^2"), (var, "x"), (from, "0"), (to, "1")]).map(|v| format!("int({})", v.join(", "))),
        1 => form(h, t!("Производная", "Derivative"), &[(formula, "x^3"), (var, "x"), (t!("В точке", "At"), "2")]).map(|v| format!("der({})", v.join(", "))),
        2 => form(h, t!("Сумма", "Sum"), &[(formula, "n^2"), (var, "n"), (from, "1"), (to, "10")]).map(|v| format!("sum({})", v.join(", "))),
        3 => form(h, t!("Предел", "Limit"), &[(formula, "sin(x)/x"), (var, "x"), (t!("Стремится к", "Goes to"), "0")]).map(|v| format!("lim({})", v.join(", "))),
        4 => form(h, t!("Уравнение", "Equation"), &[("", "x^2 - 5x + 6 = 0")]).and_then(|mut v| v.pop()),
        _ => return more(),
    };
    let Some(made) = made else { return };
    let alone = which == 4 || st(|s| s.fresh) || text(item(FIELD)).trim().is_empty();
    if alone {
        field_text(FIELD, &made);
        equals();
    } else {
        type_in(&made);
    }
}

/// ƒ…: the functions without a key of their own, and what the user saved.
fn more() {
    let groups: [(&str, &[&str]); 5] = [
        (t!("Тригонометрия", "Trigonometry"), &["cot(", "sec(", "csc(", "acot(", "atan2(", "sinh(", "cosh(", "tanh(", "asinh(", "acosh(", "atanh(", "deg(", "rad(", "°"]),
        (t!("Числа", "Numbers"), &["root(", "log2(", "exp(", "round(", "floor(", "ceil(", "trunc(", "frac(", "sign(", "hypot(", "gamma(", "beta(", "erf("]),
        (t!("Целые", "Whole numbers"), &["nPr(", "gcd(", "lcm(", "mod("]),
        (t!("Списки", "Lists"), &["mean(", "min(", "max(", "sum(", "prod("]),
        (t!("Постоянные", "Constants"), &["φ", "τ", "∞", "g0", "c0"]),
    ];
    let (values, functions) = st(|s| (s.engine.vars.iter().map(|(n, v)| (n.clone(), num(*v))).collect::<Vec<_>>(), s.engine.functions()));
    let mut typed: Vec<String> = Vec::new();
    let picked = theme::passing_menu(|| unsafe {
        let label = |s: &str| theme::add_menu_label(s) as *const u16;
        let bar = CreatePopupMenu();
        let mut group = |title: &str, rows: Vec<(String, String)>| {
            let m = CreatePopupMenu();
            for (shown, text) in rows {
                typed.push(text);
                AppendMenuW(m, MF_OWNERDRAW, typed.len(), label(&shown));
            }
            AppendMenuW(bar, MF_POPUP | MF_OWNERDRAW, m as usize, label(title));
        };
        for (title, names) in groups {
            group(title, names.iter().map(|n| (n.trim_end_matches('(').to_string(), n.to_string())).collect());
        }
        if !functions.is_empty() {
            group(t!("Мои функции", "My functions"), functions.into_iter().map(|f| (f.clone(), f.split('(').next().unwrap_or("").to_string() + "(")).collect());
        }
        if !values.is_empty() {
            group(t!("Мои значения", "My values"), values.into_iter().map(|(n, v)| (format!("{n}\t{v}"), n)).collect());
            AppendMenuW(bar, MF_OWNERDRAW, 9999, label(t!("Забыть мои значения и функции", "Forget my values and functions")));
        }
        theme::menu_bg(bar);
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(item(SCI0 + 5), &mut r);
        let id = TrackPopupMenu(bar, TPM_RETURNCMD | TPM_RIGHTALIGN, r.right, r.bottom, 0, main_h(), null());
        DestroyMenu(bar);
        id as usize
    });
    if picked == 9999 {
        st(|s| s.engine.forget_names());
        save();
    } else if let Some(s) = picked.checked_sub(1).and_then(|i| typed.get(i)) {
        type_in(s);
    }
}

fn chip(i: usize) {
    match i {
        0 => {
            st(|s| s.engine.deg = !s.engine.deg);
            if st(|s| s.answer.is_some()) { equals() } else { changed() }
        }
        1 => {
            st(|s| s.sci = !s.sci);
            layout();
        }
        2 => st(|s| s.memory = 0.0),
        3 => {
            let m = st(|s| num(s.memory));
            type_in(&if m.starts_with('-') { format!("({m})") } else { m });
        }
        4 | 5 => {
            let sign = if i == 4 { 1.0 } else { -1.0 };
            st(|s| s.memory += sign * s.answer.as_ref().map_or(s.live, |a| a.value).unwrap_or(0.0));
        }
        6 | 7 => {
            if st(|s| s.answer.is_none()) {
                equals();
            }
            let to = if i == 6 { Form::Exact } else { Form::Eng };
            st(|s| s.form = if s.form == to { Form::Decimal } else { to });
        }
        _ => {
            if let Some(v) = shown() {
                copy_text(main_h(), &v);
            }
        }
    }
    chips();
    save();
    repaint(main_h());
}

/// The labels of the switches on the card.
fn chips() {
    let (deg, sci, memory) = st(|s| (s.engine.deg, s.sci, s.memory != 0.0));
    let b = |i| item(CHIP0 + i);
    set_text(b(0), if deg { "DEG" } else { "RAD" });
    set_text(b(1), if sci { "SCI" } else { "BASIC" });
    set_active(b(3), memory);
}

fn set_active(b: HWND, on: bool) {
    unsafe {
        SetPropW(b, w("wr-active").as_ptr(), on as usize as HANDLE);
        InvalidateRect(b, null(), 0);
    }
}

// ---- lists ----
fn fill(id: usize, n: usize) {
    let l = item(id);
    send(l, LB_RESETCONTENT, 0, 0);
    for i in 0..n {
        send(l, LB_ADDSTRING, 0, i as isize);
    }
    repaint(l);
}

fn fill_history() {
    fill(HIST, st(|s| s.history.len()));
}

/// Works out the amount in every unit from the converter's field, which takes sums too.
fn convert_all() {
    let s = text(item(VALUE));
    st(|x| {
        let c = &units::ALL[x.category];
        let v = if s.trim().is_empty() { None } else { x.engine.value(&s).ok() };
        x.amounts = c.units.iter().map(|u| v.map(|v| units::convert(v, &c.units[x.unit], u))).collect();
    });
    repaint(item(UNITS));
    repaint(main_h());
}

fn pick_category(i: usize) {
    st(|s| (s.category, s.unit) = (i, 0));
    convert_all();
    fill(UNITS, units::ALL[i].units.len());
    repaint(item(CATS));
}

fn draw_row(d: &DRAWITEMSTRUCT) {
    let i = d.itemID as usize;
    let (p, base) = (colours(), card());
    let small = || draw::Font::new("Segoe UI", 9, 400);
    let line = DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
    draw::buffered(d.hDC, d.rcItem, |dc, r| {
        draw::fill(dc, &r, p.bg);
        let row = RECT { left: r.left + px(2), top: r.top + px(2), right: r.right - px(4), bottom: r.bottom - px(2) };
        let inner = RECT { left: row.left + px(12), right: row.right - px(12), ..row };
        match d.CtlID as usize {
            CATS => {
                let Some(c) = units::ALL.get(i) else { return };
                let on = st(|s| s.category) == i;
                if on {
                    smooth::round_fill(dc, row, base, px(14));
                }
                draw::text(dc, c.name, inner, if on { p.accent } else { p.dim }, &draw::Font::new("Segoe UI", 10, if on { 600 } else { 400 }), DT_LEFT | line);
            }
            UNITS => {
                let (c, unit, v) = st(|s| (s.category, s.unit, s.amounts.get(i).copied().flatten()));
                let Some(u) = units::ALL[c].units.get(i) else { return };
                let on = unit == i;
                smooth::panel(dc, row, base, on.then_some(p.accent), px(16));
                let value = format!("{} {}", v.map_or("–".into(), grouped), u.sym);
                let f = draw::Font::new("Segoe UI", 12, 600);
                let wide = draw::width(dc, &value, &f).min((inner.right - inner.left) * 2 / 3);
                draw::text(dc, &value, RECT { left: inner.right - wide, ..inner }, if on { p.accent } else { p.text }, &f, DT_RIGHT | line);
                draw::text(dc, u.name, RECT { right: inner.right - wide - px(8), ..inner }, p.dim, &small(), DT_LEFT | line);
            }
            _ => {
                let Some((sum, answer)) = st(|s| s.history.get(i).cloned()) else { return };
                smooth::round_fill(dc, row, if d.itemState & ODS_SELECTED != 0 { mix(base, p.text, 0.08) } else { base }, px(16));
                let mid = (row.top + row.bottom) / 2;
                draw::text(dc, &sum, RECT { top: row.top + px(4), bottom: mid, ..inner }, p.dim, &small(), DT_RIGHT | line);
                draw::text(dc, &answer, RECT { top: mid - px(2), bottom: row.bottom - px(4), ..inner }, p.accent, &draw::Font::new("Segoe UI", 13, 600), DT_RIGHT | line);
            }
        }
    });
}

// ---- programmer ----
fn bases() {
    let v = prog::eval(&text(item(CODE))).map(prog::bases).unwrap_or_default();
    for (i, v) in v.iter().enumerate() {
        set_text(item(BASE0 + i), &format!("{}   {}", BASES[i], if v.is_empty() { "–" } else { v }));
    }
}

fn prog_key(k: &Key) {
    match k.0 {
        "⌫" => backspace(CODE),
        "AC" => field_text(CODE, ""),
        "=" => {
            if let Some(v) = prog::eval(&text(item(CODE))) {
                field_text(CODE, &prog::show(v));
            }
        }
        "A" | "B" | "C" | "D" | "E" | "F" => {
            // a hex digit starts a 0x literal when none is open
            let t = before(CODE);
            let open = t.rfind("0x").is_some_and(|i| t[i + 2..].chars().all(|c| c.is_ascii_hexdigit()));
            insert(CODE, &format!("{}{}", if open { "" } else { "0x" }, k.1));
        }
        _ => insert(CODE, k.1),
    }
}

// ---- window ----
fn current_field() -> HWND {
    item(match st(|s| s.page) {
        Page::Convert => VALUE,
        Page::Prog => CODE,
        _ => FIELD,
    })
}

fn show_page(page: Page) {
    st(|s| s.page = page);
    for i in 0..4 {
        set_active(item(TABS + i), i == page as usize);
    }
    layout();
    unsafe { SetFocus(if page == Page::History { item(HIST) } else { current_field() }) };
}

/// The card behind the field of this page, in client pixels.
fn card_rect() -> RECT {
    let (cx, _) = client(main_h());
    let height = match st(|s| s.page) {
        Page::Calc => 176,
        Page::Convert => 84,
        _ => 56,
    };
    RECT { left: px(12), top: px(52), right: cx - side(cx) - px(12), bottom: px(52 + height) }
}

/// A wide window has the history at the right of the keys.
fn side(cx: i32) -> i32 {
    if st(|s| s.page) == Page::Calc && cx >= px(700) { px(280) } else { 0 }
}

/// Puts `ids` in a grid of `columns`, or hides them.
fn grid(first: usize, n: usize, columns: usize, area: Option<RECT>) {
    let Some(r) = area else {
        (first..first + n).for_each(|id| put(id, None));
        return;
    };
    let gap = px(6);
    let rows = n.div_ceil(columns) as i32;
    let edge = |i: i32, n: i32, from: i32, size: i32| from + (size + gap) * i / n;
    for i in 0..n {
        let (row, col) = ((i / columns) as i32, (i % columns) as i32);
        // the last key takes what is left of its row
        let to = if i == n - 1 { columns as i32 } else { col + 1 };
        let (x, y) = (edge(col, columns as i32, r.left, r.right - r.left), edge(row, rows, r.top, r.bottom - r.top));
        let (x2, y2) = (edge(to, columns as i32, r.left, r.right - r.left) - gap, edge(row + 1, rows, r.top, r.bottom - r.top) - gap);
        put(first + i, Some(RECT { left: x, top: y, right: x2, bottom: y2 }));
    }
}

fn put(id: usize, r: Option<RECT>) {
    let h = item(id);
    unsafe {
        match r {
            Some(r) => {
                MoveWindow(h, r.left, r.top, (r.right - r.left).max(0), (r.bottom - r.top).max(0), 1);
                ShowWindow(h, SW_SHOWNA);
            }
            None => {
                ShowWindow(h, SW_HIDE);
            }
        }
    }
}

fn layout() {
    let h = main_h();
    let (cx, cy) = client(h);
    if cx == 0 || item(PROG0).is_null() {
        return; // minimized, or not made yet
    }
    let (page, sci) = st(|s| (s.page, s.sci));
    let c = card_rect();
    let on = |p: Page, r: RECT| (page == p).then_some(r);
    grid(TABS, 4, 4, Some(RECT { left: px(12), top: px(8), right: cx - px(12), bottom: px(44) }));
    let line = RECT { left: c.left + px(14), top: c.top + px(12), right: c.right - px(14), bottom: c.top + px(46) };
    put(FIELD, on(Page::Calc, line));
    put(VALUE, on(Page::Convert, line));
    put(CODE, on(Page::Prog, line));
    grid(CHIP0, CHIPS.len(), CHIPS.len(), on(Page::Calc, RECT { left: c.left + px(10), top: c.bottom - px(42), right: c.right - px(10), bottom: c.bottom - px(12) }));
    let keys = RECT { left: c.left, top: c.bottom + px(10), right: c.right, bottom: cy - px(12) };
    // the ten rows share the height; the scientific ones are lower
    let split = if sci { keys.top + (keys.bottom - keys.top) * 42 / 100 } else { keys.top };
    grid(SCI0, SCI.len(), 6, on(Page::Calc, RECT { bottom: split - px(6), ..keys }).filter(|_| sci));
    grid(BASIC0, BASIC.len(), 5, on(Page::Calc, RECT { top: split, ..keys }));
    let codes = keys.top + px(4 * 36);
    grid(BASE0, 4, 1, on(Page::Prog, RECT { bottom: codes - px(6), ..keys }));
    grid(PROG0, PROG.len(), 6, on(Page::Prog, RECT { top: codes, ..keys }));
    let cats = px(118);
    put(CATS, on(Page::Convert, RECT { right: keys.left + cats, ..keys }));
    put(UNITS, on(Page::Convert, RECT { left: keys.left + cats + px(6), ..keys }));
    let w = side(cx);
    let list = match page {
        Page::History => Some(RECT { left: px(12), top: px(52), right: cx - px(12), bottom: cy - px(56) }),
        _ if w > 0 => Some(RECT { left: cx - w, top: px(52), right: cx - px(12), bottom: cy - px(56) }),
        _ => None,
    };
    put(HIST, list);
    put(WIPE, list.map(|r| RECT { top: r.bottom + px(8), bottom: cy - px(12), ..r }));
    repaint(h);
}

fn paint(dc: HDC, all: RECT) {
    let p = colours();
    draw::fill(dc, &all, p.bg);
    let page = st(|s| s.page);
    if page == Page::History {
        return;
    }
    let c = card_rect();
    smooth::round_fill(dc, c, card(), px(36));
    let line = DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
    let inner = RECT { left: c.left + px(16), right: c.right - px(16), ..c };
    let small = draw::Font::new("Segoe UI", 9, 400);
    if page == Page::Convert {
        let (cat, unit, area) = st(|s| (s.category, s.unit, s.amounts.first().copied().flatten()));
        let cat = &units::ALL[cat];
        let land = area.filter(|_| cat.name == "Area").and_then(units::ropani);
        let note = land.unwrap_or_else(|| format!("{}   {}", cat.units[unit].name, cat.note));
        draw::text(dc, &note, RECT { top: c.top + px(50), bottom: c.bottom - px(8), ..inner }, p.dim, &small, line);
    }
    if page == Page::Calc {
        let (big, note, done) = display();
        let room = inner.right - inner.left;
        let font = |pt| draw::Font::new("Segoe UI", pt, 600);
        let pt = [28, 24, 20, 17, 14].into_iter().find(|&pt| draw::width(dc, &big, &font(pt)) <= room).unwrap_or(12);
        draw::text(dc, &big, RECT { top: c.top + px(46), bottom: c.top + px(100), ..inner }, if done { p.accent } else { p.dim }, &font(pt), line);
        let ink = if !done && !note.is_empty() { key_look(CLR, false)[2] } else { p.dim };
        draw::text(dc, &note, RECT { top: c.top + px(100), bottom: c.top + px(126), ..inner }, ink, &small, line);
    }
}

/// On the sum's field: signs as on the keys, and typing after an answer.
unsafe extern "system" fn field_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    let mut wp = wp;
    match msg {
        WM_CHAR if wp >= 32 => {
            let sign = match wp as u8 {
                b'*' if wp < 128 => '×',
                b'/' if wp < 128 => '÷',
                b'-' if wp < 128 => '−',
                _ => '\0',
            };
            if sign != '\0' {
                wp = sign as usize;
            }
            if st(|s| s.fresh) {
                if let Some(c) = char::from_u32(wp as u32) {
                    type_in(&c.to_string());
                    return 0;
                }
            }
        }
        WM_PASTE if st(|s| std::mem::take(&mut s.fresh)) => field_text(FIELD, ""),
        // moving in the old sum means changing it
        WM_KEYDOWN if [VK_LEFT, VK_RIGHT, VK_HOME, VK_END, VK_BACK, VK_DELETE].contains(&(wp as u16)) => st(|s| s.fresh = false),
        WM_LBUTTONDOWN => st(|s| s.fresh = false),
        _ => {}
    }
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

fn set_fonts() {
    let new = [font("Segoe UI", 15), font("Segoe UI", 13), font("Segoe UI", 11), font("Segoe UI", 9), font("Consolas", 11)].map(|f| f as isize);
    let old = st(|s| std::mem::replace(&mut s.fonts, new));
    let give = |ids: std::ops::Range<usize>, f: isize| ids.for_each(|id| { send(item(id), WM_SETFONT, f as usize, 1); });
    give(FIELD..CODE + 1, new[0]);
    give(BASIC0..BASIC0 + BASIC.len(), new[1]);
    give(PROG0..PROG0 + PROG.len(), new[2]);
    give(SCI0..SCI0 + SCI.len(), new[2]);
    give(TABS..TABS + 4, new[3]);
    give(CHIP0..CHIP0 + CHIPS.len(), new[3]);
    give(BASE0..BASE0 + 4, new[4]);
    old.into_iter().filter(|f| *f != 0).for_each(|f| unsafe { _ = DeleteObject(f as HFONT) });
}

fn create(h: HWND) {
    st(|s| s.main = h as isize);
    load();
    for id in [FIELD, VALUE, CODE] {
        ctl(h, "EDIT", "", WS_TABSTOP | (ES_RIGHT | ES_AUTOHSCROLL) as u32, 0, id);
    }
    unsafe { SetWindowSubclass(item(FIELD), Some(field_proc), 5, 0) };
    let button = |id: usize, label: &str, kind: usize| set_kind(ctl(h, "BUTTON", label, WS_TABSTOP, 0, id), KIND_KEY + kind);
    let tabs = [t!("Счёт", "Calculator"), t!("Единицы", "Convert"), t!("Программист", "Programmer"), t!("История", "History")];
    tabs.iter().enumerate().for_each(|(i, l)| button(TABS + i, l, TAB));
    CHIPS.iter().enumerate().for_each(|(i, l)| button(CHIP0 + i, l, CHIP));
    BASES.iter().enumerate().for_each(|(i, l)| button(BASE0 + i, l, FN));
    for (first, keys) in [(SCI0, &SCI[..]), (BASIC0, &BASIC[..]), (PROG0, &PROG[..])] {
        keys.iter().enumerate().for_each(|(i, k)| button(first + i, k.0, k.2));
    }
    button(WIPE, t!("Очистить историю", "Clear history"), CLR);
    for id in [HIST, CATS, UNITS] {
        ctl(h, "LISTBOX", "", WS_TABSTOP | WS_VSCROLL | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT | LBS_OWNERDRAWVARIABLE) as u32, 0, id);
    }
    set_fonts();
    fill(CATS, units::ALL.len());
    fill_history();
    set_text(item(VALUE), "1");
    pick_category(0);
    chips();
    bases();
}

fn pressed(id: usize) {
    match id {
        i if (TABS..TABS + 4).contains(&i) => return show_page([Page::Calc, Page::Convert, Page::Prog, Page::History][i - TABS]),
        i if (CHIP0..CHIP0 + CHIPS.len()).contains(&i) => chip(i - CHIP0),
        i if (BASE0..BASE0 + 4).contains(&i) => {
            let v = prog::eval(&text(item(CODE))).map(prog::bases).unwrap_or_default();
            if !v[i - BASE0].is_empty() {
                copy_text(main_h(), &v[i - BASE0]);
            }
        }
        WIPE => {
            st(|s| s.history.clear());
            fill_history();
            save();
        }
        i if (SCI0..SCI0 + SCI.len()).contains(&i) => match SCI[i - SCI0] {
            (_, "", _) => ask(i - SCI0),
            (_, s, _) => type_in(s),
        },
        i if (BASIC0..BASIC0 + BASIC.len()).contains(&i) => match BASIC[i - BASIC0] {
            ("⌫", ..) => backspace(FIELD),
            ("AC", ..) => field_text(FIELD, ""),
            ("=", ..) => equals(),
            (_, s, _) => type_in(s),
        },
        i if (PROG0..PROG0 + PROG.len()).contains(&i) => prog_key(&PROG[i - PROG0]),
        _ => return,
    }
    unsafe { SetFocus(current_field()) };
    // the focus selects the whole text: the next key would replace it
    let mut end = 0u32;
    send(current_field(), EM_GETSEL, 0, &mut end as *mut u32 as isize);
    send(current_field(), EM_SETSEL, end as usize, end as isize);
}

fn picked(id: usize) {
    let i = send(item(id), LB_GETCURSEL, 0, 0);
    if i < 0 {
        return;
    }
    let i = i as usize;
    match id {
        CATS => pick_category(i),
        UNITS => {
            // the clicked unit becomes the one typed in, with the amount it showed
            let v = st(|s| {
                s.unit = i;
                s.amounts.get(i).copied().flatten()
            });
            if let Some(v) = v {
                field_text(VALUE, &num(v));
            }
            convert_all();
        }
        _ => {
            let Some((sum, _)) = st(|s| s.history.get(i).cloned()) else { return };
            if st(|s| s.page) == Page::History {
                show_page(Page::Calc);
            }
            field_text(FIELD, &sum);
            unsafe { SetFocus(item(FIELD)) };
        }
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => create(h),
        WM_SIZE => layout(),
        WM_PAINT => draw::paint(h, paint),
        WM_SETFOCUS => {
            unsafe { SetFocus(current_field()) };
        }
        WM_GETMINMAXINFO => {
            let m = unsafe { &mut *(lp as *mut MINMAXINFO) };
            m.ptMinTrackSize = POINT { x: px(360), y: px(540) };
        }
        WM_MEASUREITEM => {
            let m = unsafe { &mut *(lp as *mut MEASUREITEMSTRUCT) };
            m.itemHeight = px(match m.CtlID as usize {
                HIST => 58,
                UNITS => 46,
                _ => 36,
            }) as u32;
            return 1;
        }
        WM_DRAWITEM => {
            draw_row(unsafe { &*(lp as *const DRAWITEMSTRUCT) });
            return 1;
        }
        RESCALED => {
            set_fonts();
            layout();
        }
        WM_COMMAND => {
            let (id, code) = (wp & 0xffff, (wp >> 16) as u32);
            match id {
                FIELD if code == EN_CHANGE => changed(),
                VALUE if code == EN_CHANGE => convert_all(),
                CODE if code == EN_CHANGE => bases(),
                FIELD | VALUE | CODE => {}
                HIST | CATS | UNITS if code == LBN_SELCHANGE => picked(id),
                UNITS if code == LBN_DBLCLK => {
                    if let Some(v) = st(|s| s.amounts.get(s.unit).copied().flatten()) {
                        copy_text(h, &num(v));
                    }
                }
                HIST | CATS | UNITS => {}
                ENTER => match st(|s| s.page) {
                    Page::Prog => prog_key(&PROG[PROG.len() - 1]),
                    Page::History => picked(HIST),
                    Page::Convert => {}
                    Page::Calc => equals(),
                },
                ESCAPE if st(|s| s.page) == Page::History => show_page(Page::Calc),
                ESCAPE => set_text(current_field(), ""),
                _ if code == BN_CLICKED => pressed(id),
                _ => {}
            }
        }
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    0
}

pub fn run() {
    theme::set_look(theme::Look { pal: colours, field: card, key: key_look });
    let h = window("wintools-calc", t!("Калькулятор", "Calculator", tw: "小算盤", uk: "Калькулятор"), 432, 760, proc, MAIN, 0);
    show_page(Page::Calc);
    let ctrl = |k: u8, id| (true, k as u16, id);
    crate::gui::run(h, &[(false, VK_RETURN, ENTER), (false, VK_ESCAPE, ESCAPE), ctrl(b'1', TABS), ctrl(b'2', TABS + 1), ctrl(b'3', TABS + 2), ctrl(b'4', TABS + 3)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key types something the engine reads.
    #[test]
    fn keys_type_what_the_engine_reads() {
        let mut e = Engine::default();
        for (label, s, _) in SCI.iter().chain(&BASIC).filter(|k| !k.1.is_empty() && !["=", ", ", ")", "x"].contains(&k.1)) {
            let after = s.starts_with(['²', '^', '⁻', '!', '×', '%', '÷', '−', '+']);
            let sum = match *s {
                "nCr(" => "nCr(5, 2)".to_string(),
                "." => ".5".to_string(),
                s if s.ends_with('(') => format!("{}{s}1)", if after { "2" } else { "" }),
                "²" | "⁻¹" | "!" | "%" => format!("2{s}"),
                s if after => format!("2{s}1"),
                s => s.to_string(),
            };
            assert!(e.value(&sum).is_ok(), "{label}: {sum}");
        }
    }
}
