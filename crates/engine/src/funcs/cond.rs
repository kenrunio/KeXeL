//! SUMIFS and its family, and the database functions.
use super::*;
use crate::ast::Op;
use crate::eval::{num, text, Agg};
use crate::index;
use crate::store::*;

#[derive(Clone, Debug)]
pub enum Crit { Num(Op, f64), Text(Op, String, bool), Bool(Op, bool), Err(Op, E), Blank(bool), Bare }
pub fn wild(pat: &[char], s: &[char]) -> bool {
    let (mut p, mut i, mut star, mut mark) = (0, 0, usize::MAX, 0);
    while i < s.len() {
        if p < pat.len() && pat[p] == '~' && p + 1 < pat.len() && pat[p + 1] == s[i] { p += 2; i += 1 }
        else if p < pat.len() && pat[p] == '*' { star = p; mark = i; p += 1 }
        else if p < pat.len() && pat[p] != '~' && (pat[p] == '?' || pat[p] == s[i]) { p += 1; i += 1 }
        else if star != usize::MAX { p = star + 1; mark += 1; i = mark } else { return false; }
    }
    while p < pat.len() && pat[p] == '*' { p += 1 }
    p == pat.len()
}
pub fn like(pat: &str, s: &str) -> bool { wild(&pat.to_lowercase().chars().collect::<Vec<_>>(), &s.to_lowercase().chars().collect::<Vec<_>>()) }
impl Crit {
    pub fn parse(v: &Val) -> Crit {
        match v {
            Val::Num(x) => Crit::Num(Op::Eq, *x), Val::Bool(b) => Crit::Bool(Op::Eq, *b), Val::Empty => Crit::Num(Op::Eq, 0.0), Val::Err(e) => Crit::Err(Op::Eq, *e),
            Val::Str(s) => {
                let (op, r) = [("<=", Op::Le), (">=", Op::Ge), ("<>", Op::Ne), ("<", Op::Lt), (">", Op::Gt), ("=", Op::Eq)].iter().find_map(|(t, o)| s.strip_prefix(t).map(|r| (*o, r))).unwrap_or((Op::Eq, s));
                if r.is_empty() { return if s.is_empty() { Crit::Bare } else { Crit::Blank(op == Op::Eq) }; }
                if let Some((x, _)) = crate::numfmt::parse_number(r) { return Crit::Num(op, x); }
                if r.eq_ignore_ascii_case("true") { return Crit::Bool(op, true); } if r.eq_ignore_ascii_case("false") { return Crit::Bool(op, false); }
                if let Some(e) = E::parse(r) { return Crit::Err(op, e); }
                Crit::Text(op, r.to_lowercase(), r.contains(['*', '?', '~']))
            }
            _ => Crit::Err(Op::Eq, E::Value),
        }
    }
    pub fn test(&self, v: &Val) -> bool {
        use std::cmp::Ordering::*;
        let by = |op: &Op, o: std::cmp::Ordering| match op { Op::Eq => o == Equal, Op::Ne => o != Equal, Op::Lt => o == Less, Op::Le => o != Greater, Op::Gt => o == Greater, _ => o != Less };
        match (self, v) {
            (Crit::Num(op, x), Val::Num(y)) => by(op, y.partial_cmp(x).unwrap_or(Less)),
            (Crit::Num(Op::Eq, x), Val::Str(s)) => crate::numfmt::parse_number(s).map_or(false, |y| y.0 == *x),
            (Crit::Text(op, p, w), Val::Str(s)) => match op { Op::Eq | Op::Ne => (if *w { like(p, s) } else { s.to_lowercase() == *p }) == (*op == Op::Eq), _ => by(op, crate::eval::text_order(s, p)) },
            (Crit::Bool(op, b), Val::Bool(c)) => by(op, c.cmp(b)),
            (Crit::Err(op, e), Val::Err(f)) => (e == f) == (*op == Op::Eq),
            (Crit::Blank(eq), v) => matches!(v, Val::Empty) == *eq,
            (Crit::Bare, v) => matches!(v, Val::Empty) || matches!(v, Val::Str(s) if s.is_empty()),
            (Crit::Num(op, _) | Crit::Text(op, ..) | Crit::Bool(op, _) | Crit::Err(op, _), _) => *op == Op::Ne,
        }
    }
    /// The key every matching cell shares, when matching is a plain equality.
    fn key(&self, ev: &Ev, q: &Rect) -> Option<Option<u64>> {
        match self {
            Crit::Num(Op::Eq, x) => { let c = ev.sheet(q.s)?.col(q.c0)?; if (q.r0 as usize / N..=q.r1 as usize / N).any(|k| c.chunk(k).map_or(false, |c| c.mask & T_STR != 0)) { None } else { Some(Some((x + 0.0).to_bits())) } }
            Crit::Text(Op::Eq, p, false) => Some(index::val_key(&ev.wb.pool, &Val::str(p))),
            Crit::Bool(Op::Eq, b) => Some(index::val_key(&ev.wb.pool, &Val::Bool(*b))),
            _ => None,
        }
    }
}
/// Narrow `sel` to the rows of one 1,024-row block that meet a condition.
fn sieve(ev: &Ev, c: &Crit, ch: Option<&Chunk>, a: usize, b: usize, sel: &mut [u8]) {
    let Some(ch) = ch else { if !c.test(&Val::Empty) { sel.fill(0) } return };
    if let Crit::Num(op, x) = c {
        if ch.mask & T_STR == 0 || *op != Op::Eq {
            let x = *x; let (v, t) = (&ch.v[a..b], &ch.t[a..b]);
            macro_rules! go { ($f:expr) => { for i in 0..sel.len() { sel[i] &= (t[i] == T_NUM && $f(v[i])) as u8 } } }
            match op { Op::Eq => go!(|y| y == x), Op::Lt => go!(|y| y < x), Op::Le => go!(|y| y <= x), Op::Gt => go!(|y| y > x), Op::Ge => go!(|y| y >= x), _ => for i in 0..sel.len() { sel[i] &= !(t[i] == T_NUM && v[i] == x) as u8 } }
            return;
        }
    }
    for i in 0..sel.len() { if sel[i] != 0 { sel[i] = c.test(&ev.wb.val(ch.t[a + i], ch.v[a + i])) as u8 } }
}
/// Totals of `sum` over the rows where every condition holds.
pub fn total(ev: &Ev, sum: Option<Rect>, conds: &[(Rect, Crit)]) -> Result<Agg, E> {
    let q0 = conds[0].0;
    if conds.iter().any(|c| c.0.rows() != q0.rows() || c.0.cols() != q0.cols()) { return Err(E::Value); }
    if let Some(s) = sum { if s.rows() != q0.rows() || s.cols() != q0.cols() { return Err(E::Value); } }
    let mut t = Agg::ZERO;
    let ext = ev.used_end(q0.s).0.max(conds.iter().map(|c| ev.used_end(c.0.s).0).max().unwrap());
    let lo = conds.iter().map(|c| c.0.r0).chain(sum.map(|s| s.r0)).min().unwrap();
    let rows = (q0.rows() as u32).min(ext.max(sum.map_or(0, |s| ev.used_end(s.s).0)).saturating_sub(lo));
    if sum.is_none() && conds.iter().all(|c| c.1.test(&Val::Empty)) { t.n = (q0.rows() - rows as usize) * q0.cols() }
    if rows == 0 { return Ok(t); }
    let plain = q0.cols() == 1 && !conds.iter().any(|c| ev.overlaid(&c.0)) && !sum.map_or(false, |s| ev.overlaid(&s));
    if !plain {
        for r in 0..rows { for c in 0..q0.cols() as u32 {
            if conds.iter().all(|(q, k)| k.test(&ev.cell(q.s, q.r0 + r, q.c0 + c))) {
                match sum { None => t.n += 1, Some(s) => match ev.cell(s.s, s.r0 + r, s.c0 + c) { Val::Num(x) => t.add(x), Val::Err(e) => return Err(e), _ => {} } }
            }
        } }
        return Ok(t);
    }
    // Equalities first: a shared table goes straight to the matching rows.
    let cut = |q: &Rect| Rect { r1: q.r0 + rows - 1, ..*q };
    let mut eq = Vec::new(); let mut keys = Vec::new(); let mut rest = Vec::new();
    for (q, k) in conds { match k.key(ev, q) { Some(Some(x)) => { eq.push(cut(q)); keys.push(x) } Some(None) => return Ok(t), None => rest.push((*q, k)) } }
    if !eq.is_empty() {
        if let Some(e) = index::groups(ev, &eq) {
            let g = e.get();
            let Some(id) = g.group(index::join_keys(&keys)) else { return Ok(t) };
            if rest.is_empty() { return match sum { None => { t.n += g.rows(id).len(); Ok(t) } Some(s) => g.total(ev, id, &cut(&s)) }; }
            for r in g.rows(id) {
                if rest.iter().all(|(q, k)| k.test(&ev.cell(q.s, q.r0 + r, q.c0))) {
                    match sum { None => t.n += 1, Some(s) => match ev.cell(s.s, s.r0 + r, s.c0) { Val::Num(x) => t.add(x), Val::Err(e) => return Err(e), _ => {} } }
                }
            }
            return Ok(t);
        }
    }
    let col = |q: &Rect| ev.sheet(q.s).and_then(|s| s.col(q.c0));
    let same = conds.iter().all(|c| c.0.r0 % N as u32 == q0.r0 % N as u32) && sum.map_or(true, |s| s.r0 % N as u32 == q0.r0 % N as u32);
    let mut r = 0u32;
    while r < rows {
        let at = |q: &Rect| ((q.r0 + r) as usize / N, (q.r0 + r) as usize % N);
        let n = if same { (N - at(&q0).1).min((rows - r) as usize) } else { 1 };
        let mut sel = [1u8; N]; let sel = &mut sel[..n];
        for (q, k) in conds { let (b, o) = at(q); sieve(ev, k, col(q).and_then(|c| c.chunk(b)), o, o + n, sel) }
        match sum {
            None => t.n += sel.iter().map(|x| *x as usize).sum::<usize>(),
            Some(s) => {
                let (b, o) = at(&s);
                if let Some(ch) = col(&s).and_then(|c| c.chunk(b)) {
                    let (v, y) = (&ch.v[o..o + n], &ch.t[o..o + n]);
                    for i in 0..n { if sel[i] != 0 { if y[i] == T_NUM { t.add(v[i]) } else if y[i] == T_ERR { return Err(E::from_code(v[i] as u8)); } } }
                }
            }
        }
        r += n as u32;
    }
    Ok(t)
}
fn rect(v: &Val) -> Result<Rect, E> { match v { Val::Ref(q) => Ok(*q), Val::Err(e) => Err(*e), _ => Err(E::Value) } }
fn conds(ev: &Ev, a: &[Val]) -> Result<Vec<(Rect, Crit)>, E> {
    if a.len() % 2 != 0 { return Err(E::Value); }
    a.chunks(2).map(|p| Ok((rect(&p[0])?, Crit::parse(&ev.value(p[1].clone()))))).collect()
}
/// SUMIF lets the sum range be given by its first cell.
fn shaped(a: &[Val], i: usize) -> Result<Rect, E> { let q = rect(&a[0])?; match a.get(i) { None | Some(Val::Empty) => Ok(q), Some(v) => { let s = rect(v)?; Ok(Rect { r1: (s.r0 + q.r1 - q.r0).min(MAX_ROW - 1), c1: (s.c0 + q.c1 - q.c0).min(MAX_COL - 1), ..s }) } } }
fn mean(t: Agg) -> R { if t.n == 0 { Err(E::Div0) } else { math::ok(t.sum / t.n as f64) } }

