//! Numerical calculus, after Yogi Calc: integrals (Gauss-Kronrod), slopes (Ridders), limits, series and roots (Brent).
use super::engine::Res;

pub type F<'a> = &'a mut dyn FnMut(f64) -> Res<f64>;

/// Drops numerical noise: 2.9999999999997 is 3.
pub fn clean(v: f64) -> f64 {
    if v.is_finite() && (v - v.round()).abs() < 1e-9 * v.abs().max(1.0) { v.round() } else { v }
}

/// f(x), or the middle of its neighbours where f has a hole (sin(x)/x at 0).
fn safe(f: F, x: f64) -> Res<f64> {
    let v = f(x)?;
    if v.is_finite() {
        return Ok(v);
    }
    let h = 1e-8 * (1.0 + x.abs());
    let w = 0.5 * (f(x - h)? + f(x + h)?);
    Ok(if w.is_finite() { w } else { v })
}

struct Piece {
    a: f64,
    b: f64,
    value: f64,
    error: f64,
}

fn piece(f: F, a: f64, b: f64) -> Res<Piece> {
    // nodes and weights of the 7/15 point rule
    const X: [f64; 7] = [
        0.991_455_371_120_812_6, 0.949_107_912_342_758_5, 0.864_864_423_359_769_1, 0.741_531_185_599_394_4, 0.586_087_235_467_691_1,
        0.405_845_151_377_397_2, 0.207_784_955_007_898_47,
    ];
    const K: [f64; 8] = [
        0.022_935_322_010_529_224, 0.063_092_092_629_978_55, 0.104_790_010_322_250_18, 0.140_653_259_715_525_92, 0.169_004_726_639_267_9,
        0.190_350_578_064_785_4, 0.204_432_940_075_298_9, 0.209_482_141_084_727_82,
    ];
    const G: [f64; 4] = [0.129_484_966_168_869_7, 0.279_705_391_489_276_64, 0.381_830_050_505_118_9, 0.417_959_183_673_469_4];
    let (c, half) = (0.5 * (a + b), 0.5 * (b - a));
    let mid = safe(f, c)?;
    let (mut k, mut g) = (mid * K[7], mid * G[3]);
    for j in 0..7 {
        let s = safe(f, c - half * X[j])? + safe(f, c + half * X[j])?;
        k += K[j] * s;
        if j % 2 == 1 {
            g += G[j / 2] * s;
        }
    }
    Ok(Piece { a, b, value: k * half, error: ((k - g) * half).abs() })
}

/// The integral of f from a to b; either limit may be infinite.
pub fn integral(f: F, a: f64, b: f64) -> Res<f64> {
    if a.is_nan() || b.is_nan() {
        return Err("The limits must be numbers".into());
    }
    if a == b {
        return Ok(0.0);
    }
    if a > b {
        return integral(f, b, a).map(|v| -v);
    }
    // an infinite range is folded onto a finite one
    match (a.is_infinite(), b.is_infinite()) {
        (true, true) => adaptive(&mut |t| { let d = 1.0 - t * t; Ok(f(t / d)? * (1.0 + t * t) / (d * d)) }, -1.0, 1.0),
        (false, true) => adaptive(&mut |t| { let d = 1.0 - t; Ok(f(a + t / d)? / (d * d)) }, 0.0, 1.0),
        (true, false) => adaptive(&mut |t| Ok(f(b - (1.0 - t) / t)? / (t * t)), 0.0, 1.0),
        _ => adaptive(f, a, b),
    }
}

fn adaptive(f: F, lo: f64, hi: f64) -> Res<f64> {
    let mut parts = vec![piece(f, lo, hi)?];
    let sum = |p: &[Piece]| p.iter().fold((0.0, 0.0), |(v, e), p| (v + p.value, e + p.error));
    let (mut total, mut error) = sum(&parts);
    while error > (1e-11 * total.abs()).max(1e-14) && parts.len() < 4000 {
        let worst = (0..parts.len()).max_by(|&i, &j| parts[i].error.total_cmp(&parts[j].error)).unwrap_or(0);
        let (a, b) = (parts[worst].a, parts[worst].b);
        let mid = 0.5 * (a + b);
        if mid <= a || mid >= b {
            break; // cannot be split further
        }
        let (l, r) = (piece(f, a, mid)?, piece(f, mid, b)?);
        total += l.value + r.value - parts[worst].value;
        error += l.error + r.error - parts[worst].error;
        parts[worst] = l;
        parts.push(r);
    }
    let (total, error) = sum(&parts); // added again: no drift from the running sums
    if !total.is_finite() || (parts.len() >= 4000 && error > 1e-3 * total.abs().max(1.0)) {
        return Err("This integral doesn't settle to a number".into());
    }
    Ok(total)
}

