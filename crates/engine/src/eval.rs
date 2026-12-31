//! Works out one formula for one cell.
use crate::ast::*;
use crate::book::Book;
use crate::funcs::{self, Kind};
use crate::index::Caches;
use crate::store::*;
use crate::value::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

pub type Env = Vec<(Arc<str>, Val)>;

/// Results of cells that depend on each other, before they are written back.
#[derive(Default)]
pub struct Overlay { pub cols: HashMap<(u32, u32), Vec<OvCol>>, pub demand: bool }
pub struct OvCol { pub r0: u32, pub v: Vec<Option<Val>> }
impl Overlay {
    fn hit(&self, s: u32, r: u32, c: u32) -> Option<&Option<Val>> {
        self.cols.get(&(s, c))?.iter().find(|o| r >= o.r0 && r < o.r0 + o.v.len() as u32).map(|o| &o.v[(r - o.r0) as usize])
    }
    pub fn touches(&self, q: &Rect) -> bool {
        if self.cols.len() < q.cols() { self.cols.iter().any(|(k, v)| k.0 == q.s && k.1 >= q.c0 && k.1 <= q.c1 && v.iter().any(|o| o.r0 <= q.r1 && o.r0 + o.v.len() as u32 > q.r0)) }
        else { (q.c0..=q.c1).any(|c| self.cols.get(&(q.s, c)).map_or(false, |v| v.iter().any(|o| o.r0 <= q.r1 && o.r0 + o.v.len() as u32 > q.r0))) }
    }
}
/// Answers worked out for many rows at once, for one function call inside a formula.
pub struct Pre<'a> { pub at: usize, pub row0: u32, pub v: &'a [Val] }

pub struct Ev<'a> {
    pub wb: &'a Book, pub s: u32, pub row: u32, pub col: u32,
    pub ov: Option<&'a Overlay>, pub missing: Cell<Option<(u32, u32, u32)>>,
    pub caches: &'a Caches, pub near: RefCell<Vec<(crate::index::Key, Arc<crate::index::Entry>)>>,
    pub reads: RefCell<Vec<Rect>>, pub pre: Vec<Pre<'a>>, pub depth: Cell<u32>,
}
#[derive(Clone, Copy)]
pub struct Agg { pub sum: f64, pub n: usize, pub min: f64, pub max: f64 }
impl Agg {
    pub const ZERO: Agg = Agg { sum: 0.0, n: 0, min: f64::INFINITY, max: f64::NEG_INFINITY };
    pub fn add(&mut self, x: f64) { self.sum += x; self.n += 1; self.min = self.min.min(x); self.max = self.max.max(x) }
    pub fn join(&mut self, o: &Agg) { self.sum += o.sum; self.n += o.n; self.min = self.min.min(o.min); self.max = self.max.max(o.max) }
}

