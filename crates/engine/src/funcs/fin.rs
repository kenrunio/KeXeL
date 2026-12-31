//! Loans, returns, depreciation, bonds.
use super::math::{ok, opt};
use super::textfn::{add_months, days360, yearfrac};
use super::*;
use crate::eval::num;
use crate::numfmt::{month_days, ymd};

fn n(a: &[Val]) -> Result<Vec<f64>, E> { a.iter().map(num).collect() }
fn need(c: bool) -> Result<(), E> { if c { Ok(()) } else { Err(E::Num) } }
fn g(a: &[f64], i: usize) -> f64 { *a.get(i).unwrap_or(&0.0) }
fn pmt(r: f64, n: f64, pv: f64, fv: f64, t: f64) -> f64 { if r == 0.0 { -(pv + fv) / n } else { let q = (1.0 + r).powf(n); -(pv * q + fv) * r / ((1.0 + r * t) * (q - 1.0)) } }
fn fv(r: f64, n: f64, p: f64, pv: f64, t: f64) -> f64 { if r == 0.0 { -(pv + p * n) } else { let q = (1.0 + r).powf(n); -(pv * q + p * (1.0 + r * t) * (q - 1.0) / r) } }
fn ipmt(r: f64, k: f64, n: f64, pv: f64, f: f64, t: f64) -> f64 { if t != 0.0 && k == 1.0 { return 0.0; } let p = pmt(r, n, pv, f, t); let i = fv(r, k - 1.0, p, pv, t) * r; if t != 0.0 { i / (1.0 + r) } else { i } }
/// Newton's method, then a search by halves when that wanders off.
fn root(guess: f64, f: impl Fn(f64) -> f64) -> R {
    let mut x = guess;
    for _ in 0..100 { let y = f(x); let h = 1e-6 * (1.0 + x.abs()); let d = (f(x + h) - f(x - h)) / (2.0 * h); let s = y / d; if !s.is_finite() { break; } let nx = x - s; if nx <= -1.0 { x = (x - 1.0) / 2.0; continue; } x = nx; if s.abs() < 1e-14 * (1.0 + x.abs()) { return ok(x); } }
    if f(x).abs() < 1e-7 { return ok(x); }
    let mut lo = -0.999999; let mut fl = f(lo); let mut hi = lo;
    while hi < 1e6 { hi = if hi < 1.0 { hi + 0.02 } else { hi * 1.5 }; let fh = f(hi); if fl * fh <= 0.0 { for _ in 0..200 { let m = (lo + hi) / 2.0; let v = f(m); if fl * v <= 0.0 { hi = m } else { lo = m; fl = v } } return ok((lo + hi) / 2.0); } lo = hi; fl = fh }
    Err(E::Num)
}
fn xdata(ev: &Ev, v: &Val, d: &Val) -> Result<(Vec<f64>, Vec<f64>), E> { let (v, d) = (ev.nums(&[v.clone()])?, ev.nums(&[d.clone()])?); need(v.len() == d.len() && !v.is_empty() && d.iter().all(|x| x.floor() >= d[0].floor()))?; Ok((v, d.iter().map(|x| x.floor()).collect())) }
fn ddb(c: f64, s: f64, l: f64, p: f64, f: f64) -> f64 { let r = (f / l).min(1.0); let old = if r >= 1.0 { if p == 1.0 { c } else { 0.0 } } else { c * (1.0 - r).powf(p - 1.0) }; let new = c * (1.0 - r).powf(p); (old - new.max(s)).max(0.0) }
fn vdb(c: f64, s: f64, l: f64, a: f64, b: f64, f: f64, stay: bool) -> f64 {
    let (mut book, mut t, mut p) = (c, 0.0, 0.0); let mut line = false;
    while p < b { let e = (book - s).max(0.0); let d = (book * f / l).min(e); let sl = if l - p > 0.0 { e / (l - p).max(1e-300) } else { 0.0 }; if !stay && sl > d { line = true } let d = if line { sl.min(e) } else { d }; let part = ((p + 1.0).min(b) - p.max(a)).max(0.0); t += d * part; book -= d; p += 1.0 } t
}
/// Coupon dates around settlement: (previous, next, how many remain).
fn coup(s: f64, m: f64, f: f64) -> (f64, f64, f64) {
    let k = (12.0 / f) as i32; let mut i = 0; let end = { let (y, mo, d) = ymd(m); d == month_days(y, mo) };
    let at = |i: i32| { let d = add_months(m, -k * i); if end { let (y, mo, _) = ymd(d); crate::numfmt::serial(y, mo as i32, month_days(y, mo) as i32) } else { d } };
    while at(i) > s { i += 1 } (at(i), at(i - 1), i as f64)
}
fn span(a: f64, b: f64, basis: i32) -> f64 { match basis { 0 => days360(a, b, false), 4 => days360(a, b, true), _ => b - a } }
fn period(p: f64, x: f64, f: f64, basis: i32) -> f64 { match basis { 1 => x - p, 3 => 365.0 / f, _ => 360.0 / f } }
fn price(s: f64, m: f64, c: f64, y: f64, red: f64, f: f64, b: i32) -> f64 {
    let (p, x, k) = coup(s, m, f); let e = period(p, x, f, b); let a = span(p, s, b); let d = if b == 0 || b == 4 { e - a } else { x - s }; let cp = 100.0 * c / f; let w = d / e;
    if k == 1.0 { return (red + cp) / (1.0 + w * y / f) - cp * a / e; }
    let q = 1.0 + y / f; (0..k as i32).map(|i| cp / q.powf(i as f64 + w)).sum::<f64>() + red / q.powf(k - 1.0 + w) - cp * a / e
}
fn bond(a: &[f64], f: usize) -> Result<(), E> { need(a[0] < a[1] && matches!(a[f] as i32, 1 | 2 | 4) && (0.0..5.0).contains(&g(a, f + 1))) }
fn duration(a: &[f64]) -> f64 { let (s, m, c, y, f, b) = (a[0], a[1], a[2], a[3], a[4], g(a, 5) as i32); let (p, x, k) = coup(s, m, f); let e = period(p, x, f, b); let d = if b == 0 || b == 4 { e - span(p, s, b) } else { x - s }; let q = 1.0 + y / f; let (mut t, mut v) = (0.0, 0.0); for i in 0..k as i32 { let w = i as f64 + d / e; let z = (100.0 * c / f + if i as f64 == k - 1.0 { 100.0 } else { 0.0 }) / q.powf(w); t += z * w / f; v += z } t / v }
macro_rules! f { ($r:ident, $s:literal, $d:literal, $f:expr) => { $r.e($s, ALL, |_, a| { let f: fn(&[f64]) -> R = $f; f(&n(a)?) }, $d) } }

