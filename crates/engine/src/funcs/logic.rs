//! IF and friends, tests of what a cell holds, LET and LAMBDA.
use super::*;
use crate::eval::{num, truth};
use std::sync::Arc;

fn arg(ev: &Ev, a: &[Expr], i: usize, env: &Env) -> Val { a.get(i).map_or(Val::Empty, |x| ev.eval(x, env)) }
fn all(ev: &Ev, a: &[Val], f: &mut dyn FnMut(bool)) -> Result<(), E> {
    let mut n = 0;
    for x in a { ev.each(x, &mut |v, ranged| { match v { Val::Err(e) => return Err(*e), Val::Empty | Val::Str(_) if ranged => {} Val::Str(_) => { f(truth(v)?); n += 1 } v => { f(truth(v)?); n += 1 } } Ok(()) })? }
    if n == 0 { Err(E::Value) } else { Ok(()) }
}
/// Where `v` is an array, choose item by item between two results.
fn choose(ev: &Ev, v: Val, bad: fn(&Val) -> bool, other: impl Fn() -> Val) -> R {
    let v = ev.value(v);
    if let Val::Arr(_) = v { let o = ev.value(other()); return Ok(crate::eval::spread(&[&v, &o], &mut |x| if bad(&x[0]) { x[1].clone() } else { x[0].clone() })); }
    Ok(if bad(&v) { match other() { Val::Empty => Val::Num(0.0), o => o } } else { v })
}
fn lambda(ev: &Ev, v: &Val, n: usize) -> Result<(), E> { let _ = ev; match v { Val::Lambda(l) if l.params.len() == n => Ok(()), Val::Err(e) => Err(*e), _ => Err(E::Value) } }
fn single(ev: &Ev, v: Val) -> Val { match ev.value(v) { Val::Arr(a) if a.v.len() == 1 => a.v[0].clone(), Val::Arr(_) => Val::Err(E::Calc), Val::Empty => Val::Num(0.0), v => v } }