/// The sum range and conditions of a call, so the graphics card can do the same work.
pub fn plan(name: &str, ev: &Ev, a: &[Val]) -> Result<(Option<Rect>, Vec<(Rect, Crit)>), E> {
    match name {
        "SUMIF" | "AVERAGEIF" => Ok((Some(shaped(a, 2)?), conds(ev, &a[..2])?)),
        "COUNTIF" | "COUNTIFS" => Ok((None, conds(ev, a)?)),
        _ => Ok((Some(rect(&a[0])?), conds(ev, &a[1..])?)),
    }
}
pub fn answer(name: &str, t: Agg) -> R {
    match name { "SUMIF" | "SUMIFS" => math::ok(t.sum), "AVERAGEIF" | "AVERAGEIFS" => mean(t), "COUNTIF" | "COUNTIFS" => math::ok(t.n as f64), "MAXIFS" => math::ok(if t.n == 0 { 0.0 } else { t.max }), _ => math::ok(if t.n == 0 { 0.0 } else { t.min }) }
}
macro_rules! fam { ($r:ident, $n:literal, $s:literal, $l:expr, $d:literal) => { $r.e($s, $l, |ev, a| { let (s, c) = plan($n, ev, a)?; answer($n, total(ev, s, &c)?) }, $d) } }

