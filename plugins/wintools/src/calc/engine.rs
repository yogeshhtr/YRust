//! The maths of the calculator, after Yogi Calc: natural typing (`2πr`, `3(x+1)`, `sin 30`), saved values and functions,
//! integrals, derivatives, sums, limits and equations. No Windows calls.
use super::calculus::{self, F};
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::{E, PI, TAU};
use std::rc::Rc;

pub type Res<T> = Result<T, String>;

/// Every function name the parser knows.
const FUNCS: [&str; 55] = [
    "sin", "cos", "tan", "cot", "sec", "csc", "asin", "acos", "atan", "acot", "atan2", "sinh", "cosh", "tanh", "asinh", "acosh", "atanh",
    "ln", "log", "log2", "log10", "exp", "sqrt", "cbrt", "root", "abs", "floor", "ceil", "round", "trunc", "sign", "gamma", "fact", "nCr",
    "nPr", "gcd", "lcm", "min", "max", "mod", "hypot", "deg", "rad", "mean", "avg", "erf", "frac", "sum", "prod", "int", "der", "der2",
    "lim", "solve", "beta",
];
/// Functions whose first argument is a formula, worked out for many values of a variable.
const SPECIAL: [&str; 7] = ["int", "der", "der2", "lim", "sum", "prod", "solve"];
/// Steps one answer may take: a double integral of a sum must end in an error, not in a hung window.
const FUEL: u64 = 20_000_000;

fn constant(name: &str) -> Option<f64> {
    Some(match name {
        "pi" => PI,
        "tau" => TAU,
        "e" => E,
        "phi" => (1.0 + 5f64.sqrt()) / 2.0,
        "inf" => f64::INFINITY,
        "g0" => 9.80665,
        "c0" => 299_792_458.0,
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq)]
enum Node {
    Num(f64),
    Var(String),
    /// `-` negate, `!` factorial, `%` percent, `°` degrees
    Un(char, Box<Node>),
    Bin(char, Box<Node>, Box<Node>),
    Call(String, Vec<Node>),
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Id(String),
    Op(char),
}

/// The calculator's own signs as plain ones, and commas: outside brackets `1,234.5` is grouping and `0,5` a decimal comma;
/// inside brackets a comma separates values.
fn normalize(s: &str) -> Vec<char> {
    let s = s.replace("⁻¹", "^(-1)").replace("**", "^");
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::with_capacity(c.len() + 8);
    let mut depth = 0;
    for (i, &ch) in c.iter().enumerate() {
        match ch {
            '×' | '·' => out.push('*'),
            '÷' => out.push('/'),
            '−' | '–' => out.push('-'),
            '＝' => out.push('='),
            'π' => out.extend(" pi ".chars()),
            '∞' => out.extend(" inf ".chars()),
            'τ' => out.extend(" tau ".chars()),
            'φ' => out.extend(" phi ".chars()),
            '²' => out.extend("^2".chars()),
            '³' => out.extend("^3".chars()),
            ',' if depth == 0 && i > 0 && c[i - 1].is_ascii_digit() => {
                let digits = c[i + 1..].iter().take_while(|d| d.is_ascii_digit()).count();
                if digits != 3 {
                    out.push('.');
                }
            }
            _ => {
                match ch {
                    '(' | '[' => depth += 1,
                    ')' | ']' => depth -= 1,
                    _ => {}
                }
                out.push(ch);
            }
        }
    }
    out
}

struct Parser<'a> {
    toks: Vec<Tok>,
    p: usize,
    depth: u32,
    names: &'a dyn Fn(&str) -> bool, // saved values
    fns: &'a dyn Fn(&str) -> bool,   // saved functions
}

