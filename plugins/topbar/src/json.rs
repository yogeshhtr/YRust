//! Reads JSON, as much of it as the web answers need (weather, lyrics). No Windows calls.

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

const DEEPEST: usize = 40;

impl Json {
    pub fn parse(text: &str) -> Option<Json> {
        let mut p = Parser { b: text.trim_start_matches('\u{FEFF}').as_bytes(), i: 0 };
        let v = p.value(0)?;
        p.space();
        (p.i == p.b.len()).then_some(v)
    }

    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(v) => v.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn list(&self) -> &[Json] {
        match self {
            Json::Arr(v) => v,
            _ => &[],
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn num(&self) -> Option<f64> {
        match self {
            Json::Num(n) => Some(*n),
            _ => None,
        }
    }
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.b.get(self.i).is_some_and(|c| b" \t\r\n".contains(c)) {
            self.i += 1;
        }
    }

    /// Takes `c`, with the space before it.
    fn eat(&mut self, c: u8) -> bool {
        self.space();
        let is = self.b.get(self.i) == Some(&c);
        self.i += is as usize;
        is
    }

    fn word(&mut self, w: &str, v: Json) -> Option<Json> {
        self.b[self.i..].starts_with(w.as_bytes()).then(|| {
            self.i += w.len();
            v
        })
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        self.space();
        match *self.b.get(self.i)? {
            _ if depth > DEEPEST => None,
            b'n' => self.word("null", Json::Null),
            b't' => self.word("true", Json::Bool(true)),
            b'f' => self.word("false", Json::Bool(false)),
            b'"' => self.string().map(Json::Str),
            b'[' => {
                self.i += 1;
                let mut v = vec![];
                if self.eat(b']') {
                    return Some(Json::Arr(v));
                }
                loop {
                    v.push(self.value(depth + 1)?);
                    if self.eat(b']') {
                        return Some(Json::Arr(v));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            b'{' => {
                self.i += 1;
                let mut v = vec![];
                if self.eat(b'}') {
                    return Some(Json::Obj(v));
                }
                loop {
                    self.space();
                    let k = self.string()?;
                    if !self.eat(b':') {
                        return None;
                    }
                    v.push((k, self.value(depth + 1)?));
                    if self.eat(b'}') {
                        return Some(Json::Obj(v));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            _ => {
                let from = self.i;
                while self.b.get(self.i).is_some_and(|c| b"+-.eE0123456789".contains(c)) {
                    self.i += 1;
                }
                std::str::from_utf8(&self.b[from..self.i]).ok()?.parse().ok().map(Json::Num)
            }
        }
    }

    fn hex(&mut self) -> Option<u32> {
        let s = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
        self.i += 4;
        u32::from_str_radix(s, 16).ok()
    }

    fn string(&mut self) -> Option<String> {
        if self.b.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut out = vec![];
        loop {
            let c = *self.b.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
                    let ch = match e {
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'b' | b'f' => ' ',
                        b'u' => {
                            let mut u = self.hex()?;
                            if (0xD800..0xDC00).contains(&u) && self.b[self.i..].starts_with(b"\\u") {
                                self.i += 2;
                                let low = self.hex()?;
                                u = 0x10000 + ((u - 0xD800) << 10) + (low.wrapping_sub(0xDC00) & 0x3FF);
                            }
                            char::from_u32(u).unwrap_or('\u{FFFD}')
                        }
                        e => e as char,
                    };
                    out.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
                }
                c => out.push(c),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_web_sends() {
        let j = Json::parse(r#" {"a": [1, -2.5e1, true, null, "x\"\n\u0928\ud83d\ude00é"], "b": {"c": {}} , "d": []} "#).unwrap();
        let a = j.get("a").unwrap().list();
        assert_eq!((a[0].num(), a[1].num(), &a[2], &a[3]), (Some(1.0), Some(-25.0), &Json::Bool(true), &Json::Null));
        assert_eq!(a[4].text(), Some("x\"\nन😀é"));
        assert_eq!(j.get("b").and_then(|b| b.get("c")), Some(&Json::Obj(vec![])));
        assert_eq!((j.get("d").unwrap().list().len(), j.get("e")), (0, None));
    }

    #[test]
    fn junk_is_no_answer() {
        for s in ["", "{", "[1,]", "{\"a\" 1}", "[1] x", "\"\\", "\"\\u12", "nul", "-", "<html>", "\"\\ud800"] {
            assert_eq!(Json::parse(s), None, "{s}");
        }
        assert_eq!(Json::parse(&"[".repeat(100_000)), None);
    }
}