struct Db { rows: Vec<usize>, col: Option<usize>, a: std::sync::Arc<Arr> }
fn db(ev: &Ev, a: &[Val]) -> Result<Db, E> {
    let (d, c) = (ev.arr(&a[0])?, ev.arr(&a[2])?);
    let head = |v: &Val| text(v).ok().and_then(|n| (0..d.cols).find(|i| text(d.at(0, *i)).map_or(false, |h| h.eq_ignore_ascii_case(&n))));
    let col = match &ev.value(a[1].clone()) { Val::Empty => None, Val::Num(x) => { if *x < 1.0 || *x > d.cols as f64 { return Err(E::Value); } Some(*x as usize - 1) } v => Some(head(v).ok_or(E::Value)?) };
    let keys: Vec<Option<usize>> = (0..c.cols).map(|i| head(c.at(0, i))).collect();
    let rows = (1..d.rows).filter(|r| (1..c.rows).any(|k| (0..c.cols).all(|i| {
        let w = c.at(k, i); if matches!(w, Val::Empty) { return true; }
        let Some(j) = keys[i] else { return false };
        let crit = match w { Val::Str(s) if !s.starts_with(['<', '>', '=']) => Crit::Text(Op::Eq, format!("{}*", s.to_lowercase()), true), w => Crit::parse(w) };
        crit.test(d.at(*r, j))
    }))).collect();
    Ok(Db { rows, col, a: d })
}
fn dbn(ev: &Ev, a: &[Val]) -> Result<Vec<f64>, E> { let d = db(ev, a)?; let c = d.col.ok_or(E::Value)?; let mut o = vec![]; for r in &d.rows { match d.a.at(*r, c) { Val::Num(x) => o.push(*x), Val::Err(e) => return Err(*e), _ => {} } } Ok(o) }
pub(crate) fn database(r: &mut Reg) {
    r.e("DSUM(database,field,criteria)", 0, |ev, a| math::ok(dbn(ev, a)?.iter().sum()), "Total of matching records.");
    r.e("DAVERAGE(database,field,criteria)", 0, |ev, a| { let v = dbn(ev, a)?; if v.is_empty() { Err(E::Div0) } else { math::ok(v.iter().sum::<f64>() / v.len() as f64) } }, "Average of matching records.");
    r.e("DCOUNT(database,field,criteria)", 0, |ev, a| { let d = db(ev, a)?; math::ok(match d.col { None => d.rows.len(), Some(c) => d.rows.iter().filter(|r| matches!(d.a.at(**r, c), Val::Num(_))).count() } as f64) }, "How many matching records hold a number.");
    r.e("DCOUNTA(database,field,criteria)", 0, |ev, a| { let d = db(ev, a)?; math::ok(match d.col { None => d.rows.len(), Some(c) => d.rows.iter().filter(|r| !matches!(d.a.at(**r, c), Val::Empty)).count() } as f64) }, "How many matching records are filled in.");
    r.e("DMAX(database,field,criteria)", 0, |ev, a| { let v = dbn(ev, a)?; math::ok(if v.is_empty() { 0.0 } else { v.into_iter().fold(f64::MIN, f64::max) }) }, "Largest of matching records.");
    r.e("DMIN(database,field,criteria)", 0, |ev, a| { let v = dbn(ev, a)?; math::ok(if v.is_empty() { 0.0 } else { v.into_iter().fold(f64::MAX, f64::min) }) }, "Smallest of matching records.");
    r.e("DPRODUCT(database,field,criteria)", 0, |ev, a| math::ok(dbn(ev, a)?.iter().product()), "Product of matching records.");
    r.e("DGET(database,field,criteria)", 0, |ev, a| { let d = db(ev, a)?; match d.rows.len() { 0 => Err(E::Value), 1 => Ok(d.a.at(d.rows[0], d.col.ok_or(E::Value)?).clone()), _ => Err(E::Num) } }, "The one matching record.");
    fn var(v: Vec<f64>, k: f64) -> Result<f64, E> { let n = v.len() as f64; if n - k <= 0.0 { return Err(E::Div0); } let m = v.iter().sum::<f64>() / n; Ok(v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (n - k)) }
    r.e("DSTDEV(database,field,criteria)", 0, |ev, a| math::ok(var(dbn(ev, a)?, 1.0)?.sqrt()), "Standard deviation of a sample of matching records.");
    r.e("DSTDEVP(database,field,criteria)", 0, |ev, a| math::ok(var(dbn(ev, a)?, 0.0)?.sqrt()), "Standard deviation of all matching records.");
    r.e("DVAR(database,field,criteria)", 0, |ev, a| math::ok(var(dbn(ev, a)?, 1.0)?), "Variance of a sample of matching records.");
    r.e("DVARP(database,field,criteria)", 0, |ev, a| math::ok(var(dbn(ev, a)?, 0.0)?), "Variance of all matching records.");
}
pub(crate) fn add(r: &mut Reg) {
    const ODD: u32 = 0xAAAA_AAAA; const EVEN: u32 = 0x5555_5554;
    fam!(r, "SUMIF", "SUMIF(range,criteria,[sum_range])", 2, "Adds the cells that meet a condition.");
    r.e("PERCENTOF(data_subset,data_all)", 0, |ev, a| { let mut t = [0.0f64; 2]; for i in 0..2 { ev.each(&a[i], &mut |v, _| { if let Val::Num(x) = v { t[i] += x } Ok(()) })? } if t[1] == 0.0 { return Err(E::Div0); } math::ok(t[0] / t[1]) }, "What share of the whole a part of the data makes up.");
    fam!(r, "SUMIFS", "SUMIFS(sum_range,criteria_range1,criteria1,...)", EVEN, "Adds the cells that meet several conditions.");
    fam!(r, "COUNTIF", "COUNTIF(range,criteria)", 2, "Counts the cells that meet a condition.");
    fam!(r, "COUNTIFS", "COUNTIFS(criteria_range1,criteria1,...)", ODD, "Counts the rows that meet several conditions.");
    fam!(r, "AVERAGEIF", "AVERAGEIF(range,criteria,[average_range])", 2, "Averages the cells that meet a condition.");
    fam!(r, "AVERAGEIFS", "AVERAGEIFS(average_range,criteria_range1,criteria1,...)", EVEN, "Averages the cells that meet several conditions.");
    fam!(r, "MAXIFS", "MAXIFS(max_range,criteria_range1,criteria1,...)", EVEN, "Largest of the cells that meet conditions.");
    fam!(r, "MINIFS", "MINIFS(min_range,criteria_range1,criteria1,...)", EVEN, "Smallest of the cells that meet conditions.");
    let _ = num;
}