impl Parser<'_> {
    fn known(&self, w: &str) -> bool {
        FUNCS.contains(&w) || constant(w).is_some() || matches!(w, "Ans" | "x" | "y") || (self.names)(w) || (self.fns)(w)
    }

    /// `xsin` is x and sin; an unknown word stays one name.
    fn split(&self, w: &str, out: &mut Vec<Tok>) {
        let whole = self.known(w) || w.chars().count() == 1 || w.contains(|c: char| c.is_ascii_digit() || c == '_');
        if !whole {
            for (i, _) in w.char_indices().skip(1).collect::<Vec<_>>().into_iter().rev() {
                if self.known(&w[..i]) {
                    out.push(Tok::Id(w[..i].to_string()));
                    return self.split(&w[i..], out);
                }
            }
        }
        out.push(Tok::Id(w.to_string()));
    }

    fn tokenize(&mut self, s: &[char]) -> Res<()> {
        let mut toks = Vec::new();
        let digit = |i: usize| s.get(i).is_some_and(char::is_ascii_digit);
        let mut i = 0;
        while i < s.len() {
            let c = s[i];
            let from = i;
            if c.is_whitespace() {
                i += 1;
            } else if c.is_ascii_digit() || (c == '.' && digit(i + 1)) {
                while digit(i) || s.get(i) == Some(&'.') {
                    i += 1;
                }
                // 1.5E-3 takes a capital E: a small e is Euler's number
                if s.get(i) == Some(&'E') {
                    let j = i + 1 + matches!(s.get(i + 1), Some('-' | '+')) as usize;
                    if digit(j) {
                        i = j;
                        while digit(i) {
                            i += 1;
                        }
                    }
                }
                let t: String = s[from..i].iter().collect();
                toks.push(Tok::Num(t.parse().map_err(|_| format!("Bad number: {t}"))?));
            } else if c.is_alphabetic() || c == '_' {
                while s.get(i).is_some_and(|c| c.is_alphanumeric() || *c == '_') {
                    i += 1;
                }
                self.split(&s[from..i].iter().collect::<String>(), &mut toks);
            } else if "+-*/^(),!%|=°√;[]".contains(c) {
                toks.push(Tok::Op(match c {
                    ';' => ',',
                    '[' => '(',
                    ']' => ')',
                    c => c,
                }));
                i += 1;
            } else {
                return Err(format!("I don't understand '{c}'"));
            }
        }
        self.toks = toks;
        Ok(())
    }

    fn is(&self, c: char) -> bool {
        self.toks.get(self.p) == Some(&Tok::Op(c))
    }

    fn eat(&mut self, c: char) -> bool {
        let hit = self.is(c);
        self.p += hit as usize;
        hit
    }

    /// A closing bracket; missing ones at the very end are forgiven.
    fn close(&mut self) -> Res<()> {
        if self.eat(')') || self.p >= self.toks.len() { Ok(()) } else { Err("Expected ')'".into()) }
    }

    fn expr(&mut self) -> Res<Node> {
        let mut a = self.term()?;
        loop {
            let op = if self.eat('+') {
                '+'
            } else if self.eat('-') {
                '-'
            } else {
                return Ok(a);
            };
            a = Node::Bin(op, Box::new(a), Box::new(self.term()?));
        }
    }

    fn starts_value(&self) -> bool {
        matches!(self.toks.get(self.p), Some(Tok::Num(_) | Tok::Id(_) | Tok::Op('(' | '√')))
    }

    fn term(&mut self) -> Res<Node> {
        let mut a = self.unary()?;
        loop {
            if self.eat('*') {
                a = Node::Bin('*', Box::new(a), Box::new(self.unary()?));
            } else if self.eat('/') {
                a = Node::Bin('/', Box::new(a), Box::new(self.unary()?));
            } else if matches!(self.toks.get(self.p), Some(Tok::Id(w)) if w == "mod") {
                self.p += 1; // 7 mod 4
                a = Node::Call("mod".into(), vec![a, self.unary()?]);
            } else if self.starts_value() {
                a = Node::Bin('*', Box::new(a), Box::new(self.power()?)); // 2x, 3(x+1)
            } else {
                return Ok(a);
            }
        }
    }

    fn unary(&mut self) -> Res<Node> {
        self.depth += 1;
        if self.depth > 100 {
            return Err("Too many brackets".into()); // the recursion must not overflow the stack
        }
        let v = if self.eat('-') {
            Node::Un('-', Box::new(self.unary()?))
        } else if self.eat('+') {
            self.unary()?
        } else {
            self.power()?
        };
        self.depth -= 1;
        Ok(v)
    }

    fn power(&mut self) -> Res<Node> {
        let base = self.postfix()?;
        // right to left, and 2^-3 works
        Ok(if self.eat('^') { Node::Bin('^', Box::new(base), Box::new(self.unary()?)) } else { base })
    }

    fn postfix(&mut self) -> Res<Node> {
        let mut a = self.primary()?;
        while let Some(c) = ['!', '%', '°'].into_iter().find(|&c| self.is(c)) {
            self.p += 1;
            a = Node::Un(c, Box::new(a));
        }
        Ok(a)
    }

    fn primary(&mut self) -> Res<Node> {
        let Some(t) = self.toks.get(self.p).cloned() else { return Err("The formula ends too early".into()) };
        self.p += 1;
        match t {
            Tok::Num(v) => Ok(Node::Num(v)),
            Tok::Id(name) => {
                let func = FUNCS.contains(&name.as_str());
                if (func || (self.fns)(&name)) && self.eat('(') {
                    let mut args = Vec::new();
                    if !self.is(')') {
                        args.push(self.expr()?);
                        while self.eat(',') {
                            args.push(self.expr()?);
                        }
                    }
                    self.close()?;
                    return Ok(Node::Call(name, args));
                }
                if func && !SPECIAL.contains(&name.as_str()) && !(self.names)(&name) {
                    // sin x, ln 2, sin -30: without brackets a function takes the next power
                    if self.starts_value() || self.is('-') {
                        self.depth += 1;
                        if self.depth > 100 {
                            return Err("Too many functions".into());
                        }
                        let arg = if self.is('-') { self.unary()? } else { self.power()? };
                        self.depth -= 1;
                        return Ok(Node::Call(name, vec![arg]));
                    }
                    return Err(format!("{name} needs a value, like {name}(30)"));
                }
                Ok(Node::Var(name))
            }
            Tok::Op('(') => {
                let e = self.expr()?;
                self.close()?;
                Ok(e)
            }
            Tok::Op('|') => {
                let e = self.expr()?;
                if !self.eat('|') {
                    return Err("Missing '|'".into());
                }
                Ok(Node::Call("abs".into(), vec![e]))
            }
            Tok::Op('√') => {
                self.depth += 1;
                if self.depth > 100 {
                    return Err("Too many roots".into());
                }
                let a = self.postfix()?;
                self.depth -= 1;
                Ok(Node::Call("sqrt".into(), vec![a]))
            }
            Tok::Op(c) => Err(format!("Unexpected '{c}'")),
        }
    }
}

