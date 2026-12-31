//! Averages, spread, ranking, regression.
use super::math::{invert, ok, opt};
use super::*;
use crate::eval::num;

pub fn sum(v: &[f64]) -> f64 { v.iter().sum() }
pub fn mean(v: &[f64]) -> Result<f64, E> { if v.is_empty() { Err(E::Div0) } else { Ok(sum(v) / v.len() as f64) } }
pub fn dev(v: &[f64]) -> Result<f64, E> { let m = mean(v)?; Ok(v.iter().map(|x| (x - m) * (x - m)).sum()) }
pub fn var(v: &[f64], k: usize) -> Result<f64, E> { if v.len() <= k { Err(E::Div0) } else { Ok(dev(v)? / (v.len() - k) as f64) } }
fn sorted(ev: &Ev, a: &[Val]) -> Result<Vec<f64>, E> { let mut v = ev.nums(a)?; v.sort_by(f64::total_cmp); Ok(v) }
/// Text counts as 0 and TRUE as 1.
fn numsa(ev: &Ev, a: &[Val]) -> Result<Vec<f64>, E> { let mut o = vec![]; for x in a { ev.each(x, &mut |v, r| { match v { Val::Empty if r => {} Val::Str(_) if r => o.push(0.0), v => o.push(num(v)?) } Ok(()) })? } Ok(o) }
pub fn pairs(ev: &Ev, a: &Val, b: &Val) -> Result<(Vec<f64>, Vec<f64>), E> {
    let (x, y) = (ev.arr(a)?, ev.arr(b)?); if x.v.len() != y.v.len() { return Err(E::NA); }
    let (mut p, mut q) = (vec![], vec![]);
    for k in x.v.iter().zip(&y.v) { match k { (Val::Err(e), _) | (_, Val::Err(e)) => return Err(*e), (Val::Num(a), Val::Num(b)) => { p.push(*a); q.push(*b) } _ => {} } }
    Ok((p, q))
}
struct Co { n: f64, mx: f64, my: f64, xx: f64, yy: f64, xy: f64 }
fn co(ev: &Ev, y: &Val, x: &Val) -> Result<Co, E> { let (y, x) = pairs(ev, y, x)?; if x.is_empty() { return Err(E::Div0); } let (mx, my) = (mean(&x)?, mean(&y)?); let mut c = Co { n: x.len() as f64, mx, my, xx: 0.0, yy: 0.0, xy: 0.0 }; for (a, b) in x.iter().zip(&y) { c.xx += (a - mx) * (a - mx); c.yy += (b - my) * (b - my); c.xy += (a - mx) * (b - my) } Ok(c) }
fn div(a: f64, b: f64) -> R { if b == 0.0 { Err(E::Div0) } else { ok(a / b) } }
fn pct(v: &[f64], p: f64, exc: bool) -> R {
    let n = v.len() as f64; if v.is_empty() || !(0.0..=1.0).contains(&p) { return Err(E::Num); }
    let k = if exc { p * (n + 1.0) - 1.0 } else { p * (n - 1.0) }; if k < 0.0 || k > n - 1.0 { return Err(E::Num); }
    let i = k.floor() as usize; let f = k - k.floor(); ok(if f == 0.0 { v[i] } else { v[i] + f * (v[i + 1] - v[i]) })
}
fn rank(ev: &Ev, a: &[Val], avg: bool) -> R { let x = num(&a[0])?; let v = ev.nums(&a[1..2])?; let up = opt(a, 2, 0.0)? != 0.0; let same = v.iter().filter(|y| **y == x).count(); if same == 0 { return Err(E::NA); } let b = v.iter().filter(|y| if up { **y < x } else { **y > x }).count() as f64 + 1.0; ok(if avg { b + (same as f64 - 1.0) / 2.0 } else { b }) }
fn prank(ev: &Ev, a: &[Val], exc: bool) -> R {
    let v = sorted(ev, &a[..1])?; let x = num(&a[1])?; let s = opt(a, 2, 3.0)?; if v.is_empty() || s < 1.0 { return Err(E::Num); } if x < v[0] || x > v[v.len() - 1] { return Err(E::NA); }
    let n = v.len() as f64; let below = v.iter().filter(|y| **y < x).count(); let k = if v[below] == x { below as f64 } else { below as f64 - 1.0 + (x - v[below - 1]) / (v[below] - v[below - 1]) };
    ok(math::round_to(if exc { (k + 1.0) / (n + 1.0) } else if n == 1.0 { 1.0 } else { k / (n - 1.0) }, s as i32, false))
}
fn mode(v: &[f64]) -> Result<Vec<f64>, E> { let mut c: Vec<(f64, usize)> = vec![]; let mut ix: HashMap<u64, usize> = HashMap::new(); for x in v { let k = *ix.entry((x + 0.0).to_bits()).or_insert_with(|| { c.push((*x, 0)); c.len() - 1 }); c[k].1 += 1 } let m = c.iter().map(|x| x.1).max().unwrap_or(0); if m < 2 { return Err(E::NA); } Ok(c.iter().filter(|x| x.1 == m).map(|x| x.0).collect()) }