pub fn num(v: &Val) -> Result<f64, E> {
    match v {
        Val::Num(x) => Ok(*x), Val::Empty => Ok(0.0), Val::Bool(b) => Ok(*b as u8 as f64),
        Val::Str(s) => crate::numfmt::parse_number(s).map(|x| x.0).ok_or(E::Value),
        Val::Err(e) => Err(*e), Val::Arr(a) => num(&a.v[0]), _ => Err(E::Value),
    }
}
pub fn text(v: &Val) -> Result<Arc<str>, E> {
    match v {
        Val::Str(s) => Ok(s.clone()), Val::Empty => Ok("".into()), Val::Num(x) => Ok(crate::numfmt::general(*x).into()),
        Val::Bool(b) => Ok(if *b { "TRUE" } else { "FALSE" }.into()), Val::Err(e) => Err(*e), Val::Arr(a) => text(&a.v[0]), _ => Err(E::Value),
    }
}
pub fn truth(v: &Val) -> Result<bool, E> {
    match v {
        Val::Bool(b) => Ok(*b), Val::Num(x) => Ok(*x != 0.0), Val::Empty => Ok(false), Val::Err(e) => Err(*e), Val::Arr(a) => truth(&a.v[0]),
        Val::Str(s) if s.eq_ignore_ascii_case("true") => Ok(true), Val::Str(s) if s.eq_ignore_ascii_case("false") => Ok(false), _ => Err(E::Value),
    }
}
/// Excel treats numbers that agree to about 15 digits as equal.
#[inline(always)]
pub fn near(a: f64, b: f64) -> bool { a == b || (a - b).abs() <= a.abs().max(b.abs()) * 8.9e-16 }
#[inline(always)]
pub fn snap(a: f64, r: f64) -> f64 { if r != 0.0 && r.abs() <= a.abs() * 8.9e-16 { 0.0 } else { r } }
#[inline(always)]
pub fn cmp_num(op: Op, a: f64, b: f64) -> bool {
    let eq = near(a, b);
    match op { Op::Eq => eq, Op::Ne => !eq, Op::Lt => a < b && !eq, Op::Le => a < b || eq, Op::Gt => a > b && !eq, _ => a > b || eq }
}
/// Numbers, then text, then TRUE and FALSE.
pub fn order(a: &Val, b: &Val) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    let rank = |v: &Val| match v { Val::Num(_) => 0, Val::Str(_) => 1, Val::Bool(_) => 2, Val::Err(_) => 3, _ => 4 };
    match (a, b) {
        (Val::Num(x), Val::Num(y)) => if near(*x, *y) { Equal } else { x.partial_cmp(y).unwrap_or(Equal) },
        (Val::Str(x), Val::Str(y)) => text_order(x, y),
        (Val::Bool(x), Val::Bool(y)) => x.cmp(y),
        (Val::Empty, Val::Empty) => Equal,
        (Val::Empty, y) => match y { Val::Num(_) => order(&Val::Num(0.0), y), Val::Str(s) => if s.is_empty() { Equal } else { Less }, Val::Bool(b) => false.cmp(b), _ => Less },
        (_, Val::Empty) => order(b, a).reverse(),
        _ => rank(a).cmp(&rank(b)),
    }
}
pub fn text_order(x: &str, y: &str) -> std::cmp::Ordering {
    if x.is_ascii() && y.is_ascii() {
        // Excel sorts punctuation before digits before letters.
        let k = |b: u8| { let b = b.to_ascii_lowercase(); if b.is_ascii_alphabetic() { 512 + b as u16 } else if b.is_ascii_digit() { 256 + b as u16 } else { b as u16 } };
        x.bytes().map(k).cmp(y.bytes().map(k))
    } else { x.to_lowercase().cmp(&y.to_lowercase()) }
}
pub fn compare(op: Op, a: &Val, b: &Val) -> Val {
    if let Val::Err(e) = a { return Val::Err(*e); }
    if let Val::Err(e) = b { return Val::Err(*e); }
    if let (Val::Num(x), Val::Num(y)) = (a, b) { return Val::Bool(cmp_num(op, *x, *y)); }
    let o = order(a, b);
    Val::Bool(match op { Op::Eq => o.is_eq(), Op::Ne => o.is_ne(), Op::Lt => o.is_lt(), Op::Le => o.is_le(), Op::Gt => o.is_gt(), _ => o.is_ge() })
}
pub fn pow(a: f64, b: f64) -> R {
    if a == 0.0 && b == 0.0 { return Err(E::Num); }
    if a == 0.0 && b < 0.0 { return Err(E::Div0); }
    let mut r = a.powf(b);
    // An odd root of a negative number, such as (-8)^(1/3), is real.
    if r.is_nan() && a < 0.0 { let k = 1.0 / b; if near(k, k.round()) && k.round() % 2.0 != 0.0 { r = -(-a).powf(b) } }
    if r.is_finite() { Ok(Val::Num(r)) } else { Err(E::Num) }
}
fn binary(op: Op, a: &Val, b: &Val) -> Val {
    use Op::*;
    match op {
        Eq | Ne | Lt | Le | Gt | Ge => compare(op, a, b),
        Cat => Val::from_r((|| { let (x, y) = (text(a)?, text(b)?); let mut s = String::with_capacity(x.len() + y.len()); s.push_str(&x); s.push_str(&y); Ok(Val::from(s)) })()),
        _ => Val::from_r((|| {
            let (x, y) = (num(a)?, num(b)?);
            let r = match op { Add => x + y, Sub => x - y, Mul => x * y, Div => { if y == 0.0 { return Err(E::Div0); } x / y } _ => return pow(x, y) };
            if r.is_finite() { Ok(Val::Num(r)) } else { Err(E::Num) }
        })()),
    }
}
fn pick<'b>(v: &'b Val, r: usize, c: usize) -> Option<&'b Val> {
    match v {
        Val::Arr(a) => { let (r, c) = (if a.rows == 1 { 0 } else { r }, if a.cols == 1 { 0 } else { c }); (r < a.rows && c < a.cols).then(|| a.at(r, c)) }
        v => Some(v),
    }
}
/// Apply `f` to every position of the given values, repeating single ones.
pub fn spread(vals: &[&Val], f: &mut dyn FnMut(&[Val]) -> Val) -> Val {
    let (mut h, mut w) = (1, 1);
    for v in vals { if let Val::Arr(a) = v { h = h.max(a.rows); w = w.max(a.cols) } }
    let mut out = Vec::with_capacity(h * w);
    let mut arg: Vec<Val> = Vec::with_capacity(vals.len());
    for r in 0..h { for c in 0..w {
        arg.clear();
        for v in vals { match pick(v, r, c) { Some(x) => arg.push(x.clone()), None => break } }
        out.push(if arg.len() == vals.len() { match f(&arg) { Val::Arr(a) => a.v[0].clone(), v => v } } else { Val::Err(E::NA) });
    } }
    Arr::new(h, w, out)
}