/// The variable a special function runs over, and whether it was named: `int(f, t, 0, 1)`.
fn bound(name: &str, args: &[Node]) -> (String, bool) {
    let long = if matches!(name, "int" | "sum" | "prod") { 4 } else { 3 };
    match args.get(1) {
        Some(Node::Var(v)) if args.len() == long => (v.clone(), true),
        _ => (if matches!(name, "sum" | "prod") { "n" } else { "x" }.into(), false),
    }
}

/// Names in a formula that are neither constants nor bound by an integral or a sum.
fn free(n: &Node, skip: &mut Vec<String>, out: &mut Vec<String>) {
    match n {
        Node::Num(_) => {}
        Node::Var(v) => {
            if constant(v).is_none() && !skip.contains(v) && !out.contains(v) {
                out.push(v.clone());
            }
        }
        Node::Un(_, a) => free(a, skip, out),
        Node::Bin(_, a, b) => {
            free(a, skip, out);
            free(b, skip, out);
        }
        Node::Call(name, args) if SPECIAL.contains(&name.as_str()) && !args.is_empty() => {
            let (v, named) = bound(name, args);
            skip.push(v);
            free(&args[0], skip, out);
            skip.pop();
            args[if named { 2 } else { 1 }..].iter().for_each(|a| free(a, skip, out));
        }
        Node::Call(_, args) => args.iter().for_each(|a| free(a, skip, out)),
    }
}

struct UserFn {
    params: Vec<String>,
    body: Node,
    text: String,
}

/// One answer. `value` is None for a saved function or a true/false.
#[derive(Debug, PartialEq)]
pub struct Out {
    pub text: String,
    pub value: Option<f64>,
    pub note: String,
}

pub struct Engine {
    pub deg: bool,
    pub vars: BTreeMap<String, f64>,
    fns: HashMap<String, Rc<UserFn>>,
    depth: u32, // user functions within each other
    level: u32, // nodes within each other
    fuel: u64,
    quiet: u32, // inside a formula tried at many points: 1/0 is a hole there, not an error
}

impl Default for Engine {
    fn default() -> Self {
        Engine { deg: true, vars: BTreeMap::new(), fns: HashMap::new(), depth: 0, level: 0, fuel: FUEL, quiet: 0 }
    }
}

