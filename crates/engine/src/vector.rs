//! Works out a formula for up to 1,024 rows in one go. Anything out of the ordinary
//! (text, errors, a division by zero) returns `None`, and those rows are done one by one.
use crate::ast::*;
use crate::eval::*;
use crate::funcs::{self, math};
use crate::store::*;
use crate::value::*;

pub enum V<'a> { C(f64), S(&'a [f64]), O(Vec<f64>) }
impl<'a> V<'a> {
    #[inline(always)] fn at(&self, i: usize) -> f64 { match self { V::C(x) => *x, V::S(s) => s[i], V::O(s) => s[i] } }
    pub fn vec(self, n: usize) -> Vec<f64> { match self { V::C(x) => vec![x; n], V::S(s) => s.to_vec(), V::O(s) => s } }
}
fn map(a: V<'_>, n: usize, f: impl Fn(f64) -> f64) -> V<'static> {
    match a { V::C(x) => V::C(f(x)), V::S(s) => V::O(s.iter().map(|x| f(*x)).collect()), V::O(mut s) => { for x in &mut s { *x = f(*x) } let _ = n; V::O(s) } }
}
fn zip(a: V<'_>, b: V<'_>, n: usize, f: impl Fn(f64, f64) -> f64) -> V<'static> {
    match (a, b) {
        (V::C(x), V::C(y)) => V::C(f(x, y)),
        (V::S(x), V::S(y)) => V::O(x.iter().zip(y).map(|(x, y)| f(*x, *y)).collect()),
        (V::O(mut x), V::S(y)) => { for (x, y) in x.iter_mut().zip(y) { *x = f(*x, *y) } V::O(x) }
        (V::O(mut x), V::C(y)) => { for x in &mut x { *x = f(*x, y) } V::O(x) }
        (V::O(mut x), V::O(y)) => { for (x, y) in x.iter_mut().zip(&y) { *x = f(*x, *y) } V::O(x) }
        (a, b) => V::O((0..n).map(|i| f(a.at(i), b.at(i))).collect()),
    }
}
fn finite(v: V) -> Option<V> { let ok = match &v { V::C(x) => x.is_finite(), V::S(_) => true, V::O(s) => s.iter().fold(0.0, |a, x| a + x * 0.0) == 0.0 }; ok.then_some(v) }

