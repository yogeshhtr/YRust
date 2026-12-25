//! Reads Markdown line by line for the notepad: what each part of a line is, and what the format buttons change.
//! Text is UTF-16, as RichEdit counts it. No Windows calls.
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Block {
    Text,
    Heading(u8),
    Quote,
    /// Units before the bullet.
    List(u8),
    /// Between two ``` lines, and those lines.
    Code,
    Table,
    Rule,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// The signs around a part: hidden unless the caret is on the line.
    Mark,
    /// Signs that stay: `>`, a table's bars, a rule.
    Dim,
    Bullet,
    Bold,
    Italic,
    Strike,
    Code,
    Link,
    /// The text of a ticked box.
    Done,
}

#[derive(Debug, PartialEq)]
pub struct Line {
    pub block: Block,
    pub spans: Vec<(Range<usize>, Kind)>,
}

/// An open ``` or ~~~ block: its sign and how many.
pub type Fence = Option<(u16, usize)>;

const fn c(ch: char) -> u16 {
    ch as u16
}

fn space(u: u16) -> bool {
    u == c(' ') || u == c('\t') || u == 0xA0
}

fn word(u: u16) -> bool {
    // a surrogate is part of an emoji or a rare letter: neither side of it is a word's edge
    char::from_u32(u as u32).is_some_and(char::is_alphanumeric)
}

fn digit(u: u16) -> bool {
    (c('0')..=c('9')).contains(&u)
}

fn run(t: &[u16], at: usize) -> usize {
    t[at..].iter().take_while(|&&u| u == t[at]).count()
}

fn indent(t: &[u16]) -> usize {
    t.iter().take_while(|&&u| space(u)).count()
}

/// A line that opens a fence: ``` or ~~~ and maybe a language.
fn opens(t: &[u16]) -> Fence {
    let i = indent(t);
    let sign = *t.get(i)?;
    let n = run(t, i);
    let ok = n >= 3 && (sign == c('~') || (sign == c('`') && !t[i + n..].contains(&c('`'))));
    ok.then_some((sign, n))
}

/// What fence is open after this line.
pub fn fence_after(t: &[u16], open: Fence) -> Fence {
    let Some((sign, n)) = open else { return opens(t) };
    let i = indent(t);
    let closes = t.get(i) == Some(&sign) && run(t, i) >= n && t[i + run(t, i)..].iter().all(|&u| space(u));
    if closes { None } else { open }
}

/// The list sign at the start of a line: where it is and where the text after it starts.
fn bullet(t: &[u16]) -> Option<(Range<usize>, usize)> {
    let i = indent(t);
    let digits = t[i..].iter().take_while(|&&u| digit(u)).count();
    let end = match *t.get(i + digits)? {
        u if digits == 0 && [c('-'), c('*'), c('+')].contains(&u) => i + 1,
        u if (1..10).contains(&digits) && [c('.'), c(')')].contains(&u) => i + digits + 1,
        _ => return None,
    };
    t.get(end).is_none_or(|&u| space(u)).then(|| (i..end, (end + 1).min(t.len())))
}

/// A box at `at`: `[ ]` or `[x]`, with a space or nothing after it. Some(ticked).
fn checkbox(t: &[u16], at: usize) -> Option<bool> {
    let b = t.get(at..at + 3)?;
    if b[0] != c('[') || b[2] != c(']') || t.get(at + 3).is_some_and(|&u| !space(u)) {
        return None;
    }
    if b[1] == c(' ') { Some(false) } else { [c('x'), c('X')].contains(&b[1]).then_some(true) }
}

