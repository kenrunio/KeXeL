//! Drop-down lists and tick boxes in cells (Data, Drop-down list; Insert, Tick box).
use crate::{n, on, rects, shown, t, Res};
use engine::store::{Choice, Rule};
use engine::value::Val;
use engine::Book;
use serde_json::{json, Value as J};

/// The choices a cell offers, worked out afresh: a list typed in, or the cells a formula names.
pub fn list(b: &Book, c: &Choice) -> Vec<String> {
    if c.tick { return vec!["TRUE".into(), "FALSE".into()]; }
    let Some(f) = &c.from else { return c.list.clone() };
    let mut o = vec![]; let mut add = |x: String| if !x.is_empty() && !o.contains(&x) && o.len() < 1000 { o.push(x) };
    match b.try_formula(c.area.s, c.area.r0, c.area.c0, f) {
        Ok(Val::Ref(q)) => if let Some(q) = b.within(q) { for r in q.r0..=q.r1 { for k in q.c0..=q.c1 { add(shown(b, q.s, r, k)) } } },
        Ok(Val::Arr(a)) => for v in &a.v { if let Ok(x) = engine::eval::text(v) { add(x.to_string()) } },
        Ok(v) => if let Ok(x) = engine::eval::text(&v) { add(x.to_string()) },
        Err(_) => {}
    } o
}
pub fn at(b: &Book, s: u32, r: u32, c: u32) -> Option<&Choice> { b.sheet(s)?.choices.iter().rev().find(|x| x.area.has(s, r, c)) }
fn fits(b: &Book, c: &Choice, x: &str) -> bool { let x = x.trim(); x.is_empty() || list(b, c).iter().any(|v| v.eq_ignore_ascii_case(x)) }
/// Why an entry is not let in, if it is not: a strict list takes only its own choices.
pub fn refuse(b: &Book, s: u32, r: u32, c: u32, x: &str) -> Option<String> {
    let k = at(b, s, r, c)?; if k.rule.is_some() || !k.strict || fits(b, k, x) { return None; } if !k.alert.1.is_empty() { return Some(k.alert.1.clone()); }
    Some(if k.tick { "This cell is a tick box: it holds TRUE or FALSE.".into() } else { format!("“{}” is not one of the choices for this cell.", x.trim()) })
}
fn limit(b: &Book, k: &Choice, x: &str, s: u32, r: u32, c: u32) -> Option<Val> {
    let x = x.trim(); if x.is_empty() { return None; } if let Some((n, _)) = engine::numfmt::parse_number(x) { return Some(Val::Num(n)); }
    // A formula is written for the first cell of the area and read from each cell's own place, as Excel does.
    let e = b.parse(x.strip_prefix('=').unwrap_or(x), k.area.r0, k.area.c0).ok()?; Some(match b.eval_at(&e, s, r, c) { Val::Arr(a) => a.v[0].clone(), Val::Ref(q) => b.get(q.s, q.r0, q.c0), v => v })
}
/// Whether what the cell now holds meets its rule. An empty cell and a formula's answer are not judged.
pub fn meets(b: &Book, s: u32, r: u32, c: u32, k: &Choice) -> bool {
    let Some(u) = &k.rule else { return true }; let v = b.get(s, r, c); if matches!(v, Val::Empty) || b.sheet(s).map_or(false, |x| x.form(r, c) != 0) { return true; }
    let lim = |x: &str| limit(b, k, x, s, r, c);
    if u.kind == "custom" { return match lim(&u.a) { Some(Val::Bool(t)) => t, Some(Val::Num(n)) => n != 0.0, Some(Val::Err(_)) => false, _ => true }; }
    let x = match (u.kind.as_str(), &v) { ("textLength", v) => engine::eval::text(v).map_or(0.0, |t| t.chars().count() as f64), (_, Val::Num(x)) => *x, _ => return false };
    if u.kind == "whole" && x.fract() != 0.0 { return false; }
    let num = |x: &str| match lim(x) { Some(Val::Num(n)) => Some(n), _ => None }; let (p, q) = (num(&u.a), num(&u.b));
    match (u.op.as_str(), p, q) { ("between", Some(p), Some(q)) => x >= p && x <= q, ("notBetween", Some(p), Some(q)) => x < p || x > q, ("equal", Some(p), _) => x == p, ("notEqual", Some(p), _) => x != p, ("greaterThan", Some(p), _) => x > p, ("lessThan", Some(p), _) => x < p, ("greaterThanOrEqual", Some(p), _) => x >= p, ("lessThanOrEqual", Some(p), _) => x <= p, _ => true }
}
/// A limit as a person reads it: a date kept as a number in an Excel file is shown as a date.
fn limit_text(u: &Rule, x: &str) -> String {
    let x = x.trim(); let Ok(n) = x.parse::<f64>() else { return x.to_string() }; let f = match u.kind.as_str() { "date" if n >= 1.0 => if engine::numfmt::locale().day_first { "dd/mm/yyyy" } else { "m/d/yyyy" }, "time" if (0.0..1.0).contains(&n) => "hh:mm", _ => return x.to_string() };
    engine::numfmt::format(f, &Val::Num(n), false).0.unwrap_or_else(|| x.to_string())
}
/// The rule in words, for the message that refuses an entry.
pub fn words(u: &Rule) -> String {
    if u.kind == "custom" { return "This entry does not meet the rule set for this cell.".into(); } let (a, b) = (limit_text(u, &u.a), limit_text(u, &u.b));
    let what = match u.kind.as_str() { "whole" => "a whole number", "decimal" => "a number", "date" => "a date", "time" => "a time", _ => "text with a length" };
    let how = match u.op.as_str() { "notBetween" => format!("not between {a} and {b}"), "equal" => format!("equal to {a}"), "notEqual" => format!("not equal to {a}"), "greaterThan" => format!("greater than {a}"), "lessThan" => format!("less than {a}"), "greaterThanOrEqual" => format!("of {a} or more"), "lessThanOrEqual" => format!("of {a} or less"), _ => format!("between {a} and {b}") };
    format!("This cell takes {what} {how}.")
}
/// Why the entry just made must be taken back, if it must: it breaks a rule that refuses.
pub fn broken(b: &Book, s: u32, r: u32, c: u32) -> Option<String> {
    let k = at(b, s, r, c)?; let u = k.rule.as_ref()?; if !k.strict || meets(b, s, r, c, k) { return None; } Some(if k.alert.1.is_empty() { words(u) } else { k.alert.1.clone() })
}
/// The messages shown when a cell is selected: the area, a title and the message.
pub fn hints(b: &Book, s: u32) -> J { json!(b.sheet(s).map_or(vec![], |sh| sh.choices.iter().filter(|k| !k.prompt.0.is_empty() || !k.prompt.1.is_empty()).map(|k| json!([k.area.r0, k.area.c0, k.area.r1, k.area.c1, k.prompt.0, k.prompt.1])).collect())) }
/// For the view: 512 a drop-down, 1024 a tick box, 256 an entry not in the list, and from bit 12 which
/// choice it is, so each gets its own colour.
pub fn flags(b: &Book, s: u32, r: u32, c: u32, lists: &mut Vec<(usize, Vec<String>)>) -> u32 {
    let Some(sh) = b.sheet(s) else { return 0 }; let Some(i) = sh.choices.iter().rposition(|x| x.area.has(s, r, c)) else { return 0 }; let k = &sh.choices[i];
    if k.tick { return 1024; } if k.rule.is_some() { return if meets(b, s, r, c, k) { 0 } else { 256 }; }
    if !lists.iter().any(|x| x.0 == i) { lists.push((i, list(b, k))) } let l = &lists.iter().find(|x| x.0 == i).unwrap().1; let v = shown(b, s, r, c);
    if v.is_empty() { return 512; } match l.iter().position(|x| x.eq_ignore_ascii_case(&v)) { Some(p) => 512 | (((p % 15) as u32 + 1) << 12), None => 512 | 256 }
}

