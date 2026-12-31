//! Page setup and grouping: how a sheet goes on paper, and its rows and columns gathered into groups that open and close.
use crate::Res;
use engine::store::*;
use engine::*;
use serde_json::{json, Value as J};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub fn page_json(p: &Page) -> J {
    let q = |q: &Option<Rect>| q.map(|q| json!([q.r0, q.c0, q.r1, q.c1]));
    json!({ "paper": p.paper, "wide": p.wide, "margins": p.margins, "scale": p.scale, "fit": p.fit.map(|f| json!([f.0, f.1])), "area": q(&p.area), "rows": p.title_rows.map(|t| json!([t.0, t.1])), "cols": p.title_cols.map(|t| json!([t.0, t.1])),
        "brows": p.breaks_rows, "bcols": p.breaks_cols, "grid": p.grid, "heads": p.heads, "centre_h": p.centre_h, "centre_v": p.centre_v, "across": p.across_first, "header": p.header, "footer": p.footer, "first": p.first })
}
/// Changes only the settings named in `v`; a null clears one.
pub fn page_set(p: &mut Page, s: u32, v: &J) -> Res<()> {
    let o = v.as_object().ok_or("missing settings")?; let pair = |x: &J| -> Option<(u32, u32)> { Some((x[0].as_u64()? as u32, x[1].as_u64()? as u32)) }; let lim = |x: u32, m: u32| x.min(m - 1);
    for (k, x) in o { match k.as_str() {
        "paper" => p.paper = x.as_u64().unwrap_or(0) as u16, "wide" => p.wide = x.as_bool().unwrap_or(false),
        "margins" => { let a = x.as_array().ok_or("margins")?; if a.len() != 6 { return Err("Six margins are needed.".into()) } for (i, m) in a.iter().enumerate() { let m = m.as_f64().ok_or("margin")?; if !(0.0..=10.0).contains(&m) { return Err("A margin must be between 0 and 10 inches.".into()) } p.margins[i] = m } }
        "scale" => { let n = x.as_u64().unwrap_or(100); if !(10..=400).contains(&n) { return Err("The scale must be between 10% and 400%.".into()) } p.scale = n as u16; p.fit = None }
        "fit" => p.fit = pair(x).map(|(a, b)| (a.min(999) as u16, b.min(999) as u16)),
        "area" => p.area = x.as_array().and_then(|a| Some(Rect::new(s, lim(a.first()?.as_u64()? as u32, MAX_ROW), lim(a.get(1)?.as_u64()? as u32, MAX_COL), lim(a.get(2)?.as_u64()? as u32, MAX_ROW), lim(a.get(3)?.as_u64()? as u32, MAX_COL)))),
        "rows" => p.title_rows = pair(x).map(|(a, b)| (lim(a.min(b), MAX_ROW), lim(a.max(b), MAX_ROW))), "cols" => p.title_cols = pair(x).map(|(a, b)| (lim(a.min(b), MAX_COL), lim(a.max(b), MAX_COL))),
        "brows" | "bcols" => { let mut v: Vec<u32> = x.as_array().into_iter().flatten().filter_map(|n| n.as_u64()).map(|n| n as u32).filter(|n| *n > 0).collect(); v.sort_unstable(); v.dedup(); if k == "brows" { p.breaks_rows = v } else { p.breaks_cols = v } }
        "grid" => p.grid = x.as_bool().unwrap_or(false), "heads" => p.heads = x.as_bool().unwrap_or(false), "centre_h" => p.centre_h = x.as_bool().unwrap_or(false), "centre_v" => p.centre_v = x.as_bool().unwrap_or(false), "across" => p.across_first = x.as_bool().unwrap_or(false),
        "header" => p.header = x.as_str().unwrap_or("").chars().take(255).collect(), "footer" => p.footer = x.as_str().unwrap_or("").chars().take(255).collect(), "first" => p.first = x.as_u64().map(|n| n.clamp(1, 9999) as u32),
        _ => return Err(format!("There is no page setting called {k}.")) } }
    Ok(())
}
/// Runs of rows (or columns) at one level: [first, last, level].
pub fn levels_json(m: &BTreeMap<u32, u8>) -> Vec<[u32; 3]> { let mut o: Vec<[u32; 3]> = vec![]; for (i, l) in m { match o.last_mut() { Some(x) if x[1] + 1 == *i && x[2] == *l as u32 => x[1] = *i, _ => o.push([*i, *i, *l as u32]) } } o }