impl<'a> Ev<'a> {
    pub fn new(wb: &'a Book, caches: &'a Caches, s: u32) -> Ev<'a> {
        Ev { wb, s, row: 0, col: 0, ov: None, missing: Cell::new(None), caches, near: Default::default(), reads: Default::default(), pre: vec![], depth: Cell::new(0) }
    }
    pub fn sheet(&self, s: u32) -> Option<&'a Sheet> { self.wb.sheet(s) }
    pub fn cell(&self, s: u32, r: u32, c: u32) -> Val {
        if let Some(o) = self.ov { if let Some(h) = o.hit(s, r, c) { match h { Some(v) => return v.clone(), None => if o.demand { if self.missing.get().is_none() { self.missing.set(Some((s, r, c))) } return Val::Err(E::Circ); } } } }
        match self.sheet(s) { Some(sh) => { let (t, v) = sh.raw(r, c); self.wb.val(t, v) } None => Val::Err(E::Ref) }
    }
    pub fn overlaid(&self, q: &Rect) -> bool { self.ov.map_or(false, |o| o.touches(q)) }
    pub fn used_end(&self, s: u32) -> (u32, u32) { self.wb.used(s) }
    /// The part of a range that can hold anything.
    pub fn clip(&self, q: &Rect) -> Option<Rect> {
        let (r, c) = self.used_end(q.s);
        let (r, c) = if self.ov.is_some() || r == 0 { let u = self.wb.extent(q.s); (r.max(u.0), c.max(u.1)) } else { (r, c) };
        if r == 0 || q.r0 >= r || q.c0 >= c { return None; }
        Some(Rect { r1: q.r1.min(r - 1), c1: q.c1.min(c - 1), ..*q })
    }
    pub fn array_of(&self, q: &Rect) -> Val {
        let mut q = *q;
        if q.rows() > 100_000 || q.cols() > 2000 {
            let k = self.clip(&q).unwrap_or(Rect { r1: q.r0, c1: q.c0, ..q });
            if q.r1 == MAX_ROW - 1 || q.rows() > 100_000 && q.r0 == 0 && q.r1 == MAX_ROW - 1 { q.r1 = k.r1.max(q.r0) }
            if q.c1 == MAX_COL - 1 { q.c1 = k.c1.max(q.c0) }
        }
        let mut v = Vec::with_capacity(q.rows() * q.cols());
        for r in q.r0..=q.r1 { for c in q.c0..=q.c1 { v.push(self.cell(q.s, r, c)) } }
        Arr::new(q.rows(), q.cols(), v)
    }
    /// A plain value or an array: never a reference.
    pub fn value(&self, v: Val) -> Val {
        match v { Val::Ref(q) => if q.is_cell() { self.cell(q.s, q.r0, q.c0) } else { self.array_of(&q) }, Val::Multi(_) => Val::Err(E::Value), v => v }
    }
    pub fn arr(&self, v: &Val) -> Result<Arc<Arr>, E> {
        match self.value(v.clone()) { Val::Arr(a) => Ok(a), Val::Err(e) => Err(e), v => Ok(Arc::new(Arr { rows: 1, cols: 1, v: vec![v] })) }
    }
    pub fn note_read(&self, q: Rect) { self.reads.borrow_mut().push(q) }

    /// Visit every value given to a function. `f(value, from_a_range)`.
    pub fn each(&self, v: &Val, f: &mut dyn FnMut(&Val, bool) -> Result<(), E>) -> Result<(), E> {
        match v {
            Val::Ref(q) => {
                let Some(q) = self.clip(q) else { return Ok(()) };
                for r in q.r0..=q.r1 { for c in q.c0..=q.c1 { f(&self.cell(q.s, r, c), true)? } }
                Ok(())
            }
            Val::Multi(m) => { for q in m.iter() { self.each(&Val::Ref(*q), f)? } Ok(()) }
            Val::Arr(a) => { for x in &a.v { f(x, true)? } Ok(()) }
            v => f(v, false),
        }
    }
    /// The numbers among a function's arguments, by the rules SUM uses.
    pub fn nums(&self, args: &[Val]) -> Result<Vec<f64>, E> {
        let mut out = Vec::new();
        for a in args {
            self.each(a, &mut |v, ranged| {
                match v { Val::Num(x) => out.push(*x), Val::Err(e) => return Err(*e), Val::Empty if !ranged => out.push(0.0), _ if ranged => {} v => out.push(num(v)?) }
                Ok(())
            })?;
        }
        Ok(out)
    }
    pub fn agg(&self, args: &[Val]) -> Result<Agg, E> {
        let mut t = Agg::ZERO;
        for a in args {
            match a {
                Val::Ref(q) => t.join(&self.agg_rect(q)?),
                Val::Multi(m) => for q in m.iter() { t.join(&self.agg_rect(q)?) },
                v => for x in self.nums(std::slice::from_ref(v))? { t.add(x) },
            }
        }
        Ok(t)
    }
    pub fn agg_rect(&self, q: &Rect) -> Result<Agg, E> {
        let mut t = Agg::ZERO;
        if self.overlaid(q) {
            // Column by column, like the fast path below, so the same error wins either way.
            let Some(k) = self.clip(q) else { return Ok(t) };
            for c in k.c0..=k.c1 { for r in k.r0..=k.r1 { match self.cell(k.s, r, c) { Val::Num(x) => t.add(x), Val::Err(e) => return Err(e), _ => {} } } }
            return Ok(t);
        }
        let Some(sh) = self.sheet(q.s) else { return Err(E::Ref) };
        for c in q.c0..=q.c1.min(sh.cols.len().max(1) as u32 - 1) {
            let Some(col) = sh.col(c) else { continue };
            let (k0, k1) = (q.r0 as usize / N, (q.r1 as usize / N).min(col.vals.len().max(1) - 1));
            let one = |k: usize| -> Result<Agg, E> {
                let Some(ch) = col.chunk(k) else { return Ok(Agg::ZERO) };
                let a = if k == k0 { q.r0 as usize % N } else { 0 };
                let b = if k == q.r1 as usize / N { q.r1 as usize % N + 1 } else { N };
                agg_slice(&ch.t[a..b], &ch.v[a..b], ch.mask)
            };
            if k1 >= k0 && k1 - k0 > 512 {
                use rayon::prelude::*;
                let parts: Vec<_> = (k0..k1 + 1).into_par_iter().with_min_len(64).map(one).collect();
                for p in parts { t.join(&p?) }
            } else { for k in k0..=k1 { t.join(&one(k)?) } }
        }
        Ok(t)
    }

    pub fn eval(&self, e: &Expr, env: &Env) -> Val {
        match e {
            Expr::Lit(v) => v.clone(),
            Expr::Missing => Val::Empty,
            Expr::Ref(r) => r.at(self.s, self.row, self.col).map_or(Val::Err(E::Ref), Val::Ref),
            Expr::RefErr => Val::Err(E::Ref),
            Expr::Raw(_) => Val::Err(E::Name),
            Expr::Paren(a) | Expr::Plus(a) => self.eval(a, env),
            Expr::Name(n) => {
                if let Some(v) = env.iter().rev().find(|x| x.0.eq_ignore_ascii_case(n)) { return v.1.clone(); }
                match self.wb.name(n) {
                    Some(x) => {
                        if self.depth.get() > 60 { return Val::Err(E::Name); }
                        self.depth.set(self.depth.get() + 1); let v = self.eval(x, &vec![]); self.depth.set(self.depth.get() - 1); v
                    }
                    None => Val::Err(E::Name),
                }
            }
            Expr::Bin(op, a, b) => {
                let (a, b) = (self.value(self.eval(a, env)), self.value(self.eval(b, env)));
                if matches!(a, Val::Arr(_)) || matches!(b, Val::Arr(_)) { spread(&[&a, &b], &mut |x| binary(*op, &x[0], &x[1])) } else { binary(*op, &a, &b) }
            }
            Expr::Neg(a) => self.unary(self.eval(a, env), |x| -x),
            Expr::Pct(a) => self.unary(self.eval(a, env), |x| x / 100.0),
            Expr::At(a) => match self.eval(a, env) {
                Val::Ref(q) if !q.is_cell() => {
                    if q.c0 == q.c1 && self.row >= q.r0 && self.row <= q.r1 { Val::Ref(Rect::cell(q.s, self.row, q.c0)) }
                    else if q.r0 == q.r1 && self.col >= q.c0 && self.col <= q.c1 { Val::Ref(Rect::cell(q.s, q.r0, self.col)) }
                    else { Val::Err(E::Value) }
                }
                Val::Arr(a) => a.v[0].clone(), v => v,
            },
            Expr::Hash(a) => match self.eval(a, env) {
                Val::Ref(q) => {
                    let r = self.sheet(q.s).and_then(|s| s.spills.iter().find(|x| x.r0 == q.r0 && x.c0 == q.c0)).copied().unwrap_or(q);
                    self.note_read(r); Val::Ref(r)
                }
                Val::Err(e) => Val::Err(e), _ => Val::Err(E::Ref),
            },
            Expr::Union(v) => {
                let mut m = Vec::new();
                for x in v { match self.eval(x, env) { Val::Ref(q) => m.push(q), Val::Multi(k) => m.extend(k.iter()), Val::Err(e) => return Val::Err(e), _ => return Val::Err(E::Value) } }
                Val::Multi(Arc::new(m))
            }
            Expr::Inter(a, b) => match (self.eval(a, env), self.eval(b, env)) {
                (Val::Ref(a), Val::Ref(b)) => a.meet(&b).map_or(Val::Err(E::Null), Val::Ref),
                (Val::Err(e), _) | (_, Val::Err(e)) => Val::Err(e), _ => Val::Err(E::Value),
            },
            Expr::Range(a, b) => match (self.eval(a, env), self.eval(b, env)) {
                (Val::Ref(a), Val::Ref(b)) if a.s == b.s => { let q = a.hull(&b); self.note_read(q); Val::Ref(q) }
                (Val::Err(e), _) | (_, Val::Err(e)) => Val::Err(e), _ => Val::Err(E::Ref),
            },
            Expr::Func(id, args) => {
                for p in &self.pre { if p.at == e as *const Expr as usize { return p.v[(self.row - p.row0) as usize].clone(); } }
                self.func(*id, args, env)
            }
            Expr::Call(f, args) => {
                let f = self.eval(f, env);
                let a: Vec<Val> = args.iter().map(|x| self.eval(x, env)).collect();
                self.call(&f, a)
            }
        }
    }
    fn unary(&self, v: Val, f: fn(f64) -> f64) -> Val {
        let one = |v: &Val| match num(v) { Ok(x) => Val::Num(f(x)), Err(e) => Val::Err(e) };
        match self.value(v) { a @ Val::Arr(_) => spread(&[&a], &mut |x| one(&x[0])), v => one(&v) }
    }
    /// Run a LAMBDA.
    pub fn call(&self, f: &Val, args: Vec<Val>) -> Val {
        match f {
            Val::Lambda(l) => {
                if args.len() > l.params.len() { return Val::Err(E::Value); }
                if self.depth.get() > 200 { return Val::Err(E::Num); }
                let mut env = l.env.clone();
                for (i, p) in l.params.iter().enumerate() { env.push((p.clone(), args.get(i).cloned().unwrap_or(Val::Empty))) }
                self.depth.set(self.depth.get() + 1); let v = self.eval(&l.body, &env); self.depth.set(self.depth.get() - 1); v
            }
            Val::Err(e) => Val::Err(*e), _ => Val::Err(E::Name),
        }
    }
    fn func(&self, id: funcs::FnId, args: &[Expr], env: &Env) -> Val {
        let d = funcs::get(id);
        match d.kind {
            Kind::Lazy(f) => Val::from_r(f(self, args, env)),
            Kind::Eager(f) => {
                let mut small: [Val; 4] = [Val::Empty, Val::Empty, Val::Empty, Val::Empty];
                let mut big;
                let v: &mut [Val] = if args.len() <= 4 { for (i, a) in args.iter().enumerate() { small[i] = self.eval(a, env) } &mut small[..args.len()] }
                    else { big = args.iter().map(|a| self.eval(a, env)).collect::<Vec<_>>(); &mut big };
                let mut lift = false;
                for (i, x) in v.iter_mut().enumerate() {
                    if d.lift >> i.min(31) & 1 == 1 {
                        if matches!(x, Val::Ref(_) | Val::Multi(_)) { *x = self.value(std::mem::replace(x, Val::Empty)) }
                        lift |= matches!(x, Val::Arr(_));
                    }
                }
                if !lift { return Val::from_r(f(self, v)); }
                // One answer for each item of the arrays given where a single value is expected.
                let on: Vec<usize> = (0..v.len()).filter(|i| d.lift >> (*i).min(31) & 1 == 1).collect();
                let vals: Vec<Val> = on.iter().map(|i| v[*i].clone()).collect();
                let refs: Vec<&Val> = vals.iter().collect();
                spread(&refs, &mut |x| { for (k, i) in on.iter().enumerate() { v[*i] = x[k].clone() } let r = Val::from_r(f(self, v)); self.value(r) })
            }
        }
    }
    /// The finished result for a cell: a plain value, or an array that spills.
    pub fn finish(&self, e: &Expr) -> Val {
        // Excel hides the rounding noise of a final subtraction or addition.
        if let Expr::Bin(op @ (Op::Add | Op::Sub), a, b) = e {
            let (a, b) = (self.value(self.eval(a, &vec![])), self.value(self.eval(b, &vec![])));
            if let (Val::Num(x), Val::Num(y)) = (&a, &b) { return Val::from(snap(*x, if *op == Op::Add { x + y } else { x - y })); }
            return if matches!(a, Val::Arr(_)) || matches!(b, Val::Arr(_)) { clean(spread(&[&a, &b], &mut |x| binary(*op, &x[0], &x[1]))) } else { clean(binary(*op, &a, &b)) };
        }
        clean(self.value(self.eval(e, &vec![])))
    }
}
fn clean(v: Val) -> Val {
    match v {
        Val::Empty => Val::Num(0.0), Val::Lambda(_) => Val::Err(E::Calc), Val::Num(x) if !x.is_finite() => Val::Err(E::Num),
        Val::Arr(a) if a.v.len() == 1 => clean(a.v[0].clone()), v => v,
    }
}
fn agg_slice(t: &[u8], v: &[f64], mask: u8) -> Result<Agg, E> {
    let mut g = Agg::ZERO;
    if mask & !T_NUM == 0 {
        // Numbers and blanks only: a blank holds 0, so the sum needs no test. Eight lanes let the processor add in parallel.
        let mut s = [0.0f64; 8]; let mut n = 0usize;
        let mut lo = [f64::INFINITY; 8]; let mut hi = [f64::NEG_INFINITY; 8];
        let (cv, ct) = (v.chunks_exact(8), t.chunks_exact(8));
        for (x, y) in cv.remainder().iter().zip(ct.remainder()) { if *y != 0 { g.add(*x) } }
        for (x, y) in cv.zip(ct) {
            for i in 0..8 {
                s[i] += x[i]; n += y[i] as usize;
                let (a, b) = if y[i] != 0 { (x[i], x[i]) } else { (f64::INFINITY, f64::NEG_INFINITY) };
                lo[i] = if a < lo[i] { a } else { lo[i] }; hi[i] = if b > hi[i] { b } else { hi[i] };
            }
        }
        g.join(&Agg { sum: ((s[0] + s[4]) + (s[1] + s[5])) + ((s[2] + s[6]) + (s[3] + s[7])), n, min: lo.iter().copied().fold(f64::INFINITY, f64::min), max: hi.iter().copied().fold(f64::NEG_INFINITY, f64::max) });
        return Ok(g);
    }
    for (x, y) in v.iter().zip(t) { match *y { T_NUM => g.add(*x), T_ERR => return Err(E::from_code(*x as u8)), _ => {} } }
    Ok(g)
}
