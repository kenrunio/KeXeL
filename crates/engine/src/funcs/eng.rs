//! Number bases, bits, units, complex numbers, Bessel functions.
use super::dist::gamma;
use super::math::{ok, opt};
use super::*;
use crate::eval::{num, text};
use std::f64::consts::PI;

fn read(v: &Val, base: u32) -> Result<i64, E> { let t = text(v)?; if t.len() > 10 { return Err(E::Num); } if t.is_empty() { return Ok(0); } let n = i64::from_str_radix(&t, base).map_err(|_| E::Num)?; if n < 0 { return Err(E::Num); } let full = (base as i64).pow(10); Ok(if n >= full / 2 { n - full } else { n }) }
fn write(n: i64, base: i64, a: &[Val], i: usize) -> R {
    let full = base.pow(10); if n >= full / 2 || n < -full / 2 { return Err(E::Num); }
    let mut m = if n < 0 { n + full } else { n }; let mut s = String::new(); while m > 0 { s.insert(0, std::char::from_digit((m % base) as u32, base as u32).unwrap().to_ascii_uppercase()); m /= base } if s.is_empty() { s.push('0') }
    if n >= 0 { let p = opt(a, i, s.len() as f64)?.trunc(); if p < s.len() as f64 || p > 10.0 { return Err(E::Num); } s = "0".repeat(p as usize - s.len()) + &s } Ok(s.into())
}
type C = (f64, f64);
fn cread(v: &Val) -> Result<(C, char), E> {
    if let Val::Num(x) = v { return Ok(((*x, 0.0), 'i')); }
    let t = text(v)?.replace(' ', ""); if t.is_empty() { return Ok(((0.0, 0.0), 'i')); }
    let u = t.chars().last().unwrap(); if u != 'i' && u != 'j' { return Ok(((t.parse().map_err(|_| E::Num)?, 0.0), 'i')); }
    let b = &t[..t.len() - 1]; let k = b.char_indices().filter(|(i, c)| *i > 0 && (*c == '+' || *c == '-') && !b[..*i].ends_with(['e', 'E'])).last().map_or(0, |x| x.0);
    let im = match &b[k..] { "" | "+" => 1.0, "-" => -1.0, s => s.parse().map_err(|_| E::Num)? }; Ok(((if k > 0 { b[..k].parse().map_err(|_| E::Num)? } else { 0.0 }, im), u))
}
fn cshow(c: C, u: char) -> R {
    if !c.0.is_finite() || !c.1.is_finite() { return Err(E::Num); } let g = crate::numfmt::general; let (a, b) = (g(c.0), g(c.1)); if b == "0" { return Ok(a.into()); }
    let im = match b.as_str() { "1" => u.to_string(), "-1" => format!("-{u}"), b => format!("{b}{u}") }; Ok(if a == "0" { im } else if im.starts_with('-') { a + &im } else { format!("{a}+{im}") }.into())
}
fn mul(a: C, b: C) -> C { (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0) }
fn cdiv(a: C, b: C) -> Result<C, E> { let d = b.0 * b.0 + b.1 * b.1; if d == 0.0 { return Err(E::Num); } Ok(((a.0 * b.0 + a.1 * b.1) / d, (a.1 * b.0 - a.0 * b.1) / d)) }
fn polar(r: f64, t: f64) -> C { (r * t.cos(), r * t.sin()) }
fn cln(c: C) -> C { (c.0.hypot(c.1).ln(), c.1.atan2(c.0)) }
fn cexp(c: C) -> C { polar(c.0.exp(), c.1) }
fn csin(c: C) -> C { (c.0.sin() * c.1.cosh(), c.0.cos() * c.1.sinh()) }
fn csinh(c: C) -> C { (c.0.sinh() * c.1.cos(), c.0.cosh() * c.1.sin()) }
fn ccosh(c: C) -> C { (c.0.cosh() * c.1.cos(), c.0.sinh() * c.1.sin()) }
fn ccos(c: C) -> C { (c.0.cos() * c.1.cosh(), -c.0.sin() * c.1.sinh()) }
macro_rules! im { ($r:ident, $s:literal, $d:literal, $f:expr) => { $r.e($s, ALL, |_, a| { let (c, u) = cread(&a[0])?; let f: fn(C) -> Result<C, E> = $f; cshow(f(c)?, u) }, $d) } }