pub(crate) fn add(r: &mut Reg) {
    f!(r, "PMT(rate,nper,pv,[fv],[type])", "Payment on a loan.", |a| { need(a[1] != 0.0)?; ok(pmt(a[0], a[1], a[2], g(a, 3), g(a, 4))) });
    f!(r, "IPMT(rate,per,nper,pv,[fv],[type])", "Interest part of a payment.", |a| { need(a[1] >= 1.0 && a[1] <= a[2])?; ok(ipmt(a[0], a[1], a[2], a[3], g(a, 4), g(a, 5))) });
    f!(r, "PPMT(rate,per,nper,pv,[fv],[type])", "Principal part of a payment.", |a| { need(a[1] >= 1.0 && a[1] <= a[2])?; ok(pmt(a[0], a[2], a[3], g(a, 4), g(a, 5)) - ipmt(a[0], a[1], a[2], a[3], g(a, 4), g(a, 5))) });
    f!(r, "PV(rate,nper,pmt,[fv],[type])", "What future payments are worth now.", |a| { let (r, k, p) = (a[0], a[1], a[2]); ok(if r == 0.0 { -(p * k + g(a, 3)) } else { let q = (1.0 + r).powf(k); -(p * (1.0 + r * g(a, 4)) * (q - 1.0) / r + g(a, 3)) / q }) });
    f!(r, "FV(rate,nper,pmt,[pv],[type])", "What savings will grow to.", |a| ok(fv(a[0], a[1], a[2], g(a, 3), g(a, 4))));
    f!(r, "NPER(rate,pmt,pv,[fv],[type])", "How many payments are needed.", |a| { let (r, p, v, f) = (a[0], a[1], a[2], g(a, 3)); if r == 0.0 { need(p != 0.0)?; return ok(-(v + f) / p); } let k = p * (1.0 + r * g(a, 4)) / r; ok(((k - f) / (k + v)).ln() / (1.0 + r).ln()) });
    f!(r, "RATE(nper,pmt,pv,[fv],[type],[guess])", "Interest rate per period.", |a| { let (k, p, v, f, t) = (a[0], a[1], a[2], g(a, 3), g(a, 4)); need(k > 0.0)?; root(*a.get(5).unwrap_or(&0.1), |r| if r.abs() < 1e-11 { v + p * k + f } else { let q = (1.0 + r).powf(k); v + p * (1.0 + r * t) * (1.0 - 1.0 / q) / r + f / q }) });
    r.e("NPV(rate,value1,...)", 1, |ev, a| { let q = 1.0 + num(&a[0])?; if q == 0.0 { return Err(E::Div0); } ok(ev.nums(&a[1..])?.iter().enumerate().map(|(i, v)| v / q.powi(i as i32 + 1)).sum()) }, "Value now of a run of cash flows.");
    r.e("IRR(values,[guess])", 2, |ev, a| { let v = ev.nums(&a[..1])?; need(v.iter().any(|x| *x > 0.0) && v.iter().any(|x| *x < 0.0))?; root(opt(a, 1, 0.1)?, |r| v.iter().enumerate().map(|(i, x)| x / (1.0 + r).powi(i as i32)).sum()) }, "Rate of return of a run of cash flows.");
    r.e("MIRR(values,finance_rate,reinvest_rate)", 6, |ev, a| { let v = ev.nums(&a[..1])?; let (f, i) = (num(&a[1])?, num(&a[2])?); let k = v.len() as f64 - 1.0; let (mut p, mut m) = (0.0, 0.0); for (j, x) in v.iter().enumerate() { if *x > 0.0 { p += x * (1.0 + i).powf(k - j as f64) } else { m += x / (1.0 + f).powi(j as i32) } } if p == 0.0 || m == 0.0 { return Err(E::Div0); } ok((-p / m).powf(1.0 / k) - 1.0) }, "Rate of return with borrowing and reinvesting rates.");
    r.e("XNPV(rate,values,dates)", 1, |ev, a| { let (v, d) = xdata(ev, &a[1], &a[2])?; let r = num(&a[0])?; need(r > -1.0)?; ok(v.iter().zip(&d).map(|(v, t)| v / (1.0 + r).powf((t - d[0]) / 365.0)).sum()) }, "Value now of dated cash flows.");
    r.e("XIRR(values,dates,[guess])", 4, |ev, a| { let (v, d) = xdata(ev, &a[0], &a[1])?; need(v.iter().any(|x| *x > 0.0) && v.iter().any(|x| *x < 0.0))?; root(opt(a, 2, 0.1)?, |r| v.iter().zip(&d).map(|(v, t)| v / (1.0 + r).powf((t - d[0]) / 365.0)).sum()) }, "Rate of return of dated cash flows.");
    fn cum(a: &[f64], int: bool) -> R { let (r, k, v, s, e, t) = (a[0], a[1], a[2], a[3], a[4], a[5]); need(r > 0.0 && k > 0.0 && v > 0.0 && s >= 1.0 && e >= s && e <= k)?; let p = pmt(r, k, v, 0.0, t); ok((s as i32..=e as i32).map(|i| { let x = ipmt(r, i as f64, k, v, 0.0, t); if int { x } else { p - x } }).sum()) }
    f!(r, "CUMIPMT(rate,nper,pv,start_period,end_period,type)", "Interest paid between two payments.", |a| cum(a, true));
    f!(r, "CUMPRINC(rate,nper,pv,start_period,end_period,type)", "Principal paid between two payments.", |a| cum(a, false));
    f!(r, "SLN(cost,salvage,life)", "Straight-line depreciation.", |a| if a[2] == 0.0 { Err(E::Div0) } else { ok((a[0] - a[1]) / a[2]) });
    f!(r, "SYD(cost,salvage,life,per)", "Sum-of-years depreciation.", |a| { need(a[2] > 0.0 && a[3] >= 1.0 && a[3] <= a[2])?; ok((a[0] - a[1]) * (a[2] - a[3] + 1.0) * 2.0 / (a[2] * (a[2] + 1.0))) });
    f!(r, "DB(cost,salvage,life,period,[month])", "Fixed declining-balance depreciation.", |a| { let (c, s, l, p, m) = (a[0], a[1], a[2], a[3].trunc(), *a.get(4).unwrap_or(&12.0)); need(c >= 0.0 && l > 0.0 && p >= 1.0 && (1.0..=12.0).contains(&m) && p <= l + (m < 12.0) as u8 as f64)?; if c == 0.0 { return ok(0.0); } let r = math::round_half(1.0 - (s / c).powf(1.0 / l), 3); let (mut t, mut d) = (0.0, 0.0); for i in 1..=p as i32 { d = if i == 1 { c * r * m / 12.0 } else if i as f64 > l { (c - t) * r * (12.0 - m) / 12.0 } else { (c - t) * r }; t += d } ok(d) });
    f!(r, "DDB(cost,salvage,life,period,[factor])", "Double declining-balance depreciation.", |a| { need(a[0] >= 0.0 && a[1] >= 0.0 && a[2] > 0.0 && a[3] >= 1.0 && a[3] <= a[2])?; ok(ddb(a[0], a[1], a[2], a[3], *a.get(4).unwrap_or(&2.0))) });
    f!(r, "VDB(cost,salvage,life,start_period,end_period,[factor],[no_switch])", "Declining-balance depreciation between two dates.", |a| { need(a[0] >= 0.0 && a[1] >= 0.0 && a[2] > 0.0 && a[3] >= 0.0 && a[4] >= a[3] && a[4] <= a[2])?; ok(vdb(a[0], a[1], a[2], a[3], a[4], *a.get(5).unwrap_or(&2.0), g(a, 6) != 0.0)) });
    f!(r, "EFFECT(nominal_rate,npery)", "Yearly rate with compounding.", |a| { let k = a[1].trunc(); need(a[0] > 0.0 && k >= 1.0)?; ok((1.0 + a[0] / k).powf(k) - 1.0) });
    f!(r, "NOMINAL(effect_rate,npery)", "Yearly rate before compounding.", |a| { let k = a[1].trunc(); need(a[0] > 0.0 && k >= 1.0)?; ok(((1.0 + a[0]).powf(1.0 / k) - 1.0) * k) });
    f!(r, "DOLLARDE(fractional_dollar,fraction)", "A price in fractions as a decimal.", |a| { let f = a[1].trunc(); need(f >= 0.0)?; if f == 0.0 { return Err(E::Div0); } ok(a[0].trunc() + a[0].fract() * 10f64.powf(f.log10().ceil()) / f) });
    f!(r, "DOLLARFR(decimal_dollar,fraction)", "A decimal price in fractions.", |a| { let f = a[1].trunc(); need(f >= 0.0)?; if f == 0.0 { return Err(E::Div0); } ok(a[0].trunc() + a[0].fract() * f / 10f64.powf(f.log10().ceil())) });
    f!(r, "ISPMT(rate,per,nper,pv)", "Interest with equal principal payments.", |a| ok(-a[3] * a[0] * (1.0 - a[1] / a[2])));
    f!(r, "RRI(nper,pv,fv)", "Growth rate between two values.", |a| { need(a[0] > 0.0)?; ok((a[2] / a[1]).powf(1.0 / a[0]) - 1.0) });
    f!(r, "PDURATION(rate,pv,fv)", "Periods needed to reach a value.", |a| { need(a[0] > 0.0 && a[1] > 0.0 && a[2] > 0.0)?; ok((a[2] / a[1]).ln() / (1.0 + a[0]).ln()) });
    r.e("FVSCHEDULE(principal,schedule)", 1, |ev, a| ok(ev.nums(&a[1..])?.iter().fold(num(&a[0])?, |p, r| p * (1.0 + r))), "Growth at a list of rates.");
    f!(r, "PRICE(settlement,maturity,rate,yld,redemption,frequency,[basis])", "Price of a bond.", |a| { bond(a, 5)?; ok(price(a[0], a[1], a[2], a[3], a[4], a[5], g(a, 6) as i32)) });
    f!(r, "YIELD(settlement,maturity,rate,pr,redemption,frequency,[basis])", "Yield of a bond.", |a| { bond(a, 5)?; let v = a.to_vec(); root(a[2].max(0.01), move |y| price(v[0], v[1], v[2], y, v[4], v[5], g(&v, 6) as i32) - v[3]) });
    f!(r, "DURATION(settlement,maturity,coupon,yld,frequency,[basis])", "Average time to a bond's payments.", |a| { bond(a, 4)?; ok(duration(a)) });
    f!(r, "MDURATION(settlement,maturity,coupon,yld,frequency,[basis])", "How far a bond's price moves with yield.", |a| { bond(a, 4)?; ok(duration(a) / (1.0 + a[3] / a[4])) });
    f!(r, "DISC(settlement,maturity,pr,redemption,[basis])", "Discount rate of a security.", |a| { need(a[0] < a[1])?; ok((a[3] - a[2]) / a[3] / yearfrac(a[0], a[1], g(a, 4) as i32)?) });
    f!(r, "INTRATE(settlement,maturity,investment,redemption,[basis])", "Interest rate of a security held to the end.", |a| { need(a[0] < a[1])?; ok((a[3] - a[2]) / a[2] / yearfrac(a[0], a[1], g(a, 4) as i32)?) });
    f!(r, "RECEIVED(settlement,maturity,investment,discount,[basis])", "Amount received at maturity.", |a| { need(a[0] < a[1])?; ok(a[2] / (1.0 - a[3] * yearfrac(a[0], a[1], g(a, 4) as i32)?)) });
    f!(r, "PRICEDISC(settlement,maturity,discount,redemption,[basis])", "Price of a discounted security.", |a| { need(a[0] < a[1])?; ok(a[3] - a[2] * a[3] * yearfrac(a[0], a[1], g(a, 4) as i32)?) });
    f!(r, "YIELDDISC(settlement,maturity,pr,redemption,[basis])", "Yield of a discounted security.", |a| { need(a[0] < a[1])?; ok((a[3] / a[2] - 1.0) / yearfrac(a[0], a[1], g(a, 4) as i32)?) });
    f!(r, "ACCRINT(issue,first_interest,settlement,rate,par,frequency,[basis],[calc_method])", "Interest built up on a security that pays interest regularly.", |a| { need(a[0] < a[2] && a[3] > 0.0 && a[4] > 0.0 && matches!(a[5] as i32, 1 | 2 | 4))?; ok(a[4] * a[3] * yearfrac(a[0], a[2], g(a, 6) as i32)?) });
    f!(r, "PRICEMAT(settlement,maturity,issue,rate,yld,[basis])", "Price of a security that pays its interest at maturity.", |a| { need(a[0] < a[1] && a[3] >= 0.0 && a[4] >= 0.0)?; let k = g(a, 5) as i32; let (dim, dsm, ai) = (yearfrac(a[2], a[1], k)?, yearfrac(a[0], a[1], k)?, yearfrac(a[2], a[0], k)?); ok(100.0 * (1.0 + dim * a[3]) / (1.0 + dsm * a[4]) - 100.0 * ai * a[3]) });
    f!(r, "YIELDMAT(settlement,maturity,issue,rate,pr,[basis])", "Yield of a security that pays its interest at maturity.", |a| { need(a[0] < a[1] && a[3] >= 0.0 && a[4] > 0.0)?; let k = g(a, 5) as i32; let (dim, dsm, ai) = (yearfrac(a[2], a[1], k)?, yearfrac(a[0], a[1], k)?, yearfrac(a[2], a[0], k)?); ok(((1.0 + dim * a[3]) / (a[4] / 100.0 + ai * a[3]) - 1.0) / dsm) });
    f!(r, "ACCRINTM(issue,settlement,rate,par,[basis])", "Interest built up to maturity.", |a| { need(a[0] < a[1])?; ok(a[3] * a[2] * yearfrac(a[0], a[1], g(a, 4) as i32)?) });
    f!(r, "TBILLPRICE(settlement,maturity,discount)", "Price of a Treasury bill.", |a| { need(a[0] < a[1] && a[1] - a[0] <= 366.0)?; ok(100.0 * (1.0 - a[2] * (a[1] - a[0]) / 360.0)) });
    f!(r, "TBILLYIELD(settlement,maturity,pr)", "Yield of a Treasury bill.", |a| { need(a[0] < a[1] && a[1] - a[0] <= 366.0)?; ok((100.0 - a[2]) / a[2] * 360.0 / (a[1] - a[0])) });
    f!(r, "TBILLEQ(settlement,maturity,discount)", "Bond-equivalent yield of a Treasury bill.", |a| { let d = a[1] - a[0]; need(d > 0.0 && d <= 366.0)?; if d <= 182.0 { return ok(365.0 * a[2] / (360.0 - a[2] * d)); } let p = 1.0 - a[2] * d / 360.0; let x = d / 365.0; ok((-2.0 * x + 2.0 * (x * x - (2.0 * x - 1.0) * (1.0 - 1.0 / p)).sqrt()) / (2.0 * x - 1.0)) });
    f!(r, "COUPNUM(settlement,maturity,frequency,[basis])", "Coupons left to pay.", |a| { bond(a, 2)?; ok(coup(a[0], a[1], a[2]).2) });
    f!(r, "COUPPCD(settlement,maturity,frequency,[basis])", "Coupon date before settlement.", |a| { bond(a, 2)?; ok(coup(a[0], a[1], a[2]).0) });
    f!(r, "COUPNCD(settlement,maturity,frequency,[basis])", "Coupon date after settlement.", |a| { bond(a, 2)?; ok(coup(a[0], a[1], a[2]).1) });
    f!(r, "COUPDAYBS(settlement,maturity,frequency,[basis])", "Days from the last coupon to settlement.", |a| { bond(a, 2)?; ok(span(coup(a[0], a[1], a[2]).0, a[0], g(a, 3) as i32)) });
    f!(r, "COUPDAYS(settlement,maturity,frequency,[basis])", "Days in the coupon period.", |a| { bond(a, 2)?; let c = coup(a[0], a[1], a[2]); ok(period(c.0, c.1, a[2], g(a, 3) as i32)) });
    f!(r, "COUPDAYSNC(settlement,maturity,frequency,[basis])", "Days from settlement to the next coupon.", |a| { bond(a, 2)?; let c = coup(a[0], a[1], a[2]); let b = g(a, 3) as i32; ok(if b == 0 || b == 4 { period(c.0, c.1, a[2], b) - span(c.0, a[0], b) } else { c.1 - a[0] }) });
}