/// Reads one line, without its line end. `open` is the fence open before it.
pub fn line(t: &[u16], open: Fence) -> Line {
    let mut spans = Vec::new();
    let done = |block, spans| Line { block, spans };
    if open.is_some() || opens(t).is_some() {
        if fence_after(t, open) != open {
            spans.push((0..t.len(), Kind::Dim)); // the ``` lines themselves
        }
        return done(Block::Code, spans);
    }
    if t.len() > 4000 {
        return done(Block::Text, spans); // no person's paragraph; matching its signs would take long
    }
    let i = indent(t);
    let Some(&first) = t.get(i) else { return done(Block::Text, spans) };
    let same = t[i..].iter().filter(|&&u| u == first).count();
    if [c('-'), c('*'), c('_')].contains(&first) && same >= 3 && t[i..].iter().all(|&u| u == first || space(u)) {
        spans.push((0..t.len(), Kind::Dim));
        return done(Block::Rule, spans);
    }
    if first == c('#') && i < 4 {
        let n = run(t, i);
        if n <= 6 && t.get(i + n).is_some_and(|&u| space(u)) {
            let from = i + n + indent(&t[i + n..]);
            spans.push((0..from, Kind::Mark));
            inline(t, from..t.len(), 0, &mut spans);
            return done(Block::Heading(n as u8), spans);
        }
    }
    if first == c('>') {
        spans.push((i..i + 1, Kind::Dim));
        inline(t, i + 1..t.len(), 0, &mut spans);
        return done(Block::Quote, spans);
    }
    if first == c('|') {
        spans.extend((i..t.len()).filter(|&j| t[j] == c('|')).map(|j| (j..j + 1, Kind::Dim)));
        if t[i..].iter().all(|u| [c('|'), c('-'), c(':'), c(' ')].contains(u)) {
            spans.push((i..t.len(), Kind::Dim));
        }
        return done(Block::Table, spans);
    }
    if let Some((sign, from)) = bullet(t) {
        spans.push((sign, Kind::Bullet));
        let mut from = from;
        if let Some(ticked) = checkbox(t, from) {
            spans.push((from..from + 3, Kind::Bullet));
            from += 3;
            if ticked {
                spans.push((from..t.len(), Kind::Done));
            }
        }
        inline(t, from..t.len(), 0, &mut spans);
        return done(Block::List(i.min(40) as u8), spans);
    }
    inline(t, 0..t.len(), 0, &mut spans);
    done(Block::Text, spans)
}

/// The run of `sign` that closes one of `n` opened before `from`: where its last `n` signs start.
fn closer(t: &[u16], from: usize, end: usize, sign: u16, n: usize) -> Option<usize> {
    let mut i = from;
    while i < end {
        let u = t[i];
        if u == c('\\') {
            i += 2;
            continue;
        }
        if u == c('`') {
            i = code_end(t, i, end).unwrap_or(i + run(t, i));
            continue;
        }
        if u != sign {
            i += 1;
            continue;
        }
        let m = run(&t[..end], i);
        let closes = !space(t[i - 1]) && (sign != c('_') || !t.get(i + m).is_some_and(|&u| word(u)));
        // ** inside *…* opens a part of its own
        if closes && m >= n && !(n == 1 && m == 2) && i > from {
            return Some(i + m - n);
        }
        i += m;
    }
    None
}

/// The end of the `code` that starts at `at`.
fn code_end(t: &[u16], at: usize, end: usize) -> Option<usize> {
    let n = run(&t[..end], at);
    let mut j = at + n;
    while j < end {
        if t[j] == c('`') {
            let m = run(&t[..end], j);
            j += m;
            if m == n {
                return Some(j);
            }
        } else {
            j += 1;
        }
    }
    None
}

fn starts(t: &[u16], s: &str) -> bool {
    let mut it = t.iter();
    s.encode_utf16().all(|u| it.next() == Some(&u))
}

