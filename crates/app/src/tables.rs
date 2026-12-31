//! Tables (Insert, Table): a block with a heading row that has a name, banded colours, and columns that formulas call by name.
use crate::{n, rect, region, t, Res};
use engine::book::Style;
use engine::store::{Sheet, Table};
use engine::value::{Rect, Val};
use engine::Book;
use serde_json::{json, Value as J};

pub fn json(b: &Book, s: u32) -> J { json!(b.sheet(s).map_or(vec![], |sh| sh.tables.iter().map(|t| json!({ "name": t.name, "q": [t.area.r0, t.area.c0, t.area.r1, t.area.c1], "head": t.head, "totals": t.totals, "style": t.style, "stripes": t.stripes, "cols": t.cols })).collect())) }
/// The heading colour and the band colour of a look. Excel's looks are numbered; the number picks the colour.
fn colours(style: &str) -> Option<(u32, u32)> {
    if style.is_empty() || style.eq_ignore_ascii_case("none") { return None; } let d: String = style.chars().rev().take_while(char::is_ascii_digit).collect(); let n: usize = d.chars().rev().collect::<String>().parse().unwrap_or(2);
    Some([(0x404040, 0xD9D9D9), (0x4472C4, 0xD9E1F2), (0xED7D31, 0xFCE4D6), (0x7B7B7B, 0xEDEDED), (0xBF9000, 0xFFF2CC), (0x5B9BD5, 0xDDEBF7), (0x70AD47, 0xE2EFDA)][(n.max(1) - 1) % 7])
}
/// What a table gives a cell that has no colour of its own.
pub fn paint(sh: &Sheet, s: u32, r: u32, c: u32, sty: &Style) -> Option<J> {
    let t = sh.tables.iter().find(|t| t.area.has(s, r, c))?; let (h, band) = colours(&t.style)?; let mut o = serde_json::Map::new();
    if t.head && r == t.area.r0 { if sty.fill.is_none() { o.insert("fill".into(), json!(format!("#{h:06x}"))); if sty.color.is_none() { o.insert("color".into(), json!("#ffffff")); } } o.insert("b".into(), json!(true)); }
    else if t.totals && r == t.area.r1 { o.insert("b".into(), json!(true)); }
    else if t.stripes && (r - t.area.r0 - t.head as u32) % 2 == 0 && sty.fill.is_none() { o.insert("fill".into(), json!(format!("#{band:06x}"))); }
    (!o.is_empty()).then(|| J::Object(o))
}
fn named(b: &Book, n: &str, but: Option<&str>) -> Res<()> {
    let ok = n.chars().next().map_or(false, |c| c.is_alphabetic() || c == '_') && n.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.')) && engine::parse_a1(n).is_none() && n.len() < 256 && !matches!(n.to_lowercase().as_str(), "r" | "c" | "true" | "false");
    if !ok { return Err("A table's name starts with a letter, has no spaces, and does not look like a cell address.".into()); }
    if but.map_or(true, |x| !x.eq_ignore_ascii_case(n)) && (b.table(n).is_some() || b.st.names.contains_key(&n.to_lowercase())) { return Err(format!("There is already something called {n}. Choose another name.")); } Ok(())
}
fn find(b: &Book, a: &J, s: u32) -> Res<usize> { let (r, c) = (n(a, "r")?, n(a, "c")?); b.sheet(s).unwrap().tables.iter().position(|t| t.area.has(s, r, c)).ok_or("There is no table at this cell.".to_string()) }

