//! Probability distributions and the special functions behind them.
use super::math::{combin, ok, opt};
use super::*;
use crate::eval::{num, truth};
use std::f64::consts::PI;

pub fn ln_gamma(x: f64) -> f64 {
    if x < 0.5 { return (PI / (PI * x).sin().abs()).ln() - ln_gamma(1.0 - x); }
    if x > 12.0 { let z = 1.0 / (x * x); return (x - 0.5) * x.ln() - x + 0.918938533204672741780329736406 + (1.0 / 12.0 - z * (1.0 / 360.0 - z * (1.0 / 1260.0 - z * (1.0 / 1680.0 - z * (1.0 / 1188.0 - z * (691.0 / 360360.0 - z / 156.0)))))) / x; }
    // Shift up to where the series is accurate.
    let (mut x, mut p) = (x, 1.0); while x <= 12.0 { p *= x; x += 1.0 } ln_gamma(x) - p.ln()
}
pub fn gamma(x: f64) -> f64 { if x == x.floor() && x > 0.0 && x < 171.0 { return math::fact(x - 1.0); } if x < 0.5 { PI / ((PI * x).sin() * gamma(1.0 - x)) } else { ln_gamma(x).exp() } }
/// Regularised lower incomplete gamma, and its complement.
pub fn gammp(a: f64, x: f64) -> (f64, f64) {
    if x <= 0.0 { return (0.0, 1.0); }
    let f = (-x + a * x.ln() - ln_gamma(a)).exp();
    if x < a + 1.0 { let (mut s, mut t, mut n) = (1.0 / a, 1.0 / a, a); for _ in 0..10000 { n += 1.0; t *= x / n; s += t; if t.abs() < s.abs() * 1e-17 { break; } } let p = s * f; (p, 1.0 - p) }
    else { let mut b = x + 1.0 - a; let mut c = 1e300; let mut d = 1.0 / b; let mut h = d; for i in 1..10000 { let an = -(i as f64) * (i as f64 - a); b += 2.0; d = an * d + b; if d.abs() < 1e-300 { d = 1e-300 } c = b + an / c; if c.abs() < 1e-300 { c = 1e-300 } d = 1.0 / d; let e = d * c; h *= e; if (e - 1.0).abs() < 1e-16 { break; } } let q = f * h; (1.0 - q, q) }
}
pub fn erf(x: f64) -> f64 { if x < 0.0 { -erf(-x) } else { gammp(0.5, x * x).0 } }
pub fn erfc(x: f64) -> f64 { if x < 0.0 { 2.0 - erfc(-x) } else { gammp(0.5, x * x).1 } }
pub fn phi(x: f64) -> f64 { (-x * x / 2.0).exp() / (2.0 * PI).sqrt() }
pub fn cdf(x: f64) -> f64 { 0.5 * erfc(-x / std::f64::consts::SQRT_2) }
pub fn cdf_inv(p: f64) -> Result<f64, E> {
    if p <= 0.0 || p >= 1.0 { return Err(E::Num); }
    let t = (-2.0 * p.min(1.0 - p).ln()).sqrt(); let mut x = t - (2.515517 + t * (0.802853 + t * 0.010328)) / (1.0 + t * (1.432788 + t * (0.189269 + t * 0.001308))); if p < 0.5 { x = -x }
    for _ in 0..6 { let e = if p < 0.5 { cdf(x) - p } else { (1.0 - p) - cdf(-x) }; let u = e / phi(x); let s = u / (1.0 + x * u / 2.0); x -= s; if s.abs() < 1e-16 * x.abs() { break; } }
    Ok(x)
}
/// Regularised incomplete beta.
pub fn betai(a: f64, b: f64, x: f64) -> f64 {
    if x <= 0.0 { return 0.0; } if x >= 1.0 { return 1.0; }
    if x > (a + 1.0) / (a + b + 2.0) { return 1.0 - betai(b, a, 1.0 - x); }
    let f = (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (-x).ln_1p()).exp();
    let tiny = |v: f64| if v.abs() < 1e-300 { 1e-300 } else { v };
    let mut c = 1.0; let mut d = 1.0 / tiny(1.0 - (a + b) * x / (a + 1.0)); let mut h = d;
    for m in 1..10000 { let m = m as f64; let n = m * (b - m) * x / ((a + 2.0 * m - 1.0) * (a + 2.0 * m)); d = 1.0 / tiny(1.0 + n * d); c = tiny(1.0 + n / c); h *= d * c; let n = -(a + m) * (a + b + m) * x / ((a + 2.0 * m) * (a + 2.0 * m + 1.0)); d = 1.0 / tiny(1.0 + n * d); c = tiny(1.0 + n / c); let e = d * c; h *= e; if (e - 1.0).abs() < 1e-16 { break; } }
    f * h / a
}
/// Where a rising function reaches `p`: bracketed, then bisected with secant steps.
fn solve(p: f64, mut lo: f64, mut hi: f64, f: impl Fn(f64) -> f64) -> R {
    if hi.is_infinite() { hi = lo + 1.0; while f(hi) < p { lo = hi; hi = hi * 2.0 + 1.0; if hi > 1e300 { return Err(E::Num); } } }
    if lo == f64::NEG_INFINITY { lo = -1.0; while f(lo) > p { lo *= 2.0; if lo < -1e300 { return Err(E::Num); } } }
    let (mut fl, mut fh) = (f(lo) - p, f(hi) - p);
    for i in 0..400 { let mut m = if i % 3 == 0 { (lo + hi) / 2.0 } else { lo - fl * (hi - lo) / (fh - fl) }; if !(m > lo && m < hi) { m = (lo + hi) / 2.0 } let v = f(m) - p; if v == 0.0 { return ok(m); } if v < 0.0 { lo = m; fl = v } else { hi = m; fh = v } if (hi - lo).abs() <= 2e-16 * (lo.abs() + hi.abs()) { break; } }
    ok((lo + hi) / 2.0)
}
fn t_cdf(t: f64, v: f64) -> f64 { let p = 0.5 * betai(v / 2.0, 0.5, v / (v + t * t)); if t > 0.0 { 1.0 - p } else { p } }
fn t_right(t: f64, v: f64) -> f64 { t_cdf(-t, v) }
fn f_cdf(x: f64, a: f64, b: f64) -> f64 { if x <= 0.0 { 0.0 } else { betai(a / 2.0, b / 2.0, a * x / (a * x + b)) } }
fn f_right(x: f64, a: f64, b: f64) -> f64 { if x <= 0.0 { 1.0 } else { betai(b / 2.0, a / 2.0, b / (a * x + b)) } }
fn t_inv(p: f64, v: f64) -> R { if p <= 0.0 || p >= 1.0 || v < 1.0 { return Err(E::Num); } if p == 0.5 { return ok(0.0); } if p < 0.5 { let Val::Num(x) = t_inv(1.0 - p, v)? else { return Err(E::Num) }; return ok(-x); } solve(p - 0.5, 0.0, f64::INFINITY, |t| 0.5 - 0.5 * betai(v / 2.0, 0.5, v / (v + t * t))) }
fn t2_inv(p: f64, v: f64) -> R { if p <= 0.0 || p > 1.0 || v < 1.0 { return Err(E::Num); } solve(-p, 0.0, f64::INFINITY, |t| -betai(v / 2.0, 0.5, v / (v + t * t))) }
fn binom(k: f64, n: f64, p: f64) -> f64 { if p == 0.0 { return (k == 0.0) as u8 as f64; } if p == 1.0 { return (k == n) as u8 as f64; } if n < 1000.0 { combin(n, k) * p.powf(k) * (1.0 - p).powf(n - k) } else { (ln_gamma(n + 1.0) - ln_gamma(k + 1.0) - ln_gamma(n - k + 1.0) + k * p.ln() + (n - k) * (-p).ln_1p()).exp() } }
fn poisson(k: f64, m: f64) -> f64 { (k * m.ln() - m - ln_gamma(k + 1.0)).exp() }
fn gamma_pdf(x: f64, a: f64, b: f64) -> f64 { ((a - 1.0) * x.ln() - x / b - a * b.ln() - ln_gamma(a)).exp() }
fn beta_pdf(x: f64, a: f64, b: f64) -> f64 { (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + (a - 1.0) * x.ln() + (b - 1.0) * (-x).ln_1p()).exp() }
fn n(a: &[Val]) -> Result<Vec<f64>, E> { a.iter().map(num).collect() }
fn need(c: bool) -> Result<(), E> { if c { Ok(()) } else { Err(E::Num) } }

