//! Formulas that read their own column further up (running balances, loan schedules, opening and closing
//! columns), compiled once and run row by row on plain numbers. Any row with something else in it (text, a
//! blank where that matters, an error) is handed back to the general evaluator.
use crate::ast::*; use crate::eval::*; use crate::funcs::{self, math}; use crate::store::*; use crate::value::*; use crate::Book;
use std::cell::Cell;
thread_local! { /// Set by tests to compare with the general evaluator.
    pub static CAREFUL: Cell<bool> = const { Cell::new(false) }; }
/// One column being worked out: its cells so far.
pub struct Run { pub s: u32, pub c: u32, pub r0: u32, pub v: Vec<Option<Val>> }
struct Cellref<'a> { row: Ax, runs: Vec<usize>, col: Option<&'a Column> }
enum Node<'a> { Num(f64), At(Cellref<'a>), Neg(Box<Node<'a>>), Pct(Box<Node<'a>>), Bin(Op, Box<Node<'a>>, Box<Node<'a>>), If(Op, Box<[Node<'a>; 4]>), One(fn(f64) -> f64, Box<Node<'a>>), Round(u8, Box<Node<'a>>, i32), Best(bool, Vec<Node<'a>>), Sum(Vec<Node<'a>>) }
pub struct Prog<'a> { top: Node<'a> }

pub fn compile<'a>(wb: &'a Book, e: &'a Expr, s: u32, row: u32, col: u32, runs: &[Run]) -> Option<Prog<'a>> { if CAREFUL.with(|c| c.get()) { return None; } Some(Prog { top: node(wb, e, s, row, col, runs)? }) }
fn node<'a>(wb: &'a Book, e: &'a Expr, s: u32, row: u32, col: u32, runs: &[Run]) -> Option<Node<'a>> {
    let go = |e: &'a Expr| node(wb, e, s, row, col, runs); let bx = |e: &'a Expr| go(e).map(Box::new);
    Some(match e {
        Expr::Lit(Val::Num(x)) => Node::Num(*x), Expr::Paren(a) | Expr::Plus(a) => go(a)?, Expr::Neg(a) => Node::Neg(bx(a)?), Expr::Pct(a) => Node::Pct(bx(a)?),
        Expr::Ref(r) if !r.area => { let q = r.at(s, row, col)?; Node::At(Cellref { row: r.r0, runs: runs.iter().enumerate().filter(|(_, k)| k.s == q.s && k.c == q.c0).map(|x| x.0).collect(), col: wb.sheet(q.s)?.col(q.c0) }) }
        Expr::Bin(op, a, b) if matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div) => Node::Bin(*op, bx(a)?, bx(b)?),
        Expr::Func(id, args) => match (funcs::get(*id).name, &args[..]) {
            ("IF", [c, a, b]) => { let c = if let Expr::Paren(c) = c { c } else { c }; let Expr::Bin(op, x, y) = c else { return None }; if !matches!(op, Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge) { return None; } Node::If(*op, Box::new([go(x)?, go(y)?, go(a)?, go(b)?])) }
            ("ABS", [a]) => Node::One(f64::abs, bx(a)?),
            (k @ ("ROUND" | "ROUNDUP" | "ROUNDDOWN"), [a, Expr::Lit(Val::Num(d))]) => Node::Round(match k { "ROUND" => 0, "ROUNDUP" => 1, _ => 2 }, bx(a)?, *d as i32),
            (k @ ("MAX" | "MIN"), a) if !a.is_empty() => Node::Best(k == "MAX", a.iter().map(go).collect::<Option<_>>()?),
            ("SUM", a) if !a.is_empty() => Node::Sum(a.iter().map(go).collect::<Option<_>>()?),
            _ => return None,
        },
        _ => return None,
    })
}
/// The number in a cell. A blank counts as nought, unless `filled` is asked for.
#[inline] fn cell(k: &Cellref, row: u32, runs: &[Run], filled: bool) -> Option<f64> {
    let r = k.row.at(row); if r < 0 || r >= MAX_ROW as i64 { return None; } let r = r as u32;
    for i in &k.runs { let u = &runs[*i]; if r >= u.r0 && ((r - u.r0) as usize) < u.v.len() { return match &u.v[(r - u.r0) as usize] { Some(Val::Num(x)) => Some(*x), _ => None }; } }
    let (t, v) = k.col.map_or((0, 0.0), |c| c.raw(r)); if t == T_NUM || (t < T_NUM && !filled) { Some(v) } else { None }
}
fn run(n: &Node, row: u32, u: &[Run]) -> Option<f64> {
    let ok = |x: f64| x.is_finite().then_some(x);
    match n {
        Node::Num(x) => Some(*x), Node::At(k) => cell(k, row, u, false), Node::Neg(a) => Some(-run(a, row, u)?), Node::Pct(a) => Some(run(a, row, u)? / 100.0),
        Node::Bin(op, a, b) => { let (a, b) = (run(a, row, u)?, run(b, row, u)?); ok(match op { Op::Add => a + b, Op::Sub => a - b, Op::Mul => a * b, _ => a / b }) }
        Node::If(op, k) => if cmp_num(*op, run(&k[0], row, u)?, run(&k[1], row, u)?) { run(&k[2], row, u) } else { run(&k[3], row, u) },
        Node::One(f, a) => ok(f(run(a, row, u)?)), Node::Round(k, a, d) => { let x = run(a, row, u)?; ok(match k { 0 => math::round_half(x, *d), 1 => math::round_to(x, *d, true), _ => math::round_to(x, *d, false) }) }
        Node::Best(max, a) => { let mut m = if *max { f64::NEG_INFINITY } else { f64::INFINITY }; for a in a { let x = if let Node::At(k) = a { cell(k, row, u, true)? } else { run(a, row, u)? }; m = if *max { m.max(x) } else { m.min(x) } } ok(m) }
        Node::Sum(a) => { let mut t = 0.0; for a in a { t += run(a, row, u)? } ok(t) }
    }
}
impl Prog<'_> {
    /// The finished cell, as `Ev::finish` would give it, or nothing if this row needs the general evaluator.
    pub fn at(&self, row: u32, u: &[Run]) -> Option<f64> {
        match &self.top { Node::At(k) => cell(k, row, u, true), Node::Bin(op @ (Op::Add | Op::Sub), a, b) => { let (a, b) = (run(a, row, u)?, run(b, row, u)?); let r = if *op == Op::Add { a + b } else { a - b }; r.is_finite().then(|| snap(a, r)) } n => run(n, row, u) }
    }
}
