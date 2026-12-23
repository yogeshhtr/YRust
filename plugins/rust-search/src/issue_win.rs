//! Issue tool: a small dialog that collects a report type, title and description, then opens a pre-filled
//! GitHub issue (or the security advisory page) in the browser. Drawn in the YRust style.
use super::*;
use yrust_common::{t, tf};
use windows_sys::Win32::Graphics::Gdi::{DrawTextW, DT_LEFT, DT_SINGLELINE, DT_VCENTER};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, ES_AUTOVSCROLL, ES_MULTILINE, ES_WANTRETURN, WS_BORDER, WS_CHILD, WS_VISIBLE, GetWindowTextW, GetWindowTextLengthW};

const IW: i32 = 520;
const IH: i32 = 460;
const TITLE_H: i32 = 44;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit { Type(u8), Submit, Mail, Site, Close }

#[derive(Default)]
struct St {
    hwnd: isize,
    _main: isize,
    scale: f32,
    fonts: Vec<isize>,
    typ: u8,
}
thread_local!(static S: RefCell<St> = RefCell::new(St::default()));
fn ss<R>(f: impl FnOnce(&mut St) -> R) -> R { S.with(|s| f(&mut s.borrow_mut())) }

static EDIT_TITLE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static EDIT_DESC: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

pub unsafe fn open(main: HWND) {
    let old = ss(|s| s.hwnd) as HWND;
    if !old.is_null() && IsWindow(old) != 0 {
        ShowWindow(old, SW_RESTORE); yrust_common::fg::force(old); return;
    }
    static CLASS: std::sync::Once = std::sync::Once::new();
    let cls = wide("rs_issue");
    CLASS.call_once(|| {
        RegisterClassW(&WNDCLASSW { style: 0, lpfnWndProc: Some(proc_), cbClsExtra: 0, cbWndExtra: 0,
            hInstance: GetModuleHandleW(null()), hIcon: LoadIconW(null_mut(), IDI_APPLICATION),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW), hbrBackground: null_mut(),
            lpszMenuName: null(), lpszClassName: cls.as_ptr() });
    });
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    let mut mi: MONITORINFO = zeroed(); mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY), &mut mi);
    let wa = mi.rcWork;
    let sc = ss(|s| s.scale);
    let sc = if sc == 0.0 { 
        // compute scale like store_win
        let dc = GetDC(null_mut()); let dpi = GetDeviceCaps(dc, 88 /*LOGPIXELSX*/); ReleaseDC(null_mut(), dc);
        (dpi as f32 / 96.0).max(0.5)
    } else { sc };
    let (w, h) = (((IW as f32 * sc) as i32).min(wa.right - wa.left), ((IH as f32 * sc) as i32).min(wa.bottom - wa.top));
    let title = wide(t!("Сообщить о проблеме", "Report an issue", ja: "問題を報告", pt: "Reportar problema", zh: "报告问题", cs: "Nahlásit problém", es: "Informar de un problema", de: "Problem melden", fr: "Signaler un problème", tr: "Sorun bildir", tw: "回報問題", ko: "문제 신고", uk: "Повідомити про проблему"));
    let hw = CreateWindowExW(WS_EX_APPWINDOW, cls.as_ptr(), title.as_ptr(), WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU | WS_CLIPCHILDREN,
        wa.left + (wa.right - wa.left - w) / 2, wa.top + (wa.bottom - wa.top - h) / 2, w, h,
        null_mut(), null_mut(), GetModuleHandleW(null()), null());
    if hw.is_null() { return; }
    ss(|s| *s = St { hwnd: hw as isize, _main: main as isize, scale: sc, typ: 0, ..Default::default() });
    let p = |v: i32| (v as f32 * sc).round() as i32;
    let et = CreateWindowExW(0, wide("EDIT").as_ptr(), null(), (WS_CHILD | WS_VISIBLE | WS_BORDER) | ES_AUTOHSCROLL as u32,
        p(24), p(150), p(IW - 48), p(28), hw, null_mut(), GetModuleHandleW(null()), null());
    EDIT_TITLE.store(et as isize, std::sync::atomic::Ordering::Relaxed);
    let ed = CreateWindowExW(0, wide("EDIT").as_ptr(), null(), (WS_CHILD | WS_VISIBLE | WS_BORDER) | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32,
        p(24), p(190), p(IW - 48), p(160), hw, null_mut(), GetModuleHandleW(null()), null());
    EDIT_DESC.store(ed as isize, std::sync::atomic::Ordering::Relaxed);
    for e in [et, ed] { SetWindowSubclass(e, Some(edit_proc), 1, 0); }
    restyle(hw);
    ShowWindow(hw, SW_SHOW);
    yrust_common::fg::force(hw);
    SetFocus(et);
}