/// Ridders' method: extrapolates an estimate whose error goes with h².
fn ridders(h: f64, est: F) -> Res<f64> {
    const N: usize = 10;
    let mut a = [[0.0f64; N]; N];
    let mut h = h;
    a[0][0] = est(h)?;
    let (mut best, mut err) = (a[0][0], f64::MAX);
    for i in 1..N {
        h /= 1.4;
        a[0][i] = est(h)?;
        let mut fac = 1.96;
        for j in 1..=i {
            a[j][i] = (a[j - 1][i] * fac - a[j - 1][i - 1]) / (fac - 1.0);
            fac *= 1.96;
            let e = (a[j][i] - a[j - 1][i]).abs().max((a[j][i] - a[j - 1][i - 1]).abs());
            if e <= err {
                (err, best) = (e, a[j][i]);
            }
        }
        if (a[i][i] - a[i - 1][i - 1]).abs() >= 2.0 * err {
            break;
        }
    }
    Ok(best)
}

/// f'(x)
pub fn slope(f: F, x: f64) -> Res<f64> {
    let d = ridders(0.05 * x.abs().max(1.0), &mut |h| Ok((f(x + h)? - f(x - h)?) / (2.0 * h)))?;
    if d.is_nan() {
        // one side only, at the edge of a domain (√ at 0)
        let e = 1e-6 * x.abs().max(1.0);
        return Ok((f(x + e)? - f(x)?) / e);
    }
    Ok(d)
}

/// f''(x)
pub fn curve(f: F, x: f64) -> Res<f64> {
    let y = f(x)?;
    ridders(0.1 * x.abs().max(1.0), &mut |h| Ok((f(x + h)? - 2.0 * y + f(x - h)?) / (h * h)))
}

/// The limit of g(h) as h falls to 0, extrapolated along h = 1/8, 1/16, ...
fn one_side(g: F) -> Res<f64> {
    const N: usize = 16;
    let mut v = [0.0f64; N];
    for (i, v) in v.iter_mut().enumerate() {
        *v = g(0.125 / f64::from(1u32 << i))?;
    }
    let last = v[N - 1];
    if last.is_infinite() {
        return Ok(last);
    }
    // grows without end: the steps stop shrinking (1/x doubles them, ln x keeps them)
    let growing = last.abs() > 20.0 && (N - 5..N).all(|i| {
        let (d1, d0) = (v[i] - v[i - 1], v[i - 1] - v[i - 2]);
        d1 * d0 > 0.0 && d1.abs() >= 0.9 * d0.abs()
    });
    if growing {
        return Ok(if last > v[N - 2] { f64::INFINITY } else { f64::NEG_INFINITY });
    }
    let (mut best, mut diff) = (last, f64::MAX);
    let mut t = [[f64::NAN; 7]; N];
    for i in 0..N {
        t[i][0] = v[i];
        for j in 1..=i.min(6) {
            t[i][j] = t[i][j - 1] + (t[i][j - 1] - t[i - 1][j - 1]) / (f64::from(1u32 << j) - 1.0);
            let d = (t[i][j] - t[i - 1][j - 1]).abs();
            if d < diff {
                (diff, best) = (d, t[i][j]);
            }
        }
    }
    if best.is_nan() {
        return Ok(v.iter().rev().copied().find(|v| !v.is_nan()).unwrap_or(f64::NAN));
    }
    if diff > 1e-4 * best.abs().max(1.0) {
        return Err("No limit: the values keep jumping around".into());
    }
    Ok(best)
}