/// The parts of a line's text. `depth` bounds parts within parts.
fn inline(t: &[u16], r: Range<usize>, depth: u8, out: &mut Vec<(Range<usize>, Kind)>) {
    let end = r.end;
    let mut i = r.start;
    while i < end && depth < 8 {
        let u = t[i];
        if u == c('\\') && i + 1 < end && t[i + 1] < 128 && (t[i + 1] as u8).is_ascii_punctuation() {
            out.push((i..i + 1, Kind::Mark));
            i += 2;
        } else if u == c('`') {
            let n = run(&t[..end], i);
            if let Some(e) = code_end(t, i, end) {
                out.push((i..i + n, Kind::Mark));
                out.push((i + n..e - n, Kind::Code));
                out.push((e - n..e, Kind::Mark));
                i = e;
            } else {
                i += n;
            }
        } else if u == c('[') || (u == c('!') && t[..end].get(i + 1) == Some(&c('['))) {
            let text = i + if u == c('!') { 2 } else { 1 };
            if let Some((close, e)) = link(&t[..end], text) {
                out.push((i..text, Kind::Mark));
                out.push((text..close, Kind::Link));
                inline(t, text..close, depth + 1, out);
                out.push((close..e, Kind::Mark));
                i = e;
            } else {
                i = text;
            }
        } else if u == c('h') && (i == 0 || !word(t[i - 1])) && (starts(&t[i..end], "https://") || starts(&t[i..end], "http://")) {
            let mut e = i + t[i..end].iter().take_while(|&&u| !space(u) && u != c('<') && u != c('>')).count();
            while e > i && ".,;:!?)*_'\"".encode_utf16().any(|p| p == t[e - 1]) {
                e -= 1;
            }
            out.push((i..e, Kind::Link));
            i = e;
        } else if [c('*'), c('_'), c('~')].contains(&u) {
            let n = run(&t[..end], i);
            let (before, after) = (i.checked_sub(1).map(|b| t[b]), t[..end].get(i + n).copied());
            let opens = after.is_some_and(|a| !space(a))
                && (u != c('_') || !before.is_some_and(word))
                && !(before.is_some_and(digit) && after.is_some_and(digit)) // 2*3*4
                && if u == c('~') { n == 2 } else { n <= 3 };
            if let Some(e) = opens.then(|| closer(t, i + n, end, u, n)).flatten() {
                let inner = i + n..e;
                out.push((i..i + n, Kind::Mark));
                if u == c('~') {
                    out.push((inner.clone(), Kind::Strike));
                } else {
                    if n != 1 {
                        out.push((inner.clone(), Kind::Bold));
                    }
                    if n != 2 {
                        out.push((inner.clone(), Kind::Italic));
                    }
                }
                inline(t, inner, depth + 1, out);
                out.push((e..e + n, Kind::Mark));
                i = e + n;
            } else {
                i += n;
            }
        } else {
            i += 1;
        }
    }
}

/// `text](address)` from `from`: where `]` is and where the link ends.
fn link(t: &[u16], from: usize) -> Option<(usize, usize)> {
    let mut depth = 0;
    let mut close = from;
    loop {
        match *t.get(close)? {
            u if u == c('\\') => close += 1,
            u if u == c('[') => depth += 1,
            u if u == c(']') && depth == 0 => break,
            u if u == c(']') => depth -= 1,
            _ => {}
        }
        close += 1;
    }
    if t.get(close + 1) != Some(&c('(')) {
        return None;
    }
    let mut depth = 0;
    for j in close + 2..t.len() {
        if t[j] == c('(') {
            depth += 1;
        } else if t[j] == c(')') {
            if depth == 0 {
                return Some((close, j + 1));
            }
            depth -= 1;
        }
    }
    None
}

/// Enter at the end of `t` (the line up to the caret): what starts the next line. An empty text ends the list instead.
pub fn next_item(t: &[u16]) -> Option<String> {
    let s = |r: Range<usize>| String::from_utf16_lossy(&t[r]);
    let i = indent(t);
    if t.get(i) == Some(&c('>')) {
        let blank = t[i + 1..].iter().all(|&u| space(u));
        return Some(if blank { String::new() } else { s(0..i) + "> " });
    }
    let (sign, mut from) = bullet(t)?;
    if from == sign.end {
        return None; // no space after the sign yet: not a list
    }
    let boxed = checkbox(t, from).is_some();
    if boxed {
        from += 3;
    }
    if t[from.min(t.len())..].iter().all(|&u| space(u)) {
        return Some(String::new());
    }
    let mark = s(sign.clone());
    let next = mark[..mark.len() - 1].parse::<u64>().map_or(mark.clone(), |n| format!("{}{}", n + 1, &mark[mark.len() - 1..]));
    Some(format!("{}{next} {}", s(0..i), if boxed { "[ ] " } else { "" }))
}