unsafe fn restyle(h: HWND) {
    let scale = ss(|s| s.scale);
    let round = if style().square() { 1i32 } else { 2i32 };
    let dark = !style().light() as i32;
    let border = rgb(c_border()) as i32;
    DwmSetWindowAttribute(h, 33, &round as *const _ as _, 4);
    DwmSetWindowAttribute(h, 20, &dark as *const _ as _, 4);
    DwmSetWindowAttribute(h, 34, &border as *const _ as _, 4);
    yrust_common::icons::apply(h, 1);
    let f = |px: i32, w: i32, face: &str| CreateFontW(-((px as f32 * scale).round() as i32), 0,0,0, w,0,0,0, DEFAULT_CHARSET as _,0,0,CLEARTYPE_QUALITY as _,0, wide(face).as_ptr()) as isize;
    let (face, _) = (ui_face(), yrust_common::style::icon_face());
    let fonts = vec![f(14, 700, face), f(12, 400, face)];
    for e in [&EDIT_TITLE, &EDIT_DESC] {
        let e = e.load(std::sync::atomic::Ordering::Relaxed) as HWND;
        if !e.is_null() { SendMessageW(e, WM_SETFONT, fonts[1] as usize, 1); }
    }
    for old in ss(|s| std::mem::replace(&mut s.fonts, fonts)) { DeleteObject(old as _); }
}

/// Tab goes from one field to the other.
unsafe extern "system" fn edit_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    if m == WM_KEYDOWN && wp == VK_TAB as usize {
        let (a, b) = (EDIT_TITLE.load(std::sync::atomic::Ordering::Relaxed) as HWND, EDIT_DESC.load(std::sync::atomic::Ordering::Relaxed) as HWND);
        SetFocus(if h == a { b } else { a });
        return 0;
    }
    if m == WM_CHAR && wp == VK_TAB as usize { return 0; }
    DefSubclassProc(h, m, wp, lp)
}