/// The limit of f at a (which may be infinite), from both sides.
pub fn limit(f: F, a: f64) -> Res<f64> {
    if a.is_infinite() {
        return one_side(&mut |t| f(a.signum() / (t * t * 64.0)));
    }
    let right = one_side(&mut |h| f(a + h))?;
    let left = one_side(&mut |h| f(a - h))?;
    if left.is_nan() || left == right {
        return Ok(right);
    }
    if right.is_nan() {
        return Ok(left);
    }
    let apart = (left - right).abs() > 1e-6 * left.abs().max(right.abs()).max(1.0);
    if left.is_infinite() || right.is_infinite() || apart {
        let show = |v| super::engine::num(clean(v));
        return Err(format!("No limit: {} from the left, {} from the right", show(left), show(right)));
    }
    Ok(0.5 * (left + right))
}

/// The sum of f(n) for whole n from a to b, which may be infinite.
pub fn sum(f: F, a: f64, b: f64) -> Res<f64> {
    let (from, to) = (a.ceil(), b.floor());
    let endless = to == f64::INFINITY;
    if !from.is_finite() || to.is_nan() || (!endless && to - from > 1e6) {
        return Err("Too many terms".into());
    }
    let (mut s, mut carry, mut n) = (0.0f64, 0.0f64, from);
    let (mut quiet, mut flips, mut prev, mut count) = (0, 0, 0.0f64, 0);
    while (endless && count < 200_000) || (!endless && n <= to) {
        let term = f(n)?;
        // Kahan's sum keeps the digits that adding a small term to a large sum loses
        let y = term - carry;
        let t = s + y;
        carry = (t - s) - y;
        s = t;
        n += 1.0;
        if endless {
            if !s.is_finite() {
                return Err("This series doesn't settle to a number".into());
            }
            quiet = if term.abs() <= 1e-17 * s.abs().max(1e-300) { quiet + 1 } else { 0 };
            if quiet > 30 {
                return Ok(s);
            }
            flips = if term * prev < 0.0 && term.abs() <= prev.abs() { flips + 1 } else { 0 };
            prev = term;
            count += 1;
        }
    }
    if !endless {
        return Ok(s);
    }
    let next = f(n)?;
    if flips > 1000 {
        return Ok(s + 0.5 * next); // alternating: the middle of two partial sums is far closer
    }
    // slow series (1/n²): the tail by Euler-Maclaurin
    let tail = integral(f, n, f64::INFINITY)? + 0.5 * next - slope(f, n)? / 12.0;
    if tail.is_nan() || tail.abs() > 1e-2 * s.abs().max(1.0) {
        return Err("This series doesn't settle to a number".into());
    }
    Ok(s + tail)
}

/// The product of f(n) for whole n from a to b.
pub fn product(f: F, a: f64, b: f64) -> Res<f64> {
    let from = a.ceil();
    let to = if b == f64::INFINITY { from + 1e6 } else { b.floor() };
    if !from.is_finite() || to.is_nan() || to - from > 1e6 {
        return Err("Too many terms".into());
    }
    let (mut p, mut n) = (1.0f64, from);
    while n <= to {
        let t = f(n)?;
        p *= t;
        if p == 0.0 || !p.is_finite() || (b.is_infinite() && (t - 1.0).abs() < 1e-16) {
            break;
        }
        n += 1.0;
    }
    Ok(p)
}

/// Brent's method between a and b, where f changes its sign.
fn brent(f: F, a: f64, b: f64, fa: f64, fb: f64) -> Res<f64> {
    let (mut a, mut b, mut fa, mut fb) = (a, b, fa, fb);
    let (mut c, mut fc, mut d, mut e) = (b, fb, b - a, b - a);
    for _ in 0..200 {
        if (fb > 0.0) == (fc > 0.0) {
            (c, fc, d, e) = (a, fa, b - a, b - a);
        }
        if fc.abs() < fb.abs() {
            (a, b, c) = (b, c, b);
            (fa, fb, fc) = (fb, fc, fb);
        }
        let tol = 2e-16 * b.abs() + 1e-15;
        let m = 0.5 * (c - b);
        if m.abs() <= tol || fb == 0.0 {
            break;
        }
        if e.abs() >= tol && fa.abs() > fb.abs() {
            let s = fb / fa;
            let (mut p, mut q) = if a == c {
                (2.0 * m * s, 1.0 - s)
            } else {
                let (u, r) = (fa / fc, fb / fc);
                (s * (2.0 * m * u * (u - r) - (b - a) * (r - 1.0)), (u - 1.0) * (r - 1.0) * (s - 1.0))
            };
            if p > 0.0 {
                q = -q;
            }
            p = p.abs();
            if 2.0 * p < (3.0 * m * q - (tol * q).abs()).min((e * q).abs()) {
                (e, d) = (d, p / q);
            } else {
                (d, e) = (m, m);
            }
        } else {
            (d, e) = (m, m);
        }
        (a, fa) = (b, fb);
        b += if d.abs() > tol { d } else { tol.copysign(m) };
        fb = f(b)?;
    }
    Ok(b)
}