/// Puts `mark` around the selection, or takes it away. Returns the range to replace, its new text and the new selection.
pub fn wrap(t: &[u16], sel: Range<usize>, mark: &str) -> (Range<usize>, String, Range<usize>) {
    let n = mark.len();
    let m: Vec<u16> = mark.encode_utf16().collect();
    // spaces at the ends stay outside: "** bold**" is not bold
    let mut sel = sel;
    while sel.start < sel.end && space(t[sel.start]) {
        sel.start += 1;
    }
    while sel.start < sel.end && space(t[sel.end - 1]) {
        sel.end -= 1;
    }
    let inner = &t[sel.clone()];
    let s = String::from_utf16_lossy(inner);
    // * next to ** is part of it, not an italic sign of its own
    let alone = |a: Option<&u16>, b: Option<&u16>| n != 1 || (a != Some(&m[0]) && b != Some(&m[0]));
    let outside = sel.start >= n && t[..sel.start].ends_with(&m) && t[sel.end..].starts_with(&m)
        && alone(sel.start.checked_sub(n + 1).and_then(|i| t.get(i)), t.get(sel.end + n));
    if outside {
        let from = sel.start - n;
        return (from..sel.end + n, s, from..from + inner.len());
    }
    if inner.len() > 2 * n && inner.starts_with(&m) && inner.ends_with(&m) && alone(inner.get(n), inner.get(inner.len() - n - 1)) {
        let (from, len) = (sel.start, inner.len() - 2 * n);
        return (sel, String::from_utf16_lossy(&inner[n..n + len]), from..from + len);
    }
    let from = sel.start + n;
    let len = inner.len();
    (sel, format!("{mark}{s}{mark}"), from..from + len)
}

