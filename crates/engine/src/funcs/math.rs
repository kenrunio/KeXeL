//! Arithmetic, rounding, trigonometry, totals and matrices.
use super::*;
use crate::eval::{num, text};

pub(crate) fn opt(a: &[Val], i: usize, d: f64) -> Result<f64, E> { match a.get(i) { None | Some(Val::Empty) => Ok(d), Some(v) => num(v) } }
pub(crate) fn ok(x: f64) -> R { if x.is_finite() { Ok(Val::Num(x)) } else { Err(E::Num) } }
fn p10(d: i32) -> f64 { 10f64.powi(d) }
fn scaled(x: f64, d: i32) -> f64 { if d >= 0 { x * p10(d) } else { x / p10(-d) } }
fn unscaled(x: f64, d: i32) -> f64 { if d >= 0 { x / p10(d) } else { x * p10(-d) } }
/// Halves go away from zero. A value a hair under a half, such as 1.005 × 100, counts as the half it was typed as.
pub fn round_half(x: f64, d: i32) -> f64 {
    let t = scaled(x.abs(), d);
    if !t.is_finite() || t >= 4.5e15 { return x; }
    unscaled((t * (1.0 + 4.0 * f64::EPSILON) + 0.5).floor(), d).copysign(x)
}
pub fn round_to(x: f64, d: i32, up: bool) -> f64 {
    let t = scaled(x.abs(), d);
    if !t.is_finite() || t >= 4.5e15 { return x; }
    let n = t.round();
    let t = if (t - n).abs() <= t * 4.0 * f64::EPSILON { n } else if up { t.ceil() } else { t.floor() };
    unscaled(t, d).copysign(x)
}
fn whole_ratio(x: f64, s: f64, up: bool) -> f64 { let q = x / s; let n = q.round(); (if (q - n).abs() <= q.abs() * 4.0 * f64::EPSILON { n } else if up { q.ceil() } else { q.floor() }) * s }
pub fn modulo(x: f64, y: f64) -> f64 { let r = x - y * (x / y).floor(); if r.abs() >= y.abs() || (r != 0.0 && (r < 0.0) != (y < 0.0)) { 0.0 } else { r } }
pub fn fact(n: f64) -> f64 { (2..=n as u64).fold(1.0, |a, k| a * k as f64) }
pub fn combin(n: f64, k: f64) -> f64 { let k = k.min(n - k); let mut r = 1.0; let mut i = 1.0; while i <= k { r = r * (n - k + i) / i; i += 1.0 } r.round() }
fn gcd(a: f64, b: f64) -> f64 { if b == 0.0 { a } else { gcd(b, a % b) } }

