//! Instant rows of the search card, shown above the file results: a calculator, Windows tools and settings by name,
//! `kill <name>` for running programs. A row is one string
//! "\u{1}title\u{1}subtitle\u{1}glyph\u{1}action" so it travels in the same list as the file paths.
use yrust_common::{t, tf};

pub const TAG: char = '\u{1}';

pub fn row(title: &str, sub: &str, glyph: &str, act: &str) -> String {
    // a file or program name may hold anything: a TAG inside one would shift the next into the action
    let clean = |s: &str| s.chars().filter(|&c| !c.is_control() || matches!(c, '\t' | '\n' | '\r')).collect::<String>();
    let (title, sub, glyph, act) = (clean(title), clean(sub), clean(glyph), clean(act));
    format!("{TAG}{title}{TAG}{sub}{TAG}{glyph}{TAG}{act}")
}

/// (title, subtitle, glyph, action) of an instant row; None for a file path.
pub fn split(r: &str) -> Option<(&str, &str, &str, &str)> {
    let mut it = r.strip_prefix(TAG)?.splitn(4, TAG);
    Some((it.next()?, it.next()?, it.next()?, it.next()?))
}

/// `yt cats` searches one site: the word, its name, and the address the words are put after (the idea: Muelle).
const SITES: [(&str, &str, &str); 5] = [
    ("yt", "YouTube", "https://www.youtube.com/results?search_query="),
    ("gh", "GitHub", "https://github.com/search?q="),
    ("wiki", "Wikipedia", "https://en.wikipedia.org/wiki/Special:Search?search="),
    ("maps", "Google Maps", "https://www.google.com/maps/search/?api=1&query="),
    ("web", "DuckDuckGo", WEB),
];
const WEB: &str = "https://duckduckgo.com/?q=";

fn site_row(name: &str, url: &str, words: &str) -> String {
    let act = format!("web:{url}{}", yrust_common::store::url_encode(words));
    row(&tf!("{name}: искать «{words}»", "Search {name} for \"{words}\""), t!("Откроется в браузере", "Opens in your browser"), "\u{E774}", &act)
}

fn site(q: &str) -> Option<String> {
    let (word, rest) = q.trim().split_once(char::is_whitespace)?;
    let s = SITES.iter().find(|s| s.0.eq_ignore_ascii_case(word))?;
    (!rest.trim().is_empty()).then(|| site_row(s.1, s.2, rest.trim()))
}

/// The row for words nothing on this PC matches. Nothing is sent anywhere unless it is picked.
pub fn web(q: &str) -> Option<String> {
    let q = q.trim();
    // a path or a pattern is no question for the web
    (q.chars().count() > 1 && !q.contains(['\\', '*', ':'])).then(|| site_row("DuckDuckGo", WEB, q))
}

pub fn answers(q: &str, procs: impl FnOnce() -> Vec<(u32, String)>) -> Vec<String> {
    answers_for_language(q, procs, yrust_common::lang!())
}

