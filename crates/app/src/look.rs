//! Conditional formatting: what colour a rule gives a cell.
use crate::Doc;
use engine::ast::{Expr, Op};
use engine::book::{Book, CondRule};
use engine::eval::{cmp_num, text};
use engine::*;
use serde_json::{json, Value as J};
use std::collections::HashMap;

pub enum Ready { None, Limits(Option<Expr>, Option<Expr>), Twice(std::collections::HashSet<String>), Over(f64), Span(f64, f64, f64) }
/// Work out once what each rule needs to know about its whole area.
pub fn prepare(d: &mut Doc, s: u32) {
    let rules = d.book.sheet(s).unwrap().rules.clone(); let b = &d.book;
    for (i, r) in rules.iter().enumerate() {
        if d.rules.get(&(s, i)).map_or(false, |x| x.0 == d.rev) { continue; }
        let vals = || -> Vec<f64> { let mut v = vec![]; if let Some(q) = b.within(r.area) { for c in q.c0..=q.c1 { for y in q.r0..=q.r1 { if let Val::Num(x) = b.get(s, y, c) { v.push(x) } } } } v.sort_by(f64::total_cmp); v };
        let limit = |x: &str| -> Option<Expr> { if x.is_empty() { return None; } b.parse(x.strip_prefix('=').unwrap_or(x), r.area.r0, r.area.c0).ok().filter(|e| !matches!(e, Expr::Name(_))).or_else(|| Some(Expr::Lit(Val::str(x)))) };
        let k = match r.kind.as_str() {
            "gt" | "lt" | "eq" | "between" => Ready::Limits(limit(&r.a), limit(&r.b)),
            "dup" => { let mut m: HashMap<String, u32> = HashMap::new(); if let Some(q) = b.within(r.area) { for c in q.c0..=q.c1 { for y in q.r0..=q.r1 { let v = b.get(s, y, c); if !matches!(v, Val::Empty) { *m.entry(text(&v).map(|t| t.to_lowercase()).unwrap_or_default()).or_default() += 1 } } } } Ready::Twice(m.into_iter().filter(|x| x.1 > 1).map(|x| x.0).collect()) }
            "top" => { let v = vals(); let n = r.a.parse::<usize>().unwrap_or(10); if v.is_empty() { Ready::None } else { Ready::Over(v[v.len().saturating_sub(n.max(1))]) } }
            "scale" | "bar" => { let v = vals(); if v.is_empty() { Ready::None } else { Ready::Span(v[0], v[v.len() / 2], v[v.len() - 1]) } }
            _ => Ready::None,
        };
        d.rules.insert((s, i), (d.rev, k));
    }
}
fn mix(a: u32, b: u32, t: f64) -> String { let f = |k: u32| { let (x, y) = ((a >> k & 255) as f64, (b >> k & 255) as f64); (x + (y - x) * t).round() as u32 }; format!("#{:02x}{:02x}{:02x}", f(16), f(8), f(0)) }
pub fn paint(b: &Book, d: &Doc, s: u32, r: u32, c: u32, rules: &[(usize, &CondRule)]) -> Option<J> {
    if rules.is_empty() { return None; } let v = b.get(s, r, c); let mut out = json!({}); let mut any = false; let num = if let Val::Num(x) = v { Some(x) } else { None };
    for (i, k) in rules { if !k.area.has(s, r, c) { continue; } let Some((_, ready)) = d.rules.get(&(s, *i)) else { continue };
        let hit = match (ready, k.kind.as_str()) {
            (Ready::Limits(p, q), kind) => { let at = |e: &Option<Expr>| e.as_ref().map(|e| b.eval_at(e, s, r, c)); let (p, q) = (at(p), at(q)); match (&v, p, q) { (Val::Empty, ..) => false, (Val::Num(x), Some(Val::Num(a)), z) => { match kind { "gt" => cmp_num(Op::Gt, *x, a), "lt" => cmp_num(Op::Lt, *x, a), "eq" => cmp_num(Op::Eq, *x, a), _ => cmp_num(Op::Ge, *x, a) && matches!(z, Some(Val::Num(z)) if cmp_num(Op::Le, *x, z)) } } (Val::Str(x), Some(Val::Str(y)), _) => kind == "eq" && x.to_lowercase() == y.to_lowercase(), _ => false } }
            (Ready::Twice(m), _) => !matches!(v, Val::Empty) && text(&v).map_or(false, |t| m.contains(&t.to_lowercase())),
            (Ready::Over(x), _) => num.map_or(false, |n| n >= *x),
            (Ready::Span(lo, mid, hi), kind) => { if let Some(n) = num { any = true; let part = |a: f64, z: f64| if z > a { ((n - a) / (z - a)).clamp(0.0, 1.0) } else { 0.5 };
                if kind == "bar" { out["bar"] = json!([part(lo.min(0.0), *hi), format!("#{:06x}", k.fill.unwrap_or(0x638EC6))]) } else { out["fill"] = json!(if n <= *mid { mix(0xF8696B, 0xFFEB84, part(*lo, *mid)) } else { mix(0xFFEB84, 0x63BE7B, part(*mid, *hi)) }) } } false }
            (_, "band") => { let o = r - k.area.r0; let skip: u32 = k.b.parse().unwrap_or(0); if k.a == "head" { o == 0 } else { o >= skip && (o - skip) % 2 == k.a.parse::<u32>().unwrap_or(1) } }
            (_, "text") => !k.a.is_empty() && text(&v).map_or(false, |t| t.to_lowercase().contains(&k.a.to_lowercase())), _ => false,
        };
        if hit { any = true; if let Some(x) = k.fill { out["fill"] = json!(format!("#{x:06x}")) } if let Some(x) = k.color { out["color"] = json!(format!("#{x:06x}")) } }
    }
    any.then_some(out)
}