/// Kind, and factor to the base unit.
fn unit(u: &str) -> Option<(u8, f64)> {
    const U: &[(&str, u8, f64)] = &[
        ("g", 0, 1.0), ("sg", 0, 14593.9029372064), ("lbm", 0, 453.59237), ("u", 0, 1.660538782e-24), ("ozm", 0, 28.349523125), ("grain", 0, 0.06479891), ("cwt", 0, 45359.237), ("shweight", 0, 45359.237), ("lcwt", 0, 50802.34544), ("uk_cwt", 0, 50802.34544), ("stone", 0, 6350.29318), ("ton", 0, 907184.74), ("uk_ton", 0, 1016046.9088), ("LTON", 0, 1016046.9088),
        ("m", 1, 1.0), ("mi", 1, 1609.344), ("Nmi", 1, 1852.0), ("in", 1, 0.0254), ("ft", 1, 0.3048), ("yd", 1, 0.9144), ("ang", 1, 1e-10), ("ell", 1, 1.143), ("ly", 1, 9.46073047258e15), ("parsec", 1, 3.08567758128155e16), ("pc", 1, 3.08567758128155e16), ("Picapt", 1, 0.0254 / 72.0), ("Pica", 1, 0.0254 / 72.0), ("pica", 1, 0.0254 / 6.0), ("survey_mi", 1, 1609.34721869444),
        ("yr", 2, 31557600.0), ("day", 2, 86400.0), ("d", 2, 86400.0), ("hr", 2, 3600.0), ("mn", 2, 60.0), ("min", 2, 60.0), ("sec", 2, 1.0), ("s", 2, 1.0),
        ("Pa", 3, 1.0), ("p", 3, 1.0), ("atm", 3, 101325.0), ("at", 3, 101325.0), ("mmHg", 3, 133.322), ("psi", 3, 6894.75729316836), ("Torr", 3, 133.3223684210526),
        ("N", 4, 1.0), ("dyn", 4, 1e-5), ("dy", 4, 1e-5), ("lbf", 4, 4.4482216152605), ("pond", 4, 0.00980665),
        ("J", 5, 1.0), ("e", 5, 1e-7), ("c", 5, 4.184), ("cal", 5, 4.1868), ("eV", 5, 1.602176487e-19), ("ev", 5, 1.602176487e-19), ("HPh", 5, 2684519.53769617), ("hh", 5, 2684519.53769617), ("Wh", 5, 3600.0), ("wh", 5, 3600.0), ("flb", 5, 1.3558179483314), ("BTU", 5, 1055.05585262), ("btu", 5, 1055.05585262),
        ("HP", 6, 745.69987158227), ("h", 6, 745.69987158227), ("PS", 6, 735.49875), ("W", 6, 1.0), ("w", 6, 1.0), ("T", 7, 1.0), ("ga", 7, 1e-4),
        ("tsp", 9, 4.92892159375e-6), ("tspm", 9, 5e-6), ("tbs", 9, 1.478676478125e-5), ("oz", 9, 2.95735295625e-5), ("cup", 9, 2.365882365e-4), ("pt", 9, 4.73176473e-4), ("us_pt", 9, 4.73176473e-4), ("uk_pt", 9, 5.6826125e-4), ("qt", 9, 9.46352946e-4), ("uk_qt", 9, 1.1365225e-3), ("gal", 9, 3.785411784e-3), ("uk_gal", 9, 4.54609e-3), ("l", 9, 1e-3), ("L", 9, 1e-3), ("lt", 9, 1e-3), ("m3", 9, 1.0), ("ft3", 9, 0.028316846592), ("in3", 9, 1.6387064e-5), ("yd3", 9, 0.764554857984), ("mi3", 9, 4168181825.44058), ("barrel", 9, 0.158987294928), ("bushel", 9, 0.03523907016688),
        ("m2", 10, 1.0), ("ha", 10, 1e4), ("ar", 10, 100.0), ("us_acre", 10, 4046.87260987425), ("uk_acre", 10, 4046.8564224), ("ft2", 10, 0.09290304), ("in2", 10, 0.00064516), ("yd2", 10, 0.83612736), ("mi2", 10, 2589988.110336), ("Morgen", 10, 2500.0),
        ("bit", 11, 1.0), ("byte", 11, 8.0), ("m/s", 12, 1.0), ("m/sec", 12, 1.0), ("m/h", 12, 1.0 / 3600.0), ("m/hr", 12, 1.0 / 3600.0), ("mph", 12, 0.44704), ("kn", 12, 1852.0 / 3600.0), ("admkn", 12, 0.514773333333333)];
    if let Some(x) = U.iter().find(|x| x.0 == u) { return Some((x.1, x.2)); }
    for (p, f) in [("Yi", 2f64.powi(80)), ("Zi", 2f64.powi(70)), ("Ei", 2f64.powi(60)), ("Pi", 2f64.powi(50)), ("Ti", 2f64.powi(40)), ("Gi", 2f64.powi(30)), ("Mi", 2f64.powi(20)), ("ki", 1024.0)] { if let Some(r) = u.strip_prefix(p) { if r == "bit" || r == "byte" { return unit(r).map(|x| (x.0, x.1 * f)); } } }
    for (p, f) in [("da", 10.0), ("Y", 1e24), ("Z", 1e21), ("E", 1e18), ("P", 1e15), ("T", 1e12), ("G", 1e9), ("M", 1e6), ("k", 1e3), ("h", 100.0), ("e", 10.0), ("d", 0.1), ("c", 0.01), ("m", 1e-3), ("u", 1e-6), ("n", 1e-9), ("p", 1e-12), ("f", 1e-15), ("a", 1e-18), ("z", 1e-21), ("y", 1e-24)] {
        if let Some(r) = u.strip_prefix(p) { if matches!(r, "g" | "u" | "m" | "ang" | "ly" | "pc" | "parsec" | "sec" | "s" | "Pa" | "p" | "atm" | "at" | "mmHg" | "N" | "dyn" | "dy" | "pond" | "J" | "e" | "c" | "cal" | "eV" | "ev" | "Wh" | "wh" | "W" | "w" | "T" | "ga" | "l" | "L" | "lt" | "m2" | "m3" | "bit" | "byte" | "m/s" | "m/sec" | "m/h" | "m/hr") { return unit(r).map(|x| (x.0, x.1 * match r { "m2" => f * f, "m3" => f * f * f, _ => f })); } }
    }
    None
}
fn kelvin(u: &str) -> Option<(f64, f64)> { match u { "C" | "cel" => Some((1.0, 273.15)), "F" | "fah" => Some((5.0 / 9.0, 459.67 * 5.0 / 9.0)), "K" | "kel" => Some((1.0, 0.0)), "Rank" => Some((5.0 / 9.0, 0.0)), "Reau" => Some((1.25, 273.15)), _ => None } }

