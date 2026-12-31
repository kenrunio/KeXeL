//! Finding things, references, and functions that reshape arrays.
use super::math::{ok, opt};
use super::*;
use crate::eval::{num, order, text, truth};
use crate::index;
use std::cmp::Ordering::*;
use std::sync::Arc;

/// A row or column to search: cells in place, or an array.
enum Line { Ref(Rect), Arr(Arc<Arr>) }
impl Line {
    fn of(ev: &Ev, v: &Val) -> Result<Line, E> {
        match v { Val::Ref(q) => if q.rows() > 1 && q.cols() > 1 { Err(E::NA) } else { Ok(Line::Ref(*q)) }, v => { let a = ev.arr(v)?; if a.rows > 1 && a.cols > 1 { Err(E::NA) } else { Ok(Line::Arr(a)) } } }
    }
    fn len(&self) -> usize { match self { Line::Ref(q) => q.rows() * q.cols(), Line::Arr(a) => a.v.len() } }
    fn get(&self, ev: &Ev, i: usize) -> Val { match self { Line::Ref(q) => if q.cols() == 1 { ev.cell(q.s, q.r0 + i as u32, q.c0) } else { ev.cell(q.s, q.r0, q.c0 + i as u32) }, Line::Arr(a) => a.v[i].clone() } }
    /// Past the last cell in use there is nothing to find.
    fn live(&self, ev: &Ev) -> usize { match self { Line::Ref(q) => ev.clip(q).map_or(0, |k| k.rows() * k.cols()), l => l.len() } }
}
fn exact(ev: &Ev, l: &Line, v: &Val, wild: bool, last: bool) -> Option<usize> {
    if let Val::Str(s) = v { if wild && s.contains(['*', '?', '~']) {
        let p: Vec<char> = s.to_lowercase().chars().collect();
        let hit = |i: &usize| matches!(l.get(ev, *i), Val::Str(t) if cond::wild(&p, &t.to_lowercase().chars().collect::<Vec<_>>()));
        return if last { (0..l.live(ev)).rev().find(hit) } else { (0..l.live(ev)).find(hit) };
    } }
    if let Line::Ref(q) = l { if q.cols() == 1 && !ev.overlaid(q) {
        let k = ev.clip(q)?;
        let key = index::val_key(&ev.wb.pool, v)?;
        if let Some(e) = index::groups(ev, &[k]) { let g = e.get(); let r = g.rows(g.group(key)?); return Some(if last { r[r.len() - 1] } else { r[0] } as usize); }
        let c = ev.sheet(q.s)?.col(q.c0)?;
        let hit = |i: &u32| { let (t, x) = c.raw(k.r0 + i); t != 0 && index::cell_key(&ev.wb.pool, t, x) == key };
        return if last { (0..k.rows() as u32).rev().find(hit) } else { (0..k.rows() as u32).find(hit) }.map(|i| i as usize);
    } }
    let hit = |i: &usize| { let x = l.get(ev, *i); std::mem::discriminant(&x) == std::mem::discriminant(v) && order(&x, v).is_eq() };
    if last { (0..l.live(ev)).rev().find(hit) } else { (0..l.live(ev)).find(hit) }
}
/// Halving search. `up`: rising data, last item not above `v`; else falling data, last item not below it.
fn halve(ev: &Ev, l: &Line, v: &Val, up: bool) -> Option<usize> {
    let (mut lo, mut hi) = (0usize, l.live(ev)); let mut best = None;
    while lo < hi {
        let mid = (lo + hi) / 2; let mut m = mid;
        let x = loop { if m >= hi { break None; } let x = l.get(ev, m); if std::mem::discriminant(&x) == std::mem::discriminant(v) { break Some(x); } m += 1 };
        match x { None => hi = mid, Some(x) => { let o = order(&x, v); if if up { o != Greater } else { o != Less } { best = Some(m); lo = m + 1 } else { hi = mid } } }
    }
    best
}
fn find(ev: &Ev, v: &Val, l: &Line, mode: i32, search: i32) -> Result<Option<usize>, E> {
    if let Val::Err(e) = v { return Err(*e); }
    if search.abs() == 2 {
        let r = halve(ev, l, v, search == 2);
        return Ok(match r { Some(i) if order(&l.get(ev, i), v).is_eq() => Some(i), Some(i) if (mode == -1) == (search == 2) && mode != 0 => Some(i), None if (mode == 1) == (search == 2) && mode != 0 => Some(0), Some(i) if mode != 0 && mode != 2 && i + 1 < l.len() => Some(i + 1), _ => None });
    }
    if let Some(i) = exact(ev, l, v, mode == 2, search == -1) { return Ok(Some(i)); }
    if mode != 1 && mode != -1 { return Ok(None); }
    let mut best: Option<(usize, Val)> = None;
    for i in 0..l.live(ev) {
        let x = l.get(ev, i); if std::mem::discriminant(&x) != std::mem::discriminant(v) { continue; }
        let o = order(&x, v);
        if (mode == -1 && o == Less || mode == 1 && o == Greater) && best.as_ref().map_or(true, |b| order(&x, &b.1) == if mode == -1 { Greater } else { Less }) { best = Some((i, x)) }
    }
    Ok(best.map(|b| b.0))
}
fn table(ev: &Ev, a: &[Val], tall: bool) -> R {
    let near = match a.get(3) { None => true, Some(v) => truth(v)? };
    let k = num(&a[2])?.trunc(); if k < 1.0 { return Err(E::Value); } let k = k as u32 - 1;
    let v = if let Val::Empty = a[0] { Val::Num(0.0) } else { a[0].clone() };
    let go = |l: Line| -> Result<usize, E> { if let Val::Err(e) = v { return Err(e); } if near { halve(ev, &l, &v, true) } else { exact(ev, &l, &v, true, false) }.ok_or(E::NA) };
    match &a[1] {
        Val::Ref(q) => {
            let (first, n) = if tall { (Rect { c1: q.c0, ..*q }, q.cols()) } else { (Rect { r1: q.r0, ..*q }, q.rows()) };
            if k as usize >= n { return Err(E::Ref); }
            let i = go(Line::Ref(first))? as u32;
            Ok(if tall { ev.cell(q.s, q.r0 + i, q.c0 + k) } else { ev.cell(q.s, q.r0 + k, q.c0 + i) })
        }
        t => {
            let t = ev.arr(t)?; let k = k as usize; if k >= if tall { t.cols } else { t.rows } { return Err(E::Ref); }
            let l = if tall { (0..t.rows).map(|r| t.at(r, 0).clone()).collect::<Vec<_>>() } else { t.v[..t.cols].to_vec() };
            let i = go(Line::Arr(Arc::new(Arr { rows: l.len(), cols: 1, v: l })))?;
            Ok(if tall { t.at(i, k) } else { t.at(k, i) }.clone())
        }
    }
}
fn zero(v: Val) -> Val { if let Val::Empty = v { Val::Num(0.0) } else { v } }
fn block(rows: usize, cols: usize, f: impl Fn(usize, usize) -> Val) -> Val { let mut v = Vec::with_capacity(rows * cols); for r in 0..rows { for c in 0..cols { v.push(zero(f(r, c))) } } Arr::new(rows, cols, v) }
fn flag(a: &[Val], i: usize) -> Result<bool, E> { match a.get(i) { None | Some(Val::Empty) => Ok(false), Some(v) => truth(v) } }
fn slice(ev: &Ev, a: &[Val], take: bool) -> R {
    let v = ev.arr(&a[0])?;
    let cut = |n: usize, i: usize| -> Result<(usize, usize), E> { match a.get(i) { None | Some(Val::Empty) => Ok((0, n)), Some(k) => { let k = num(k)?.trunc(); let m = (k.abs() as usize).min(n); Ok(match (take, k >= 0.0) { (true, true) => (0, m), (true, false) => (n - m, n), (false, true) => (m, n), (false, false) => (0, n - m) }) } } };
    let ((r0, r1), (c0, c1)) = (cut(v.rows, 1)?, cut(v.cols, 2)?);
    if r0 >= r1 || c0 >= c1 { return Err(E::Calc); }
    Ok(block(r1 - r0, c1 - c0, |r, c| v.at(r0 + r, c0 + c).clone()))
}
fn stack(ev: &Ev, a: &[Val], down: bool) -> R {
    let v = a.iter().map(|x| ev.arr(x)).collect::<Result<Vec<_>, _>>()?;
    let mut place = Vec::new(); for (i, x) in v.iter().enumerate() { for k in 0..if down { x.rows } else { x.cols } { place.push((i, k)) } }
    let w = v.iter().map(|x| if down { x.cols } else { x.rows }).max().unwrap();
    let at = |p: usize, q: usize| { let (i, k) = place[p]; let x = &v[i]; if q < if down { x.cols } else { x.rows } { if down { x.at(k, q) } else { x.at(q, k) }.clone() } else { Val::Err(E::NA) } };
    Ok(if down { block(place.len(), w, at) } else { block(w, place.len(), |r, c| at(c, r)) })
}
fn sorted(ev: &Ev, keys: &[(Vec<Val>, bool)], n: usize) -> Vec<usize> {
    let _ = ev; let mut ix: Vec<usize> = (0..n).collect();
    ix.sort_by(|a, b| { for (k, down) in keys { let (x, y) = (&k[*a], &k[*b]); let o = match (x, y) { (Val::Empty, Val::Empty) => Equal, (Val::Empty, _) => return Greater, (_, Val::Empty) => return Less, _ => order(x, y) }; let o = if *down { o.reverse() } else { o }; if o != Equal { return o; } } Equal });
    ix
}
fn key(v: &Val) -> String { match v { Val::Num(x) => format!("n{}", (x + 0.0).to_bits()), Val::Str(s) => format!("s{}", s.to_lowercase()), Val::Bool(b) => format!("b{b}"), Val::Err(e) => format!("e{}", e.text()), _ => "_".into() } }
fn line_out(ev: &Ev, a: &[Val], down: bool) -> R {
    let v = ev.arr(&a[0])?; let ig = opt(a, 1, 0.0)? as i32; let by_col = flag(a, 2)?;
    let mut o = vec![];
    for i in 0..v.v.len() { let x = if by_col { v.at(i % v.rows, i / v.rows) } else { &v.v[i] }; if (ig & 1 == 1 && matches!(x, Val::Empty)) || (ig & 2 == 2 && x.is_err()) { continue; } o.push(zero(x.clone())) }
    let n = o.len(); Ok(if down { Arr::new(n, 1, o) } else { Arr::new(1, n, o) })
}
fn wrap(ev: &Ev, a: &[Val], rows: bool) -> R {
    let v = ev.arr(&a[0])?; if v.rows > 1 && v.cols > 1 { return Err(E::Value); } let w = num(&a[1])?; if w < 1.0 { return Err(E::Num); } let w = w as usize; let pad = a.get(2).cloned().unwrap_or(Val::Err(E::NA));
    let h = v.v.len().div_ceil(w); let g = |i: usize| v.v.get(i).cloned().unwrap_or(pad.clone());
    Ok(if rows { block(h, w.min(v.v.len()), |r, c| g(r * w + c)) } else { block(w.min(v.v.len()), h, |r, c| g(c * w + r)) })
}
fn pick(ev: &Ev, a: &[Val], cols: bool) -> R {
    let v = ev.arr(&a[0])?; let n = if cols { v.cols } else { v.rows }; let mut ix = vec![];
    for x in ev.nums(&a[1..])? { let k = if x < 0.0 { n as f64 + x } else { x - 1.0 }; if k < 0.0 || k >= n as f64 || x == 0.0 { return Err(E::Value); } ix.push(k as usize) }
    Ok(if cols { block(v.rows, ix.len(), |r, c| v.at(r, ix[c]).clone()) } else { block(ix.len(), v.cols, |r, c| v.at(ix[r], c).clone()) })
}