pub fn change(b: &mut Book, cmd: &str, a: &J, s: u32) -> Option<Res<bool>> {
    match cmd {
        "table_new" => Some((|| {
            let q = rect(s, &a["q"])?; let mut k = if q.is_cell() { region(b, s, q.r0, q.c0) } else { b.within(q).map_or(q, |w| Rect { r1: w.r1.max(q.r0), c1: w.c1.max(q.c0), ..q }) };
            let sh = b.sheet(s).unwrap(); if sh.tables.iter().any(|t| t.area.meet(&k).is_some()) { return Err("Part of that is already a table. A table cannot overlap another.".into()); } if sh.merges.iter().any(|m| m.meet(&k).is_some()) { return Err("Not while cells there are merged: unmerge them first.".into()); }
            let texty = |r: u32| (k.c0..=k.c1).all(|c| matches!(b.get(s, r, c), Val::Str(_) | Val::Empty)) && (k.c0..=k.c1).any(|c| matches!(b.get(s, r, c), Val::Str(_)));
            let head = a["head"].as_bool().unwrap_or_else(|| texty(k.r0)); if head && k.rows() == 1 { if k.r1 + 1 >= engine::value::MAX_ROW { return Err("There is no room for a row under the headings.".into()); } k.r1 += 1 }
            let name = match a["name"].as_str().map(str::trim).filter(|x| !x.is_empty()) { Some(x) => { named(b, x, None)?; x.to_string() } None => b.free_table_name() }; let style = if t(a, "style").is_empty() { "TableStyleMedium2".to_string() } else { t(a, "style").to_string() };
            b.checkpoint("Create table"); let sh = b.sheet_mut(s); sh.tables.push(Table { name: name.clone(), area: k, head, totals: false, style, stripes: true, cols: vec![] }); if head && sh.filter.is_none() { sh.filter = Some(k) } b.tables_changed(); Ok(true)
        })()),
        "table_set" => Some((|| {
            let i = find(b, a, s)?; let old = b.sheet(s).unwrap().tables[i].name.clone(); let new = a["name"].as_str().map(str::trim).filter(|x| !x.is_empty() && *x != old).map(str::to_string); if let Some(x) = &new { named(b, x, Some(&old))? }
            b.checkpoint("Table"); if let Some(x) = &new { b.rename_table(&old, x); } let tb = &mut b.sheet_mut(s).tables[i]; if let Some(x) = new { tb.name = x } if let Some(x) = a["style"].as_str() { tb.style = x.to_string() } if let Some(x) = a["stripes"].as_bool() { tb.stripes = x } b.tables_changed(); Ok(true)
        })()),
        // Back to ordinary cells: the colours go, and formulas that called the table's columns by name get plain references.
        "table_off" => Some((|| { let i = find(b, a, s)?; b.checkpoint("Convert to range"); b.untable(s, i); Ok(true) })()),
        _ => None,
    }
}
/// After any change: a table grows to take in what is typed right under it or beside it, and its column names follow its heading cells.
pub fn after(b: &mut Book, cmd: &str, a: &J, s: u32) {
    if !b.order().iter().any(|i| !b.sheet(*i).unwrap().tables.is_empty()) { return; } let mut grew = false;
    if cmd == "enter" { for x in a["cells"].as_array().map(|v| v.as_slice()).unwrap_or(&[]) {
        let (Some(r), Some(c), Some(txt)) = (x[0].as_u64().map(|v| v as u32), x[1].as_u64().map(|v| v as u32), x[2].as_str()) else { continue }; if txt.is_empty() || txt.starts_with('=') || b.table_at(s, r, c).is_some() { continue; }
        let sh = b.sheet(s).unwrap(); let down = sh.tables.iter().position(|t| !t.totals && r == t.area.r1 + 1 && c >= t.area.c0 && c <= t.area.c1); let across = sh.tables.iter().position(|t| c == t.area.c1 + 1 && r >= t.area.r0 && r <= t.area.r1);
        let Some((i, new)) = down.map(|i| (i, Rect { r1: r, ..sh.tables[i].area })).or(across.map(|i| (i, Rect { c1: c, ..sh.tables[i].area }))) else { continue };
        if sh.tables.iter().enumerate().any(|(j, t)| j != i && t.area.meet(&new).is_some()) || sh.merges.iter().any(|m| m.meet(&new).is_some()) { continue; }
        let old = sh.tables[i].area; let sh = b.sheet_mut(s); sh.tables[i].area = new; if sh.filter == Some(old) { sh.filter = Some(new) } grew = true } }
    let before: Vec<(String, Vec<String>)> = b.order().iter().flat_map(|i| b.sheet(*i).unwrap().tables.iter().map(|t| (t.name.clone(), t.cols.clone()))).collect();
    let mut changed = b.sync_tables() || grew;
    for (name, old) in before { let Some(new) = b.table(&name).map(|x| x.1.cols.clone()) else { continue }; if new.len() != old.len() { continue; } for (o, n) in old.iter().zip(&new) { if o != n && !o.is_empty() && !new.iter().any(|x| x.eq_ignore_ascii_case(o)) { b.rename_col(&name, o, n); changed = true } } }
    if changed { b.tables_changed() }
}