/// Least squares. Returns coefficients (last column first, then the constant) and the statistics block.
fn linest(ev: &Ev, a: &[Val], logs: bool) -> Result<(Vec<f64>, Vec<Vec<Val>>), E> {
    let (h, w, mut y) = math::matrix(ev, &a[0])?; let n = h * w; if logs { if y.iter().any(|v| *v <= 0.0) { return Err(E::Num); } y.iter_mut().for_each(|v| *v = v.ln()) }
    let (xh, xw, x) = match a.get(1) { None | Some(Val::Empty) => (n, 1, (1..=n).map(|i| i as f64).collect()), Some(v) => math::matrix(ev, v)? };
    let (k, at): (usize, Box<dyn Fn(usize, usize) -> f64>) = if xh * xw == n { (1, Box::new(move |i, _| x[i])) } else if w == 1 && xh == n { (xw, Box::new(move |i, j| x[i * xw + j])) } else if h == 1 && xw == n { (xh, Box::new(move |i, j| x[j * xw + i])) } else { return Err(E::Ref) };
    let c = match a.get(2) { None | Some(Val::Empty) => true, Some(v) => crate::eval::truth(v)? };
    // Centre first: it keeps the sums accurate.
    let mx: Vec<f64> = (0..k).map(|j| if c { (0..n).map(|i| at(i, j)).sum::<f64>() / n as f64 } else { 0.0 }).collect(); let my = if c { mean(&y)? } else { 0.0 };
    let mut g = vec![0.0; k * k]; let mut r = vec![0.0; k];
    for i in 0..n { for p in 0..k { let xp = at(i, p) - mx[p]; r[p] += xp * (y[i] - my); for q in 0..k { g[p * k + q] += xp * (at(i, q) - mx[q]) } } }
    let inv = invert(k, &g).1.unwrap_or(vec![0.0; k * k]);
    let b: Vec<f64> = (0..k).map(|p| (0..k).map(|q| inv[p * k + q] * r[q]).sum()).collect();
    let b0 = my - (0..k).map(|j| b[j] * mx[j]).sum::<f64>();
    let sse: f64 = (0..n).map(|i| { let e = y[i] - b0 - (0..k).map(|j| b[j] * at(i, j)).sum::<f64>(); e * e }).sum(); let sst: f64 = y.iter().map(|v| (v - my) * (v - my)).sum();
    let df = n as f64 - k as f64 - c as u8 as f64; let s2 = sse / df;
    let nn = |x: f64| if x.is_finite() { Val::Num(x) } else { Val::Err(E::Num) }; let na = || Val::Err(E::NA);
    let mut se: Vec<Val> = (0..k).rev().map(|j| nn((s2 * inv[j * k + j]).sqrt())).collect();
    se.push(if c { let q: f64 = (0..k).map(|p| (0..k).map(|q| mx[p] * inv[p * k + q] * mx[q]).sum::<f64>()).sum(); nn((s2 * (1.0 / n as f64 + q)).sqrt()) } else { na() });
    let mut rows = vec![se]; for (p, q) in [(1.0 - sse / sst, s2.sqrt()), ((sst - sse) / k as f64 / s2, df), (sst - sse, sse)] { let mut l = vec![nn(p), nn(q)]; l.resize(k + 1, na()); rows.push(l) }
    let mut co: Vec<f64> = b.iter().rev().copied().collect(); co.push(b0); Ok((co, rows))
}
fn fit(ev: &Ev, a: &[Val], logs: bool) -> R { let (co, st) = linest(ev, a, logs)?; let w = co.len(); let mut v: Vec<Val> = co.iter().map(|x| Val::from(if logs { x.exp() } else { *x })).collect(); if a.len() > 3 && crate::eval::truth(&a[3])? { for r in st { v.extend(r) } return Ok(Arr::new(5, w, v)); } Ok(Arr::new(1, w, v)) }
fn trend(ev: &Ev, a: &[Val], logs: bool) -> R {
    let c = [a[0].clone(), a.get(1).cloned().unwrap_or(Val::Empty), a.get(3).cloned().unwrap_or(Val::Empty)]; let (co, _) = linest(ev, &c, logs)?; let k = co.len() - 1;
    let (h, w, x) = match a.get(2) { None | Some(Val::Empty) => match a.get(1) { None | Some(Val::Empty) => { let (h, w, _) = math::matrix(ev, &a[0])?; (h, w, (1..=h * w).map(|i| i as f64).collect()) } Some(v) => math::matrix(ev, v)? }, Some(v) => math::matrix(ev, v)? };
    let f = |x: &[f64]| { let t = co[k] + (0..k).map(|j| co[k - 1 - j] * x[j]).sum::<f64>(); Val::from(if logs { t.exp() } else { t }) };
    Ok(if k == 1 { Arr::new(h, w, x.iter().map(|v| f(&[*v])).collect()) } else if w == k { Arr::new(h, 1, x.chunks(k).map(f).collect()) } else if h == k { Arr::new(1, w, (0..w).map(|i| f(&(0..k).map(|j| x[j * w + i]).collect::<Vec<_>>())).collect()) } else { return Err(E::Ref) })
}
macro_rules! v1 { ($r:ident, $s:literal, $f:expr, $d:literal) => { v1!($r, "", $f, $d, $s) }; ($r:ident, $x:literal, $f:expr, $d:literal, $s:expr) => { $r.e($s, 0, |ev, a| { let f: fn(&[f64]) -> R = $f; f(&ev.nums(a)?) }, $d) } }