pub(crate) fn add(r: &mut Reg) {
    r.e("VLOOKUP(lookup_value,table_array,col_index_num,[range_lookup])", 0b1101, |ev, a| table(ev, a, true), "Finds a value in the first column and returns another column from that row.");
    r.e("HLOOKUP(lookup_value,table_array,row_index_num,[range_lookup])", 0b1101, |ev, a| table(ev, a, false), "Finds a value in the first row and returns another row from that column.");
    r.e("LOOKUP(lookup_value,lookup_vector,[result_vector])", 1, |ev, a| {
        let t = ev.arr(&a[1])?; let wide = a.len() < 3 && t.cols > t.rows;
        let (l, res) = if a.len() > 2 { (Line::of(ev, &a[1])?, Line::of(ev, &a[2])?) } else {
            let f = |k: usize| { let v: Vec<Val> = if wide { t.v[k * t.cols..(k + 1) * t.cols].to_vec() } else { (0..t.rows).map(|r| t.at(r, k).clone()).collect() }; Line::Arr(Arc::new(Arr { rows: v.len(), cols: 1, v })) };
            (f(0), f(if wide { t.rows - 1 } else { t.cols - 1 })) };
        if let Val::Err(e) = a[0] { return Err(e); }
        let i = halve(ev, &l, &a[0], true).ok_or(E::NA)?; if i >= res.len() { return Err(E::NA); } Ok(res.get(ev, i))
    }, "Finds a value in a sorted list and returns its partner.");
    r.e("MATCH(lookup_value,lookup_array,[match_type])", 0b101, |ev, a| {
        let l = Line::of(ev, &a[1])?; let m = opt(a, 2, if a.len() > 2 { 0.0 } else { 1.0 })?;
        if let Val::Err(e) = a[0] { return Err(e); }
        ok(if m == 0.0 { exact(ev, &l, &a[0], true, false) } else { halve(ev, &l, &a[0], m > 0.0) }.ok_or(E::NA)? as f64 + 1.0)
    }, "Position of a value in a list.");
    r.e("XMATCH(lookup_value,lookup_array,[match_mode],[search_mode])", 0b1101, |ev, a| ok(find(ev, &a[0], &Line::of(ev, &a[1])?, opt(a, 2, 0.0)? as i32, opt(a, 3, 1.0)? as i32)?.ok_or(E::NA)? as f64 + 1.0), "Position of a value in a list.");
    r.e("XLOOKUP(lookup_value,lookup_array,return_array,[if_not_found],[match_mode],[search_mode])", 0b110001, |ev, a| {
        let l = Line::of(ev, &a[1])?; let tall = match &l { Line::Ref(q) => q.cols() == 1, Line::Arr(x) => x.cols == 1 };
        let Some(i) = find(ev, &a[0], &l, opt(a, 4, 0.0)? as i32, opt(a, 5, 1.0)? as i32)? else { return match a.get(3) { None | Some(Val::Empty) => Err(E::NA), Some(v) => Ok(v.clone()) } };
        match &a[2] {
            Val::Ref(q) => { if if tall { q.rows() } else { q.cols() } != l.len() { return Err(E::Value); } Ok(Val::Ref(if tall { Rect { r0: q.r0 + i as u32, r1: q.r0 + i as u32, ..*q } } else { Rect { c0: q.c0 + i as u32, c1: q.c0 + i as u32, ..*q } })) }
            v => { let v = ev.arr(v)?; if if tall { v.rows } else { v.cols } != l.len() { return Err(E::Value); } Ok(if tall { block(1, v.cols, |_, c| v.at(i, c).clone()) } else { block(v.rows, 1, |r, _| v.at(r, i).clone()) }) }
        }
    }, "Finds a value in one list and returns its partner from another.");
    r.e("INDEX(array,row_num,[column_num],[area_num])", 0b1110, |ev, a| {
        let (mut i, mut j) = (num(&a[1])?.trunc(), opt(a, 2, 0.0)?.trunc());
        if i < 0.0 || j < 0.0 { return Err(E::Value); }
        let src = match &a[0] { Val::Multi(m) => Val::Ref(*m.get((opt(a, 3, 1.0)? - 1.0) as usize).ok_or(E::Ref)?), v => v.clone() };
        let (h, w) = match &src { Val::Ref(q) => (q.rows(), q.cols()), Val::Err(e) => return Err(*e), v => { let v = ev.arr(v)?; (v.rows, v.cols) } };
        if a.len() == 2 && h == 1 && w > 1 { j = i; i = if j == 0.0 { 0.0 } else { 1.0 } }
        if i > h as f64 || j > w as f64 { return Err(E::Ref); }
        let (i, j) = (i as u32, j as u32);
        match &src {
            Val::Ref(q) => { let j = if a.len() == 2 && w == 1 { 1 } else { j }; Ok(Val::Ref(Rect { r0: if i > 0 { q.r0 + i - 1 } else { q.r0 }, r1: if i > 0 { q.r0 + i - 1 } else { q.r1 }, c0: if j > 0 { q.c0 + j - 1 } else { q.c0 }, c1: if j > 0 { q.c0 + j - 1 } else { q.c1 }, s: q.s })) }
            v => { let v = ev.arr(v)?; let (i, j) = (i as usize, j as usize); let j = if a.len() == 2 && w == 1 { 1 } else { j }; Ok(match (i, j) { (0, 0) => Val::Arr(v), (0, j) => block(h, 1, |r, _| v.at(r, j - 1).clone()), (i, 0) => block(1, w, |_, c| v.at(i - 1, c).clone()), (i, j) => v.at(i - 1, j - 1).clone() }) }
        }
    }, "The value at a row and column of a range.");
    r.e("OFFSET(reference,rows,cols,[height],[width])", 0b11110, |ev, a| {
        let Val::Ref(q) = &a[0] else { return Err(E::Value) };
        let (dr, dc) = (num(&a[1])?.trunc(), num(&a[2])?.trunc());
        let (h, w) = (opt(a, 3, q.rows() as f64)?.trunc(), opt(a, 4, q.cols() as f64)?.trunc());
        if h == 0.0 || w == 0.0 { return Err(E::Ref); }
        let (r0, c0) = (q.r0 as f64 + dr + if h < 0.0 { h + 1.0 } else { 0.0 }, q.c0 as f64 + dc + if w < 0.0 { w + 1.0 } else { 0.0 });
        let (r1, c1) = (r0 + h.abs() - 1.0, c0 + w.abs() - 1.0);
        if r0 < 0.0 || c0 < 0.0 || r1 >= MAX_ROW as f64 || c1 >= MAX_COL as f64 { return Err(E::Ref); }
        let k = Rect::new(q.s, r0 as u32, c0 as u32, r1 as u32, c1 as u32); ev.note_read(k); Ok(Val::Ref(k))
    }, "A range moved from a starting cell.");
    r.e("INDIRECT(ref_text,[a1])", ALL, |ev, a| {
        let t = text(&a[0])?;
        let k = if a.len() > 1 && !truth(&a[1])? { r1c1(ev, &t).ok_or(E::Ref)? } else {
            let e = crate::ast::parse(&t, ev.row, ev.col, &|n| ev.wb.sheet_id(n)).map_err(|_| E::Ref)?;
            if !matches!(e, Expr::Ref(_) | Expr::Name(_)) { return Err(E::Ref); }
            match ev.eval(&e, &vec![]) { Val::Ref(q) => q, _ => return Err(E::Ref) } };
        ev.note_read(k); Ok(Val::Ref(k))
    }, "The cell or range that a text names.");
    fn r1c1(ev: &Ev, t: &str) -> Option<Rect> {
        let (s, t) = match t.rsplit_once('!') { Some((n, t)) => (ev.wb.sheet_id(n.trim_matches('\''))?, t), None => (ev.s, t) };
        let one = |t: &str| -> Option<(u32, u32)> {
            let u = t.trim().to_uppercase(); let u = u.strip_prefix('R')?; let i = u.find('C')?;
            let f = |x: &str, base: u32, m: u32| -> Option<u32> { let v = if x.is_empty() { base as i64 } else if let Some(d) = x.strip_prefix('[') { base as i64 + d.strip_suffix(']')?.parse::<i64>().ok()? } else { x.parse::<i64>().ok()? - 1 }; (v >= 0 && v < m as i64).then_some(v as u32) };
            Some((f(&u[..i], ev.row, MAX_ROW)?, f(&u[i + 1..], ev.col, MAX_COL)?)) };
        let (a, b) = t.split_once(':').map_or((t, t), |x| x); let ((r0, c0), (r1, c1)) = (one(a)?, one(b)?); Some(Rect::new(s, r0, c0, r1, c1))
    }
    fn rc(ev: &Ev, a: &[Val], col: bool) -> R {
        match a.first() { None | Some(Val::Empty) => ok(if col { ev.col } else { ev.row } as f64 + 1.0), Some(Val::Err(e)) => Err(*e),
            Some(Val::Ref(q)) => { let n = if col { q.cols() } else { ev.clip(q).map_or(1, |k| k.rows().max(1)).max(if q.rows() < 100_000 { q.rows() } else { 1 }) }; if n == 1 { return ok(if col { q.c0 } else { q.r0 } as f64 + 1.0); } Ok(if col { block(1, n, |_, c| Val::Num((q.c0 as usize + c + 1) as f64)) } else { block(n, 1, |r, _| Val::Num((q.r0 as usize + r + 1) as f64)) }) } _ => Err(E::Value) }
    }
    r.e("ROW([reference])", 0, |ev, a| rc(ev, a, false), "Row number of a cell.");
    r.e("COLUMN([reference])", 0, |ev, a| rc(ev, a, true), "Column number of a cell.");
    r.e("ROWS(array)", 0, |ev, a| ok(match &a[0] { Val::Ref(q) => q.rows(), v => ev.arr(v)?.rows } as f64), "How many rows.");
    r.e("COLUMNS(array)", 0, |ev, a| ok(match &a[0] { Val::Ref(q) => q.cols(), v => ev.arr(v)?.cols } as f64), "How many columns.");
    r.e("AREAS(reference)", 0, |_, a| match &a[0] { Val::Ref(_) => ok(1.0), Val::Multi(m) => ok(m.len() as f64), Val::Err(e) => Err(*e), _ => Err(E::Value) }, "How many separate ranges.");
    r.e("ADDRESS(row_num,column_num,[abs_num],[a1],[sheet_text])", ALL, |_, a| {
        let (r, c, k) = (num(&a[0])?, num(&a[1])?, opt(a, 2, 1.0)? as i32); let a1 = a.len() < 4 || matches!(a[3], Val::Empty) || truth(&a[3])?;
        if r < 1.0 || c < 1.0 || r > MAX_ROW as f64 || c > MAX_COL as f64 || !(1..=4).contains(&k) { return Err(E::Value); }
        let (ar, ac) = (k == 1 || k == 2, k == 1 || k == 3); let d = |b: bool| if b { "$" } else { "" };
        let s = if a1 { format!("{}{}{}{}", d(ac), col_name(c as u32 - 1), d(ar), r as u32) } else { let f = |p: &str, b: bool, v: f64| if b { format!("{p}{v}") } else { format!("{p}[{v}]") }; f("R", ar, r) + &f("C", ac, c) };
        Ok(match a.get(4) { None | Some(Val::Empty) => s, Some(n) => format!("{}!{s}", crate::ast::quote_sheet(&text(n)?)) }.into())
    }, "Writes a cell address as text.");
    r.e("HYPERLINK(link_location,[friendly_name])", ALL, |_, a| Ok(a.get(1).unwrap_or(&a[0]).clone()), "Text that opens a link.");
    r.e("TRANSPOSE(array)", 0, |ev, a| { let v = ev.arr(&a[0])?; Ok(block(v.cols, v.rows, |r, c| v.at(c, r).clone())) }, "Swaps rows and columns.");
    r.e("UNIQUE(array,[by_col],[exactly_once])", 0, |ev, a| {
        let v = ev.arr(&a[0])?; let (by, once) = (flag(a, 1)?, flag(a, 2)?); let n = if by { v.cols } else { v.rows };
        let k: Vec<String> = (0..n).map(|i| if by { (0..v.rows).map(|r| key(v.at(r, i))).collect::<Vec<_>>().join("\u{1}") } else { (0..v.cols).map(|c| key(v.at(i, c))).collect::<Vec<_>>().join("\u{1}") }).collect();
        let mut seen: HashMap<&str, usize> = HashMap::new(); for x in &k { *seen.entry(x).or_default() += 1 }
        let mut got = std::collections::HashSet::new(); let ix: Vec<usize> = (0..n).filter(|i| if once { seen[k[*i].as_str()] == 1 } else { got.insert(&k[*i]) }).collect();
        Ok(if by { block(v.rows, ix.len(), |r, c| v.at(r, ix[c]).clone()) } else { block(ix.len(), v.cols, |r, c| v.at(ix[r], c).clone()) })
    }, "Each different row once.");
    r.e("SORT(array,[sort_index],[sort_order],[by_col])", 0, |ev, a| {
        let v = ev.arr(&a[0])?; let by = flag(a, 3)?; let k = match a.get(1) { None | Some(Val::Empty) => vec![1.0], Some(x) => ev.nums(std::slice::from_ref(x))? }; let o = match a.get(2) { None | Some(Val::Empty) => vec![1.0], Some(x) => ev.nums(std::slice::from_ref(x))? };
        let (n, m) = if by { (v.cols, v.rows) } else { (v.rows, v.cols) };
        let mut keys = vec![]; for (i, x) in k.iter().enumerate() { if *x < 1.0 || *x > m as f64 { return Err(E::Value); } let j = *x as usize - 1; keys.push(((0..n).map(|r| if by { v.at(j, r) } else { v.at(r, j) }.clone()).collect(), *o.get(i).unwrap_or(&o[0]) < 0.0)) }
        let ix = sorted(ev, &keys, n);
        Ok(if by { block(v.rows, v.cols, |r, c| v.at(r, ix[c]).clone()) } else { block(v.rows, v.cols, |r, c| v.at(ix[r], c).clone()) })
    }, "Sorts rows.");
    r.e("SORTBY(array,by_array1,[sort_order1],...)", 0, |ev, a| {
        let v = ev.arr(&a[0])?; let mut keys = vec![];
        for p in a[1..].chunks(2) { let k = ev.arr(&p[0])?; if k.v.len() != v.rows { return Err(E::Value); } keys.push((k.v.clone(), opt(p, 1, 1.0)? < 0.0)) }
        let ix = sorted(ev, &keys, v.rows); Ok(block(v.rows, v.cols, |r, c| v.at(ix[r], c).clone()))
    }, "Sorts rows by another list.");
    r.e("FILTER(array,include,[if_empty])", 0, |ev, a| {
        let (v, k) = (ev.arr(&a[0])?, ev.arr(&a[1])?); let by = k.rows == 1 && k.cols == v.cols && v.rows != 1; if !by && k.v.len() != v.rows { return Err(E::Value); }
        let mut ix = vec![]; for (i, x) in k.v.iter().enumerate() { if truth(x)? { ix.push(i) } }
        if ix.is_empty() { return a.get(2).cloned().ok_or(E::Calc); }
        Ok(if by { block(v.rows, ix.len(), |r, c| v.at(r, ix[c]).clone()) } else { block(ix.len(), v.cols, |r, c| v.at(ix[r], c).clone()) })
    }, "Only the rows that pass a test.");
    r.e("QUERY(data,query,[headers])", 0, |ev, a| {
        let first = if let Val::Ref(q) = &a[0] { Some(q.c0) } else { None }; let d = ev.arr(&a[0])?;
        let h = match a.get(2) { Some(Val::Empty) | None => None, Some(v) => { let n = crate::eval::num(v)?; (n >= 0.0).then_some(n as usize) } };
        super::query::query(&d, &crate::eval::text(&a[1])?, h, first)
    }, "Picks, groups and totals a table with a sentence such as \"select A, sum(C) where B > 0 group by A\" (as in Google Sheets).");
    // The cell shows a small chart of its data; its value is empty, so sums over it are not upset.
    r.e("SPARKLINE(data,[options])", 0, |_, _| Ok(Val::str("")), "A small chart in the cell. Options: {\"charttype\",\"column\"; \"color\",\"green\"} (line, column, bar, winloss; color, negcolor, max, min).");
    r.e("SEQUENCE(rows,[columns],[start],[step])", ALL, |_, a| { let (h, w, s, d) = (num(&a[0])?.trunc(), opt(a, 1, 1.0)?.trunc(), opt(a, 2, 1.0)?, opt(a, 3, 1.0)?); if h < 1.0 || w < 1.0 || h * w > 2e7 { return Err(E::Value); } Ok(block(h as usize, w as usize, |r, c| Val::Num(s + d * (r * w as usize + c) as f64))) }, "A run of numbers.");
    r.e("TAKE(array,rows,[columns])", 0b110, |ev, a| slice(ev, a, true), "The first or last rows and columns.");
    r.e("DROP(array,rows,[columns])", 0b110, |ev, a| slice(ev, a, false), "All but the first or last rows and columns.");
    r.e("VSTACK(array1,[array2],...)", 0, |ev, a| stack(ev, a, true), "Puts arrays one under another.");
    r.e("HSTACK(array1,[array2],...)", 0, |ev, a| stack(ev, a, false), "Puts arrays side by side.");
    r.e("TOCOL(array,[ignore],[scan_by_column])", 0, |ev, a| line_out(ev, a, true), "Everything in one column.");
    r.e("TOROW(array,[ignore],[scan_by_column])", 0, |ev, a| line_out(ev, a, false), "Everything in one row.");
    r.e("WRAPROWS(vector,wrap_count,[pad_with])", 0, |ev, a| wrap(ev, a, true), "Folds a list into rows.");
    r.e("WRAPCOLS(vector,wrap_count,[pad_with])", 0, |ev, a| wrap(ev, a, false), "Folds a list into columns.");
    r.e("CHOOSECOLS(array,col_num1,...)", 0, |ev, a| pick(ev, a, true), "Chosen columns.");
    r.e("CHOOSEROWS(array,row_num1,...)", 0, |ev, a| pick(ev, a, false), "Chosen rows.");
    r.e("EXPAND(array,rows,[columns],[pad_with])", 0b110, |ev, a| { let v = ev.arr(&a[0])?; let (h, w) = (opt(a, 1, v.rows as f64)? as usize, opt(a, 2, v.cols as f64)? as usize); if h < v.rows || w < v.cols || h * w > 20_000_000 { return Err(E::Value); } let p = a.get(3).cloned().unwrap_or(Val::Err(E::NA)); Ok(block(h, w, |r, c| if r < v.rows && c < v.cols { v.at(r, c).clone() } else { p.clone() })) }, "Pads an array to a size.");
}
