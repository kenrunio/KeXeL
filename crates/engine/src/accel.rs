//! Work that is handed to a graphics card when it is there and worth it.
//!
//! SUMIFS and its family with fixed ranges, filled down many rows, compare every row of a
//! table with every formula. Each condition column is replaced by ranks (the position of a
//! value among the sorted different values), so a condition becomes "rank between a and b":
//! whole-number tests that are exact and fast on any card.
use crate::ast::*;
use crate::book::Book;
use crate::calc::Block;
use crate::eval::*;
use crate::funcs::{self, cond};
use crate::store::*;
use crate::value::*;
use rayon::prelude::*;
use std::sync::Arc;

pub struct Job<'a> {
    /// One list of ranks per condition; an id names the content, so a card can keep its copy.
    pub ranks: Vec<(u64, &'a [u32])>,
    /// For each question, the lowest and highest rank wanted in each condition.
    pub bounds: Vec<u32>, pub questions: usize,
    pub sum: Option<(u64, &'a [f64])>,
    /// What to do with the values of the rows that meet every condition.
    pub pick: Pick,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick { Total, Max, Min }
pub trait Accel: Send + Sync {
    fn name(&self) -> String;
    /// Total and count for each question. `None` hands the work back to the processor.
    fn totals(&self, j: &Job) -> Option<Vec<(f64, u32)>>;
}
/// Below this many row tests the processor finishes before a card has started.
const WORTH: f64 = 6e7;

pub struct Ranked { ranks: Vec<u32>, nums: Vec<f64>, texts: Vec<u32> }
fn rank(wb: &Book, q: &Rect, n: usize) -> Option<Ranked> {
    let mut nums = vec![]; let mut texts = vec![]; let col = wb.sheet(q.s)?.col(q.c0)?;
    for i in 0..n as u32 { let (t, v) = col.raw(q.r0 + i); match t { T_NUM => nums.push(v + 0.0), T_STR => texts.push(wb.pool.fold(v)), T_EMPTY => {} _ => return None } }
    nums.par_sort_unstable_by(f64::total_cmp); nums.dedup(); texts.par_sort_unstable(); texts.dedup();
    let k = nums.len() as u32;
    let ranks = (0..n as u32).into_par_iter().with_min_len(4096).map(|i| { let (t, v) = col.raw(q.r0 + i); match t { T_NUM => 1 + nums.partition_point(|x| *x < v) as u32, T_STR => 1 + k + texts.partition_point(|x| *x < wb.pool.fold(v)) as u32, _ => 0 } }).collect();
    Some(Ranked { ranks, nums, texts })
}
impl Ranked {
    /// The ranks that meet a condition. (1, 0) when none can.
    /// `close` is how a formula compares numbers: equal when they agree to 15 digits. Conditions such as ">5" compare exactly.
    fn span(&self, wb: &Book, c: &cond::Crit, close: bool) -> Option<(u32, u32)> {
        let k = self.nums.len() as u32;
        match c {
            cond::Crit::Num(op, x) => { let (mut lo, mut hi) = (self.nums.partition_point(|v| v < x), self.nums.partition_point(|v| v <= x));
                if close { while lo > 0 && near(self.nums[lo - 1], *x) { lo -= 1 } while hi < self.nums.len() && near(self.nums[hi], *x) { hi += 1 } } let (lo, hi) = (lo as u32, hi as u32);
                Some(match op { Op::Eq => { if !self.texts.is_empty() { return None; } if hi > lo { (lo + 1, hi) } else { (1, 0) } } Op::Lt => (1, lo), Op::Le => (1, hi), Op::Gt => (hi + 1, k), Op::Ge => (lo + 1, k), _ => return None }) }
            cond::Crit::Text(Op::Eq, p, false) => Some(match wb.pool.fold_of(p).and_then(|f| self.texts.binary_search(&f).ok()) { Some(i) => (1 + k + i as u32, 1 + k + i as u32), None => (1, 0) }),
            _ => None,
        }
    }
}
/// Answers for every suitable call inside a block's formula, by the call's place in the tree.
pub fn prepare(wb: &Book, b: &Block, a: u32, z: u32, cells: &mut u64) -> Vec<(usize, Vec<Val>)> {
    let Some(card) = &wb.accel else { return vec![] }; let m = (z - a + 1) as usize; if m < 64 { return vec![]; }
    let mut calls = vec![]; wb.form(b.f).walk(&mut |e| if let Expr::Func(id, v) = e { if matches!(funcs::get(*id).name, "SUMIF" | "SUMIFS" | "COUNTIF" | "COUNTIFS" | "AVERAGEIF" | "AVERAGEIFS" | "MAXIFS" | "MINIFS" | "SUMPRODUCT") { calls.push((e, funcs::get(*id).name, v)) } });
    let mut out = vec![]; for (e, name, args) in calls { if crate::calc::STOP.load(std::sync::atomic::Ordering::Relaxed) { break; } if let Some(v) = if name == "SUMPRODUCT" { product(wb, card, b, a, m, args) } else { one(wb, card, b, a, m, name, args) } { *cells += m as u64; out.push((e as *const Expr as usize, v)) } } out
}
fn one(wb: &Book, card: &Arc<dyn Accel>, b: &Block, a: u32, m: usize, name: &'static str, args: &[Expr]) -> Option<Vec<Val>> {
    let fixed = |e: &Expr| matches!(e, Expr::Ref(r) if r.area && r.r0.abs && r.r1.abs);
    let first = if matches!(name, "SUMIFS" | "AVERAGEIFS" | "MAXIFS" | "MINIFS") { 1 } else { 0 };
    for (i, x) in args.iter().enumerate() { let range = (i >= first && (i - first) % 2 == 0) || i < first; if range && !fixed(x) { return None; } }
    let plan = |r: u32| -> Option<(Option<Rect>, Vec<(Rect, cond::Crit)>)> { let mut ev = Ev::new(wb, &wb.caches, b.s); ev.row = r; ev.col = b.c; let v: Vec<Val> = args.iter().map(|x| ev.eval(x, &vec![])).map(|v| if let Val::Ref(q) = v { if q.is_cell() { return ev.value(v); } v } else { v }).collect(); cond::plan(name, &ev, &v).ok() };
    run(wb, card, a, m, name, &plan, false)
}
type Plan<'p> = dyn Fn(u32) -> Option<(Option<Rect>, Vec<(Rect, cond::Crit)>)> + Sync + 'p;
/// SUMPRODUCT used as a count or a total with conditions, such as `SUMPRODUCT(($A$2:$A$9<A2)*($B$2:$B$9>B2)*$C$2:$C$9)`
/// or `SUMPRODUCT(--($A$2:$A$9<A2),$C$2:$C$9)`: the same work as COUNTIFS or SUMIFS when every cell holds a number.
fn product(wb: &Book, card: &Arc<dyn Accel>, b: &Block, a: u32, m: usize, args: &[Expr]) -> Option<Vec<Val>> {
    let fixed = |e: &Expr| matches!(e, Expr::Ref(r) if r.area && r.r0.abs && r.r1.abs);
    fn bare(e: &Expr) -> &Expr { match e { Expr::Paren(x) => bare(x), _ => e } }
    // A comparison counts as 1 or 0 only once it is multiplied or negated twice; alone, SUMPRODUCT takes it as 0.
    fn factors<'e>(e: &'e Expr, made: bool, out: &mut Vec<(&'e Expr, bool)>) { match bare(e) { Expr::Bin(Op::Mul, l, r) => { factors(l, true, out); factors(r, true, out) } Expr::Neg(x) if matches!(bare(x), Expr::Neg(_)) => { if let Expr::Neg(y) = bare(x) { factors(y, true, out) } } x => out.push((x, made)) } }
    let mut fs = vec![]; for x in args { factors(x, false, &mut fs) }
    let (mut tests, mut sum): (Vec<(&Expr, Op, &Expr)>, Option<&Expr>) = (vec![], None);
    let flip = |o: Op| match o { Op::Lt => Op::Gt, Op::Gt => Op::Lt, Op::Le => Op::Ge, Op::Ge => Op::Le, o => o };
    for (f, made) in fs {
        match f {
            Expr::Bin(o @ (Op::Eq | Op::Lt | Op::Le | Op::Gt | Op::Ge), l, r) if made => { let (l, r) = (bare(l), bare(r)); if fixed(l) && !fixed(r) { tests.push((l, *o, r)) } else if fixed(r) && !fixed(l) { tests.push((r, flip(*o), l)) } else { return None } }
            x if fixed(x) && sum.is_none() => sum = Some(x),
            _ => return None,
        }
    }
    if tests.is_empty() { return None; }
    let plan = |r: u32| -> Option<(Option<Rect>, Vec<(Rect, cond::Crit)>)> {
        let mut ev = Ev::new(wb, &wb.caches, b.s); ev.row = r; ev.col = b.c;
        let area = |ev: &mut Ev, x: &Expr| if let Val::Ref(q) = ev.eval(x, &vec![]) { Some(q) } else { None };
        let mut c = vec![]; for (q, o, x) in &tests { let q = area(&mut ev, q)?; let v = ev.eval(x, &vec![]); let v = if let Val::Ref(p) = v { if !p.is_cell() { return None; } ev.value(Val::Ref(p)) } else { v }; let Val::Num(x) = v else { return None }; c.push((q, cond::Crit::Num(*o, x))) }
        let s = match sum { Some(x) => Some(area(&mut ev, x)?), None => None }; Some((s, c)) };
    run(wb, card, a, m, "SUMPRODUCT", &plan, true)
}
/// Hands the conditions to the card. `strict` is SUMPRODUCT's rule: a blank or text anywhere sends it back to the processor.
fn run(wb: &Book, card: &Arc<dyn Accel>, a: u32, m: usize, name: &'static str, plan: &Plan, strict: bool) -> Option<Vec<Val>> {
    let (sum, conds) = plan(a)?; if conds.is_empty() || conds.len() > 4 { return None; }
    let q0 = conds[0].0; if q0.cols() != 1 || conds.iter().any(|c| c.0.rows() != q0.rows() || c.0.cols() != 1) || sum.map_or(false, |s| s.rows() != q0.rows() || s.cols() != 1) { return None; }
    // When every condition is "equals", the processor's lookup table is quicker still.
    if conds.iter().all(|c| matches!(c.1, cond::Crit::Num(Op::Eq, _) | cond::Crit::Text(Op::Eq, _, false))) { return None; }
    let end = conds.iter().map(|c| wb.used(c.0.s).0.saturating_sub(c.0.r0)).chain(sum.map(|s| wb.used(s.s).0.saturating_sub(s.r0))).max()?; let n = q0.rows().min(end as usize); if strict && n != q0.rows() { return None; }
    if (n as f64) * (m as f64) * (conds.len() as f64) < WORTH { return None; }
    let id = |q: &Rect| crate::index::join_keys(&[wb.sheet(q.s).and_then(|s| s.col(q.c0)).map_or(0, |c| c.ver), q.r0 as u64, n as u64]);
    let mut kept = wb.ranked.lock().unwrap(); if kept.len() > 12 { kept.clear() }
    let mut rk: Vec<(u64, Arc<Ranked>)> = vec![]; for (q, _) in &conds { let k = id(q); let r = match kept.get(&k) { Some(r) => r.clone(), None => { let r = Arc::new(rank(wb, q, n)?); kept.insert(k, r.clone()); r } }; rk.push((k, r)) }
    drop(kept);
    if strict && rk.iter().any(|r| !r.1.texts.is_empty() || r.1.ranks.contains(&0)) { return None; }
    // An "equals" condition lets the processor look at only the rows with that value, which is far quicker
    // than any card when the value is rare. Count only those rows before deciding.
    let left = conds.iter().zip(&rk).filter(|(c, _)| matches!(c.1, cond::Crit::Num(Op::Eq, _) | cond::Crit::Text(Op::Eq, _, false))).map(|(_, r)| n as f64 / (r.1.nums.len() + r.1.texts.len()).max(1) as f64).fold(n as f64, f64::min);
    if left * (m as f64) * (conds.len() as f64) < WORTH { return None; }
    let mut vals = vec![]; let mut some = vec![];
    if let Some(s) = sum {
        let col = wb.sheet(s.s)?.col(s.c0)?; vals.reserve(n); let mut gaps = false;
        for i in 0..n as u32 { let (t, v) = col.raw(s.r0 + i); if t == T_ERR || (strict && t != T_NUM && t != T_EMPTY) { return None; } gaps |= t != T_NUM; vals.push(if t == T_NUM { v } else { 0.0 }) }
        // Only numbers count towards an average, a largest or a smallest.
        if gaps && (name.starts_with("AVERAGE") || name == "MAXIFS" || name == "MINIFS") { some = (0..n as u32).map(|i| (col.raw(s.r0 + i).0 == T_NUM) as u32).collect(); }
    }
    let k = rk.len() + !some.is_empty() as usize;
    let bounds: Vec<Vec<u32>> = (0..m as u32).into_par_iter().with_min_len(256).map(|i| { let (_, c) = plan(a + i)?; let mut o = Vec::with_capacity(2 * k); for (c, r) in c.iter().zip(&rk) { let (lo, hi) = r.1.span(wb, &c.1, strict)?; o.push(lo); o.push(hi) } if !some.is_empty() { o.push(1); o.push(1) } Some(o) }).collect::<Option<_>>()?;
    let mut ranks: Vec<(u64, &[u32])> = rk.iter().map(|r| (r.0, &r.1.ranks[..])).collect(); if !some.is_empty() { ranks.push((id(&sum?) ^ 0x5555, &some)) }
    let got = card.totals(&Job { ranks, bounds: bounds.concat(), questions: m, sum: sum.map(|s| (id(&s) ^ 0xAAAA, &vals[..])), pick: match name { "MAXIFS" => Pick::Max, "MINIFS" => Pick::Min, _ => Pick::Total } })?;
    let name = if name == "SUMPRODUCT" { if sum.is_some() { "SUMIFS" } else { "COUNTIFS" } } else { name };
    Some(got.into_iter().map(|(s, n)| Val::from_r(cond::answer(name, Agg { sum: s, n: n as usize, min: s, max: s }))).collect())
}