/// Keeps a root found, once; next to a pole (tan) the sign changes too, but the value there is huge.
fn add(found: &mut Vec<f64>, f: F, r: f64, size: f64) -> Res<()> {
    if f(r)?.abs() <= 1e-7 * size.max(1.0) && !found.iter().any(|a| (a - r).abs() < 1e-7 * (1.0 + r.abs())) {
        found.push(r);
    }
    Ok(())
}

/// Every real root of f in [lo, hi]: sign changes, and places where it only touches zero (x² at 0).
pub fn roots(f: F, lo: f64, hi: f64, samples: usize) -> Res<Vec<f64>> {
    let xs: Vec<f64> = (0..=samples).map(|i| lo + (hi - lo) * i as f64 / samples as f64).collect();
    let ys = xs.iter().map(|&x| f(x)).collect::<Res<Vec<f64>>>()?;
    let mut found: Vec<f64> = Vec::new();
    for i in 0..=samples {
        let y = ys[i];
        if y == 0.0 {
            add(&mut found, f, xs[i], 1.0)?;
            continue;
        }
        let Some(&next) = ys.get(i + 1) else { break };
        if !y.is_finite() || !next.is_finite() {
            continue;
        }
        if y * next < 0.0 {
            let r = brent(f, xs[i], xs[i + 1], y, next)?;
            add(&mut found, f, r, y.abs().min(next.abs()))?;
        } else if i > 0 && ys[i - 1].is_finite() && ys[i - 1] * next > 0.0 && y.abs() <= ys[i - 1].abs() && y.abs() <= next.abs() {
            let m = lowest(f, xs[i - 1], xs[i + 1])?;
            if f(m)?.abs() < 1e-12 * next.abs().max(1.0) {
                add(&mut found, f, m, 1.0)?;
            }
        }
    }
    found.sort_by(f64::total_cmp);
    Ok(found.into_iter().map(|r| if r.abs() < 1e-7 { 0.0 } else { clean(r) }).collect())
}

/// Where |f| is smallest between a and b (golden section).
fn lowest(f: F, a: f64, b: f64) -> Res<f64> {
    let g = (5f64.sqrt() - 1.0) / 2.0;
    let (mut a, mut b) = (a, b);
    let (mut c, mut d) = (b - g * (b - a), a + g * (b - a));
    let (mut fc, mut fd) = (f(c)?.abs(), f(d)?.abs());
    for _ in 0..90 {
        if fc < fd {
            (b, d, fd) = (d, c, fc);
            c = b - g * (b - a);
            fc = f(c)?.abs();
        } else {
            (a, c, fc) = (c, d, fd);
            d = a + g * (b - a);
            fd = f(d)?.abs();
        }
    }
    Ok(0.5 * (a + b))
}

/// A root near `guess`: Newton first, then a widening search for a sign change.
pub fn near(f: F, guess: f64) -> Res<f64> {
    let mut x = guess;
    for _ in 0..60 {
        let y = f(x)?;
        if y == 0.0 {
            return Ok(x);
        }
        let h = 1e-7 * x.abs().max(1.0);
        let d = (f(x + h)? - f(x - h)?) / (2.0 * h);
        let next = x - y / d;
        if !next.is_finite() {
            break;
        }
        if (next - x).abs() < 1e-13 * x.abs().max(1.0) {
            if f(next)?.abs() < 1e-9 * y.abs().max(1.0) {
                return Ok(clean(next));
            }
            break;
        }
        x = next;
    }
    let y = f(guess)?;
    let mut step = 0.1 * guess.abs().max(1.0);
    for _ in 0..80 {
        for to in [guess + step, guess - step] {
            let v = f(to)?;
            if v.is_finite() && y * v < 0.0 {
                let r = brent(f, guess, to, y, v)?;
                if f(r)?.abs() < 1e-6 * y.abs().max(1.0) {
                    return Ok(clean(r));
                }
            }
        }
        step *= 1.3;
    }
    Err("No real solution found".into())
}