/// Gives every line of `text` the line sign, or takes it away when all have it. `#` steps through the heading sizes.
pub fn prefix(text: &str, sign: &str) -> String {
    let lines: Vec<&str> = text.split('\r').collect();
    let bare = |l: &str| -> (String, String, String) {
        // (indent, the sign it has, the rest)
        let body = l.trim_start_matches([' ', '\t']);
        let u: Vec<u16> = body.encode_utf16().collect();
        let mut from = match bullet(&u) {
            Some((_, from)) => from,
            None if body.starts_with("> ") => 2,
            None if matches!(line(&u, None).block, Block::Heading(_)) => body.len() - body.trim_start_matches('#').trim_start().len(),
            None => 0,
        };
        if from > 0 && checkbox(&u, from).is_some() {
            from = (from + 4).min(u.len());
        }
        (l[..l.len() - body.len()].to_string(), String::from_utf16_lossy(&u[..from]), String::from_utf16_lossy(&u[from..]))
    };
    let parts: Vec<_> = lines.iter().map(|l| bare(l)).collect();
    let used = |rest: &str| lines.len() == 1 || !rest.is_empty();
    let step = parts[0].1.trim_end().len();
    let new = match sign {
        "# " if parts[0].1.starts_with('#') && step < 3 => "#".repeat(step + 1) + " ",
        "# " if parts[0].1.starts_with('#') => String::new(),
        _ if parts.iter().all(|p| p.1 == sign || !used(&p.2)) => String::new(),
        _ => sign.to_string(),
    };
    parts.into_iter().map(|(indent, _, rest)| if used(&rest) { format!("{indent}{new}{rest}") } else { indent + &rest }).collect::<Vec<_>>().join("\r")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    /// The line's block and its parts as text.
    fn read(s: &str) -> (Block, Vec<(String, Kind)>) {
        let t = u(s);
        let l = line(&t, None);
        (l.block, l.spans.into_iter().map(|(r, k)| (String::from_utf16_lossy(&t[r]), k)).collect())
    }

    fn has(s: &str, part: &str, kind: Kind) -> bool {
        read(s).1.contains(&(part.to_string(), kind))
    }

    fn plain(s: &str) -> bool {
        read(s) == (Block::Text, vec![])
    }

    #[test]
    fn blocks() {
        for (s, b) in [("# Title", Block::Heading(1)), ("### T", Block::Heading(3)), ("#tag", Block::Text), ("> q", Block::Quote), ("- item", Block::List(0)),
            ("  12. item", Block::List(2)), ("-item", Block::Text), ("---", Block::Rule), ("* * *", Block::Rule), ("| a | b |", Block::Table), ("```rust", Block::Code), ("", Block::Text)] {
            assert_eq!(read(s).0, b, "{s}");
        }
        assert!(has("# Title", "# ", Kind::Mark));
        assert!(has("- [x] done", " done", Kind::Done));
        assert!(has("- [ ] open", "[ ]", Kind::Bullet));
    }

    #[test]
    fn fences_open_and_close() {
        let f = fence_after(&u("```rust"), None);
        assert_eq!(f, Some((c('`'), 3)));
        assert_eq!(fence_after(&u("# not a title"), f), f);
        assert_eq!(line(&u("# not a title"), f), Line { block: Block::Code, spans: vec![] });
        assert_eq!(fence_after(&u("~~~"), f), f);
        assert_eq!(fence_after(&u("```"), f), None);
        assert_eq!(fence_after(&u("```inline```"), None), None);
    }

    #[test]
    fn parts_of_a_line() {
        assert!(has("a **bold** b", "bold", Kind::Bold));
        assert!(has("a *it* b", "it", Kind::Italic));
        assert!(has("__b__ and _i_", "i", Kind::Italic));
        assert!(has("~~gone~~", "gone", Kind::Strike));
        assert!(has("***both***", "both", Kind::Bold) && has("***both***", "both", Kind::Italic));
        assert!(has("**a *b***", "a *b*", Kind::Bold) && has("**a *b***", "b", Kind::Italic));
        assert!(has("*a **b** c*", "a **b** c", Kind::Italic) && has("*a **b** c*", "b", Kind::Bold));
        assert!(has("`**x**`", "**x**", Kind::Code) && !has("`**x**`", "x", Kind::Bold));
        assert!(has("see [here](http://a.b/c_(d)).", "](http://a.b/c_(d))", Kind::Mark));
        assert!(has("go https://a.b/x_y, now", "https://a.b/x_y", Kind::Link));
        assert!(has("😀 **жирный**", "жирный", Kind::Bold));
        for s in ["2*3*4", "snake_case_name", "a * b * c", "**open", "5 < 6 ~ 7", "[x] y", "C:\\Users\\me", "**", "a ****"] {
            assert!(plain(s), "{s}: {:?}", read(s));
        }
        assert!(has("\\*no\\*", "\\", Kind::Mark) && !has("\\*no\\*", "no\\", Kind::Italic));
    }

    #[test]
    fn strange_lines_do_not_panic() {
        let signs = ["*", "_", "`", "[", "]", "(", ")", "\\", "~", "!", "#", ">", "|", "-", " ", "a", "1", ".", "😀"];
        let mut seed = 7usize;
        for n in 0..4000 {
            let s: String = (0..n % 24).map(|_| {
                seed = seed.wrapping_mul(1103515245).wrapping_add(12345) & 0x7fff_ffff;
                signs[(seed >> 8) % signs.len()]
            }).collect();
            let t = u(&s);
            for (r, _) in line(&t, None).spans {
                assert!(r.start <= r.end && r.end <= t.len(), "{s}");
            }
            next_item(&t);
            prefix(&s, "- ");
            wrap(&t, 0..t.len(), "**");
        }
    }

    #[test]
    fn enter_goes_on_with_the_list() {
        for (s, n) in [("- a", Some("- ")), ("  * a", Some("  * ")), ("9. a", Some("10. ")), ("- [x] a", Some("- [ ] ")), ("> a", Some("> ")), ("- ", Some("")), ("- [ ] ", Some("")), ("a", None), ("-", None)] {
            assert_eq!(next_item(&u(s)).as_deref(), n, "{s}");
        }
    }

    #[test]
    fn buttons_add_and_take_away() {
        let t = u("make bold");
        assert_eq!(wrap(&t, 5..9, "**"), (5..9, "**bold**".into(), 7..11));
        let t = u("make **bold**");
        assert_eq!(wrap(&t, 7..11, "**"), (5..13, "bold".into(), 5..9));
        assert_eq!(wrap(&t, 5..13, "**"), (5..13, "bold".into(), 5..9));
        assert_eq!(wrap(&t, 7..11, "*").1, "*bold*");
        assert_eq!(prefix("a\rb", "- "), "- a\r- b");
        assert_eq!(prefix("- a\r- b", "- "), "a\rb");
        assert_eq!(prefix("- a", "- [ ] "), "- [ ] a");
        assert_eq!(prefix("- [x] a", "- "), "- a");
        for (from, to) in [("a", "# a"), ("# a", "## a"), ("## a", "### a"), ("### a", "a")] {
            assert_eq!(prefix(from, "# "), to);
        }
        assert_eq!(prefix("", "- "), "- ");
    }
}