fn column<'a>(ev: &Ev<'a>, s: u32, c: u32, r: u32, n: usize) -> Option<V<'a>> {
    let col = match ev.sheet(s)?.col(c) { Some(c) => c, None => return Some(V::C(0.0)) };
    let (k, o) = (r as usize / N, r as usize % N);
    let good = |ch: &Chunk, a: usize, b: usize| ch.mask & !T_NUM == 0 || ch.t[a..b].iter().all(|t| *t <= T_NUM);
    if o + n <= N { return match col.chunk(k) { None => Some(V::C(0.0)), Some(ch) => good(ch, o, o + n).then(|| V::S(&ch.v[o..o + n])) }; }
    let mut out = vec![0.0; n]; let m = N - o;
    if let Some(ch) = col.chunk(k) { if !good(ch, o, N) { return None; } out[..m].copy_from_slice(&ch.v[o..]) }
    if let Some(ch) = col.chunk(k + 1) { if !good(ch, 0, n - m) { return None; } out[m..].copy_from_slice(&ch.v[..n - m]) }
    Some(V::O(out))
}
/// Totals of a range for each row: fixed ranges once, ranges that grow downwards as a running total.
fn totals(ev: &Ev, r: &RefE, row: u32, n: usize) -> Option<Vec<Agg>> {
    let q = r.at(ev.s, row, ev.col)?;
    if r.r0.abs && r.r1.abs { return Some(vec![ev.agg_rect(&q).ok()?; n]); }
    if !(r.r0.abs && !r.r1.abs) || r.r0.v as i64 > r.r1.at(row) { return None; }
    r.at(ev.s, row + n as u32 - 1, ev.col)?;
    let mut t = ev.agg_rect(&q).ok()?; let mut out = Vec::with_capacity(n); out.push(t);
    let sh = ev.sheet(q.s)?;
    for i in 1..n as u32 { for c in q.c0..=q.c1 { let (k, v) = sh.raw(q.r1 + i, c); if k == T_NUM { t.add(v) } else if k == T_ERR { return None; } } out.push(t) }
    Some(out)
}
pub fn nums<'a>(ev: &Ev<'a>, e: &'a Expr, row: u32, n: usize) -> Option<V<'a>> {
    match e {
        Expr::Lit(Val::Num(x)) => Some(V::C(*x)),
        Expr::Paren(a) | Expr::Plus(a) => nums(ev, a, row, n),
        Expr::Ref(r) if !r.area => {
            let q = r.at(ev.s, row, ev.col)?;
            if r.r0.abs { let (t, v) = ev.sheet(q.s)?.raw(q.r0, q.c0); return (t <= T_NUM).then_some(V::C(v)); }
            r.at(ev.s, row + n as u32 - 1, ev.col)?;
            column(ev, q.s, q.c0, q.r0, n)
        }
        Expr::Neg(a) => Some(map(nums(ev, a, row, n)?, n, |x| -x)),
        Expr::Pct(a) => Some(map(nums(ev, a, row, n)?, n, |x| x / 100.0)),
        Expr::Bin(op, a, b) => {
            if !matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Pow) { return None; }
            let (a, b) = (nums(ev, a, row, n)?, nums(ev, b, row, n)?);
            finite(match op {
                Op::Add => zip(a, b, n, |x, y| x + y), Op::Sub => zip(a, b, n, |x, y| x - y), Op::Mul => zip(a, b, n, |x, y| x * y), Op::Div => zip(a, b, n, |x, y| x / y),
                _ => zip(a, b, n, |x, y| if x == 0.0 && y == 0.0 { f64::NAN } else { x.powf(y) }),
            })
        }
        Expr::Func(id, args) => {
            if ev.pre.iter().any(|p| p.at == e as *const Expr as usize) {
                let p = ev.pre.iter().find(|p| p.at == e as *const Expr as usize)?; let a = (row - p.row0) as usize;
                return p.v[a..a + n].iter().map(|v| if let Val::Num(x) = v { Some(*x) } else { None }).collect::<Option<Vec<_>>>().map(V::O);
            }
            let name = funcs::get(*id).name;
            let one = |f: fn(f64) -> f64| -> Option<V<'static>> { finite(map(nums(ev, &args[0], row, n)?, n, f)) };
            match name {
                "PI" => Some(V::C(std::f64::consts::PI)),
                "ABS" => one(f64::abs), "SQRT" => one(f64::sqrt), "EXP" => one(f64::exp), "LN" => one(f64::ln), "LOG10" => one(f64::log10),
                "SIN" => one(f64::sin), "COS" => one(f64::cos), "TAN" => one(f64::tan), "ATAN" => one(f64::atan),
                "INT" => one(|x| { let n = x.round(); if near(x, n) { n } else { x.floor() } }),
                "ROUND" | "ROUNDUP" | "ROUNDDOWN" => {
                    let V::C(d) = nums(ev, &args[1], row, n)? else { return None }; let d = d as i32;
                    let x = nums(ev, &args[0], row, n)?;
                    Some(match name { "ROUND" => map(x, n, |x| math::round_half(x, d)), "ROUNDUP" => map(x, n, |x| math::round_to(x, d, true)), _ => map(x, n, |x| math::round_to(x, d, false)) })
                }
                "MOD" => finite(zip(nums(ev, &args[0], row, n)?, nums(ev, &args[1], row, n)?, n, |x, y| if y == 0.0 { f64::NAN } else { math::modulo(x, y) })),
                "POWER" => finite(zip(nums(ev, &args[0], row, n)?, nums(ev, &args[1], row, n)?, n, |x, y| if x == 0.0 && y == 0.0 { f64::NAN } else { x.powf(y) })),
                "IF" if args.len() == 3 => {
                    let c = bools(ev, &args[0], row, n)?; let (a, b) = (nums(ev, &args[1], row, n)?, nums(ev, &args[2], row, n)?);
                    Some(V::O((0..n).map(|i| if c[i] { a.at(i) } else { b.at(i) }).collect()))
                }
                "SUM" | "AVERAGE" | "MIN" | "MAX" | "COUNT" => {
                    if name == "SUM" && args.iter().all(|a| matches!(a, Expr::Ref(r) if !r.r0.abs && r.r0 == r.r1)) {
                        // Across a row: add whole columns together.
                        let mut t = vec![0.0; n];
                        for a in args { let Expr::Ref(r) = a else { return None }; let q = r.at(ev.s, row, ev.col)?; r.at(ev.s, row + n as u32 - 1, ev.col)?; if q.cols() > 64 { return None; } for c in q.c0..=q.c1 { let v = column(ev, q.s, c, q.r0, n)?; for (i, t) in t.iter_mut().enumerate() { *t += v.at(i) } } }
                        return finite(V::O(t));
                    }
                    let [Expr::Ref(r)] = &args[..] else { return None }; if !r.area { return None; }
                    finite(V::O(totals(ev, r, row, n)?.iter().map(|t| match name { "SUM" => t.sum, "COUNT" => t.n as f64, "AVERAGE" => t.sum / t.n as f64, "MIN" => if t.n == 0 { 0.0 } else { t.min }, _ => if t.n == 0 { 0.0 } else { t.max } }).collect()))
                }
                _ => None,
            }
        }
        _ => None,
    }
}
fn bools(ev: &Ev, e: &Expr, row: u32, n: usize) -> Option<Vec<bool>> {
    match e {
        Expr::Paren(a) => bools(ev, a, row, n),
        Expr::Bin(op, a, b) if matches!(op, Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge) => { let (a, b) = (nums(ev, a, row, n)?, nums(ev, b, row, n)?); Some((0..n).map(|i| cmp_num(*op, a.at(i), b.at(i))).collect()) }
        Expr::Func(id, args) => match funcs::get(*id).name {
            k @ ("AND" | "OR") => { let mut t = vec![k == "AND"; n]; for a in args { let v = bools(ev, a, row, n)?; for i in 0..n { if k == "AND" { t[i] &= v[i] } else { t[i] |= v[i] } } } Some(t) }
            "NOT" => Some(bools(ev, &args[0], row, n)?.into_iter().map(|x| !x).collect()), _ => None,
        },
        _ => None,
    }
}
/// The finished numbers for a run of rows.
pub fn finish(ev: &Ev, e: &Expr, row: u32, n: usize) -> Option<Vec<f64>> {
    if let Expr::Bin(op @ (Op::Add | Op::Sub), a, b) = e {
        let (a, b) = (nums(ev, a, row, n)?, nums(ev, b, row, n)?);
        return finite(if *op == Op::Add { zip(a, b, n, |x, y| snap(x, x + y)) } else { zip(a, b, n, |x, y| snap(x, x - y)) }).map(|v| v.vec(n));
    }
    // A formula that only points at another cell must keep that cell's kind, so blanks and text go the slow way.
    nums(ev, e, row, n).and_then(finite).map(|v| v.vec(n))
}