fn answers_for_language(q: &str, procs: impl FnOnce() -> Vec<(u32, String)>, lang: yrust_common::Lang) -> Vec<String> {
    let q = q.trim();
    let ql = q.to_lowercase();
    let mut v = vec![];
    let first = ql.split(' ').next().unwrap_or("");
    if ["issue", "report", "баг", "ошибка", "проблема", "issue"].contains(&first) {
        v.push(row(t!("Сообщить о проблеме", "Report an issue", ja: "問題を報告", pt: "Reportar problema", zh: "报告问题", cs: "Nahlásit problém", es: "Informar de un problema", de: "Problem melden", fr: "Signaler un problème", tr: "Sorun bildir", tw: "回報問題", ko: "문제 신고", uk: "Повідомити про проблему"), t!("Откроет GitHub с заполненным шаблоном", "Opens GitHub with a filled-in template", ja: "テンプレート付きで GitHub を開く", pt: "Abre o GitHub com um modelo preenchido", zh: "打开 GitHub 并填写模板", cs: "Otevře GitHub s předvyplněnou šablonou", es: "Abre GitHub con una plantilla rellenada", de: "Öffnet GitHub mit einer ausgefüllten Vorlage", fr: "Ouvre GitHub avec un modèle prérempli", tr: "GitHub’ı doldurulmuş bir şablonla açar", tw: "開啟 GitHub 並填入範本", ko: "채워진 템플릿으로 GitHub를 엽니다", uk: "Відкриє GitHub із заповненим шаблоном"), "\u{E90F}", "issue"));
        return v;
    }
    if ["app", "apps", "приложение", "приложения", "магазин приложений"].contains(&first) {
        v.push(row(t!("Магазин приложений", "App store", ja: "アプリストア", pt: "Loja de apps", zh: "应用商店", cs: "Obchod s aplikacemi", es: "Tienda de apps", de: "App-Store", fr: "Boutique d’applications", tr: "Uygulama mağazası", tw: "應用程式商店", ko: "앱 스토어", uk: "Магазин застосунків"), t!("Одобренные проекты YRust", "Approved YRust projects", ja: "承認済み YRust プロジェクト", pt: "Projetos YRust aprovados", zh: "已批准的 YRust 项目", cs: "Schválené projekty YRust", es: "Proyectos aprobados de YRust", de: "Freigegebene YRust-Projekte", fr: "Projets YRust approuvés", tr: "Onaylanmış YRust projeleri", tw: "已核准的 YRust 專案", ko: "승인된 YRust 프로젝트", uk: "Схвалені проєкти YRust"), "\u{E719}", "apps"));
        return v;
    }
    v.extend(site(q));
    if let Some(x) = calc(q) {
        let s = num(x);
        v.push(row(&format!("= {s}"), t!("Калькулятор  ·  ↵ копировать", "Calculator  ·  ↵ copy", ja: "電卓  ·  ↵ コピー", pt: "Calculadora  ·  ↵ copiar", zh: "计算器  ·  ↵ 复制", es: "Calculadora  ·  ↵ copiar", de: "Rechner  ·  ↵ kopieren", fr: "Calculatrice  ·  ↵ copier", tr: "Hesap makinesi · kopyalamak için Enter", tw: "小算盤  ·  ↵ 複製", uk: "Калькулятор  ·  ↵ копіювати"), "\u{E8EF}", &format!("copy:{s}")));
    }
    if let Some(name) = ql.strip_prefix("kill ").map(str::trim).filter(|n| !n.is_empty()) {
        let mut p: Vec<(u32, String)> = procs().into_iter().filter(|(pid, n)| *pid > 4 && n.to_lowercase().contains(name)).collect();
        p.sort_by_key(|a| a.1.to_lowercase());
        for (pid, n) in p.into_iter().take(6) {
            v.push(row(&tf!("Завершить {n}", "End {n}", ja: "{n} を終了", pt: "Encerrar {n}", zh: "结束 {n}", es: "Finalizar {n}", de: "{n} beenden", fr: "Fin {n}", tr: "{n} işlemini sonlandır", tw: "結束 {n}", uk: "Завершити {n}"), &format!("PID {pid}"), "\u{E711}", &format!("kill:{pid}")));
        }
        return v;
    }
    let query_len = ql.chars().count();
    // A whole tool name can be two Han characters (for example Terminal in Chinese).
    // Keep the three-character minimum for ordinary prefixes.
    let short_ideographs = query_len == 2 && ql.chars().all(|c| matches!(c,
        '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
        | '\u{20000}'..='\u{2ffff}' | '\u{30000}'..='\u{323af}'));
    if query_len < 3 && !short_ideographs {
        return v;
    }
    // wintools has its own Start Menu entry for these: keep Windows' row only when the command itself is typed
    let ours = !cfg!(test) && std::env::var_os("ProgramFiles").is_some_and(|p| std::path::Path::new(&p).join(r"wintools\wintools.exe").is_file());
    let replaced = |c: &str| ["notepad", "calc", "regedit", "devmgmt.msc", "diskmgmt.msc", "eventvwr.msc"].contains(&c);
    let description = |k: &(&'static str, &'static str, &'static str, &'static str, &'static str, &'static str)| {
        use yrust_common::Lang;
        yrust_common::tables::text(lang, k.2).unwrap_or(match lang {
            Lang::Ru => k.1,
            Lang::Ja => k.3,
            Lang::Pt => k.4,
            Lang::Zh => k.5,
            _ => k.2,
        })
    };
    // These destinations are suggestions for Rust Search, not Run history presets.
    const SETTINGS: &[(&str, &str, &str, &str, &str, &str)] = &[
        ("ms-settings:regionlanguage", "Язык и регион", "Language and region", "言語と地域", "Idioma e região", "语言和区域"),
        ("ms-settings:dateandtime", "Дата и время, часовой пояс", "Date and time, time zone", "日付と時刻、タイム ゾーン", "Data e hora, fuso horário", "日期和时间、时区"),
    ];
    // For a short localized Settings query, rank the Settings home above its individual pages and legacy applets.
    let settings_home = short_ideographs
        .then(|| crate::run::KNOWN.iter().find(|k| k.0 == "ms-settings:"))
        .flatten();
    let known = settings_home.into_iter()
        .chain(crate::run::KNOWN.iter().chain(SETTINGS).filter(|k| settings_home.is_none_or(|home| k.0 != home.0)))
        .filter(|k| !(ours && replaced(k.0) && !k.0.starts_with(&ql))).filter(|k| {
        let d = description(k).to_lowercase();
        d.contains(&ql) || (!short_ideographs && (k.2.to_lowercase().contains(&ql) || k.0.to_lowercase().starts_with(&ql)))
    });
    for k in known.take(3) {
        v.push(row(description(k), k.0, "\u{E756}", &format!("run:{}", k.0)));
    }
    v
}