/// Simpson's rule, plenty for these smooth curves.
fn area(a: f64, b: f64, n: usize, f: impl Fn(f64) -> f64) -> f64 { let h = (b - a) / n as f64; (0..=n).map(|i| f(a + h * i as f64) * if i == 0 || i == n { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 }).sum::<f64>() * h / 3.0 }
fn series(x: f64, n: f64, sign: f64) -> f64 { let (mut t, mut s) = ((x / 2.0).powf(n) / gamma(n + 1.0), 0.0); for k in 1..500 { s += t; t *= sign * x * x / 4.0 / (k as f64 * (k as f64 + n)); if t.abs() < s.abs() * 1e-18 { break; } } s }
fn jn(x: f64, n: f64) -> f64 { if x.abs() < 12.0 { series(x, n, -1.0) } else { area(0.0, PI, 2000 + 4 * x.abs() as usize, |t| (n * t - x * t.sin()).cos()) / PI } }
fn kn(x: f64, n: f64) -> f64 { let top = (2.0 * (750.0 + n * 10.0) / x).ln().max(1.0).min(50.0); area(0.0, top, 20000, |t| (-x * t.cosh() + n * t).exp() / 2.0 + (-x * t.cosh() - n * t).exp() / 2.0) }
fn yn(x: f64, n: f64) -> f64 { let sg = if n as i64 % 2 == 0 { 1.0 } else { -1.0 }; let top = ((2.0 * 750.0 / x).ln()).max(2.0).min(50.0); (area(0.0, PI, 4000, |t| (x * t.sin() - n * t).sin()) - area(0.0, top, 40000, |t| ((n * t).exp() + sg * (-n * t).exp()) * (-x * t.sinh()).exp())) / PI }