unsafe extern "system" fn proc_(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == yrust_common::style::msg() { restyle(h); InvalidateRect(h, null(), 0); return 0; }
    let pos = || ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
    match m {
        WM_NCHITTEST => {
            let mut p = POINT { x: pos().0, y: pos().1 }; ScreenToClient(h, &mut p);
            let s = ss(|s| s.scale);
            let top = (p.y as f32) < TITLE_H as f32 * s && (p.x as f32) < (IW - 46) as f32 * s; // without the close button
            if top { HTCAPTION as isize } else { HTCLIENT as isize }
        }
        WM_LBUTTONUP => { click(h, hit_at(pos().0, pos().1)); 0 }
        WM_CTLCOLOREDIT => {
            SetTextColor(wp as HDC, rgb(c_text()));
            SetBkColor(wp as HDC, rgb(c_menu_bg()));
            SetDCBrushColor(wp as HDC, rgb(c_menu_bg()));
            GetStockObject(DC_BRUSH) as LRESULT
        }
        WM_PAINT => { paint(h); 0 }
        WM_DESTROY => { for e in [&EDIT_TITLE, &EDIT_DESC] { e.store(0, std::sync::atomic::Ordering::Relaxed); } for f in ss(|s| std::mem::take(&mut s.fonts)) { DeleteObject(f as _); } ss(|s| s.hwnd = 0); 0 }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

fn hit_at(x: i32, y: i32) -> Option<Hit> {
    let sc = ss(|s| s.scale);
    let (x, y) = ((x as f32 / sc) as i32, (y as f32 / sc) as i32);
    if x >= IW - 46 && (0..TITLE_H).contains(&y) { return Some(Hit::Close); }
    for i in 0..4u8 {
        let l = 24 + i as i32 * 120;
        if (l..l + 110).contains(&x) && (100..132).contains(&y) { return Some(Hit::Type(i)); }
    }
    if (24..160).contains(&x) && (370..402).contains(&y) { return Some(Hit::Submit); }
    if (172..340).contains(&x) && (370..402).contains(&y) { return Some(Hit::Mail); }
    if (24..420).contains(&x) && (428..450).contains(&y) { return Some(Hit::Site); }
    None
}

unsafe fn click(h: HWND, hit: Option<Hit>) {
    match hit {
        Some(Hit::Type(i)) => { ss(|s| s.typ = i); InvalidateRect(h, null(), 0); }
        Some(Hit::Submit) => {
            let typ = ss(|s| s.typ);
            let kind = match typ { 1 => "Idea", 2 => "Question", 3 => "Security", _ => "Bug" };
            let title = get_edit(EDIT_TITLE.load(std::sync::atomic::Ordering::Relaxed) as HWND);
            let desc = get_edit(EDIT_DESC.load(std::sync::atomic::Ordering::Relaxed) as HWND);
            if typ == 3 {
                let _ = yrust_common::store::open_in_browser(&yrust_common::store::advisory_url("yogeshhtr/YRust"));
                let _ = DestroyWindow(h); return;
            }
            let version = yrust_common::install::installed_version().unwrap_or_else(|| "unknown".to_string());
            let body = yrust_common::store::issue_tool_body(kind, &desc, &version, yrust_common::windows_build(), None);
            let t = if title.is_empty() { tf!("{kind}: сообщение из YRust", "{kind} from YRust", ja: "YRust からの {kind}", pt: "{kind} da YRust", zh: "来自 YRust 的{kind}", cs: "{kind} z YRust", es: "{kind} de YRust", de: "{kind} aus YRust", fr: "{kind} depuis YRust", tr: "YRust’tan {kind}", tw: "來自 YRust 的{kind}", ko: "YRust에서 보낸 {kind}", uk: "{kind} з YRust") } else { title };
            let url = yrust_common::store::issue_url("yogeshhtr/YRust", &t, &body);
            let _ = yrust_common::store::open_in_browser(&url);
            let _ = DestroyWindow(h);
        }
        Some(Hit::Mail) => {
            let kind = ["Bug", "Idea", "Question", "Security"][ss(|s| s.typ).min(3) as usize];
            let title = get_edit(EDIT_TITLE.load(std::sync::atomic::Ordering::Relaxed) as HWND);
            let desc = get_edit(EDIT_DESC.load(std::sync::atomic::Ordering::Relaxed) as HWND);
            let version = yrust_common::install::installed_version().unwrap_or_else(|| "unknown".to_string());
            let footer = format!("\r\n\r\nYRust: {version}\r\nWindows build: {}", yrust_common::windows_build());
            // stays open when no mail program answered: the text is not lost
            if yrust_common::launch::url(&yrust_common::about::mail_url(&format!("[YRust] {kind}: {title}"), &desc, &footer)) {
                let _ = DestroyWindow(h);
            }
        }
        Some(Hit::Site) => { yrust_common::launch::url(yrust_common::about::SITE); }
        Some(Hit::Close) => { let _ = DestroyWindow(h); }
        None => {}
    }
}

fn get_edit(hw: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(hw);
        if n <= 0 { return String::new(); }
        let mut buf = vec![0u16; (n + 1) as usize];
        GetWindowTextW(hw, buf.as_mut_ptr(), n + 1);
        String::from_utf16_lossy(&buf[..n as usize])
    }
}

unsafe fn paint(h: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc0 = BeginPaint(h, &mut ps);
    let mut rc: RECT = zeroed();
    GetClientRect(h, &mut rc);
    let dc = CreateCompatibleDC(dc0);
    let bmp = CreateCompatibleBitmap(dc0, rc.right, rc.bottom);
    let old = SelectObject(dc, bmp);
    let sc = ss(|s| s.scale);
    let p = |v: i32| (v as f32 * sc).round() as i32;
    let (bg, txt, dim, acc) = (c_bg(), c_text(), c_dim(), c_accent());
    fill(dc, 0, 0, rc.right, rc.bottom, bg);
    fill(dc, 0, 0, rc.right, p(TITLE_H), c_menu_bg());
    draw_text(dc, "\u{2715}", p(IW - 30), p(12), txt, 13, 400, sc);
    draw_text(dc, t!("Сообщить о проблеме", "Report an issue", ja: "問題を報告", pt: "Reportar problema", zh: "报告问题", cs: "Nahlásit problém", es: "Informar de un problema", de: "Problem melden", fr: "Signaler un problème", tr: "Sorun bildir", tw: "回報問題", ko: "문제 신고", uk: "Повідомити про проблему"), p(24), p(12), txt, 14, 700, sc);
    let types = [
        t!("Ошибка", "Bug", ja: "バグ", pt: "Erro", zh: "错误", cs: "Chyba", es: "Error", de: "Fehler", fr: "Bogue", tr: "Hata", tw: "錯誤", ko: "버그", uk: "Помилка"),
        t!("Идея", "Idea", ja: "アイデア", pt: "Ideia", zh: "想法", cs: "Nápad", es: "Idea", de: "Idee", fr: "Idée", tr: "Fikir", tw: "想法", ko: "아이디어", uk: "Ідея"),
        t!("Вопрос", "Question", ja: "質問", pt: "Pergunta", zh: "问题", cs: "Otázka", es: "Pregunta", de: "Frage", fr: "Question", tr: "Soru", tw: "問題", ko: "질문", uk: "Питання"),
        t!("Безопасность", "Security", ja: "セキュリティ", pt: "Segurança", zh: "安全", cs: "Zabezpečení", es: "Seguridad", de: "Sicherheit", fr: "Sécurité", tr: "Güvenlik", tw: "安全性", ko: "보안", uk: "Безпека"),
    ];
    let typ = ss(|s| s.typ);
    for i in 0..4u8 {
        let l = p(24 + i as i32 * 120); let t_ = p(100); let r = l + p(110); let b = t_ + p(32);
        let fillc = if typ == i { acc } else { c_menu_bg() };
        let br = CreateSolidBrush(rgb(fillc)); let rr = RECT { left: l, top: t_, right: r, bottom: b }; FillRect(dc, &rr, br); DeleteObject(br);
        let fg = if typ == i { bg } else { txt };
        draw_text(dc, types[i as usize], l + p(8), t_ + p(6), fg, 12, 600, sc);
    }
    draw_text(dc, t!("Название", "Title", ja: "タイトル", pt: "Título", zh: "标题", cs: "Název", es: "Título", de: "Titel", fr: "Titre", tr: "Başlık", tw: "標題", ko: "제목", uk: "Назва"), p(24), p(132), dim, 11, 400, sc);
    draw_text(dc, t!("Описание", "Description", ja: "説明", pt: "Descrição", zh: "描述", cs: "Popis", es: "Descripción", de: "Beschreibung", fr: "Description", tr: "Açıklama", tw: "描述", ko: "설명", uk: "Опис"), p(24), p(172), dim, 11, 400, sc);
    let sb = (p(24), p(370), p(160), p(402));
    let br = CreateSolidBrush(rgb(acc)); let rr = RECT { left: sb.0, top: sb.1, right: sb.2, bottom: sb.3 }; FillRect(dc, &rr, br); DeleteObject(br);
    draw_text(dc, t!("Отправить", "Submit", ja: "送信", pt: "Enviar", zh: "提交", cs: "Odeslat", es: "Enviar", de: "Absenden", fr: "Envoyer", tr: "Gönder", tw: "送出", ko: "제출", uk: "Надіслати"), sb.0 + p(8), sb.1 + p(6), bg, 12, 700, sc);
    draw_text(dc, t!("Откроет GitHub в браузере. YRust ничего не публикует за вас.", "Opens GitHub in your browser. YRust never posts for you.", ja: "ブラウザーで GitHub を開きます。YRust が代わりに投稿することはありません。", pt: "Abre o GitHub no navegador. A YRust nunca publica por você.", zh: "在浏览器中打开 GitHub。YRust 不会代你发布。", cs: "Otevře GitHub v prohlížeči. YRust za vás nic nezveřejňuje.", es: "Abre GitHub en tu navegador. YRust nunca publica por ti.", de: "Öffnet GitHub im Browser. YRust veröffentlicht nie für dich.", fr: "Ouvre GitHub dans votre navigateur. YRust ne publie jamais à votre place.", tr: "GitHub’ı tarayıcınızda açar. YRust sizin adınıza hiçbir şey yayınlamaz.", tw: "在瀏覽器中開啟 GitHub。YRust 不會代你發布。", ko: "브라우저에서 GitHub를 엽니다. YRust는 대신 게시하지 않습니다.", uk: "Відкриє GitHub у браузері. YRust ніколи не публікує за вас."), p(24), p(410), dim, 10, 400, sc);
    let mail = RECT { left: p(172), top: p(370), right: p(340), bottom: p(402) };
    let br = CreateSolidBrush(rgb(c_menu_bg())); FillRect(dc, &mail, br); DeleteObject(br);
    draw_text(dc, t!("Отправить по почте", "Send by email"), mail.left + p(8), mail.top + p(6), txt, 12, 600, sc);
    let site = yrust_common::about::SITE.trim_start_matches("https://");
    draw_text(dc, &format!("{}  \u{2022}  {site}  \u{2022}  {}", yrust_common::about::AUTHOR, yrust_common::about::EMAIL), p(24), p(428), acc, 10, 400, sc);
    BitBlt(dc0, 0, 0, rc.right, rc.bottom, dc, 0, 0, SRCCOPY);
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    EndPaint(h, &ps);
}

unsafe fn draw_text(dc: HDC, s: &str, x: i32, y: i32, fg: Rgb, size: i32, weight: i32, sc: f32) {
    let f = CreateFontW(-((size as f32 * sc).round() as i32), 0,0,0, weight,0,0,0, DEFAULT_CHARSET as _,0,0,CLEARTYPE_QUALITY as _,0, wide(yrust_common::style::sans_face()).as_ptr());
    let of = SelectObject(dc, f);
    SetTextColor(dc, rgb(fg));
    SetBkMode(dc, 1); // TRANSPARENT
    let mut r = RECT { left: x, top: y, right: x + (480.0 * sc) as i32, bottom: y + (20.0 * sc).round() as i32 };
    DrawTextW(dc, wide(s).as_ptr(), -1, &mut r, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
    SelectObject(dc, of);
    DeleteObject(f);
}