/// The text as arithmetic (+ - * / % ^, parentheses, decimal point or comma), when it has at least one operator.
pub fn calc(s: &str) -> Option<f64> {
    let t: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).map(|c| match c { ',' => '.', '×' | 'x' => '*', '÷' => '/', c => c }).collect();
    let ops = t.iter().skip(1).any(|c| "+-*/%^".contains(*c));
    if !ops || !t.iter().any(char::is_ascii_digit) || !t.iter().all(|c| c.is_ascii_digit() || "+-*/%^().".contains(*c)) {
        return None;
    }
    let mut p = Parser { t: &t, i: 0 };
    let v = p.sum()?;
    (p.i == t.len() && v.is_finite()).then_some(v)
}

struct Parser<'a> {
    t: &'a [char],
    i: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.t.get(self.i).copied()
    }
    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?;
        while let Some(c @ ('+' | '-')) = self.peek() {
            self.i += 1;
            let r = self.product()?;
            v = if c == '+' { v + r } else { v - r };
        }
        Some(v)
    }
    fn product(&mut self) -> Option<f64> {
        let mut v = self.power()?;
        while let Some(c @ ('*' | '/' | '%')) = self.peek() {
            self.i += 1;
            let r = self.power()?;
            v = match c { '*' => v * r, '/' => v / r, _ => v % r };
        }
        Some(v)
    }
    fn power(&mut self) -> Option<f64> {
        let b = self.unary()?;
        if self.peek() == Some('^') {
            self.i += 1;
            return Some(b.powf(self.power()?)); // right-associative
        }
        Some(b)
    }
    fn unary(&mut self) -> Option<f64> {
        match self.peek()? {
            '-' => { self.i += 1; Some(-self.unary()?) }
            '+' => { self.i += 1; self.unary() }
            '(' => {
                self.i += 1;
                let v = self.sum()?;
                (self.peek() == Some(')')).then(|| self.i += 1)?;
                Some(v)
            }
            _ => {
                let st = self.i;
                while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
                    self.i += 1;
                }
                self.t[st..self.i].iter().collect::<String>().parse().ok()
            }
        }
    }
}

