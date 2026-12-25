//! The programmer page: whole numbers in four bases, bit operators.

/// Operators by rising precedence: or, xor, and, shifts, then + -, * /, ^.
/// None = bad expression or no finite result.
pub fn eval(s: &str) -> Option<f64> {
    let s = s.replace(',', ".").replace('×', "*").replace('÷', "/").replace('−', "-");
    let s: Vec<char> = s.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if s.len() > 1000 {
        return None; // also bounds the recursion below
    }
    let mut p = Parser { s, i: 0, depth: 0 };
    let v = p.or()?;
    (p.i == p.s.len() && v.is_finite()).then_some(v)
}

fn int(v: f64) -> Option<i64> {
    (v.fract() == 0.0 && v.abs() < 9e15).then_some(v as i64)
}

struct Parser {
    s: Vec<char>,
    i: usize,
    depth: u32,
}

impl Parser {
    fn eat(&mut self, word: &str) -> bool {
        let n = word.chars().count();
        let hit = self.s.len() >= self.i + n && self.s[self.i..self.i + n].iter().copied().eq(word.chars());
        if hit {
            self.i += n;
        }
        hit
    }
    fn or(&mut self) -> Option<f64> {
        let mut v = self.xor()?;
        while self.eat("or") || self.eat("|") {
            v = (int(v)? | int(self.xor()?)?) as f64;
        }
        Some(v)
    }
    fn xor(&mut self) -> Option<f64> {
        let mut v = self.and()?;
        while self.eat("xor") {
            v = (int(v)? ^ int(self.and()?)?) as f64;
        }
        Some(v)
    }
    fn and(&mut self) -> Option<f64> {
        let mut v = self.shift()?;
        while self.eat("and") || self.eat("&") {
            v = (int(v)? & int(self.shift()?)?) as f64;
        }
        Some(v)
    }
    fn shift(&mut self) -> Option<f64> {
        let mut v = self.sum()?;
        loop {
            let left = self.eat("<<");
            if !left && !self.eat(">>") {
                return Some(v);
            }
            let (a, n) = (int(v)?, int(self.sum()?).filter(|n| (0..63).contains(n))?);
            v = if left { a.checked_mul(1i64 << n)? } else { a >> n } as f64;
        }
    }
    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?;
        loop {
            if self.eat("+") {
                v += self.product()?;
            } else if self.eat("-") {
                v -= self.product()?;
            } else {
                return Some(v);
            }
        }
    }
    fn product(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        loop {
            if self.eat("*") {
                v *= self.unary()?;
            } else if self.eat("/") {
                v /= self.unary()?;
            } else if self.eat("mod") {
                v %= self.unary()?;
            } else {
                return Some(v);
            }
        }
    }
    fn unary(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 100 {
            return None; // a pasted wall of brackets must not overflow the stack
        }
        let v = if self.eat("-") {
            -self.unary()?
        } else if self.eat("+") {
            self.unary()?
        } else if self.eat("~") {
            !int(self.unary()?)? as f64
        } else {
            self.power()?
        };
        self.depth -= 1;
        Some(v)
    }
    fn power(&mut self) -> Option<f64> {
        let mut v = self.atom()?;
        loop {
            if self.eat("%") {
                v /= 100.0;
            } else if self.eat("!") {
                let n = int(v).filter(|n| (0..=170).contains(n))?;
                v = (1..=n).map(|i| i as f64).product();
            } else {
                break;
            }
        }
        if self.eat("^") {
            v = v.powf(self.unary()?);
        }
        Some(v)
    }
    fn atom(&mut self) -> Option<f64> {
        if self.eat("(") {
            let v = self.or()?;
            return self.eat(")").then_some(v);
        }
        for (prefix, radix) in [("0x", 16), ("0b", 2), ("0o", 8)] {
            if self.eat(prefix) {
                let start = self.i;
                // "0xffand1": the a of "and" is not a hex digit
                while self.s.get(self.i).is_some_and(|c| c.is_digit(radix)) && !self.s[self.i..].starts_with(&['a', 'n', 'd']) {
                    self.i += 1;
                }
                return i64::from_str_radix(&self.s[start..self.i].iter().collect::<String>(), radix).ok().map(|v| v as f64);
            }
        }
        let start = self.i;
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == '.') {
            self.i += 1;
        }
        self.s[start..self.i].iter().collect::<String>().parse().ok()
    }
}

/// Whole numbers that `int` counts as exact keep every digit. The output parses back with `eval`.
pub fn show(v: f64) -> String {
    int(v).map_or_else(|| super::engine::num(v), |n| n.to_string())
}

/// The result in base 16, 10, 8 and 2; empty for fractions. Negative numbers as their 64 bits.
pub fn bases(v: f64) -> [String; 4] {
    int(v).map_or_else(Default::default, |i| [format!("{i:X}"), i.to_string(), format!("{i:o}"), format!("{i:b}")])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_with_precedence() {
        for (s, v) in [("1+2*3", "7"), ("-2^2", "-4"), ("2^3^2", "512"), ("50%*200", "100"), ("(1+2)×3", "9"), ("5!", "120"), ("0xff and 0x0f", "15"),
            ("0xFFand1", "1"), ("1<<4|1", "17"), ("6 xor 3", "5"), ("7 mod 4", "3"), ("~0", "-1"), ("0b101 or 0o10", "13")] {
            assert_eq!(eval(s).map(show).as_deref(), Some(v), "{s}");
        }
        for s in ["", "1/0", "1+", "(1", "abc", "1.5 and 1", "1<<99", "200!", &"(".repeat(10_000), &"~".repeat(999)] {
            assert_eq!(eval(s), None, "{s}");
        }
        assert_eq!(bases(255.0), ["FF", "255", "377", "11111111"]);
        assert_eq!(bases(0.5)[0], "");
    }
}