fn pair(v: &J) -> (String, String) { (v[0].as_str().unwrap_or("").trim().to_string(), v[1].as_str().unwrap_or("").trim().to_string()) }
pub fn change(b: &mut Book, cmd: &str, a: &J, s: u32) -> Option<Res<bool>> {
    match cmd {
        "choice_set" => Some((|| {
            let all = rects(s, &a["areas"])?; let tick = on(a, "tick"); let from = a["from"].as_str().map(str::trim).filter(|x| !x.is_empty()).map(|x| if x.starts_with('=') { x.to_string() } else { format!("={x}") });
            let list: Vec<String> = a["list"].as_array().map_or(vec![], |v| v.iter().filter_map(|x| x.as_str()).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect());
            if !tick && from.is_none() && list.is_empty() { return Err("Give the choices: type them, one to a line, or name the cells that hold them.".into()); }
            if list.iter().any(|x| x.contains(',')) { return Err("A choice cannot hold a comma, as Excel keeps the list with commas between.".into()); }
            if let Some(f) = &from { b.parse(f, all[0].r0, all[0].c0).map_err(|_| "Those cells could not be read. Write them as, say, =$A$1:$A$9 or =Sheet2!A:A.".to_string())?; }
            b.checkpoint(if tick { "Tick boxes" } else { "Drop-down list" }); let sh = b.sheet_mut(s);
            for q in &all { sh.choices = std::mem::take(&mut sh.choices).into_iter().flat_map(|x| x.area.minus(q).into_iter().map(move |p| Choice { area: p, ..x.clone() })).collect(); sh.choices.push(Choice { area: *q, list: list.clone(), from: from.clone(), tick, strict: tick || on(a, "strict"), rule: None, prompt: pair(&a["prompt"]), alert: pair(&a["alert"]) }) }
            // Tick boxes start unticked.
            if tick { let v: Vec<(u32, u32, String)> = all.iter().flat_map(|q| { let b = &*b; (q.r0..=q.r1.min(q.r0 + 9999)).flat_map(move |r| (q.c0..=q.c1.min(q.c0 + 255)).map(move |c| (r, c))).filter(|(r, c)| matches!(b.get(s, *r, *c), Val::Empty)).map(|(r, c)| (r, c, "FALSE".to_string())).collect::<Vec<_>>() }).collect(); if !v.is_empty() { b.enter_many(s, &v, "Tick boxes")?; b.undo.pop(); } }
            Ok(true)
        })()),
        // Data, Validation rule: what may be typed in the cells.
        "rule_set" => Some((|| {
            let all = rects(s, &a["areas"])?; let u = Rule { kind: t(a, "kind").into(), op: if t(a, "op").is_empty() { "between".into() } else { t(a, "op").into() }, a: t(a, "a").trim().into(), b: t(a, "b").trim().into() };
            if !["whole", "decimal", "date", "time", "textLength", "custom"].contains(&u.kind.as_str()) || !["between", "notBetween", "equal", "notEqual", "greaterThan", "lessThan", "greaterThanOrEqual", "lessThanOrEqual"].contains(&u.op.as_str()) { return Err("There is no such rule.".into()); }
            let two = u.kind != "custom" && matches!(u.op.as_str(), "between" | "notBetween"); if u.a.is_empty() || (two && u.b.is_empty()) { return Err(if u.kind == "custom" { "Give the formula that must come out true, such as =A1>B1.".into() } else if two { "Give both limits.".to_string() } else { "Give the value to compare with.".into() }); }
            for x in [&u.a, &u.b] { if !x.is_empty() && engine::numfmt::parse_number(x).is_none() { b.parse(x.strip_prefix('=').unwrap_or(x), all[0].r0, all[0].c0).map_err(|e| format!("“{x}” is not a number, a date or a formula: {e}"))?; } }
            b.checkpoint("Validation rule"); let sh = b.sheet_mut(s);
            for q in &all { sh.choices = std::mem::take(&mut sh.choices).into_iter().flat_map(|x| x.area.minus(q).into_iter().map(move |p| Choice { area: p, ..x.clone() })).collect(); sh.choices.push(Choice { area: *q, list: vec![], from: None, tick: false, strict: on(a, "strict"), rule: Some(u.clone()), prompt: pair(&a["prompt"]), alert: pair(&a["alert"]) }) }
            Ok(true)
        })()),
        "choice_clear" => Some((|| { let all = rects(s, &a["areas"])?; if !b.sheet(s).unwrap().choices.iter().any(|x| all.iter().any(|q| x.area.meet(q).is_some())) { return Err("There are no drop-down lists, tick boxes or rules there.".into()); } b.checkpoint("Remove drop-down lists"); let sh = b.sheet_mut(s); for q in &all { sh.choices = std::mem::take(&mut sh.choices).into_iter().flat_map(|x| x.area.minus(q).into_iter().map(move |p| Choice { area: p, ..x.clone() })).collect() } Ok(true) })()),
        // Clicking a tick box, or Space on the selected ones: all ticked if any is not, else all unticked.
        "tick" => Some((|| {
            let all = rects(s, &a["areas"])?; let cells: Vec<(u32, u32)> = all.iter().flat_map(|q| (q.r0..=q.r1.min(q.r0 + 9999)).flat_map(move |r| (q.c0..=q.c1.min(q.c0 + 255)).map(move |c| (r, c)))).filter(|(r, c)| at(b, s, *r, *c).map_or(false, |k| k.tick)).collect();
            if cells.is_empty() { return Ok(false); } let to = if cells.iter().any(|(r, c)| !matches!(b.get(s, *r, *c), Val::Bool(true))) { "TRUE" } else { "FALSE" };
            b.enter_many(s, &cells.iter().map(|(r, c)| (*r, *c, to.to_string())).collect::<Vec<_>>(), if to == "TRUE" { "Tick" } else { "Untick" })?; Ok(true)
        })()),
        _ => None,
    }
}
pub fn handle(b: &Book, cmd: &str, a: &J, s: u32) -> Option<Res<J>> {
    if cmd != "choice_list" { return None; }
    Some((|| { let (r, c) = (n(a, "r")?, n(a, "c")?); let Some(k) = at(b, s, r, c) else { return Ok(json!({ "none": true })) }; let _ = t;
        Ok(json!({ "list": list(b, k), "tick": k.tick, "strict": k.strict, "from": k.from, "typed": k.list, "area": [k.area.r0, k.area.c0, k.area.r1, k.area.c1], "prompt": [k.prompt.0, k.prompt.1], "alert": [k.alert.0, k.alert.1],
            "rule": k.rule.as_ref().map(|u| json!({ "kind": u.kind, "op": u.op, "a": limit_text(u, &u.a), "b": limit_text(u, &u.b), "words": words(u) })) })) })())
}