/// 4 → "4", 0.1+0.2 → "0.3": at most 10 decimals, trailing zeros dropped.
fn num(x: f64) -> String {
    let s = format!("{x:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates() {
        assert_eq!(calc("2+2*2"), Some(6.0));
        assert_eq!(calc("(1+2)^2^1"), Some(9.0));
        assert_eq!(calc("10 / 4"), Some(2.5));
        assert_eq!(calc("1,5*2"), Some(3.0));
        assert_eq!(calc("-3+1"), Some(-2.0));
        assert_eq!(calc("2024"), None, "a plain number is a search, not a sum");
        assert_eq!(calc("report-2024"), None);
        assert_eq!(calc("1/0"), None);
        assert_eq!(calc("(1+2"), None);
        assert_eq!(num(0.1 + 0.2), "0.3");
        assert_eq!(num(-0.0), "0");
    }

    #[test]
    fn rows() {
        let r = answers("2+2", Vec::new);
        assert_eq!(split(&r[0]).map(|x| x.3), Some("copy:4"));
        let k = answers("kill note", || vec![(10, "notepad.exe".into()), (11, "chrome.exe".into())]);
        assert_eq!(k.len(), 1);
        assert_eq!(split(&k[0]).map(|x| x.3), Some("kill:10"));
        assert!(answers("редактор реестра", Vec::new).iter().any(|r| split(r).is_some_and(|x| x.3 == "run:regedit")));
        assert_eq!(split(r"C:\a.txt"), None);
    }

    #[test]
    fn words_after_a_sites_name_search_it() {
        let act = |q: &str| answers(q, Vec::new).first().and_then(|r| split(r).map(|x| x.3.to_string()));
        assert_eq!(act("yt cats & dogs").as_deref(), Some("web:https://www.youtube.com/results?search_query=cats+%26+dogs"));
        assert_eq!(act("WIKI नेपाल").as_deref(), Some("web:https://en.wikipedia.org/wiki/Special:Search?search=%E0%A4%A8%E0%A5%87%E0%A4%AA%E0%A4%BE%E0%A4%B2"));
        assert_eq!((act("yt"), act("yt "), act("ytx cats")), (None, None, None));
        assert!(web("some words").is_some());
        assert!([r"C:\x", "*.rs", "a", " "].iter().all(|q| web(q).is_none()));
    }

    #[test]
    fn a_name_cannot_forge_the_action() {
        let r = row("Calc\u{1}x\u{1}y\u{1}run:evil", "s\u{1}", "g", "copy:a\nb\u{1}");
        assert_eq!(split(&r), Some(("Calcxyrun:evil", "s", "g", "copy:a\nb")));
    }

    #[test]
    fn two_ideograph_localized_tool_queries() {
        use yrust_common::Lang;
        let simplified = "\u{7ec8}\u{7aef}";
        let traditional = "\u{7d42}\u{7aef}";
        let actions = |q: &str, lang| {
            answers_for_language(q, Vec::new, lang).into_iter()
                .filter_map(|r| split(&r).map(|(title, _, _, action)| (title.to_owned(), action.to_owned())))
                .collect::<Vec<_>>()
        };
        assert!(actions(simplified, Lang::Zh).contains(&(format!("Windows {simplified}"), "run:wt".into())));
        assert!(actions(traditional, Lang::ZhTw).contains(&(format!("Windows {traditional}\u{6a5f}"), "run:wt".into())));
        let assert_top = |q: &str, lang, title: &str, action: &str| {
            assert_eq!(actions(q, lang).first(), Some(&(title.to_owned(), action.to_owned())), "query {q:?}");
        };
        assert_top("设置", Lang::Zh, "Windows 设置", "run:ms-settings:");
        assert_top("設定", Lang::ZhTw, "Windows 設定", "run:ms-settings:");
        assert_top("语言", Lang::Zh, "语言和区域", "run:ms-settings:regionlanguage");
        assert_top("語言", Lang::ZhTw, "語言與地區", "run:ms-settings:regionlanguage");
        assert_top("时区", Lang::Zh, "日期和时间、时区", "run:ms-settings:dateandtime");
        assert_top("時區", Lang::ZhTw, "日期與時間、時區", "run:ms-settings:dateandtime");
        assert_top("服务", Lang::Zh, "服务", "run:services.msc");
        assert_top("言語", Lang::Ja, "言語と地域", "run:ms-settings:regionlanguage");
        assert_top("電卓", Lang::Ja, "電卓", "run:calc");
        assert_top("time zone", Lang::En, "Date and time, time zone", "run:ms-settings:dateandtime");
        assert!(actions(simplified, Lang::En).is_empty(), "match labels in the active locale only");
        assert!(actions("시각", Lang::En).is_empty(), "this is not a general short-query expansion");
        assert!(actions("Ter", Lang::Zh).iter().any(|(_, action)| action == "run:wt"));
        assert!(actions("te", Lang::En).is_empty(), "do not expand short Latin queries");
        assert!(actions("\u{7ec8}", Lang::Zh).is_empty(), "ignore one-character prefixes");
        assert!(actions("\u{7ec8}a", Lang::Zh).is_empty(), "do not expand mixed short queries");
    }
}