pub(crate) fn add(r: &mut Reg) {
    r.e("AVERAGE(number1,[number2],...)", 0, |ev, a| { let t = ev.agg(a)?; div(t.sum, t.n as f64) }, "The mean.");
    r.e("AVERAGEA(value1,[value2],...)", 0, |ev, a| ok(mean(&numsa(ev, a)?)?), "The mean, counting text as 0 and TRUE as 1.");
    r.e("COUNT(value1,[value2],...)", 0, |ev, a| {
        let mut n = 0; for x in a { match x { Val::Ref(q) if !ev.overlaid(q) => { if let Ok(t) = ev.agg_rect(q) { n += t.n; continue; } ev.each(x, &mut |v, _| { n += matches!(v, Val::Num(_)) as usize; Ok(()) })? } x => ev.each(x, &mut |v, r| { n += match v { Val::Num(_) => true, Val::Empty => !r, Val::Bool(_) => !r, v @ Val::Str(_) => !r && num(v).is_ok(), _ => false } as usize; Ok(()) })? } }
        ok(n as f64)
    }, "How many numbers there are.");
    r.e("COUNTA(value1,[value2],...)", 0, |ev, a| { let mut n = 0; for x in a { ev.each(x, &mut |v, r| { n += (!r || !matches!(v, Val::Empty)) as usize; Ok(()) })? } ok(n as f64) }, "How many cells are filled in.");
    r.e("COUNTBLANK(range)", 0, |ev, a| { let Val::Ref(q) = a[0] else { return Err(E::Value) }; let mut n = 0; ev.each(&a[0], &mut |v, _| { n += match v { Val::Empty => false, Val::Str(s) => !s.is_empty(), _ => true } as usize; Ok(()) })?; ok((q.rows() * q.cols() - n) as f64) }, "How many cells are empty.");
    r.e("MAX(number1,[number2],...)", 0, |ev, a| { let t = ev.agg(a)?; ok(if t.n == 0 { 0.0 } else { t.max }) }, "The largest number.");
    r.e("MIN(number1,[number2],...)", 0, |ev, a| { let t = ev.agg(a)?; ok(if t.n == 0 { 0.0 } else { t.min }) }, "The smallest number.");
    r.e("MAXA(value1,[value2],...)", 0, |ev, a| { let v = numsa(ev, a)?; ok(if v.is_empty() { 0.0 } else { v.into_iter().fold(f64::MIN, f64::max) }) }, "The largest, counting text as 0 and TRUE as 1.");
    r.e("MINA(value1,[value2],...)", 0, |ev, a| { let v = numsa(ev, a)?; ok(if v.is_empty() { 0.0 } else { v.into_iter().fold(f64::MAX, f64::min) }) }, "The smallest, counting text as 0 and TRUE as 1.");
    r.e("MEDIAN(number1,[number2],...)", 0, |ev, a| pct(&sorted(ev, a)?, 0.5, false), "The middle number.");
    for s in ["MODE(number1,[number2],...)", "MODE.SNGL(number1,[number2],...)"] { r.e(s, 0, |ev, a| ok(mode(&ev.nums(a)?)?[0]), "The most frequent number."); }
    r.e("MODE.MULT(number1,[number2],...)", 0, |ev, a| { let m = mode(&ev.nums(a)?)?; Ok(Arr::new(m.len(), 1, m.into_iter().map(Val::Num).collect())) }, "Every most frequent number.");
    for s in ["STDEV(number1,[number2],...)", "STDEV.S(number1,[number2],...)"] { v1!(r, "", |v| ok(var(v, 1)?.sqrt()), "Standard deviation of a sample.", s); }
    for s in ["STDEVP(number1,[number2],...)", "STDEV.P(number1,[number2],...)"] { v1!(r, "", |v| ok(var(v, 0)?.sqrt()), "Standard deviation of everything.", s); }
    for s in ["VAR(number1,[number2],...)", "VAR.S(number1,[number2],...)"] { v1!(r, "", |v| ok(var(v, 1)?), "Variance of a sample.", s); }
    for s in ["VARP(number1,[number2],...)", "VAR.P(number1,[number2],...)"] { v1!(r, "", |v| ok(var(v, 0)?), "Variance of everything.", s); }
    r.e("STDEVA(value1,[value2],...)", 0, |ev, a| ok(var(&numsa(ev, a)?, 1)?.sqrt()), "Sample standard deviation, counting text as 0.");
    r.e("STDEVPA(value1,[value2],...)", 0, |ev, a| ok(var(&numsa(ev, a)?, 0)?.sqrt()), "Standard deviation, counting text as 0.");
    r.e("VARA(value1,[value2],...)", 0, |ev, a| ok(var(&numsa(ev, a)?, 1)?), "Sample variance, counting text as 0.");
    r.e("VARPA(value1,[value2],...)", 0, |ev, a| ok(var(&numsa(ev, a)?, 0)?), "Variance, counting text as 0.");
    v1!(r, "AVEDEV(number1,[number2],...)", |v| { let m = mean(v)?; ok(v.iter().map(|x| (x - m).abs()).sum::<f64>() / v.len() as f64) }, "Average distance from the mean.");
    v1!(r, "DEVSQ(number1,[number2],...)", |v| ok(dev(v)?), "Sum of squared distances from the mean.");
    v1!(r, "GEOMEAN(number1,[number2],...)", |v| if v.is_empty() || v.iter().any(|x| *x <= 0.0) { Err(E::Num) } else { ok((v.iter().map(|x| x.ln()).sum::<f64>() / v.len() as f64).exp()) }, "Geometric mean.");
    v1!(r, "HARMEAN(number1,[number2],...)", |v| if v.is_empty() || v.iter().any(|x| *x <= 0.0) { Err(E::Num) } else { ok(v.len() as f64 / v.iter().map(|x| 1.0 / x).sum::<f64>()) }, "Harmonic mean.");
    v1!(r, "SKEW(number1,[number2],...)", |v| { let n = v.len() as f64; if n < 3.0 { return Err(E::Div0); } let (m, s) = (mean(v)?, var(v, 1)?.sqrt()); if s == 0.0 { return Err(E::Div0); } ok(n / (n - 1.0) / (n - 2.0) * v.iter().map(|x| ((x - m) / s).powi(3)).sum::<f64>()) }, "How lopsided a sample is.");
    v1!(r, "SKEW.P(number1,[number2],...)", |v| { let (m, s) = (mean(v)?, var(v, 0)?.sqrt()); if v.len() < 3 || s == 0.0 { return Err(E::Div0); } ok(v.iter().map(|x| ((x - m) / s).powi(3)).sum::<f64>() / v.len() as f64) }, "How lopsided the data is.");
    v1!(r, "KURT(number1,[number2],...)", |v| { let n = v.len() as f64; if n < 4.0 { return Err(E::Div0); } let (m, s) = (mean(v)?, var(v, 1)?.sqrt()); if s == 0.0 { return Err(E::Div0); } ok(n * (n + 1.0) / ((n - 1.0) * (n - 2.0) * (n - 3.0)) * v.iter().map(|x| ((x - m) / s).powi(4)).sum::<f64>() - 3.0 * (n - 1.0) * (n - 1.0) / ((n - 2.0) * (n - 3.0))) }, "How peaked the data is.");
    r.e("TRIMMEAN(array,percent)", 2, |ev, a| { let v = sorted(ev, &a[..1])?; let p = num(&a[1])?; if v.is_empty() || !(0.0..1.0).contains(&p) { return Err(E::Num); } let k = (v.len() as f64 * p / 2.0 + 1e-12).floor() as usize; ok(mean(&v[k..v.len() - k])?) }, "The mean without the extremes.");
    r.e("LARGE(array,k)", 2, |ev, a| { let v = sorted(ev, &a[..1])?; let k = num(&a[1])?.ceil(); if k < 1.0 || k > v.len() as f64 { Err(E::Num) } else { ok(v[v.len() - k as usize]) } }, "The k-th largest number.");
    r.e("SMALL(array,k)", 2, |ev, a| { let v = sorted(ev, &a[..1])?; let k = num(&a[1])?.ceil(); if k < 1.0 || k > v.len() as f64 { Err(E::Num) } else { ok(v[k as usize - 1]) } }, "The k-th smallest number.");
    for s in ["RANK(number,ref,[order])", "RANK.EQ(number,ref,[order])"] { r.e(s, 5, |ev, a| rank(ev, a, false), "Position of a number in a list."); }
    r.e("RANK.AVG(number,ref,[order])", 5, |ev, a| rank(ev, a, true), "Position in a list, averaging ties.");
    for s in ["PERCENTILE(array,k)", "PERCENTILE.INC(array,k)"] { r.e(s, 2, |ev, a| pct(&sorted(ev, &a[..1])?, num(&a[1])?, false), "The value below which a share of the data falls."); }
    r.e("PERCENTILE.EXC(array,k)", 2, |ev, a| pct(&sorted(ev, &a[..1])?, num(&a[1])?, true), "Percentile, leaving out both ends.");
    for s in ["QUARTILE(array,quart)", "QUARTILE.INC(array,quart)"] { r.e(s, 2, |ev, a| pct(&sorted(ev, &a[..1])?, num(&a[1])?.trunc() / 4.0, false), "A quarter point of the data."); }
    r.e("QUARTILE.EXC(array,quart)", 2, |ev, a| pct(&sorted(ev, &a[..1])?, num(&a[1])?.trunc() / 4.0, true), "A quarter point, leaving out both ends.");
    for s in ["PERCENTRANK(array,x,[significance])", "PERCENTRANK.INC(array,x,[significance])"] { r.e(s, 6, |ev, a| prank(ev, a, false), "Rank of a value as a share."); }
    r.e("PERCENTRANK.EXC(array,x,[significance])", 6, |ev, a| prank(ev, a, true), "Rank as a share, leaving out both ends.");
    for s in ["CORREL(array1,array2)", "PEARSON(array1,array2)"] { r.e(s, 0, |ev, a| { let c = co(ev, &a[0], &a[1])?; div(c.xy, (c.xx * c.yy).sqrt()) }, "How closely two lists move together."); }
    r.e("RSQ(known_ys,known_xs)", 0, |ev, a| { let c = co(ev, &a[0], &a[1])?; div(c.xy * c.xy, c.xx * c.yy) }, "Share of the variation a line explains.");
    for s in ["COVAR(array1,array2)", "COVARIANCE.P(array1,array2)"] { r.e(s, 0, |ev, a| { let c = co(ev, &a[0], &a[1])?; ok(c.xy / c.n) }, "Covariance of everything."); }
    r.e("COVARIANCE.S(array1,array2)", 0, |ev, a| { let c = co(ev, &a[0], &a[1])?; div(c.xy, c.n - 1.0) }, "Covariance of a sample.");
    r.e("SLOPE(known_ys,known_xs)", 0, |ev, a| { let c = co(ev, &a[0], &a[1])?; div(c.xy, c.xx) }, "Slope of the best-fit line.");
    r.e("INTERCEPT(known_ys,known_xs)", 0, |ev, a| { let c = co(ev, &a[0], &a[1])?; if c.xx == 0.0 { return Err(E::Div0); } ok(c.my - c.xy / c.xx * c.mx) }, "Where the best-fit line meets the axis.");
    r.e("STEYX(known_ys,known_xs)", 0, |ev, a| { let c = co(ev, &a[0], &a[1])?; if c.n < 3.0 || c.xx == 0.0 { return Err(E::Div0); } ok(((c.yy - c.xy * c.xy / c.xx) / (c.n - 2.0)).sqrt()) }, "Typical error of the best-fit line.");
    for s in ["FORECAST(x,known_ys,known_xs)", "FORECAST.LINEAR(x,known_ys,known_xs)"] { r.e(s, 1, |ev, a| { let c = co(ev, &a[1], &a[2])?; if c.xx == 0.0 { return Err(E::Div0); } ok(c.my + c.xy / c.xx * (num(&a[0])? - c.mx)) }, "A value on the best-fit line."); }
    r.e("LINEST(known_ys,[known_xs],[const],[stats])", 0, |ev, a| fit(ev, a, false), "Best-fit line, with its statistics.");
    r.e("LOGEST(known_ys,[known_xs],[const],[stats])", 0, |ev, a| fit(ev, a, true), "Best-fit growth curve, with its statistics.");
    r.e("TREND(known_ys,[known_xs],[new_xs],[const])", 0, |ev, a| trend(ev, a, false), "Values along the best-fit line.");
    r.e("GROWTH(known_ys,[known_xs],[new_xs],[const])", 0, |ev, a| trend(ev, a, true), "Values along the best-fit growth curve.");
    r.e("FREQUENCY(data_array,bins_array)", 0, |ev, a| { let d = ev.nums(&a[..1])?; let b = ev.nums(&a[1..2])?; let mut s: Vec<usize> = (0..b.len()).collect(); s.sort_by(|x, y| b[*x].total_cmp(&b[*y])); let mut o = vec![0.0; b.len() + 1]; for x in d { let k = s.iter().find(|i| x <= b[**i]).copied().unwrap_or(b.len()); o[k] += 1.0 } Ok(Arr::new(o.len(), 1, o.into_iter().map(Val::Num).collect())) }, "How many values fall in each band.");
    r.e("STANDARDIZE(x,mean,standard_dev)", ALL, |_, a| { let s = num(&a[2])?; if s <= 0.0 { Err(E::Num) } else { ok((num(&a[0])? - num(&a[1])?) / s) } }, "Distance from the mean in standard deviations.");
    r.e("FISHER(x)", ALL, |_, a| ok(num(&a[0])?.atanh()), "Fisher transformation.");
    r.e("FISHERINV(y)", ALL, |_, a| ok(num(&a[0])?.tanh()), "Inverse Fisher transformation.");
    for s in ["PERMUT(number,number_chosen)", "PERMUTATIONA(number,number_chosen)"] { r.e(s, ALL, if s.starts_with("PERMUT(") { |_, a| { let (n, k) = (num(&a[0])?.trunc(), num(&a[1])?.trunc()); if n < 0.0 || k < 0.0 || k > n { return Err(E::Num); } let mut p = 1.0; let mut i = 0.0; while i < k { p *= n - i; i += 1.0 } ok(p) } } else { |_, a| ok(num(&a[0])?.trunc().powf(num(&a[1])?.trunc())) }, "Ways to arrange chosen items."); }
    r.e("PROB(x_range,prob_range,lower_limit,[upper_limit])", 12, |ev, a| { let (x, p) = pairs(ev, &a[0], &a[1])?; if (sum(&p) - 1.0).abs() > 1e-9 || p.iter().any(|v| *v < 0.0) { return Err(E::Num); } let l = num(&a[2])?; let u = opt(a, 3, l)?; ok(x.iter().zip(&p).filter(|v| *v.0 >= l && *v.0 <= u).map(|v| v.1).sum()) }, "Chance of falling in a range.");
    fn sub(ev: &Ev, k: i32, v: &[Val], skip_err: bool, hide: bool) -> R {
        let mut o = vec![]; let mut filled = 0;
        for x in v { let Val::Ref(q) = x else { o.extend(ev.arr(x)?.v.iter().filter(|v| !(skip_err && v.is_err())).cloned()); continue; }; let Some(q) = ev.clip(q) else { continue }; let sh = ev.sheet(q.s).unwrap();
            for r in q.r0..=q.r1 { if (hide || sh.filter.is_some()) && sh.hidden_rows.contains(&r) { continue; } for c in q.c0..=q.c1 { if ev.wb.is_subtotal(q.s, r, c) { continue; } let v = ev.cell(q.s, r, c); if skip_err && v.is_err() { continue; } o.push(v) } } }
        for v in &o { if !matches!(v, Val::Empty) { filled += 1 } }
        if k == 3 { return ok(filled as f64); }
        let arr = [Arr::new(o.len().max(1), 1, if o.is_empty() { vec![Val::Empty] } else { o })];
        let f = ["AVERAGE", "COUNT", "", "MAX", "MIN", "PRODUCT", "STDEV", "STDEVP", "SUM", "VAR", "VARP", "MEDIAN", "MODE.SNGL"].get(k as usize - 1).ok_or(E::Value)?;
        match get(find(f).unwrap()).kind { Kind::Eager(f) => f(ev, &arr), _ => Err(E::Value) }
    }
    r.e("SUBTOTAL(function_num,ref1,...)", 1, |ev, a| { let k = num(&a[0])? as i32; if !(1..=11).contains(&(k % 100)) { return Err(E::Value); } sub(ev, k % 100, &a[1..], false, k > 100) }, "A total that skips filtered rows and other subtotals.");
    r.e("AGGREGATE(function_num,options,ref1,...)", 3, |ev, a| {
        let (k, o) = (num(&a[0])? as i32, num(&a[1])? as i32); let skip = matches!(o, 2 | 3 | 6 | 7); let hide = matches!(o, 1 | 3 | 5 | 7);
        if (1..=13).contains(&k) { return sub(ev, k, &a[2..], skip, hide); }
        let v: Vec<Val> = ev.arr(&a[2])?.v.iter().filter(|v| !(skip && v.is_err())).cloned().collect(); if v.is_empty() { return Err(E::Num); }
        let f = match k { 14 => "LARGE", 15 => "SMALL", 16 => "PERCENTILE.INC", 17 => "QUARTILE.INC", 18 => "PERCENTILE.EXC", 19 => "QUARTILE.EXC", _ => return Err(E::Value) };
        match get(find(f).unwrap()).kind { Kind::Eager(f) => f(ev, &[Arr::new(v.len(), 1, v), a.get(3).cloned().ok_or(E::Value)?]), _ => Err(E::Value) }
    }, "A total that can skip errors and hidden rows.");
}