pub fn matrix(ev: &Ev, v: &Val) -> Result<(usize, usize, Vec<f64>), E> {
    let a = ev.arr(v)?;
    let mut o = Vec::with_capacity(a.v.len());
    for x in &a.v { match x { Val::Num(x) => o.push(*x), Val::Err(e) => return Err(*e), _ => return Err(E::Value) } }
    Ok((a.rows, a.cols, o))
}
/// Gauss-Jordan with row swaps: the determinant, and the inverse when there is one.
pub fn invert(n: usize, m: &[f64]) -> (f64, Option<Vec<f64>>) {
    let mut a = m.to_vec();
    let mut b: Vec<f64> = (0..n * n).map(|i| (i / n == i % n) as u8 as f64).collect();
    let mut det = 1.0;
    for i in 0..n {
        let p = (i..n).max_by(|x, y| a[x * n + i].abs().total_cmp(&a[y * n + i].abs())).unwrap();
        if a[p * n + i] == 0.0 { return (0.0, None); }
        if p != i { for k in 0..n { a.swap(p * n + k, i * n + k); b.swap(p * n + k, i * n + k) } det = -det }
        let d = a[i * n + i]; det *= d;
        for k in 0..n { a[i * n + k] /= d; b[i * n + k] /= d }
        for r in 0..n { if r != i { let f = a[r * n + i]; if f != 0.0 { for k in 0..n { a[r * n + k] -= f * a[i * n + k]; b[r * n + k] -= f * b[i * n + k] } } } }
    }
    (det, Some(b))
}
fn pairs(ev: &Ev, a: &[Val], f: fn(f64, f64) -> f64) -> R {
    let (x, y) = (ev.arr(&a[0])?, ev.arr(&a[1])?);
    if x.v.len() != y.v.len() { return Err(E::NA); }
    let mut t = 0.0;
    for p in x.v.iter().zip(&y.v) { match p { (Val::Err(e), _) | (_, Val::Err(e)) => return Err(*e), (Val::Num(a), Val::Num(b)) => t += f(*a, *b), _ => {} } }
    ok(t)
}
fn rnd() -> f64 {
    use std::cell::Cell;
    use std::hash::{BuildHasher, Hasher};
    thread_local!(static S: Cell<u64> = Cell::new(std::collections::hash_map::RandomState::new().build_hasher().finish() | 1));
    S.with(|s| { let mut x = s.get(); x ^= x << 13; x ^= x >> 7; x ^= x << 17; s.set(x); (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64 })
}
macro_rules! one { ($r:ident, $s:literal, $f:expr, $d:literal) => { $r.e($s, ALL, |_, a| { let f: fn(f64) -> f64 = $f; ok(f(num(&a[0])?)) }, $d) } }

pub(crate) fn add(r: &mut Reg) {
    r.e("SUM(number1,[number2],...)", 0, |ev, a| ok(ev.agg(a)?.sum), "Adds numbers.");
    r.e("PRODUCT(number1,[number2],...)", 0, |ev, a| { let v = ev.nums(a)?; ok(if v.is_empty() { 0.0 } else { v.iter().product() }) }, "Multiplies numbers together.");
    r.e("SUMSQ(number1,[number2],...)", 0, |ev, a| ok(ev.nums(a)?.iter().map(|x| x * x).sum()), "Adds the squares of numbers.");
    r.e("SUMPRODUCT(array1,[array2],...)", 0, |ev, a| {
        let v = a.iter().map(|x| ev.arr(x)).collect::<Result<Vec<_>, _>>()?;
        if v.iter().any(|x| x.rows != v[0].rows || x.cols != v[0].cols) { return Err(E::Value); }
        let mut t = 0.0;
        for i in 0..v[0].v.len() { let mut p = 1.0; for x in &v { match &x.v[i] { Val::Num(n) => p *= n, Val::Err(e) => return Err(*e), _ => p = 0.0 } } t += p }
        ok(t)
    }, "Multiplies matching items, then adds the results.");
    one!(r, "ABS(number)", f64::abs, "The number without its sign.");
    one!(r, "SIGN(number)", |x| if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 }, "1, 0 or -1 for positive, zero or negative.");
    one!(r, "INT(number)", |x| { let n = x.round(); if crate::eval::near(x, n) { n } else { x.floor() } }, "Rounds down to a whole number.");
    one!(r, "SQRT(number)", f64::sqrt, "Square root.");
    one!(r, "SQRTPI(number)", |x| (x * std::f64::consts::PI).sqrt(), "Square root of a number times pi.");
    one!(r, "EXP(number)", f64::exp, "e raised to a power.");
    one!(r, "LN(number)", f64::ln, "Natural logarithm.");
    one!(r, "LOG10(number)", f64::log10, "Base-10 logarithm.");
    r.e("LOG(number,[base])", ALL, |_, a| { let (x, b) = (num(&a[0])?, opt(a, 1, 10.0)?); if x <= 0.0 || b <= 0.0 { return Err(E::Num); } if b == 1.0 { return Err(E::Div0); } ok(if b == 10.0 { x.log10() } else if b == 2.0 { x.log2() } else { x.ln() / b.ln() }) }, "Logarithm to a chosen base.");
    r.e("POWER(number,power)", ALL, |_, a| crate::eval::pow(num(&a[0])?, num(&a[1])?), "A number raised to a power.");
    r.e("PI()", 0, |_, _| ok(std::f64::consts::PI), "The number pi.");
    one!(r, "SIN(number)", f64::sin, "Sine of an angle in radians.");
    one!(r, "COS(number)", f64::cos, "Cosine of an angle in radians.");
    one!(r, "TAN(number)", f64::tan, "Tangent of an angle in radians.");
    one!(r, "SEC(number)", |x| 1.0 / x.cos(), "Secant.");
    one!(r, "CSC(number)", |x| 1.0 / x.sin(), "Cosecant.");
    one!(r, "COT(number)", |x| 1.0 / x.tan(), "Cotangent.");
    one!(r, "SECH(number)", |x| 1.0 / x.cosh(), "Hyperbolic secant.");
    one!(r, "CSCH(number)", |x| 1.0 / x.sinh(), "Hyperbolic cosecant.");
    one!(r, "COTH(number)", |x| 1.0 / x.tanh(), "Hyperbolic cotangent.");
    one!(r, "ASIN(number)", f64::asin, "Angle whose sine is the number.");
    one!(r, "ACOS(number)", f64::acos, "Angle whose cosine is the number.");
    one!(r, "ATAN(number)", f64::atan, "Angle whose tangent is the number.");
    one!(r, "ACOT(number)", |x| std::f64::consts::FRAC_PI_2 - x.atan(), "Angle whose cotangent is the number.");
    one!(r, "ACOTH(number)", |x| (1.0 / x).atanh(), "Inverse hyperbolic cotangent.");
    r.e("ATAN2(x_num,y_num)", ALL, |_, a| { let (x, y) = (num(&a[0])?, num(&a[1])?); if x == 0.0 && y == 0.0 { Err(E::Div0) } else { ok(y.atan2(x)) } }, "Angle to a point.");
    one!(r, "SINH(number)", f64::sinh, "Hyperbolic sine.");
    one!(r, "COSH(number)", f64::cosh, "Hyperbolic cosine.");
    one!(r, "TANH(number)", f64::tanh, "Hyperbolic tangent.");
    one!(r, "ASINH(number)", f64::asinh, "Inverse hyperbolic sine.");
    one!(r, "ACOSH(number)", f64::acosh, "Inverse hyperbolic cosine.");
    one!(r, "ATANH(number)", f64::atanh, "Inverse hyperbolic tangent.");
    one!(r, "DEGREES(angle)", f64::to_degrees, "Radians to degrees.");
    one!(r, "RADIANS(angle)", f64::to_radians, "Degrees to radians.");
    r.e("ROUND(number,num_digits)", ALL, |_, a| ok(round_half(num(&a[0])?, num(&a[1])? as i32)), "Rounds to a number of digits.");
    r.e("ROUNDUP(number,num_digits)", ALL, |_, a| ok(round_to(num(&a[0])?, num(&a[1])? as i32, true)), "Rounds away from zero.");
    r.e("ROUNDDOWN(number,num_digits)", ALL, |_, a| ok(round_to(num(&a[0])?, num(&a[1])? as i32, false)), "Rounds towards zero.");
    r.e("TRUNC(number,[num_digits])", ALL, |_, a| ok(round_to(num(&a[0])?, opt(a, 1, 0.0)? as i32, false)), "Cuts off decimals.");
    r.e("MOD(number,divisor)", ALL, |_, a| { let (x, y) = (num(&a[0])?, num(&a[1])?); if y == 0.0 { Err(E::Div0) } else { ok(modulo(x, y)) } }, "Remainder after dividing.");
    r.e("QUOTIENT(numerator,denominator)", ALL, |_, a| { let (x, y) = (num(&a[0])?, num(&a[1])?); if y == 0.0 { Err(E::Div0) } else { ok((x / y).trunc()) } }, "Whole part of a division.");
    r.e("CEILING(number,significance)", ALL, |_, a| { let (x, s) = (num(&a[0])?, num(&a[1])?); if s == 0.0 || x == 0.0 { return ok(0.0); } if x > 0.0 && s < 0.0 { return Err(E::Num); } ok(whole_ratio(x, s, true)) }, "Rounds up to a multiple.");
    r.e("FLOOR(number,significance)", ALL, |_, a| { let (x, s) = (num(&a[0])?, num(&a[1])?); if x == 0.0 { return ok(0.0); } if s == 0.0 { return Err(E::Div0); } if x > 0.0 && s < 0.0 { return Err(E::Num); } ok(whole_ratio(x, s, false)) }, "Rounds down to a multiple.");
    fn cf(a: &[Val], up: bool) -> R { let (x, s, m) = (num(&a[0])?, opt(a, 1, 1.0)?.abs(), opt(a, 2, 0.0)?); if s == 0.0 { return ok(0.0); } ok(if x < 0.0 && m != 0.0 { -whole_ratio(-x, s, up) } else { whole_ratio(x, s, up) }) }
    r.e("CEILING.MATH(number,[significance],[mode])", ALL, |_, a| cf(a, true), "Rounds up to a multiple.");
    r.e("FLOOR.MATH(number,[significance],[mode])", ALL, |_, a| cf(a, false), "Rounds down to a multiple.");
    r.e("CEILING.PRECISE(number,[significance])", ALL, |_, a| cf(a, true), "Rounds up to a multiple.");
    r.e("FLOOR.PRECISE(number,[significance])", ALL, |_, a| cf(a, false), "Rounds down to a multiple.");
    r.e("MROUND(number,multiple)", ALL, |_, a| { let (x, m) = (num(&a[0])?, num(&a[1])?); if x == 0.0 || m == 0.0 { return ok(0.0); } if x * m < 0.0 { return Err(E::Num); } ok(round_half(x / m, 0) * m) }, "Rounds to the nearest multiple.");
    one!(r, "EVEN(number)", |x| (2.0 * (x.abs() / 2.0).ceil()).copysign(x), "Rounds away from zero to an even number.");
    one!(r, "ODD(number)", |x| if x == 0.0 { 1.0 } else { (2.0 * ((x.abs() - 1.0) / 2.0).ceil().max(0.0) + 1.0).copysign(x) }, "Rounds away from zero to an odd number.");
    r.e("FACT(number)", ALL, |_, a| { let n = num(&a[0])?.trunc(); if n < 0.0 || n > 170.0 { Err(E::Num) } else { ok(fact(n)) } }, "Factorial.");
    r.e("FACTDOUBLE(number)", ALL, |_, a| { let mut n = num(&a[0])?.trunc(); if n < -1.0 || n > 300.0 { return Err(E::Num); } let mut p = 1.0; while n > 1.0 { p *= n; n -= 2.0 } ok(p) }, "Product of every second number down to 1 or 2.");
    r.e("COMBIN(number,number_chosen)", ALL, |_, a| { let (n, k) = (num(&a[0])?.trunc(), num(&a[1])?.trunc()); if n < 0.0 || k < 0.0 || k > n { Err(E::Num) } else { ok(combin(n, k)) } }, "Ways to choose items, in any order.");
    r.e("COMBINA(number,number_chosen)", ALL, |_, a| { let (n, k) = (num(&a[0])?.trunc(), num(&a[1])?.trunc()); if n < 0.0 || k < 0.0 { Err(E::Num) } else if k == 0.0 { ok(1.0) } else { ok(combin(n + k - 1.0, k)) } }, "Ways to choose items when they can repeat.");
    r.e("GCD(number1,[number2],...)", 0, |ev, a| { let mut g = 0.0; for x in ev.nums(a)? { if x < 0.0 { return Err(E::Num); } g = gcd(g, x.trunc()) } ok(g) }, "Largest number that divides them all.");
    r.e("LCM(number1,[number2],...)", 0, |ev, a| { let mut l = 1.0; for x in ev.nums(a)? { if x < 0.0 { return Err(E::Num); } if x.trunc() == 0.0 { return ok(0.0); } l = l / gcd(l, x.trunc()) * x.trunc() } ok(l) }, "Smallest number they all divide.");
    r.e("MULTINOMIAL(number1,[number2],...)", 0, |ev, a| { let v = ev.nums(a)?; if v.iter().any(|x| *x < 0.0) { return Err(E::Num); } let (mut t, mut p) = (0.0, 1.0); for x in v { t += x.trunc(); p *= combin(t, x.trunc()) } ok(p) }, "Factorial of a sum over the product of factorials.");
    r.e("RAND()", 0, |_, _| ok(rnd()), "A random number from 0 up to 1.");
    r.e("RANDBETWEEN(bottom,top)", ALL, |_, a| { let (l, h) = (num(&a[0])?.ceil(), num(&a[1])?.floor()); if l > h { Err(E::Num) } else { ok(l + (rnd() * (h - l + 1.0)).floor()) } }, "A random whole number in a range.");
    r.e("RANDARRAY([rows],[columns],[min],[max],[whole_number])", ALL, |_, a| {
        let (h, w, l, u, i) = (opt(a, 0, 1.0)?, opt(a, 1, 1.0)?, opt(a, 2, 0.0)?, opt(a, 3, 1.0)?, opt(a, 4, 0.0)? != 0.0);
        if h < 1.0 || w < 1.0 || l > u || h * w > 2e7 { return Err(E::Value); }
        Ok(Arr::new(h as usize, w as usize, (0..h as usize * w as usize).map(|_| Val::Num(if i { l + (rnd() * (u - l + 1.0)).floor() } else { l + rnd() * (u - l) })).collect()))
    }, "A block of random numbers.");
    r.e("ROMAN(number,[form])", ALL, |_, a| {
        let mut n = num(&a[0])? as i32; if !(0..4000).contains(&n) { return Err(E::Value); }
        let mut s = String::new();
        for (v, t) in [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] { while n >= v { s.push_str(t); n -= v } }
        Ok(s.into())
    }, "Writes a number in Roman numerals.");
    r.e("ARABIC(text)", ALL, |_, a| {
        let s = text(&a[0])?.trim().to_uppercase(); let (s, g) = s.strip_prefix('-').map_or((s.as_str(), 1.0), |x| (x, -1.0));
        let mut v = Vec::new(); for c in s.chars() { v.push(match c { 'I' => 1.0, 'V' => 5.0, 'X' => 10.0, 'L' => 50.0, 'C' => 100.0, 'D' => 500.0, 'M' => 1000.0, _ => return Err(E::Value) }) }
        ok(g * v.iter().enumerate().map(|(i, x)| if v.get(i + 1).map_or(false, |n| n > x) { -x } else { *x }).sum::<f64>())
    }, "Reads Roman numerals.");
    r.e("BASE(number,radix,[min_length])", ALL, |_, a| {
        let (mut n, b, l) = (num(&a[0])?.trunc(), num(&a[1])?.trunc(), opt(a, 2, 0.0)?);
        if n < 0.0 || n >= 9007199254740992.0 || !(2.0..=36.0).contains(&b) || !(0.0..=255.0).contains(&l) { return Err(E::Num); }
        let mut s = Vec::new(); while n > 0.0 { s.push(std::char::from_digit((n % b) as u32, b as u32).unwrap().to_ascii_uppercase()); n = (n / b).floor() }
        if s.is_empty() { s.push('0') } while s.len() < l as usize { s.push('0') }
        Ok(s.iter().rev().collect::<String>().into())
    }, "Writes a number in another base.");
    r.e("DECIMAL(text,radix)", ALL, |_, a| { let b = num(&a[1])? as u32; if !(2..=36).contains(&b) { return Err(E::Num); } let mut n = 0.0; for c in text(&a[0])?.trim().chars() { n = n * b as f64 + c.to_digit(b).ok_or(E::Num)? as f64 } ok(n) }, "Reads a number written in another base.");
    r.e("SERIESSUM(x,n,m,coefficients)", 0b0111, |ev, a| { let (x, n, m) = (num(&a[0])?, num(&a[1])?, num(&a[2])?); ok(ev.nums(&a[3..4])?.iter().enumerate().map(|(i, c)| c * x.powf(n + i as f64 * m)).sum()) }, "Sum of a power series.");
    r.e("SUMX2MY2(array_x,array_y)", 0, |ev, a| pairs(ev, a, |x, y| x * x - y * y), "Sum of the differences of squares.");
    r.e("SUMX2PY2(array_x,array_y)", 0, |ev, a| pairs(ev, a, |x, y| x * x + y * y), "Sum of the sums of squares.");
    r.e("SUMXMY2(array_x,array_y)", 0, |ev, a| pairs(ev, a, |x, y| (x - y) * (x - y)), "Sum of squared differences.");
    r.e("MDETERM(array)", 0, |ev, a| { let (h, w, m) = matrix(ev, &a[0])?; if h != w { Err(E::Value) } else { ok(invert(h, &m).0) } }, "Determinant of a square block.");
    r.e("MINVERSE(array)", 0, |ev, a| { let (h, w, m) = matrix(ev, &a[0])?; if h != w { return Err(E::Value); } let v = invert(h, &m).1.ok_or(E::Num)?; Ok(Arr::new(h, h, v.into_iter().map(Val::Num).collect())) }, "Inverse of a square block.");
    r.e("MMULT(array1,array2)", 0, |ev, a| {
        let ((h, k, x), (k2, w, y)) = (matrix(ev, &a[0])?, matrix(ev, &a[1])?); if k != k2 { return Err(E::Value); }
        let mut o = vec![0.0; h * w]; for i in 0..h { for j in 0..k { let f = x[i * k + j]; for c in 0..w { o[i * w + c] += f * y[j * w + c] } } }
        Ok(Arr::new(h, w, o.into_iter().map(Val::Num).collect()))
    }, "Matrix product.");
    r.e("MUNIT(dimension)", ALL, |_, a| { let n = num(&a[0])?; if !(1.0..=2000.0).contains(&n) { return Err(E::Value); } let n = n as usize; Ok(Arr::new(n, n, (0..n * n).map(|i| Val::Num((i / n == i % n) as u8 as f64)).collect())) }, "Identity matrix.");
}