pub(crate) fn add(r: &mut Reg) {
    macro_rules! base { ($s:literal, $from:literal, $to:literal, $d:literal) => { r.e($s, ALL, |_, a| { let n = if $from == 10 { let x = num(&a[0])?.trunc(); if x.abs() > 1e15 { return Err(E::Num); } x as i64 } else { read(&a[0], $from)? }; if $to == 10 { ok(n as f64) } else { write(n, $to, a, 1) } }, $d) } }
    base!("BIN2DEC(number)", 2, 10, "Binary to decimal."); base!("BIN2HEX(number,[places])", 2, 16, "Binary to hexadecimal."); base!("BIN2OCT(number,[places])", 2, 8, "Binary to octal.");
    base!("DEC2BIN(number,[places])", 10, 2, "Decimal to binary."); base!("DEC2HEX(number,[places])", 10, 16, "Decimal to hexadecimal."); base!("DEC2OCT(number,[places])", 10, 8, "Decimal to octal.");
    base!("HEX2DEC(number)", 16, 10, "Hexadecimal to decimal."); base!("HEX2BIN(number,[places])", 16, 2, "Hexadecimal to binary."); base!("HEX2OCT(number,[places])", 16, 8, "Hexadecimal to octal.");
    base!("OCT2DEC(number)", 8, 10, "Octal to decimal."); base!("OCT2BIN(number,[places])", 8, 2, "Octal to binary."); base!("OCT2HEX(number,[places])", 8, 16, "Octal to hexadecimal.");
    fn bits(v: &Val) -> Result<u64, E> { let x = num(v)?; if x < 0.0 || x != x.floor() || x >= 281474976710656.0 { Err(E::Num) } else { Ok(x as u64) } }
    r.e("BITAND(number1,number2)", ALL, |_, a| ok((bits(&a[0])? & bits(&a[1])?) as f64), "Bits set in both.");
    r.e("BITOR(number1,number2)", ALL, |_, a| ok((bits(&a[0])? | bits(&a[1])?) as f64), "Bits set in either.");
    r.e("BITXOR(number1,number2)", ALL, |_, a| ok((bits(&a[0])? ^ bits(&a[1])?) as f64), "Bits set in one only.");
    fn shift(v: &Val, s: f64) -> R { let x = bits(v)? as f64; if s.abs() > 53.0 { return Err(E::Num); } let y = (x * 2f64.powf(s)).floor(); if y >= 281474976710656.0 { Err(E::Num) } else { ok(y) } }
    r.e("BITLSHIFT(number,shift_amount)", ALL, |_, a| shift(&a[0], num(&a[1])?.trunc()), "Moves bits left.");
    r.e("BITRSHIFT(number,shift_amount)", ALL, |_, a| shift(&a[0], -num(&a[1])?.trunc()), "Moves bits right.");
    r.e("DELTA(number1,[number2])", ALL, |_, a| ok((num(&a[0])? == opt(a, 1, 0.0)?) as u8 as f64), "1 when two numbers are equal.");
    r.e("GESTEP(number,[step])", ALL, |_, a| ok((num(&a[0])? >= opt(a, 1, 0.0)?) as u8 as f64), "1 when a number reaches a step.");
    r.e("CONVERT(number,from_unit,to_unit)", ALL, |_, a| { let (x, f, t) = (num(&a[0])?, text(&a[1])?, text(&a[2])?); if let (Some(p), Some(q)) = (kelvin(&f), kelvin(&t)) { return ok(if f == t { x } else { math::round_half((x * p.0 + p.1 - q.1) / q.0, 11) }); } let (p, q) = (unit(&f).ok_or(E::NA)?, unit(&t).ok_or(E::NA)?); if p.0 != q.0 { return Err(E::NA); } ok(x * (p.1 / q.1)) }, "Changes a measurement to another unit.");
    r.e("COMPLEX(real_num,i_num,[suffix])", ALL, |_, a| { let u = a.get(2).map_or(Ok("i".into()), text)?; if &*u != "i" && &*u != "j" { return Err(E::Value); } cshow((num(&a[0])?, num(&a[1])?), u.chars().next().unwrap()) }, "Makes a complex number.");
    r.e("IMABS(inumber)", ALL, |_, a| { let c = cread(&a[0])?.0; ok(c.0.hypot(c.1)) }, "Size of a complex number.");
    r.e("IMREAL(inumber)", ALL, |_, a| ok(cread(&a[0])?.0 .0), "Real part.");
    r.e("IMAGINARY(inumber)", ALL, |_, a| ok(cread(&a[0])?.0 .1), "Imaginary part.");
    r.e("IMARGUMENT(inumber)", ALL, |_, a| { let c = cread(&a[0])?.0; if c == (0.0, 0.0) { return Err(E::Div0); } ok(c.1.atan2(c.0)) }, "Angle of a complex number.");
    im!(r, "IMCONJUGATE(inumber)", "Complex conjugate.", |c| Ok((c.0, -c.1)));
    im!(r, "IMSQRT(inumber)", "Square root of a complex number.", |c| Ok(polar(c.0.hypot(c.1).sqrt(), c.1.atan2(c.0) / 2.0)));
    im!(r, "IMEXP(inumber)", "Exponential of a complex number.", |c| Ok(cexp(c)));
    im!(r, "IMLN(inumber)", "Natural logarithm of a complex number.", |c| Ok(cln(c)));
    im!(r, "IMLOG10(inumber)", "Base-10 logarithm of a complex number.", |c| { let l = cln(c); Ok((l.0 / 10f64.ln(), l.1 / 10f64.ln())) });
    im!(r, "IMLOG2(inumber)", "Base-2 logarithm of a complex number.", |c| { let l = cln(c); Ok((l.0 / 2f64.ln(), l.1 / 2f64.ln())) });
    im!(r, "IMSIN(inumber)", "Sine of a complex number.", |c| Ok(csin(c)));
    im!(r, "IMCOS(inumber)", "Cosine of a complex number.", |c| Ok(ccos(c)));
    im!(r, "IMTAN(inumber)", "Tangent of a complex number.", |c| cdiv(csin(c), ccos(c)));
    im!(r, "IMSEC(inumber)", "Secant of a complex number.", |c| cdiv((1.0, 0.0), ccos(c)));
    im!(r, "IMCSC(inumber)", "Cosecant of a complex number.", |c| cdiv((1.0, 0.0), csin(c)));
    im!(r, "IMCOT(inumber)", "Cotangent of a complex number.", |c| cdiv(ccos(c), csin(c)));
    im!(r, "IMSINH(inumber)", "Hyperbolic sine of a complex number.", |c| Ok(csinh(c)));
    im!(r, "IMCOSH(inumber)", "Hyperbolic cosine of a complex number.", |c| Ok(ccosh(c)));
    im!(r, "IMSECH(inumber)", "Hyperbolic secant of a complex number.", |c| cdiv((1.0, 0.0), ccosh(c)));
    im!(r, "IMCSCH(inumber)", "Hyperbolic cosecant of a complex number.", |c| cdiv((1.0, 0.0), csinh(c)));
    r.e("IMPOWER(inumber,number)", ALL, |_, a| { let (c, u) = cread(&a[0])?; let n = num(&a[1])?; if c == (0.0, 0.0) && n <= 0.0 { return Err(E::Num); } cshow(polar(c.0.hypot(c.1).powf(n), c.1.atan2(c.0) * n), u) }, "A complex number raised to a power.");
    fn fold(ev: &Ev, a: &[Val], z: C, f: fn(C, C) -> C) -> R { let (mut t, mut u) = (z, 'i'); for x in a { ev.each(x, &mut |v, r| { if r && matches!(v, Val::Empty) { return Ok(()); } let c = cread(v)?; if c.0 .1 != 0.0 { u = c.1 } t = f(t, c.0); Ok(()) })? } cshow(t, u) }
    r.e("IMSUM(inumber1,[inumber2],...)", 0, |ev, a| fold(ev, a, (0.0, 0.0), |x, y| (x.0 + y.0, x.1 + y.1)), "Adds complex numbers.");
    r.e("IMPRODUCT(inumber1,[inumber2],...)", 0, |ev, a| fold(ev, a, (1.0, 0.0), mul), "Multiplies complex numbers.");
    r.e("IMSUB(inumber1,inumber2)", ALL, |_, a| { let ((x, u), (y, _)) = (cread(&a[0])?, cread(&a[1])?); cshow((x.0 - y.0, x.1 - y.1), u) }, "Subtracts complex numbers.");
    r.e("IMDIV(inumber1,inumber2)", ALL, |_, a| { let ((x, u), (y, _)) = (cread(&a[0])?, cread(&a[1])?); cshow(cdiv(x, y)?, u) }, "Divides complex numbers.");
    macro_rules! bes { ($s:literal, $f:expr, $pos:literal, $d:literal) => { r.e($s, ALL, |_, a| { let (x, n) = (num(&a[0])?, num(&a[1])?.trunc()); if n < 0.0 || ($pos && x <= 0.0) { return Err(E::Num); } let f: fn(f64, f64) -> f64 = $f; ok(f(x, n)) }, $d) } }
    bes!("BESSELJ(x,n)", jn, false, "Bessel function Jn."); bes!("BESSELI(x,n)", |x, n| series(x, n, 1.0), false, "Modified Bessel function In."); bes!("BESSELK(x,n)", kn, true, "Modified Bessel function Kn."); bes!("BESSELY(x,n)", yn, true, "Bessel function Yn.");
}