pub(crate) fn add(r: &mut Reg) {
    r.z("IF(logical_test,value_if_true,[value_if_false])", |ev, a, env| {
        let t = ev.value(ev.eval(&a[0], env));
        if let Val::Arr(_) = t {
            let (x, y) = (ev.value(arg(ev, a, 1, env)), if a.len() > 2 { ev.value(arg(ev, a, 2, env)) } else { Val::Bool(false) });
            return Ok(crate::eval::spread(&[&t, &x, &y], &mut |v| match truth(&v[0]) { Ok(true) => v[1].clone(), Ok(false) => v[2].clone(), Err(e) => Val::Err(e) }));
        }
        if truth(&t)? { Ok(arg(ev, a, 1, env)) } else if a.len() > 2 { Ok(arg(ev, a, 2, env)) } else { Ok(Val::Bool(false)) }
    }, "One answer when a test is true, another when it is false.");
    r.z("IFERROR(value,value_if_error)", |ev, a, env| choose(ev, ev.eval(&a[0], env), |v| v.is_err(), || arg(ev, a, 1, env)), "A fallback for any error.");
    r.z("IFNA(value,value_if_na)", |ev, a, env| choose(ev, ev.eval(&a[0], env), |v| matches!(v, Val::Err(E::NA)), || arg(ev, a, 1, env)), "A fallback for #N/A.");
    r.z("IFS(logical_test1,value_if_true1,...)", |ev, a, env| {
        if a.len() % 2 != 0 { return Err(E::NA); }
        for p in a.chunks(2) { if truth(&ev.value(ev.eval(&p[0], env)))? { return Ok(ev.eval(&p[1], env)); } }
        Err(E::NA)
    }, "The answer beside the first true test.");
    r.z("SWITCH(expression,value1,result1,...)", |ev, a, env| {
        let v = ev.value(ev.eval(&a[0], env)); if let Val::Err(e) = v { return Err(e); }
        let mut i = 1;
        while i + 1 < a.len() { let w = ev.value(ev.eval(&a[i], env)); if crate::eval::order(&v, &w).is_eq() { return Ok(ev.eval(&a[i + 1], env)); } i += 2 }
        if i < a.len() { Ok(ev.eval(&a[i], env)) } else { Err(E::NA) }
    }, "The result beside the first matching value.");
    r.z("CHOOSE(index_num,value1,...)", |ev, a, env| { let i = num(&ev.value(ev.eval(&a[0], env)))?.trunc(); if i < 1.0 || i as usize >= a.len() { return Err(E::Value); } Ok(ev.eval(&a[i as usize], env)) }, "Picks an item from a list by number.");
    r.e("AND(logical1,[logical2],...)", 0, |ev, a| { let mut t = true; all(ev, a, &mut |b| t &= b)?; Ok(t.into()) }, "TRUE when everything is true.");
    r.e("OR(logical1,[logical2],...)", 0, |ev, a| { let mut t = false; all(ev, a, &mut |b| t |= b)?; Ok(t.into()) }, "TRUE when anything is true.");
    r.e("XOR(logical1,[logical2],...)", 0, |ev, a| { let mut t = false; all(ev, a, &mut |b| t ^= b)?; Ok(t.into()) }, "TRUE when an odd number are true.");
    r.e("NOT(logical)", ALL, |_, a| Ok((!truth(&a[0])?).into()), "Swaps TRUE and FALSE.");
    r.e("TRUE()", 0, |_, _| Ok(true.into()), "TRUE.");
    r.e("FALSE()", 0, |_, _| Ok(false.into()), "FALSE.");
    r.z("LET(name1,value1,calculation,...)", |ev, a, env| {
        if a.len() % 2 == 0 { return Err(E::Value); }
        let mut env = env.clone();
        for p in a[..a.len() - 1].chunks(2) { let Expr::Name(n) = &p[0] else { return Err(E::Name) }; let v = ev.eval(&p[1], &env); env.push((n.clone(), v)) }
        Ok(ev.eval(&a[a.len() - 1], &env))
    }, "Names parts of a formula, then uses them.");
    r.z("LAMBDA([parameter1],...)", |_, a, env| {
        let mut p: Vec<Arc<str>> = vec![];
        let Some((body, ps)) = a.split_last() else { return Err(E::Value) };
        for x in ps { let Expr::Name(n) = x else { return Err(E::Value) }; p.push(n.clone()) }
        Ok(Val::Lambda(Arc::new(Lambda { params: p, body: body.clone(), env: env.clone() })))
    }, "Makes a function of your own.");
    r.e("MAP(array1,lambda,...)", 0, |ev, a| {
        let (f, v) = a.split_last().unwrap(); lambda(ev, f, v.len())?;
        let v: Vec<Val> = v.iter().map(|x| ev.value(x.clone())).collect();
        Ok(crate::eval::spread(&v.iter().collect::<Vec<_>>(), &mut |x| single(ev, ev.call(f, x.to_vec()))))
    }, "Runs a LAMBDA on every item.");
    r.e("REDUCE(initial_value,array,lambda)", 0, |ev, a| { lambda(ev, &a[2], 2)?; let mut t = a[0].clone(); for x in &ev.arr(&a[1])?.v { t = ev.call(&a[2], vec![t, x.clone()]) } Ok(t) }, "Rolls an array up into one value.");
    r.e("SCAN(initial_value,array,lambda)", 0, |ev, a| { lambda(ev, &a[2], 2)?; let v = ev.arr(&a[1])?; let mut t = a[0].clone(); let mut o = vec![]; for x in &v.v { t = single(ev, ev.call(&a[2], vec![t, x.clone()])); o.push(t.clone()) } Ok(Arr::new(v.rows, v.cols, o)) }, "Rolls an array up, showing each step.");
    r.e("BYROW(array,lambda)", 0, |ev, a| { lambda(ev, &a[1], 1)?; let v = ev.arr(&a[0])?; Ok(Arr::new(v.rows, 1, (0..v.rows).map(|r| single(ev, ev.call(&a[1], vec![Arr::new(1, v.cols, v.v[r * v.cols..(r + 1) * v.cols].to_vec())]))).collect())) }, "Runs a LAMBDA on each row.");
    r.e("BYCOL(array,lambda)", 0, |ev, a| { lambda(ev, &a[1], 1)?; let v = ev.arr(&a[0])?; Ok(Arr::new(1, v.cols, (0..v.cols).map(|c| single(ev, ev.call(&a[1], vec![Arr::new(v.rows, 1, (0..v.rows).map(|r| v.at(r, c).clone()).collect())]))).collect())) }, "Runs a LAMBDA on each column.");
    r.e("MAKEARRAY(rows,columns,lambda)", 3, |ev, a| { lambda(ev, &a[2], 2)?; let (h, w) = (num(&a[0])?, num(&a[1])?); if h < 1.0 || w < 1.0 || h * w > 1e7 { return Err(E::Value); } let (h, w) = (h as usize, w as usize); Ok(Arr::new(h, w, (0..h * w).map(|i| single(ev, ev.call(&a[2], vec![Val::Num((i / w + 1) as f64), Val::Num((i % w + 1) as f64)]))).collect())) }, "Builds an array with a LAMBDA.");
}
pub(crate) fn info(r: &mut Reg) {
    macro_rules! is { ($s:literal, $p:pat, $d:literal) => { r.e($s, ALL, |_, a| Ok(matches!(a[0], $p).into()), $d) } }
    is!("ISBLANK(value)", Val::Empty, "Is the cell empty?");
    is!("ISNUMBER(value)", Val::Num(_), "Is it a number?");
    is!("ISTEXT(value)", Val::Str(_), "Is it text?");
    is!("ISLOGICAL(value)", Val::Bool(_), "Is it TRUE or FALSE?");
    is!("ISERROR(value)", Val::Err(_), "Is it any error?");
    is!("ISNA(value)", Val::Err(E::NA), "Is it #N/A?");
    r.e("ISNONTEXT(value)", ALL, |_, a| Ok((!matches!(a[0], Val::Str(_))).into()), "Is it anything but text?");
    r.e("ISERR(value)", ALL, |_, a| Ok(matches!(a[0], Val::Err(e) if e != E::NA).into()), "Is it an error other than #N/A?");
    r.e("ISEVEN(number)", ALL, |_, a| Ok((num(&a[0])?.trunc() % 2.0 == 0.0).into()), "Is it even?");
    r.e("ISODD(number)", ALL, |_, a| Ok((num(&a[0])?.trunc() % 2.0 != 0.0).into()), "Is it odd?");
    r.e("ISREF(value)", 0, |_, a| Ok(matches!(a[0], Val::Ref(_) | Val::Multi(_)).into()), "Is it a cell reference?");
    r.e("ISOMITTED(argument)", 0, |_, a| Ok(matches!(a[0], Val::Empty).into()), "Was a LAMBDA argument left out?");
    r.e("ISFORMULA(reference)", 0, |ev, a| match a[0] { Val::Ref(q) => Ok((ev.sheet(q.s).map_or(0, |s| s.form(q.r0, q.c0)) != 0).into()), Val::Err(e) => Err(e), _ => Err(E::Value) }, "Does the cell hold a formula?");
    r.e("FORMULATEXT(reference)", 0, |ev, a| match a[0] { Val::Ref(q) => ev.wb.formula(q.s, q.r0, q.c0).map(Val::from).ok_or(E::NA), Val::Err(e) => Err(e), _ => Err(E::Value) }, "A cell's formula, as text.");
    r.e("ERROR.TYPE(error_val)", ALL, |_, a| match &a[0] { Val::Err(e) => Ok(Val::Num(match e { E::Spill => 9.0, E::Calc => 14.0, E::Circ => 13.0, e => *e as u8 as f64 })), _ => Err(E::NA) }, "A number for the kind of error.");
    r.e("TYPE(value)", 0, |ev, a| Ok(Val::Num(match ev.value(a[0].clone()) { Val::Str(_) => 2.0, Val::Bool(_) => 4.0, Val::Err(_) => 16.0, Val::Arr(_) => 64.0, Val::Lambda(_) => 128.0, _ => 1.0 })), "A number for the kind of value.");
    r.e("NA()", 0, |_, _| Err(E::NA), "The #N/A error.");
    r.e("N(value)", ALL, |_, a| match &a[0] { Val::Num(_) => Ok(a[0].clone()), Val::Bool(b) => Ok(Val::Num(*b as u8 as f64)), Val::Err(e) => Err(*e), _ => Ok(Val::Num(0.0)) }, "Turns a value into a number.");
    r.e("SHEET([value])", 0, |ev, a| { let s = match a.first() { Some(Val::Ref(q)) => q.s, Some(Val::Str(n)) => ev.wb.sheet_id(n).ok_or(E::NA)?, _ => ev.s }; Ok(Val::Num(ev.wb.order().iter().position(|x| *x == s).ok_or(E::NA)? as f64 + 1.0)) }, "Position of a sheet.");
    r.e("SHEETS()", 0, |ev, _| Ok(Val::Num(ev.wb.order().len() as f64)), "How many sheets there are.");
    r.e("CELL(info_type,[reference])", 1, |ev, a| {
        let q = match a.get(1) { Some(Val::Ref(q)) => *q, _ => Rect::cell(ev.s, ev.row, ev.col) };
        Ok(match crate::eval::text(&a[0])?.to_lowercase().as_str() {
            "address" => format!("${}${}", col_name(q.c0), q.r0 + 1).into(), "col" => Val::Num(q.c0 as f64 + 1.0), "row" => Val::Num(q.r0 as f64 + 1.0), "contents" => ev.cell(q.s, q.r0, q.c0),
            "type" => match ev.cell(q.s, q.r0, q.c0) { Val::Empty => "b", Val::Str(_) => "l", _ => "v" }.into(), _ => return Err(E::Value) })
    }, "Facts about a cell.");
}