/// The rows (or columns) of the group whose total is at `at`: the run next to it that sits one level deeper.
fn detail(m: &BTreeMap<u32, u8>, at: u32, before: bool) -> Option<(u32, u32, u8)> {
    let base = m.get(&at).copied().unwrap_or(0); let deeper = |i: u32| m.get(&i).map_or(false, |l| *l > base);
    if before { let a = at + 1; if !deeper(a) { return None } let mut z = a; while deeper(z + 1) { z += 1 } Some((a, z, base)) } else { let z = at.checked_sub(1)?; if !deeper(z) { return None } let mut a = z; while a > 0 && deeper(a - 1) { a -= 1 } Some((a, z, base)) }
}
pub fn change(b: &mut Book, cmd: &str, a: &J, s: u32) -> Option<Res<bool>> {
    if cmd == "subtotal" || cmd == "unsubtotal" { return Some(subtotal(b, a, s, cmd == "subtotal").map(|_| true)) }
    if !matches!(cmd, "page" | "group" | "ungroup" | "unoutline" | "outline_level" | "fold" | "summary_where") { return None }
    Some(act(b, cmd, a, s).map(|_| true))
}
const FN: [(u32, &str); 11] = [(9, "Total"), (3, "Count"), (1, "Average"), (4, "Max"), (5, "Min"), (6, "Product"), (2, "Count"), (7, "StdDev"), (8, "StdDevp"), (10, "Var"), (11, "Varp")];
/// Data, Subtotal: a total row under each run of the same value in one column, a grand total at the end, and the rows grouped.
/// Totals already made this way are taken out first, so asking again replaces them.
fn subtotal(b: &mut Book, a: &J, s: u32, add: bool) -> Res<()> {
    let q = crate::rect(s, &a["q"])?; let q = b.within(q).ok_or("There is no table there.")?; if q.r1 <= q.r0 { return Err("Select a table with a heading row and at least one row under it.".into()) }
    let by = a["by"].as_u64().map(|x| x as u32).unwrap_or(q.c0); let f = a["fn"].as_u64().unwrap_or(9) as u32; let word = FN.iter().find(|x| x.0 == f).ok_or("That is not a total Excel knows.")?.1;
    let cols: Vec<u32> = a["cols"].as_array().map(|v| v.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).filter(|c| *c >= q.c0 && *c <= q.c1).collect()).unwrap_or_default(); if add && cols.is_empty() { return Err("Tick at least one column to total.".into()) } if by < q.c0 || by > q.c1 { return Err("The column to group by must be in the table.".into()) }
    b.group(if add { "Subtotals" } else { "Remove subtotals" }, |b| {
        // Take out the totals made before: rows whose label ends in a total's word and that hold a SUBTOTAL.
        let mut end = q.r1; let mut r = end; while r > q.r0 { let t = crate::shown(b, s, r, by); let made = FN.iter().any(|x| t.ends_with(&format!(" {}", x.1))) && (q.c0..=q.c1).any(|c| b.is_subtotal(s, r, c)); if made { b.splice(s, true, r, -1)?; end -= 1 } r -= 1 }
        { let sh = b.sheet_mut(s); let lv = Arc::make_mut(&mut sh.levels_rows); for r in q.r0..=q.r1 { lv.remove(&r); } let h = Arc::make_mut(&mut sh.hidden_rows); for r in q.r0..=q.r1 { h.remove(&r); } sh.shut_rows = Default::default() }
        if !add { return Ok(()) }
        let mut runs: Vec<(u32, u32, String)> = vec![]; for r in q.r0 + 1..=end { let t = crate::shown(b, s, r, by); match runs.last_mut() { Some(x) if x.2 == t => x.1 = r, _ => runs.push((r, r, t)) } }
        if runs.len() > 2000 { return Err("That makes more than 2,000 totals. Sort the table, or group by a column with fewer values.".into()) }
        for (_, z, _) in runs.iter().rev() { b.splice(s, true, z + 1, 1)?; } let grand = end + runs.len() as u32 + 1; b.splice(s, true, grand, 1)?;
        let mut cells = vec![]; let col = |c: u32| col_name(c); let mut lv = BTreeMap::new(); let mut bold = vec![];
        for (i, (a0, z, t)) in runs.iter().enumerate() { let (a0, z) = (a0 + i as u32, z + i as u32); for r in a0..=z { lv.insert(r, 2u8); } let tot = z + 1; lv.insert(tot, 1); bold.push(tot); cells.push((tot, by, format!("{t} {word}")));
            for c in &cols { cells.push((tot, *c, format!("=SUBTOTAL({f},{}{}:{}{})", col(*c), a0 + 1, col(*c), z + 1))); } }
        cells.push((grand, by, format!("Grand {word}"))); for c in &cols { cells.push((grand, *c, format!("=SUBTOTAL({f},{}{}:{}{})", col(*c), q.r0 + 2, col(*c), grand))); } bold.push(grand);
        b.enter_many(s, &cells, "Subtotals")?; for r in bold { for c in std::iter::once(by).chain(cols.iter().copied()) { b.restyle(s, r, c, |x| x.bold = true) } }
        let sh = b.sheet_mut(s); sh.sum_above = false; let m = Arc::make_mut(&mut sh.levels_rows); m.extend(lv); Ok(())
    })
}
/// Which totals are closed: those whose group is wholly hidden.
fn reshut(sh: &mut Sheet, rows: bool) {
    let (m, h, before) = if rows { (&sh.levels_rows, &sh.hidden_rows, sh.sum_above) } else { (&sh.levels_cols, &sh.hidden_cols, sh.sum_left) };
    let mut t: Vec<u32> = m.keys().flat_map(|i| [i.saturating_sub(1), *i, i + 1]).collect(); t.sort_unstable(); t.dedup();
    let shut: BTreeSet<u32> = t.into_iter().filter(|i| detail(m, *i, before).map_or(false, |(a, z, _)| (a..=z).all(|k| h.contains(&k)))).collect();
    if rows { sh.shut_rows = Arc::new(shut) } else { sh.shut_cols = Arc::new(shut) }
}
fn act(b: &mut Book, cmd: &str, a: &J, s: u32) -> Res<()> {
    let n = |k: &str| a[k].as_u64().map(|x| x as u32).ok_or(format!("missing {k}")); let rows = a["rows"].as_bool().unwrap_or(true);
    let lv = |sh: &Sheet| if rows { sh.levels_rows.clone() } else { sh.levels_cols.clone() };
    match cmd {
        "page" => { b.checkpoint("Page setup"); page_set(&mut b.sheet_mut(s).page, s, &a["set"])?; }
        // Group adds a level to each row in the run; ungroup takes one away. Seven levels at most, as in Excel.
        "group" | "ungroup" => { let (x, y) = (n("from")?, n("to")?); let (from, to) = (x.min(y), x.max(y)); let up = cmd == "group"; if to - from > 2_000_000 { return Err("That is too many to group at once.".into()) }
            let m = lv(b.sheet(s).unwrap()); if up && (from..=to).any(|i| m.get(&i).copied().unwrap_or(0) >= 7) { return Err("Groups can go seven deep at most.".into()) } if !up && (from..=to).all(|i| !m.contains_key(&i)) { return Err(format!("Those {} aren't in a group.", if rows { "rows" } else { "columns" })) }
            b.checkpoint(if up { "Group" } else { "Ungroup" }); let sh = b.sheet_mut(s); let mut m = (*m).clone();
            for i in from..=to { let l = m.get(&i).copied().unwrap_or(0); let l = if up { l + 1 } else { l.saturating_sub(1) }; if l == 0 { m.remove(&i); } else { m.insert(i, l); } }
            // Rows taken out of every group can no longer be opened, so they are shown.
            if !up { let h = if rows { Arc::make_mut(&mut sh.hidden_rows) } else { Arc::make_mut(&mut sh.hidden_cols) }; for i in from..=to { if !m.contains_key(&i) { h.remove(&i); } } }
            if rows { sh.levels_rows = Arc::new(m) } else { sh.levels_cols = Arc::new(m) } reshut(sh, rows) }
        "unoutline" => { b.checkpoint("Clear outline"); let sh = b.sheet_mut(s); if rows { sh.levels_rows = Default::default(); sh.shut_rows = Default::default() } else { sh.levels_cols = Default::default(); sh.shut_cols = Default::default() } }
        // The level buttons: levels 1 to `level` show, deeper ones hide.
        "outline_level" => { let k = n("level")? as u8; b.checkpoint("Show outline level"); let sh = b.sheet_mut(s); let m = lv(sh); let h = if rows { Arc::make_mut(&mut sh.hidden_rows) } else { Arc::make_mut(&mut sh.hidden_cols) }; for (i, l) in m.iter() { if *l >= k { h.insert(*i); } else { h.remove(i); } } reshut(sh, rows) }
        // Open or close the group whose total is at `at`. Opening leaves closed groups inside it closed.
        "fold" => { let at = n("at")?; let open = a["open"].as_bool().unwrap_or(false); let sh = b.sheet(s).unwrap(); let before = if rows { sh.sum_above } else { sh.sum_left }; let m = lv(sh);
            let (x, z, _) = detail(&m, at, before).ok_or("There is no group there.")?; b.checkpoint(if open { "Show detail" } else { "Hide detail" }); let sh = b.sheet_mut(s);
            let mut shut = (*if rows { sh.shut_rows.clone() } else { sh.shut_cols.clone() }).clone(); let h = if rows { Arc::make_mut(&mut sh.hidden_rows) } else { Arc::make_mut(&mut sh.hidden_cols) };
            if open { shut.remove(&at); for i in x..=z { h.remove(&i); } for t in shut.iter().filter(|t| **t >= x.saturating_sub(1) && **t <= z + 1 && **t != at) { if let Some((p, q, _)) = detail(&m, *t, before) { if p >= x && q <= z { for i in p..=q { h.insert(i); } } } } }
            else { shut.insert(at); for i in x..=z { h.insert(i); } }
            if rows { sh.shut_rows = Arc::new(shut) } else { sh.shut_cols = Arc::new(shut) } }
        "summary_where" => { b.checkpoint("Group settings"); let sh = b.sheet_mut(s); sh.sum_above = a["above"].as_bool().unwrap_or(false); sh.sum_left = a["left"].as_bool().unwrap_or(false); reshut(sh, true); reshut(sh, false) }
        _ => {}
    }
    Ok(())
}