/// Old and new names for the same calculation.
macro_rules! d { ($r:ident, [$($s:literal),+], $d:literal, $f:expr) => { $( $r.e($s, ALL, |_, a| { let f: fn(&[f64]) -> R = $f; f(&n(a)?) }, $d); )+ } }
pub(crate) fn add(r: &mut Reg) {
    d!(r, ["NORMDIST(x,mean,standard_dev,cumulative)", "NORM.DIST(x,mean,standard_dev,cumulative)"], "Normal distribution.", |a| { need(a[2] > 0.0)?; let z = (a[0] - a[1]) / a[2]; ok(if a[3] != 0.0 { cdf(z) } else { phi(z) / a[2] }) });
    d!(r, ["NORMSDIST(z)"], "Standard normal distribution.", |a| ok(cdf(a[0])));
    d!(r, ["NORM.S.DIST(z,cumulative)"], "Standard normal distribution.", |a| ok(if a[1] != 0.0 { cdf(a[0]) } else { phi(a[0]) }));
    d!(r, ["NORMINV(probability,mean,standard_dev)", "NORM.INV(probability,mean,standard_dev)"], "Value at a point of the normal distribution.", |a| { need(a[2] > 0.0)?; ok(a[1] + a[2] * cdf_inv(a[0])?) });
    d!(r, ["NORMSINV(probability)", "NORM.S.INV(probability)"], "Value at a point of the standard normal distribution.", |a| ok(cdf_inv(a[0])?));
    d!(r, ["GAUSS(z)"], "Chance of falling between the mean and z.", |a| ok(erf(a[0] / std::f64::consts::SQRT_2) / 2.0));
    d!(r, ["PHI(x)"], "Height of the standard normal curve.", |a| ok(phi(a[0])));
    d!(r, ["ERF(lower_limit,[upper_limit])"], "Error function.", |a| ok(if a.len() > 1 { erf(a[1]) - erf(a[0]) } else { erf(a[0]) }));
    d!(r, ["ERF.PRECISE(x)"], "Error function.", |a| ok(erf(a[0])));
    d!(r, ["ERFC(x)", "ERFC.PRECISE(x)"], "One less the error function.", |a| ok(erfc(a[0])));
    d!(r, ["GAMMA(number)"], "Gamma function.", |a| { need(a[0] > 0.0 || a[0] != a[0].floor())?; ok(gamma(a[0])) });
    d!(r, ["GAMMALN(x)", "GAMMALN.PRECISE(x)"], "Logarithm of the gamma function.", |a| { need(a[0] > 0.0)?; ok(ln_gamma(a[0])) });
    d!(r, ["GAMMADIST(x,alpha,beta,cumulative)", "GAMMA.DIST(x,alpha,beta,cumulative)"], "Gamma distribution.", |a| { need(a[0] >= 0.0 && a[1] > 0.0 && a[2] > 0.0)?; ok(if a[3] != 0.0 { gammp(a[1], a[0] / a[2]).0 } else { gamma_pdf(a[0], a[1], a[2]) }) });
    d!(r, ["GAMMAINV(probability,alpha,beta)", "GAMMA.INV(probability,alpha,beta)"], "Value at a point of the gamma distribution.", |a| { need((0.0..1.0).contains(&a[0]) && a[1] > 0.0 && a[2] > 0.0)?; if a[0] == 0.0 { return ok(0.0); } let k = a[1]; let Val::Num(x) = solve(a[0], 0.0, f64::INFINITY, |x| gammp(k, x).0)? else { return Err(E::Num) }; ok(x * a[2]) });
    d!(r, ["BETADIST(x,alpha,beta,[A],[B])"], "Beta distribution.", |a| { let (l, h) = (*a.get(3).unwrap_or(&0.0), *a.get(4).unwrap_or(&1.0)); need(a[1] > 0.0 && a[2] > 0.0 && a[0] >= l && a[0] <= h && l < h)?; ok(betai(a[1], a[2], (a[0] - l) / (h - l))) });
    d!(r, ["BETA.DIST(x,alpha,beta,cumulative,[A],[B])"], "Beta distribution.", |a| { let (l, h) = (*a.get(4).unwrap_or(&0.0), *a.get(5).unwrap_or(&1.0)); need(a[1] > 0.0 && a[2] > 0.0 && a[0] >= l && a[0] <= h && l < h)?; let x = (a[0] - l) / (h - l); ok(if a[3] != 0.0 { betai(a[1], a[2], x) } else { beta_pdf(x, a[1], a[2]) / (h - l) }) });
    d!(r, ["BETAINV(probability,alpha,beta,[A],[B])", "BETA.INV(probability,alpha,beta,[A],[B])"], "Value at a point of the beta distribution.", |a| { let (l, h) = (*a.get(3).unwrap_or(&0.0), *a.get(4).unwrap_or(&1.0)); need(a[0] > 0.0 && a[0] < 1.0 && a[1] > 0.0 && a[2] > 0.0)?; let (p, q) = (a[1], a[2]); let Val::Num(x) = solve(a[0], 0.0, 1.0, |x| betai(p, q, x))? else { return Err(E::Num) }; ok(l + x * (h - l)) });
    d!(r, ["CHIDIST(x,deg_freedom)", "CHISQ.DIST.RT(x,deg_freedom)"], "Right tail of the chi-squared distribution.", |a| { need(a[0] >= 0.0 && a[1] >= 1.0)?; ok(gammp(a[1].trunc() / 2.0, a[0] / 2.0).1) });
    d!(r, ["CHISQ.DIST(x,deg_freedom,cumulative)"], "Chi-squared distribution.", |a| { need(a[0] >= 0.0 && a[1] >= 1.0)?; ok(if a[2] != 0.0 { gammp(a[1].trunc() / 2.0, a[0] / 2.0).0 } else { gamma_pdf(a[0], a[1].trunc() / 2.0, 2.0) }) });
    d!(r, ["CHIINV(probability,deg_freedom)", "CHISQ.INV.RT(probability,deg_freedom)"], "Value at a point of the right tail.", |a| { need(a[0] > 0.0 && a[0] <= 1.0 && a[1] >= 1.0)?; let v = a[1].trunc(); solve(-a[0], 0.0, f64::INFINITY, |x| -gammp(v / 2.0, x / 2.0).1) });
    d!(r, ["CHISQ.INV(probability,deg_freedom)"], "Value at a point of the chi-squared distribution.", |a| { need((0.0..1.0).contains(&a[0]) && a[1] >= 1.0)?; let v = a[1].trunc(); solve(a[0], 0.0, f64::INFINITY, |x| gammp(v / 2.0, x / 2.0).0) });
    d!(r, ["TDIST(x,deg_freedom,tails)"], "Student's t distribution.", |a| { need(a[0] >= 0.0 && a[1] >= 1.0 && (a[2] == 1.0 || a[2] == 2.0))?; ok(a[2] * t_right(a[0], a[1].trunc())) });
    d!(r, ["T.DIST(x,deg_freedom,cumulative)"], "Student's t distribution.", |a| { need(a[1] >= 1.0)?; let v = a[1].trunc(); ok(if a[2] != 0.0 { t_cdf(a[0], v) } else { (ln_gamma((v + 1.0) / 2.0) - ln_gamma(v / 2.0)).exp() / (v * PI).sqrt() * (1.0 + a[0] * a[0] / v).powf(-(v + 1.0) / 2.0) }) });
    d!(r, ["T.DIST.RT(x,deg_freedom)"], "Right tail of the t distribution.", |a| { need(a[1] >= 1.0)?; ok(t_right(a[0], a[1].trunc())) });
    d!(r, ["T.DIST.2T(x,deg_freedom)"], "Both tails of the t distribution.", |a| { need(a[0] >= 0.0 && a[1] >= 1.0)?; ok(2.0 * t_right(a[0], a[1].trunc())) });
    d!(r, ["TINV(probability,deg_freedom)", "T.INV.2T(probability,deg_freedom)"], "Value for a two-tailed chance.", |a| t2_inv(a[0], a[1].trunc()));
    d!(r, ["T.INV(probability,deg_freedom)"], "Value at a point of the t distribution.", |a| t_inv(a[0], a[1].trunc()));
    d!(r, ["FDIST(x,deg_freedom1,deg_freedom2)", "F.DIST.RT(x,deg_freedom1,deg_freedom2)"], "Right tail of the F distribution.", |a| { need(a[0] >= 0.0 && a[1] >= 1.0 && a[2] >= 1.0)?; ok(f_right(a[0], a[1].trunc(), a[2].trunc())) });
    d!(r, ["F.DIST(x,deg_freedom1,deg_freedom2,cumulative)"], "F distribution.", |a| { need(a[0] >= 0.0 && a[1] >= 1.0 && a[2] >= 1.0)?; let (p, q, x) = (a[1].trunc(), a[2].trunc(), a[0]); ok(if a[3] != 0.0 { f_cdf(x, p, q) } else { (ln_gamma((p + q) / 2.0) - ln_gamma(p / 2.0) - ln_gamma(q / 2.0) + p / 2.0 * (p / q).ln() + (p / 2.0 - 1.0) * x.ln() - (p + q) / 2.0 * (p * x / q).ln_1p()).exp() }) });
    d!(r, ["FINV(probability,deg_freedom1,deg_freedom2)", "F.INV.RT(probability,deg_freedom1,deg_freedom2)"], "Value at a point of the right tail.", |a| { need(a[0] > 0.0 && a[0] <= 1.0 && a[1] >= 1.0 && a[2] >= 1.0)?; let (p, q) = (a[1].trunc(), a[2].trunc()); solve(-a[0], 0.0, f64::INFINITY, |x| -f_right(x, p, q)) });
    d!(r, ["F.INV(probability,deg_freedom1,deg_freedom2)"], "Value at a point of the F distribution.", |a| { need((0.0..1.0).contains(&a[0]) && a[1] >= 1.0 && a[2] >= 1.0)?; let (p, q) = (a[1].trunc(), a[2].trunc()); solve(a[0], 0.0, f64::INFINITY, |x| f_cdf(x, p, q)) });
    d!(r, ["BINOMDIST(number_s,trials,probability_s,cumulative)", "BINOM.DIST(number_s,trials,probability_s,cumulative)"], "Chance of a number of successes.", |a| { let (k, m, p) = (a[0].trunc(), a[1].trunc(), a[2]); need(k >= 0.0 && k <= m && (0.0..=1.0).contains(&p))?; ok(if a[3] != 0.0 { if k == m { 1.0 } else if m < 500.0 { (0..=k as u32).map(|i| binom(i as f64, m, p)).sum() } else { betai(m - k, k + 1.0, 1.0 - p) } } else { binom(k, m, p) }) });
    d!(r, ["BINOM.DIST.RANGE(trials,probability_s,number_s,[number_s2])"], "Chance of a range of successes.", |a| { let (m, p, k) = (a[0].trunc(), a[1], a[2].trunc()); let h = a.get(3).map_or(k, |x| x.trunc()); need(k >= 0.0 && h >= k && h <= m && (0.0..=1.0).contains(&p))?; ok((k as u32..=h as u32).map(|i| binom(i as f64, m, p)).sum()) });
    d!(r, ["CRITBINOM(trials,probability_s,alpha)", "BINOM.INV(trials,probability_s,alpha)"], "Fewest successes that reach a chance.", |a| { let m = a[0].trunc(); need(m >= 0.0 && a[1] > 0.0 && a[1] < 1.0 && a[2] > 0.0 && a[2] < 1.0)?; let (mut t, mut k) = (0.0, 0.0); while k <= m { t += binom(k, m, a[1]); if t >= a[2] { break; } k += 1.0 } ok(k) });
    fn negb(f: f64, s: f64, p: f64) -> f64 { combin(f + s - 1.0, s - 1.0) * p.powf(s) * (1.0 - p).powf(f) }
    d!(r, ["NEGBINOMDIST(number_f,number_s,probability_s)"], "Chance of failures before successes.", |a| { need(a[0] >= 0.0 && a[1] >= 1.0 && a[2] > 0.0 && a[2] < 1.0)?; ok(negb(a[0].trunc(), a[1].trunc(), a[2])) });
    d!(r, ["NEGBINOM.DIST(number_f,number_s,probability_s,cumulative)"], "Chance of failures before successes.", |a| { need(a[0] >= 0.0 && a[1] >= 1.0 && a[2] > 0.0 && a[2] < 1.0)?; ok(if a[3] != 0.0 { betai(a[1].trunc(), a[0].trunc() + 1.0, a[2]) } else { negb(a[0].trunc(), a[1].trunc(), a[2]) }) });
    fn hyp(x: f64, n: f64, m: f64, t: f64) -> f64 { if x > m || n - x > t - m { 0.0 } else { combin(m, x) * combin(t - m, n - x) / combin(t, n) } }
    d!(r, ["HYPGEOMDIST(sample_s,number_sample,population_s,number_pop)"], "Chance when drawing without replacement.", |a| { need(a[0] >= 0.0 && a[0] <= a[1].min(a[2]) && a[1] <= a[3] && a[2] <= a[3])?; ok(hyp(a[0].trunc(), a[1].trunc(), a[2].trunc(), a[3].trunc())) });
    d!(r, ["HYPGEOM.DIST(sample_s,number_sample,population_s,number_pop,cumulative)"], "Chance when drawing without replacement.", |a| { need(a[0] >= 0.0 && a[0] <= a[1].min(a[2]) && a[1] <= a[3] && a[2] <= a[3])?; let k = a[0].trunc(); ok(if a[4] != 0.0 { (0..=k as u32).map(|i| hyp(i as f64, a[1].trunc(), a[2].trunc(), a[3].trunc())).sum() } else { hyp(k, a[1].trunc(), a[2].trunc(), a[3].trunc()) }) });
    d!(r, ["POISSON(x,mean,cumulative)", "POISSON.DIST(x,mean,cumulative)"], "Chance of a number of events.", |a| { need(a[0] >= 0.0 && a[1] >= 0.0)?; let k = a[0].trunc(); if a[1] == 0.0 { return ok((k == 0.0 || a[2] != 0.0) as u8 as f64); } ok(if a[2] != 0.0 { gammp(k + 1.0, a[1]).1 } else { poisson(k, a[1]) }) });
    d!(r, ["EXPONDIST(x,lambda,cumulative)", "EXPON.DIST(x,lambda,cumulative)"], "Exponential distribution.", |a| { need(a[0] >= 0.0 && a[1] > 0.0)?; ok(if a[2] != 0.0 { -(-a[1] * a[0]).exp_m1() } else { a[1] * (-a[1] * a[0]).exp() }) });
    d!(r, ["WEIBULL(x,alpha,beta,cumulative)", "WEIBULL.DIST(x,alpha,beta,cumulative)"], "Weibull distribution.", |a| { need(a[0] >= 0.0 && a[1] > 0.0 && a[2] > 0.0)?; let z = (a[0] / a[2]).powf(a[1]); ok(if a[3] != 0.0 { -(-z).exp_m1() } else { a[1] / a[2] * (a[0] / a[2]).powf(a[1] - 1.0) * (-z).exp() }) });
    d!(r, ["LOGNORMDIST(x,mean,standard_dev)"], "Lognormal distribution.", |a| { need(a[0] > 0.0 && a[2] > 0.0)?; ok(cdf((a[0].ln() - a[1]) / a[2])) });
    d!(r, ["LOGNORM.DIST(x,mean,standard_dev,cumulative)"], "Lognormal distribution.", |a| { need(a[0] > 0.0 && a[2] > 0.0)?; let z = (a[0].ln() - a[1]) / a[2]; ok(if a[3] != 0.0 { cdf(z) } else { phi(z) / (a[0] * a[2]) }) });
    d!(r, ["LOGINV(probability,mean,standard_dev)", "LOGNORM.INV(probability,mean,standard_dev)"], "Value at a point of the lognormal distribution.", |a| { need(a[2] > 0.0)?; ok((a[1] + a[2] * cdf_inv(a[0])?).exp()) });
    d!(r, ["CONFIDENCE(alpha,standard_dev,size)", "CONFIDENCE.NORM(alpha,standard_dev,size)"], "Half the width of a confidence interval.", |a| { need(a[1] > 0.0 && a[2] >= 1.0)?; ok(cdf_inv(1.0 - a[0] / 2.0)? * a[1] / a[2].trunc().sqrt()) });
    d!(r, ["CONFIDENCE.T(alpha,standard_dev,size)"], "Half the width of a confidence interval, small samples.", |a| { need(a[0] > 0.0 && a[0] < 1.0 && a[1] > 0.0 && a[2] >= 2.0)?; let Val::Num(t) = t2_inv(a[0], a[2].trunc() - 1.0)? else { return Err(E::Num) }; ok(t * a[1] / a[2].trunc().sqrt()) });
    fn ttest(ev: &Ev, a: &[Val]) -> R {
        let (tails, k) = (num(&a[2])?, num(&a[3])? as i32); need(tails == 1.0 || tails == 2.0)?;
        let (t, v) = if k == 1 { let (x, y) = stat::pairs(ev, &a[0], &a[1])?; let d: Vec<f64> = x.iter().zip(&y).map(|p| p.0 - p.1).collect(); let m = d.len() as f64; (stat::mean(&d)? / (stat::var(&d, 1)? / m).sqrt(), m - 1.0) }
            else { let (x, y) = (ev.nums(&a[..1])?, ev.nums(&a[1..2])?); let (p, q) = (x.len() as f64, y.len() as f64); let (u, w) = (stat::var(&x, 1)?, stat::var(&y, 1)?); let g = stat::mean(&x)? - stat::mean(&y)?;
                match k { 2 => { let s = ((p - 1.0) * u + (q - 1.0) * w) / (p + q - 2.0); (g / (s * (1.0 / p + 1.0 / q)).sqrt(), p + q - 2.0) } 3 => { let (c, d) = (u / p, w / q); (g / (c + d).sqrt(), (c + d) * (c + d) / (c * c / (p - 1.0) + d * d / (q - 1.0))) } _ => return Err(E::Num) } };
        ok(tails * t_right(t.abs(), v))
    }
    for s in ["TTEST(array1,array2,tails,type)", "T.TEST(array1,array2,tails,type)"] { r.e(s, 12, ttest, "Chance that two averages are the same."); }
    for s in ["FTEST(array1,array2)", "F.TEST(array1,array2)"] { r.e(s, 0, |ev, a| { let (x, y) = (ev.nums(&a[..1])?, ev.nums(&a[1..2])?); let (u, w) = (stat::var(&x, 1)?, stat::var(&y, 1)?); if w == 0.0 || u == 0.0 { return Err(E::Div0); } let p = f_right(u / w, x.len() as f64 - 1.0, y.len() as f64 - 1.0); ok(2.0 * p.min(1.0 - p)) }, "Chance that two spreads are the same."); }
    for s in ["ZTEST(array,x,[sigma])", "Z.TEST(array,x,[sigma])"] { r.e(s, 6, |ev, a| { let x = ev.nums(&a[..1])?; let s = opt(a, 2, f64::NAN)?; let s = if s.is_nan() { stat::var(&x, 1)?.sqrt() } else { s }; ok(cdf(-(stat::mean(&x)? - num(&a[1])?) / (s / (x.len() as f64).sqrt()))) }, "Chance of an average this large."); }
    for s in ["CHITEST(actual_range,expected_range)", "CHISQ.TEST(actual_range,expected_range)"] { r.e(s, 0, |ev, a| { let ((h, w, x), (h2, w2, y)) = (math::matrix(ev, &a[0])?, math::matrix(ev, &a[1])?); if h != h2 || w != w2 || h * w < 2 { return Err(E::NA); } let c: f64 = x.iter().zip(&y).map(|p| (p.0 - p.1).powi(2) / p.1).sum(); let v = if h == 1 { w - 1 } else if w == 1 { h - 1 } else { (h - 1) * (w - 1) }; ok(gammp(v as f64 / 2.0, c / 2.0).1) }, "Chance that counts match what was expected."); }
    let _ = truth;
}
