//! Charts and sparklines: what the window asks for, and changes to them.
use crate::{hex, n, on, plain, rect, t, Res};
use engine::chart::{Chart, Spark};
use engine::*;
use serde_json::{json, Value as J};
use std::hash::{Hash, Hasher};

/// More points than this cannot be told apart on a screen, and would slow every change.
const MOST: usize = 100_000;
pub fn refs(v: &J) -> Res<Vec<Option<Rect>>> { v.as_array().ok_or("missing cells")?.iter().map(|x| if x.is_null() { Ok(None) } else { let s = x[0].as_u64().ok_or("missing sheet")? as u32; let q = J::Array(x.as_array().ok_or("missing cells")?[1..].to_vec()); rect(s, &q).map(Some) }).collect() }
fn put(q: &Option<Rect>) -> J { q.map_or(J::Null, |q| json!([q.s, q.r0, q.c0, q.r1, q.c1])) }
pub fn list(sh: &store::Sheet) -> J { json!(sh.charts.iter().map(|c| json!({ "id": c.id, "kind": c.kind, "opts": files::charts::opts(c), "refs": c.refs.iter().map(put).collect::<Vec<_>>(), "x": c.x, "y": c.y, "w": c.w, "h": c.h })).collect::<Vec<_>>()) }

/// The names and figures a chart draws. Rows hidden by a filter are left out, as in Excel, unless asked for.
pub fn data(b: &Book, kind: &str, o: &J, refs: &[Option<Rect>]) -> J {
    let k = match files::charts::table(b, kind, o, refs) { Ok(k) => k, Err(e) => return json!({ "error": e, "labels": [], "series": [], "n": 0 }) };
    let line: Vec<Vec<(u32, u32, u32)>> = k.labels.iter().map(|l| &l.at).chain(k.series.iter().map(|s| &s.vals)).map(|v| v.iter().flat_map(|q| (q.r0..=q.r1).flat_map(move |r| (q.c0..=q.c1).map(move |c| (q.s, r, c)))).take(MOST).collect()).collect();
    let Some(first) = line.iter().max_by_key(|v| v.len()) else { return json!({ "labels": [], "series": [], "n": 0 }) };
    let seen: Vec<usize> = (0..first.len()).filter(|i| { let (s, r, c) = first[*i]; let sh = b.sheet(s).unwrap(); on(o, "hidden") || !(if k.byrow { sh.hidden_cols.contains(&c) } else { sh.hidden_rows.contains(&r) }) }).collect();
    let date = |v: &[(u32, u32, u32)]| v.iter().take(200).find(|p| !matches!(b.get(p.0, p.1, p.2), Val::Empty)).map_or(false, |p| matches!(b.get(p.0, p.1, p.2), Val::Num(_)) && numfmt::is_date(&b.style_of(p.0, p.1, p.2).fmt));
    let nums = |v: &[(u32, u32, u32)]| seen.iter().map(|i| { let Some(p) = v.get(*i) else { return J::Null }; match b.get(p.0, p.1, p.2) { Val::Num(x) => json!(x), Val::Bool(x) => json!(x as u8), _ => J::Null } }).collect::<Vec<_>>();
    let labels: Vec<J> = k.labels.iter().zip(&line).map(|(l, v)| { let d = date(v); json!({ "name": l.name, "date": d, "t": seen.iter().map(|i| { v.get(*i).map_or(String::new(), |p| plain(b.shown(p.0, p.1, p.2).0.unwrap_or_default()).trim().to_string()) }).collect::<Vec<_>>(), "n": if d { json!(nums(v)) } else { J::Null } }) }).collect();
    let series: Vec<J> = k.series.iter().zip(&line[k.labels.len()..]).map(|(s, v)| { let f = v.iter().take(200).find(|p| matches!(b.get(p.0, p.1, p.2), Val::Num(_))).map_or(String::new(), |p| b.style_of(p.0, p.1, p.2).fmt.clone()); json!({ "name": s.name, "date": numfmt::is_date(&f), "fmt": if f == "General" { "" } else { &f }, "v": nums(v) }) }).collect();
    // Series with their own across values each stand alone.
    let own = |v: &Vec<Rect>| -> J { if v.is_empty() { J::Null } else { json!(v.iter().flat_map(|q| (q.r0..=q.r1).flat_map(move |r| (q.c0..=q.c1).map(move |c| (q.s, r, c)))).take(MOST).map(|(s, r, c)| if let Val::Num(x) = b.get(s, r, c) { json!(x) } else { J::Null }).collect::<Vec<_>>()) } };
    let mut series = series; for (j, s) in series.iter_mut().zip(&k.series) { if !s.x.is_empty() || !s.size.is_empty() { j["x"] = own(&s.x); j["z"] = own(&s.size) } }
    json!({ "labels": labels, "series": series, "n": seen.len(), "byrow": k.byrow, "head": k.head, "cut": first.len() >= MOST })
}
/// Every chart on a sheet. One the window already has is not sent again.
pub fn all(b: &Book, s: u32, a: &J) -> J {
    let mut m = serde_json::Map::new(); let Some(sh) = b.sheet(s) else { return J::Object(m) };
    for c in &sh.charts { let d = data(b, &c.kind, &files::charts::opts(c), &c.refs); let mut h = std::collections::hash_map::DefaultHasher::new(); d.to_string().hash(&mut h); let h = format!("{:x}", h.finish()); let id = c.id.to_string(); let new = a["have"][&id].as_str() != Some(&h); m.insert(id, if new { json!({ "h": h, "d": d }) } else { json!({ "h": h }) }); } J::Object(m)
}
/// Colour names SPARKLINE understands, as Google Sheets does.
fn named(x: &str) -> Option<u32> { let x = x.trim().to_lowercase(); if let Some(h) = x.strip_prefix('#') { return u32::from_str_radix(h, 16).ok().filter(|_| h.len() == 6); } Some(match x.as_str() { "red" => 0xd13438, "green" => 0x107c41, "blue" => 0x1f6fc5, "orange" => 0xed7d31, "purple" => 0x7a4cc2, "gray" | "grey" => 0x8a8a8a, "black" => 0x000000, "yellow" => 0xffc000, "pink" => 0xe3008c, "teal" => 0x038387, "brown" => 0x8e562e, _ => return None }) }
/// Cells whose formula is SPARKLINE: [row, column, kind, colour, values, options].
fn formula_sparks(b: &Book, s: u32, areas: &[Rect]) -> Vec<J> {
    let (Some(id), Some(sh)) = (engine::funcs::find("SPARKLINE"), b.sheet(s)) else { return vec![] }; let mut o = vec![];
    let nums = |v: &Val| -> Vec<J> { let one = |v: &Val| match v { Val::Num(x) => json!(x), _ => J::Null }; match v { Val::Ref(q) => b.within(*q).map_or(vec![], |q| (q.r0..=q.r1).flat_map(|r| (q.c0..=q.c1).map(move |c| (r, c))).take(2000).map(|(r, c)| one(&b.get(q.s, r, c))).collect()), Val::Arr(a) => a.v.iter().take(2000).map(one).collect(), v => vec![one(v)] } };
    for q in areas { let Some(k) = b.within(*q) else { continue }; for r in k.r0..=k.r1 { for c in k.c0..=k.c1 {
        let f = sh.form(r, c); if f == 0 { continue; } let mut e = b.form(f); while let engine::ast::Expr::At(x) | engine::ast::Expr::Paren(x) = e { e = x }
        let engine::ast::Expr::Func(i, args) = e else { continue }; if *i != id || args.is_empty() { continue; }
        let data = b.eval_at(&args[0], s, r, c);
        let mut opt = serde_json::Map::new(); if let Some(x) = args.get(1) { if let Val::Arr(a) = b.eval_at(x, s, r, c) { if a.cols >= 2 { for i in 0..a.rows { if let (Ok(k), v) = (engine::eval::text(a.at(i, 0)), a.at(i, 1)) { opt.insert(k.to_lowercase(), match v { Val::Num(n) => json!(n), v => json!(engine::eval::text(v).map(|t| t.to_string()).unwrap_or_default()) }); } } } } }
        let kind = match opt.get("charttype").and_then(|v| v.as_str()).unwrap_or("line").to_lowercase().as_str() { "column" => "col", "bar" => "bar", "winloss" => "win", _ => "line" };
        let col = opt.get("color").or(opt.get("color1")).and_then(|v| v.as_str()).and_then(named).unwrap_or(0x1f6fc5); let neg = opt.get("negcolor").and_then(|v| v.as_str()).and_then(named);
        o.push(json!([r, c, kind, hex(Some(col)), nums(&data), { "neg": hex(neg), "max": opt.get("max").and_then(|v| v.as_f64()), "min": opt.get("min").and_then(|v| v.as_f64()), "color2": opt.get("color2").and_then(|v| v.as_str()).and_then(named).map(|c| format!("#{c:06x}")) }]));
    } } } o
}
pub fn sparks(b: &Book, s: u32, areas: &[Rect]) -> Vec<J> {
    let mut o = formula_sparks(b, s, areas); let sh = b.sheet(s).unwrap(); o.extend(sh.sparks.iter().filter(|(k, _)| areas.iter().any(|q| q.has(s, k.0, k.1))).map(|(k, p)| { let v: Vec<J> = b.within(p.data).map_or(vec![], |q| (q.r0..=q.r1).flat_map(|r| (q.c0..=q.c1).map(move |c| (r, c))).take(2000).map(|(r, c)| match b.get(q.s, r, c) { Val::Num(x) => json!(x), _ => J::Null }).collect()); json!([k.0, k.1, p.kind, hex(Some(p.color)), v]) })); o
}
/// Charts Excel cannot draw itself, for the window to turn into pictures before saving.
pub fn shots(b: &Book) -> J { json!(b.order().iter().flat_map(|s| b.sheet(*s).unwrap().charts.iter().map(move |c| (*s, c))).filter(|(_, c)| files::charts::modern(&c.kind) || files::charts::xml(b, c).is_none()).map(|(s, c)| { let o = files::charts::opts(c); json!({ "s": s, "id": c.id, "kind": c.kind, "w": c.w, "h": c.h, "d": data(b, &c.kind, &o, &c.refs), "opts": o }) }).collect::<Vec<_>>()) }
fn size(a: &J, k: &str, old: f32, least: f32) -> f32 { a[k].as_f64().map_or(old, |x| (x as f32).clamp(least, 2e7)) }
fn known(k: &str) -> Res<String> { if !k.is_empty() && k.len() < 24 && k.chars().all(|c| c.is_ascii_alphanumeric()) { Ok(k.into()) } else { Err("That is not a kind of chart.".into()) } }
pub fn add(b: &mut Book, s: u32, kind: &str, o: &J, refs: Vec<Option<Rect>>, at: [f32; 4]) -> Res<u32> {
    let kind = known(kind)?; let id = b.order().iter().flat_map(|s| b.sheet(*s).unwrap().charts.iter().map(|c| c.id)).max().unwrap_or(0) + 1;
    b.sheet_mut(s).charts.push(Chart { id, kind, opts: if o.is_object() { o.to_string() } else { "{}".into() }, refs, x: at[0].max(0.0), y: at[1].max(0.0), w: at[2].clamp(60.0, 4000.0), h: at[3].clamp(50.0, 4000.0) }); Ok(id)
}
/// `None` when this is not a request about charts.
pub fn change(b: &mut Book, cmd: &str, a: &J, s: u32, extra: &mut J) -> Option<Res<bool>> {
    let mut go = || -> Res<bool> { match cmd {
        "chart_add" => { let r = refs(&a["refs"])?; known(t(a, "kind"))?; b.checkpoint("Insert chart"); let id = add(b, s, t(a, "kind"), &a["opts"], r, [size(a, "x", 40.0, 0.0), size(a, "y", 40.0, 0.0), size(a, "w", 480.0, 60.0), size(a, "h", 288.0, 50.0)])?; *extra = json!({ "id": id }) }
        "chart_set" => { let id = n(a, "id")?; let r = if a["refs"].is_array() { Some(refs(&a["refs"])?) } else { None }; let kind = if a["kind"].is_string() { Some(known(t(a, "kind"))?) } else { None }; if !b.sheet(s).map_or(false, |x| x.charts.iter().any(|c| c.id == id)) { return Err("That chart is no longer there.".into()); }
            b.checkpoint(if kind.is_some() { "Change chart type" } else if r.is_some() { "Chart data" } else if a["opts"].is_object() { "Edit chart" } else if !a["w"].is_null() { "Resize chart" } else { "Move chart" }); let c = b.sheet_mut(s).charts.iter_mut().find(|c| c.id == id).unwrap();
            if let Some(r) = r { c.refs = r } if let Some(k) = kind { c.kind = k } if let Some(p) = a["opts"].as_object() { let mut o = files::charts::opts(c); if let Some(m) = o.as_object_mut() { for (k, v) in p { if v.is_null() { m.remove(k); } else { m.insert(k.clone(), v.clone()); } } } c.opts = o.to_string() }
            (c.x, c.y, c.w, c.h) = (size(a, "x", c.x, 0.0), size(a, "y", c.y, 0.0), size(a, "w", c.w, 60.0).min(4000.0), size(a, "h", c.h, 50.0).min(4000.0)) }
        "chart_front" => { let id = n(a, "id")?; b.checkpoint("Arrange charts"); let v = &mut b.sheet_mut(s).charts; let Some(i) = v.iter().position(|c| c.id == id) else { return Ok(false) }; let c = v.remove(i); if on(a, "back") { v.insert(0, c) } else { v.push(c) } }
        "chart_del" => { let id = n(a, "id")?; b.checkpoint("Delete chart"); b.sheet_mut(s).charts.retain(|c| c.id != id) }
        // One small chart in each cell of `to`, each drawing its own row (or column) of `data`.
        "spark" => { let (to, d) = (rect(s, &a["to"])?, refs(&json!([a["data"]]))?[0].ok_or("missing cells")?); let d = b.within(d).ok_or("Those cells are empty.")?; let n = to.rows() * to.cols(); if n > 100_000 || to.rows() > 1 && to.cols() > 1 { return Err("Choose one row or one column of cells for the sparklines.".into()); }
            let byrow = if n == 1 { None } else if d.rows() == n { Some(true) } else if d.cols() == n { Some(false) } else { return Err(format!("There are {n} cells to fill, but the figures have {} rows and {} columns.", d.rows(), d.cols())); }; b.checkpoint("Sparklines"); let color = crate::color(&a["color"]).unwrap_or(0x0067a2); let kind = known(t(a, "kind"))?;
            for i in 0..n as u32 { let k = if to.cols() > 1 { (to.r0, to.c0 + i) } else { (to.r0 + i, to.c0) }; let data = match byrow { None => d, Some(true) => Rect { r0: d.r0 + i, r1: d.r0 + i, ..d }, Some(false) => Rect { c0: d.c0 + i, c1: d.c0 + i, ..d } }; b.sheet_mut(s).sparks.insert(k, Spark { kind: kind.clone(), data, color }); } }
        "unspark" => { let q = rect(s, &a["q"])?; b.checkpoint("Clear sparklines"); b.sheet_mut(s).sparks.retain(|k, _| !q.has(s, k.0, k.1)) }
        _ => return Err(String::new()) } Ok(true) };
    if cmd.starts_with("chart_") || cmd.ends_with("spark") { Some(go()) } else { None }
}