fn is_name(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl Engine {
    fn parse_with(&self, s: &str, extra: &[String]) -> Res<Node> {
        let s = normalize(s);
        if s.len() > 1000 {
            return Err("Too long".into());
        }
        let names = |w: &str| self.vars.contains_key(w) || extra.iter().any(|e| e == w);
        let fns = |w: &str| self.fns.contains_key(w);
        let mut p = Parser { toks: Vec::new(), p: 0, depth: 0, names: &names, fns: &fns };
        p.tokenize(&s)?;
        if p.toks.is_empty() {
            return Err("Type something first".into());
        }
        let n = p.expr()?;
        match p.toks.get(p.p) {
            None => Ok(n),
            Some(Tok::Op(c)) => Err(format!("Unexpected '{c}'")),
            Some(_) => Err("Something is missing between two values".into()),
        }
    }

    fn parse(&self, s: &str) -> Res<Node> {
        self.parse_with(s, &[])
    }

    /// The value of a plain sum. Nothing is remembered.
    pub fn value(&mut self, s: &str) -> Res<f64> {
        let n = self.parse(s)?;
        self.fuel = FUEL;
        let v = self.eval(&n)?;
        if v.is_nan() { Err("No real answer".into()) } else { Ok(v) }
    }

    /// The answer shown while typing; None for what takes long (an integral) or is not finished.
    pub fn live(&mut self, s: &str) -> Option<f64> {
        let heavy = |n: &str| s.contains(&format!("{n}("));
        if s.contains(['=', '＝']) || SPECIAL.into_iter().any(heavy) {
            return None;
        }
        self.value(s).ok()
    }

    pub fn functions(&self) -> Vec<String> {
        let mut v: Vec<String> = self.fns.values().map(|f| f.text.clone()).collect();
        v.sort();
        v
    }

    pub fn forget_names(&mut self) {
        self.vars.clear();
        self.fns.clear();
    }

    /// `f(x, y) = x^2 + y`: (name, parameters) of the left side.
    fn signature(left: &str) -> Option<(String, Vec<String>)> {
        let (name, rest) = left.trim().split_once('(')?;
        let params: Vec<String> = rest.trim().strip_suffix(')')?.split(',').map(|p| p.trim().to_string()).collect();
        (is_name(name.trim()) && params.iter().all(|p| is_name(p))).then(|| (name.trim().to_string(), params))
    }

    pub fn define(&mut self, line: &str) -> Res<String> {
        let (left, right) = line.split_once('=').ok_or("Write a function like f(x) = x^2 + 1")?;
        let (name, params) = Self::signature(left).ok_or("Write a function like f(x) = x^2 + 1")?;
        if FUNCS.contains(&name.as_str()) || constant(&name).is_some() {
            return Err(format!("'{name}' is already a built-in name"));
        }
        let body = self.parse_with(right, &params)?;
        let text = format!("{name}({}) = {}", params.join(", "), right.trim());
        self.fns.insert(name.clone(), Rc::new(UserFn { params, body, text }));
        Ok(name)
    }

    /// Works out one line: a sum, `a = 5`, `f(x) = …` or an equation.
    pub fn run(&mut self, line: &str) -> Res<Out> {
        self.fuel = FUEL;
        let line = line.trim().replace('＝', "=");
        let Some((left, right)) = line.split_once('=') else {
            let v = self.value(&line)?;
            self.vars.insert("Ans".into(), v);
            return Ok(Out { text: grouped(v), value: Some(v), note: String::new() });
        };
        if right.contains('=') {
            return Err("Use only one =".into());
        }
        if Self::signature(left).is_some_and(|(n, _)| !FUNCS.contains(&n.as_str())) {
            let name = self.define(&line)?;
            return Ok(Out { text: self.fns[&name].text.clone(), value: None, note: format!("Saved. Use it anywhere, e.g. {name}(2)") });
        }
        let name = left.trim();
        if is_name(name) && !FUNCS.contains(&name) && constant(name).is_none() {
            if let Ok(n) = self.parse(right) {
                let mut names = Vec::new();
                free(&n, &mut Vec::new(), &mut names);
                if names.iter().all(|v| self.vars.contains_key(v)) {
                    let v = self.eval(&n)?;
                    if v.is_nan() {
                        return Err("No real answer".into());
                    }
                    self.vars.insert(name.into(), v);
                    self.vars.insert("Ans".into(), v);
                    return Ok(Out { text: format!("{name} = {}", grouped(v)), value: Some(v), note: format!("Saved as '{name}'") });
                }
            }
        }
        self.equation(left, right)
    }

    fn equation(&mut self, left: &str, right: &str) -> Res<Out> {
        let h = Node::Bin('-', Box::new(self.parse(left)?), Box::new(self.parse(right)?));
        let mut names = Vec::new();
        free(&h, &mut Vec::new(), &mut names);
        let mut unknown: Vec<&String> = names.iter().filter(|n| !self.vars.contains_key(*n)).collect();
        // x may have been given a value earlier, but an equation in x asks for x
        let x = "x".to_string();
        if unknown.is_empty() && names.contains(&x) {
            unknown.push(&x);
        }
        let v = match unknown[..] {
            [] => {
                let d = self.eval(&h)?;
                let text = if d.abs() < 1e-9 { "True" } else { "False" };
                return Ok(Out { text: text.into(), value: None, note: format!("left − right = {}", num(d)) });
            }
            [v] => v.clone(),
            _ => return Err(format!("More than one unknown: {}", unknown.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "))),
        };
        let roots = self.over(&v, &h, |f| {
            let mut all = calculus::roots(f, -100.0, 100.0, 8000)?;
            for r in calculus::roots(f, -1e5, 1e5, 20000)? {
                if r.abs() > 100.0 && !all.iter().any(|a| (a - r).abs() < 1e-7 * r.abs()) {
                    all.push(r);
                }
            }
            if all.is_empty() {
                all.push(calculus::near(f, 1.0)?);
            }
            all.sort_by(|a, b| a.abs().total_cmp(&b.abs())); // of many, those nearest to zero
            Ok(all)
        })?;
        let mut first: Vec<f64> = roots.iter().copied().take(6).collect();
        first.sort_by(f64::total_cmp);
        self.vars.insert("Ans".into(), first[0]);
        let shown: Vec<String> = first.iter().map(|r| format!("{v} = {}", num(*r))).collect();
        let note = match roots.len() {
            1 => String::new(),
            n if n > 6 => format!("{n} solutions found, 6 of them shown"),
            n => format!("{n} real solutions"),
        };
        Ok(Out { text: shown.join("  or  "), value: Some(first[0]), note })
    }

    /// Hands `run` the formula as a function of `name`; the name gets its old value back afterwards.
    fn over<T>(&mut self, name: &str, body: &Node, run: impl FnOnce(F) -> Res<T>) -> Res<T> {
        let old = self.vars.get(name).copied();
        self.quiet += 1;
        let out = run(&mut |x| {
            match self.vars.get_mut(name) {
                Some(v) => *v = x,
                None => {
                    self.vars.insert(name.to_string(), x);
                }
            }
            self.eval(body)
        });
        self.quiet -= 1;
        match old {
            Some(v) => self.vars.insert(name.to_string(), v),
            None => self.vars.remove(name),
        };
        out
    }

    fn eval(&mut self, n: &Node) -> Res<f64> {
        if self.level > 800 {
            return Err("Too deeply nested".into()); // the stack holds more, but not without end
        }
        self.level += 1;
        let v = self.step(n);
        self.level -= 1;
        v
    }

    fn step(&mut self, n: &Node) -> Res<f64> {
        self.fuel = self.fuel.checked_sub(1).ok_or("That takes too long to work out")?;
        Ok(match n {
            Node::Num(v) => *v,
            Node::Var(name) => match self.vars.get(name).copied().or_else(|| constant(name)) {
                Some(v) => v,
                None if name == "Ans" => 0.0,
                None if name.chars().count() == 1 => return Err(format!("'{name}' has no value. Give it one: {name} = 5")),
                None => return Err(format!("Unknown name '{name}'")),
            },
            Node::Un(op, a) => {
                let a = self.eval(a)?;
                match op {
                    '-' => -a,
                    '%' => a / 100.0,
                    '!' => factorial(a),
                    _ if self.deg => a, // °
                    _ => a.to_radians(),
                }
            }
            Node::Bin(op, a, b) => {
                let (a, b) = (self.eval(a)?, self.eval(b)?);
                match op {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    '/' if b == 0.0 && self.quiet == 0 => return Err("Can't divide by zero".into()),
                    '/' => a / b,
                    _ => power(a, b),
                }
            }
            Node::Call(name, args) => self.call(name, args)?,
        })
    }

    fn call(&mut self, name: &str, args: &[Node]) -> Res<f64> {
        if let Some(f) = self.fns.get(name).cloned() {
            return self.user(name, &f, args);
        }
        if SPECIAL.contains(&name) {
            return self.special(name, args);
        }
        let a = args.iter().map(|a| self.eval(a)).collect::<Res<Vec<f64>>>()?;
        let wants = match name {
            "atan2" | "root" | "beta" | "nCr" | "nPr" | "mod" => 2..=2,
            "log" | "round" => 1..=2,
            "gcd" | "lcm" | "min" | "max" | "mean" | "avg" | "hypot" => 1..=usize::MAX,
            _ => 1..=1,
        };
        if !wants.contains(&a.len()) {
            return Err(format!("{name} takes {} value{}", wants.start(), if *wants.start() == 1 { "" } else { "s" }));
        }
        let x = a[0];
        let deg = self.deg;
        let back = |v: f64| if deg { v.to_degrees() } else { v };
        Ok(match name {
            "sin" | "cos" | "tan" => trig(name, x, deg),
            "cot" => 1.0 / trig("tan", x, deg),
            "sec" => 1.0 / trig("cos", x, deg),
            "csc" => 1.0 / trig("sin", x, deg),
            "asin" => back(x.asin()),
            "acos" => back(x.acos()),
            "atan" => back(x.atan()),
            "acot" => back(if x == 0.0 { PI / 2.0 } else { (1.0 / x).atan() }),
            "atan2" => back(x.atan2(a[1])),
            "sinh" => x.sinh(),
            "cosh" => x.cosh(),
            "tanh" => x.tanh(),
            "asinh" => x.asinh(),
            "acosh" => x.acosh(),
            "atanh" => x.atanh(),
            "ln" => x.ln(),
            "log" if a.len() == 2 => x.ln() / a[1].ln(),
            "log" | "log10" => x.log10(),
            "log2" => x.log2(),
            "exp" => x.exp(),
            "sqrt" => x.sqrt(),
            "cbrt" => x.cbrt(),
            "root" => power(x, 1.0 / a[1]),
            "abs" => x.abs(),
            "floor" => x.floor(),
            "ceil" => x.ceil(),
            "trunc" => x.trunc(),
            "frac" => x.fract(),
            "round" => {
                let k = 10f64.powf(a.get(1).copied().unwrap_or(0.0));
                (x * k).round() / k
            }
            "sign" => if x == 0.0 { 0.0 } else { x.signum() },
            "gamma" => gamma(x),
            "beta" => gamma(x) * gamma(a[1]) / gamma(x + a[1]),
            "fact" => factorial(x),
            "nCr" => choose(x, a[1]),
            "nPr" => arrange(x, a[1]),
            "gcd" => a[1..].iter().try_fold(x.abs(), |g, v| gcd(g, *v))?,
            "lcm" => a[1..].iter().try_fold(x.abs(), |m, v| gcd(m, *v).map(|g| if g == 0.0 { 0.0 } else { (m * v).abs() / g }))?,
            "min" => a.iter().copied().fold(f64::INFINITY, f64::min),
            "max" => a.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            "mean" | "avg" => a.iter().sum::<f64>() / a.len() as f64,
            "mod" => modulo(x, a[1]),
            "hypot" => a.iter().map(|v| v * v).sum::<f64>().sqrt(),
            "deg" => x.to_degrees(),
            "rad" => x.to_radians(),
            "erf" => erf(x),
            _ => return Err(format!("Unknown function {name}")),
        })
    }

    fn user(&mut self, name: &str, f: &UserFn, args: &[Node]) -> Res<f64> {
        if args.len() != f.params.len() {
            return Err(format!("{name} takes {} value(s)", f.params.len()));
        }
        if self.depth > 20 {
            return Err(format!("{name} calls itself too deeply"));
        }
        let values = args.iter().map(|a| self.eval(a)).collect::<Res<Vec<f64>>>()?;
        let old: Vec<Option<f64>> = f.params.iter().zip(values).map(|(p, v)| self.vars.insert(p.clone(), v)).collect();
        self.depth += 1;
        let out = self.eval(&f.body);
        self.depth -= 1;
        for (p, v) in f.params.iter().zip(old) {
            match v {
                Some(v) => self.vars.insert(p.clone(), v),
                None => self.vars.remove(p),
            };
        }
        out
    }

    /// Integrals, sums and the like. They work in radians: the slope of sin(x) is cos(x).
    fn special(&mut self, name: &str, args: &[Node]) -> Res<f64> {
        let Some(body) = args.first() else { return Err(format!("{name} needs a formula")) };
        let (v, named) = bound(name, args);
        let limits = args[if named { 2 } else { 1 }..].iter().map(|a| self.eval(a)).collect::<Res<Vec<f64>>>()?;
        let usage = match name {
            "int" if limits.len() != 2 => "int(formula, from, to), e.g. int(x^2, 0, 1)",
            "sum" | "prod" if limits.len() != 2 => "sum(formula, from, to), e.g. sum(n^2, 1, 10)",
            "der" | "der2" if limits.len() != 1 => "der(formula, at), e.g. der(x^3, 2)",
            "lim" if limits.len() != 1 => "lim(formula, to), e.g. lim(sin(x)/x, 0)",
            _ => "",
        };
        if !usage.is_empty() {
            return Err(usage.into());
        }
        let deg = std::mem::replace(&mut self.deg, false);
        let out = self.over(&v, body, |f| match name {
            "int" => calculus::integral(f, limits[0], limits[1]),
            "der" => calculus::slope(f, limits[0]).map(calculus::clean),
            "der2" => calculus::curve(f, limits[0]).map(calculus::clean),
            "lim" => calculus::limit(f, limits[0]).map(calculus::clean),
            "sum" => calculus::sum(f, limits[0], limits[1]),
            "prod" => calculus::product(f, limits[0], limits[1]),
            _ => calculus::near(f, limits.first().copied().unwrap_or(1.0)),
        });
        self.deg = deg;
        out
    }
}

/// Exact at the angles a pocket calculator gets right: sin 180° = 0, and tan 90° has no value.
fn trig(name: &str, x: f64, deg: bool) -> f64 {
    let r = if deg { x.rem_euclid(360.0) } else { f64::NAN };
    let exact = |table: &[(f64, f64)]| table.iter().find(|t| t.0 == r).map(|t| t.1);
    let hit = match name {
        "sin" => exact(&[(0.0, 0.0), (30.0, 0.5), (90.0, 1.0), (150.0, 0.5), (180.0, 0.0), (210.0, -0.5), (270.0, -1.0), (330.0, -0.5)]),
        "cos" => exact(&[(0.0, 1.0), (60.0, 0.5), (90.0, 0.0), (120.0, -0.5), (180.0, -1.0), (240.0, -0.5), (270.0, 0.0), (300.0, 0.5)]),
        _ => exact(&[(0.0, 0.0), (45.0, 1.0), (90.0, f64::NAN), (135.0, -1.0), (180.0, 0.0), (225.0, 1.0), (270.0, f64::NAN), (315.0, -1.0)]),
    };
    let a = if deg { x.to_radians() } else { x };
    hit.unwrap_or_else(|| {
        let v = match name {
            "sin" => a.sin(),
            "cos" => a.cos(),
            _ => a.tan(),
        };
        if v.abs() < 1e-15 { 0.0 } else { v }
    })
}

fn power(a: f64, b: f64) -> f64 {
    if a < 0.0 && b.fract() != 0.0 {
        let inv = 1.0 / b;
        let odd = (inv - inv.round()).abs() < 1e-9 && inv.round() % 2.0 != 0.0;
        return if odd { -(-a).powf(b) } else { f64::NAN }; // (-8)^(1/3) = -2
    }
    a.powf(b)
}

fn factorial(a: f64) -> f64 {
    if a.fract() != 0.0 {
        return gamma(a + 1.0);
    }
    match a {
        a if a < 0.0 => f64::NAN,
        a if a > 170.0 => f64::INFINITY,
        a => (1..=a as u32).map(f64::from).product(),
    }
}

fn gamma(x: f64) -> f64 {
    const G: [f64; 9] = [
        0.999_999_999_999_809_9, 676.520_368_121_885_1, -1_259.139_216_722_402_8, 771.323_428_777_653_1, -176.615_029_162_140_6,
        12.507_343_278_686_905, -0.138_571_095_265_720_12, 9.984_369_578_019_572e-6, 1.505_632_735_149_311_6e-7,
    ];
    if x.fract() == 0.0 {
        return if x <= 0.0 { f64::NAN } else { factorial(x - 1.0) };
    }
    if x < 0.5 {
        return PI / ((PI * x).sin() * gamma(1.0 - x));
    }
    let x = x - 1.0;
    let t = x + 7.5;
    let a = G.iter().enumerate().skip(1).fold(G[0], |a, (i, g)| a + g / (x + i as f64));
    TAU.sqrt() * t.powf(x + 0.5) * (-t).exp() * a
}

fn choose(n: f64, r: f64) -> f64 {
    if n.fract() != 0.0 || r.fract() != 0.0 {
        return gamma(n + 1.0) / (gamma(r + 1.0) * gamma(n - r + 1.0));
    }
    if r < 0.0 || r > n {
        return 0.0;
    }
    let k = r.min(n - r);
    if k > 1e5 {
        return f64::INFINITY;
    }
    (1..=k as u32).fold(1.0, |v, i| v * (n - k + f64::from(i)) / f64::from(i)).round()
}

fn arrange(n: f64, r: f64) -> f64 {
    if n.fract() != 0.0 || r.fract() != 0.0 {
        return gamma(n + 1.0) / gamma(n - r + 1.0);
    }
    if r < 0.0 || r > n {
        return 0.0;
    }
    if r > 1e5 {
        return f64::INFINITY;
    }
    (0..r as u32).fold(1.0, |v, i| v * (n - f64::from(i)))
}

/// The rest with the sign of the divisor. 0.1 is stored a little too large, so 0.3 mod 0.1 left almost 0.1: a rest that differs
/// from 0 or from the divisor by no more than the rounding of `a` is 0.
fn modulo(a: f64, b: f64) -> f64 {
    let (r, slack) = (a - b * (a / b).floor(), a.abs() * 2.0 * f64::EPSILON);
    let whole = slack < b.abs() * 1e-3 && (r.abs() <= slack || (b - r).abs() <= slack);
    if whole { 0.0 } else { r }
}

fn gcd(a: f64, b: f64) -> Res<f64> {
    if a.fract() != 0.0 || b.fract() != 0.0 || a.abs() > 9e15 || b.abs() > 9e15 {
        return Err("gcd and lcm need whole numbers".into());
    }
    let (mut a, mut b) = (a.abs() as u64, b.abs() as u64);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    Ok(a as f64)
}

fn erf(x: f64) -> f64 {
    if x < 0.0 {
        return -erf(-x);
    }
    if x > 6.0 {
        return 1.0;
    }
    if x < 3.0 {
        let (mut sum, mut term) = (x, x);
        for k in 1..200 {
            term *= -x * x / f64::from(k);
            let add = term / f64::from(2 * k + 1);
            sum += add;
            if add.abs() < 1e-17 * sum.abs() {
                break;
            }
        }
        return 2.0 / PI.sqrt() * sum;
    }
    let t = (1..=60).rev().fold(x, |t, k| x + f64::from(k) / 2.0 / t);
    1.0 - (-x * x).exp() / PI.sqrt() / t
}

/// 12 significant digits without trailing zeros; `1.5E20` for very large and very small numbers. The parser reads it back.
pub fn num(v: f64) -> String {
    if v.is_nan() {
        return "undefined".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "∞" } else { "-∞" }.into();
    }
    let a = v.abs();
    if a < 1e15 && v.fract() == 0.0 {
        return (v as i64).to_string();
    }
    let s = format!("{v:.11e}");
    if !(1e-9..1e15).contains(&a) {
        let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
        return format!("{}E{e}", m.trim_end_matches('0').trim_end_matches('.'));
    }
    s.parse::<f64>().unwrap_or(v).to_string()
}

/// With thousands commas, for the result line.
pub fn grouped(v: f64) -> String {
    let s = num(v);
    if s.contains(['E', '∞', 'u']) {
        return s;
    }
    let (sign, body) = s.strip_prefix('-').map_or(("", s.as_str()), |b| ("-", b));
    let (int, frac) = body.split_once('.').map_or((body, String::new()), |(i, f)| (i, format!(".{f}")));
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("{sign}{out}{frac}")
}

/// Engineering notation: the exponent is a multiple of 3 (12.5E3 = 12.5 k).
pub fn eng(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return num(v);
    }
    let e = (v.abs().log10() / 3.0).floor() as i32 * 3;
    let m = v / 10f64.powi(e);
    let m = format!("{m:.6}");
    let m = m.trim_end_matches('0').trim_end_matches('.');
    if e == 0 {
        return m.into();
    }
    let prefix = [(-12, "p"), (-9, "n"), (-6, "µ"), (-3, "m"), (3, "k"), (6, "M"), (9, "G"), (12, "T")].iter().find(|p| p.0 == e);
    format!("{m}E{e}{}", prefix.map_or(String::new(), |p| format!("  ({m} {})", p.1)))
}

/// The fraction a decimal stands for (continued fractions), when its denominator is at most `max`.
fn fraction(v: f64, max: i128) -> Option<(i128, i128)> {
    if !v.is_finite() || v.abs() > 1e12 {
        return None;
    }
    let target = v.abs();
    let (mut x, mut h, mut k) = (target, (0i128, 1i128), (1i128, 0i128));
    for _ in 0..40 {
        let a = x.floor() as i128;
        h = (h.1, a * h.1 + h.0);
        k = (k.1, a * k.1 + k.0);
        if k.1 > max {
            return None;
        }
        if (h.1 as f64 / k.1 as f64 - target).abs() <= 1e-12 * target.max(1.0) {
            return Some((if v < 0.0 { -h.1 } else { h.1 }, k.1));
        }
        let rest = x - a as f64;
        if rest < 1e-15 {
            return None;
        }
        x = 1.0 / rest;
    }
    None
}

/// A short exact form when the number looks like one: 3/4, 2π/3, √2, √3/2.
pub fn exact(v: f64) -> Option<String> {
    if !v.is_finite() || v.fract() == 0.0 {
        return None;
    }
    if let Some((p, q)) = fraction(v, 10_000) {
        return Some(format!("{p}/{q}"));
    }
    if let Some((p, q)) = fraction(v / PI, 1000).filter(|f| f.0 != 0) {
        let p = match p {
            1 => String::new(),
            -1 => "-".into(),
            p => p.to_string(),
        };
        return Some(if q == 1 { format!("{p}π") } else { format!("{p}π/{q}") });
    }
    let (p, q) = fraction(v * v, 10_000).filter(|f| f.0 > 0 && f.0 * f.1 < 1_000_000_000)?;
    // √(p/q) = √(p·q)/q, with the square factors taken out: √12/4 is √3/2
    let (mut inner, mut outer, mut f) = (p * q, 1, 2);
    while f * f <= inner {
        while inner % (f * f) == 0 {
            inner /= f * f;
            outer *= f;
        }
        f += 1;
    }
    let (mut a, mut b) = (outer, q);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let (top, den) = (outer / a, q / a);
    let head = if top == 1 { format!("√{inner}") } else { format!("{top}√{inner}") };
    let sign = if v < 0.0 { "-" } else { "" };
    Some(if den == 1 { format!("{sign}{head}") } else { format!("{sign}{head}/{den}") })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(s: &str, deg: bool) -> f64 {
        Engine { deg, ..Default::default() }.value(s).unwrap_or_else(|e| panic!("{s}: {e}"))
    }

    fn near(s: &str, want: f64, tol: f64) {
        let got = ev(s, false);
        assert!((got - want).abs() <= tol * want.abs().max(1.0), "{s}: expected {want}, got {got}");
    }

    #[test]
    fn natural_typing() {
        for (s, v) in [("2+3*4", 14.0), ("-2^2", -4.0), ("2^-1", 0.5), ("2(3+4)", 14.0), ("2π", TAU), ("2pi", TAU), ("5!", 120.0), ("20%", 0.2), ("√16", 4.0),
            ("(-8)^(1/3)", -2.0), ("3E2", 300.0), ("1.5E-3", 0.0015), ("e", E), ("2^2^3", 256.0), ("|3 - 10|", 7.0), ("nCr(5, 2)", 10.0), ("mod(7, 3)", 1.0),
            ("7 mod 4", 3.0), ("0.3 mod 0.1", 0.0), ("1 mod 0.1", 0.0), ("5.5 mod 2", 1.5), ("-7 mod 4", 1.0), ("log(16, 2)", 4.0), ("(1+2", 3.0), ("3×4÷2−1", 5.0), ("5²", 25.0), ("4⁻¹", 0.25), ("1,234.5+1", 1235.5), ("0,1+0,2", 0.3),
            ("lcm(4, 6)", 12.0), ("gcd(4, 6)", 2.0), ("√√16", 2.0), ("sqrt(16", 4.0)] {
            near(s, v, 1e-12);
        }
        for s in ["", "1+", "abc", "1/0", "sin", "2)", "√-1", &"(".repeat(500), &"√".repeat(900), &"sin ".repeat(240)] {
            assert!(Engine::default().value(s).is_err(), "{s}");
        }
    }

    #[test]
    fn degrees_are_exact() {
        for (s, v) in [("sin(30)", 0.5), ("sin 180", 0.0), ("cos(90)", 0.0), ("asin(0.5)", 30.0), ("sin 30", 0.5), ("sin -30", -0.5), ("tan 45", 1.0)] {
            assert!((ev(s, true) - v).abs() < 1e-12, "{s}");
        }
        assert!(Engine::default().value("tan(90)").is_err());
        near("sin(30°)", 0.5, 1e-12);
    }

    #[test]
    fn calculus() {
        near("int(x^2, 0, 1)", 1.0 / 3.0, 1e-12);
        near("int(exp(-x^2), -inf, inf)", PI.sqrt(), 1e-9);
        near("int(exp(-t), t, 0, ∞)", 1.0, 1e-9);
        near("int(x, 1, 0)", -0.5, 1e-12);
        near("der(x^3, 2)", 12.0, 1e-8);
        near("der2(x^3, 2)", 12.0, 1e-5);
        near("lim(sin(x)/x, 0)", 1.0, 1e-8);
        near("lim((1+1/x)^x, inf)", E, 1e-5);
        near("sum(n, 1, 100)", 5050.0, 0.0);
        near("sum(1/n^2, 1, inf)", PI * PI / 6.0, 1e-8);
        near("sum(1/n!, 0, inf)", E, 1e-12);
        near("prod(n, 1, 5)", 120.0, 0.0);
        near("solve(x^2 - 2, 1)", 2f64.sqrt(), 1e-12);
        near("gamma(0.5)", PI.sqrt(), 1e-12);
        near("erf(1)", 0.842_700_792_949_714_9, 1e-12);
        assert!(Engine::default().value("lim(1/x, 0)").is_err());
    }

    #[test]
    fn names_functions_and_equations() {
        let mut e = Engine::default();
        assert_eq!(e.run("a = 12").unwrap().text, "a = 12");
        assert_eq!(e.run("2a").unwrap().text, "24");
        assert_eq!(e.run("Ans+1").unwrap().text, "25");
        assert!(e.run("f(x) = x^2 + 1").unwrap().note.starts_with("Saved"));
        assert_eq!(e.run("f(3)").unwrap().text, "10");
        assert_eq!(e.functions(), ["f(x) = x^2 + 1"]);
        assert_eq!(e.run("x^2 - 5x + 6 = 0").unwrap().text, "x = 2  or  x = 3");
        assert_eq!(e.run("2+2 = 4").unwrap().text, "True");
        assert!(e.run("x + y = 1").unwrap_err().contains("unknown"));
        assert!(!e.vars.contains_key("x"), "the unknown is not left behind");
        e.run("g(x) = g(x)").ok();
        assert!(e.run("g(1)").is_err());
        assert_eq!(e.live("int(x,0,1)"), None);
        assert_eq!(e.live("2+2"), Some(4.0));
    }

    #[test]
    fn numbers_as_shown() {
        for (v, s) in [(0.1 + 0.2, "0.3"), (1e20, "1E20"), (1.5e-12, "1.5E-12"), (-3.0, "-3"), (2.0 / 3.0, "0.666666666667"), (1e14, "100000000000000")] {
            assert_eq!(num(v), s);
            assert!((ev(s, false) / v - 1.0).abs() < 1e-9, "{s} reads back");
        }
        assert_eq!(grouped(-1234567.891), "-1,234,567.891");
        assert_eq!(grouped(999.0), "999");
        assert_eq!(eng(12500.0), "12.5E3  (12.5 k)");
        for (v, s) in [(0.75, "3/4"), (PI / 2.0, "π/2"), (2f64.sqrt(), "√2"), (3f64.sqrt() / 2.0, "√3/2"), (-0.5, "-1/2")] {
            assert_eq!(exact(v).as_deref(), Some(s));
        }
        assert_eq!(exact(4.0), None);
    }
}
