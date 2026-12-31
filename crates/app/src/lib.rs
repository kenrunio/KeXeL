#![recursion_limit = "512"]
//! What the window can ask for. Every request is a name and some JSON, and so is every answer,
//! so the same code serves the desktop window and the test page in a browser.
pub mod ai;
pub mod charts;
mod look;
pub mod prefs;
pub mod setup;
pub mod filters;
pub mod talk;
pub mod history;
pub mod choices;
pub mod web;
pub mod protect;
pub mod spell;
pub mod tables;
pub mod update;
use engine::book::{Clip, CondRule, Style};
use engine::store::*;
use engine::*;
use serde_json::{json, Value as J};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// A lock that stays usable after a fault in whoever held it: `handle` has already put things right.
pub trait Held<T> { fn get(&self) -> std::sync::MutexGuard<'_, T>; }
impl<T> Held<T> for Mutex<T> { fn get(&self) -> std::sync::MutexGuard<'_, T> { self.lock().unwrap_or_else(|e| e.into_inner()) } }
pub type Res<T> = Result<T, String>;
pub struct Doc {
    pub book: Book, pub path: Option<PathBuf>, pub rev: u64, pub saved: u64, pub lost: Vec<String>, pub frozen: usize, stamp: Option<std::time::SystemTime>, told: Vec<String>,
    clip: Option<(Clip, String)>, pub born: u64, pub kept: (u64, u64), /** Whether the web functions may fetch: not until asked, for a workbook from a file. */ pub web_ok: bool, pub rules: HashMap<(u32, usize), (u64, look::Ready)>,
}
pub struct App { pub doc: Mutex<Doc>, pub ai: Mutex<ai::Ai>, card: std::sync::OnceLock<(Option<Arc<dyn engine::accel::Accel>>, String)>,
    /// A file named when the program starts. It is opened by the window's first request, so the window shows at once and Esc can stop its calculation.
    later: Mutex<Option<PathBuf>> }

impl App {
    pub fn new(open: Option<PathBuf>) -> Arc<App> {
        set_region();
        let p = prefs::all(); let mut book = Book::new(); if let (Some(f), Some(z)) = (p["font"].as_str(), p["size"].as_f64()) { book.normal(f, (z * 10.0) as u32) } let doc = Doc { book, path: None, rev: 1, saved: 1, lost: vec![], frozen: 0, stamp: None, told: vec![], clip: None, born: history::fresh(), kept: (0, 0), rules: HashMap::new(), web_ok: true };
        let a = Arc::new(App { doc: Mutex::new(doc), ai: Mutex::new(ai::Ai::load()), card: Default::default(), later: Mutex::new(open) });
        // Waking the graphics card can take a second or more, so the window does not wait for it.
        let b = a.clone(); std::thread::spawn(move || {
            let (card, card_note) = match std::panic::catch_unwind(gpu::Card::find) { Ok(Ok(c)) => { let c: Arc<dyn engine::accel::Accel> = Arc::new(c); let n = c.name(); (Some(c), n) } Ok(Err(e)) => (None, e), Err(_) => (None, "The graphics card could not be started".into()) };
            let mut d = b.doc.get(); d.book.accel = card.clone().filter(|_| prefs::card()); let _ = b.card.set((card, card_note));
        });
        a
    }
    fn open(&self, p: &Path) -> Res<()> {
        let data = std::fs::read(p).map_err(|e| format!("{} could not be opened: {e}", p.display()))?; let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        // A file opened as the program starts may come before the card has woken; it is worth a few seconds' wait.
        let t = std::time::Instant::now(); while self.card.get().is_none() && t.elapsed().as_secs() < 10 { std::thread::sleep(std::time::Duration::from_millis(50)) }
        let card = self.card.get().and_then(|c| c.0.clone()).filter(|_| prefs::card());
        let o = if matches!(ext.as_str(), "csv" | "txt" | "tsv") { files::open_csv(&data, &p.file_stem().unwrap_or_default().to_string_lossy())? } else { files::with_card(card.clone(), || files::open_xlsx(&data))? };
        let mut d = self.doc.get(); let rev = d.rev + 1; let born = d.born; let mut book = o.book; book.accel = card;
        *d = Doc { book, path: Some(p.into()), rev, saved: rev, lost: o.lost, frozen: o.frozen, stamp: std::fs::metadata(p).and_then(|m| m.modified()).ok(), told: vec![], clip: None, born, kept: (0, 0), rules: HashMap::new(), web_ok: false };
        // A kept copy opens as a workbook of its own, not saved anywhere yet.
        if !p.starts_with(history::base()) { prefs::recent(p) }
        if p.starts_with(history::base()) { d.path = None; d.stamp = None; d.saved = rev - 1; d.born = p.file_stem().and_then(|x| x.to_str()?.parse().ok()).unwrap_or(born) } Ok(())
    }
}
#[cfg(windows)]
fn set_region() {
    let Ok(k) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey("Control Panel\\International") else { return }; let g = |n: &str| k.get_value::<String, _>(n).unwrap_or_default();
    let mut l = numfmt::locale(); let d = g("sShortDate").to_lowercase(); if !d.is_empty() { l.day_first = d.find('d').unwrap_or(9) < d.find('m').unwrap_or(0) } let c = g("sCurrency"); if !c.is_empty() { l.currency = c } let (a, p) = (g("s1159"), g("s2359")); if !a.is_empty() && !p.is_empty() { l.am = a; l.pm = p } numfmt::set_locale(l);
    #[repr(C)] #[derive(Default)] struct T([u16; 8]); extern "system" { fn GetLocalTime(t: *mut T); fn GetSystemTime(t: *mut T); }
    let (mut a, mut b) = (T::default(), T::default()); unsafe { GetSystemTime(&mut b); GetLocalTime(&mut a) } let f = |t: &T| numfmt::serial(t.0[0] as i32, t.0[1] as i32, t.0[3] as i32) * 86400.0 + t.0[4] as f64 * 3600.0 + t.0[5] as f64 * 60.0; numfmt::set_utc_offset(((f(&a) - f(&b)) / 900.0).round() as i64 * 900);
}
#[cfg(not(windows))] fn set_region() {}

fn n(a: &J, k: &str) -> Res<u32> { a[k].as_u64().map(|x| x as u32).ok_or(format!("missing {k}")) }
fn t<'a>(a: &'a J, k: &str) -> &'a str { a[k].as_str().unwrap_or("") }
fn on(a: &J, k: &str) -> bool { a[k].as_bool().unwrap_or(false) }
pub fn rect(s: u32, v: &J) -> Res<Rect> { let g = |i: usize| v[i].as_u64().map(|x| x as u32).ok_or("missing range".to_string()); let q = Rect::new(s, g(0)?, g(1)?, g(2)?, g(3)?); if q.r1 >= MAX_ROW || q.c1 >= MAX_COL { return Err("That is past the edge of the sheet.".into()); } Ok(q) }
fn rects(s: u32, v: &J) -> Res<Vec<Rect>> { v.as_array().ok_or("missing ranges")?.iter().map(|x| rect(s, x)).collect() }
fn out(q: &Rect) -> J { json!([q.r0, q.c0, q.r1, q.c1]) }
/// The first sheet that has a tab.
fn first(b: &Book) -> u32 { *b.order().iter().find(|i| !b.sheet(**i).unwrap().hidden).unwrap_or(&b.order()[0]) }
/// Excel's Go To Special: the cells of one kind inside the areas, as few rectangles as cover them.
fn special(b: &Book, s: u32, all: &[Rect], what: &str) -> Res<J> {
    let sh = b.sheet(s).unwrap(); let (ur, uc) = b.used(s); let mut v: Vec<[u32; 4]> = vec![]; let mut more = false;
    if what == "last" { return Ok(json!({ "areas": [[ur.max(1) - 1, uc.max(1) - 1, ur.max(1) - 1, uc.max(1) - 1]] })); }
    if what == "visible" {
        for q in all { let runs = |a: u32, z: u32, hid: &std::collections::BTreeSet<u32>| { let mut o = vec![]; let mut at = a; for h in hid.range(a..=z) { if *h > at { o.push((at, *h - 1)) } at = *h + 1 } if at <= z { o.push((at, z)) } o };
            for (r0, r1) in runs(q.r0, q.r1, &sh.hidden_rows) { for (c0, c1) in runs(q.c0, q.c1, &sh.hidden_cols) { if v.len() >= 2000 { more = true } else { v.push([r0, c0, r1, c1]) } } } }
        return Ok(json!({ "areas": v, "more": more }));
    }
    let is = |r: u32, c: u32| -> bool { let f = sh.form(r, c); match what {
        "blanks" => f == 0 && matches!(b.get(s, r, c), Val::Empty), "constants" => f == 0 && !matches!(b.get(s, r, c), Val::Empty), "formulas" => f != 0, "errors" => matches!(b.get(s, r, c), Val::Err(_)),
        "notes" => sh.notes.contains_key(&(r, c)) || sh.threads.contains_key(&(r, c)), "choices" => choices::at(b, s, r, c).is_some(), "rules" => sh.rules.iter().any(|x| x.area.has(s, r, c)), _ => false } };
    if !matches!(what, "blanks" | "constants" | "formulas" | "errors" | "notes" | "choices" | "rules") { return Err("There is no such kind of cell.".into()); }
    'all: for q in all { let Some(q) = b.within(*q) else { continue }; let mut before: HashMap<(u32, u32), usize> = HashMap::new();
        for c in q.c0..=q.c1 { let mut now = HashMap::new(); let mut r = q.r0; while r <= q.r1 { if !is(r, c) { r += 1; continue; } let a = r; while r <= q.r1 && is(r, c) { r += 1 }
            match before.get(&(a, r - 1)) { Some(i) => { v[*i][3] = c; now.insert((a, r - 1), *i); } None => { if v.len() >= 2000 { more = true; break 'all; } now.insert((a, r - 1), v.len()); v.push([a, c, r - 1, c]) } } } before = now } }
    Ok(json!({ "areas": v, "more": more }))
}
fn runs(v: &BTreeSet<u32>) -> Vec<[u32; 2]> { let mut o: Vec<[u32; 2]> = vec![]; for x in v { match o.last_mut() { Some(l) if l[0] + l[1] == *x => l[1] += 1, _ => o.push([*x, 1]) } } o }
pub fn plain(x: String) -> String { match x.split_once('\u{1}') { Some((a, b)) => format!("{a}{}", b.chars().skip(1).collect::<String>()), None => x } }
pub(crate) fn shown(b: &Book, s: u32, r: u32, c: u32) -> String { plain(b.shown(s, r, c).0.unwrap_or_else(|| "########".into())) }

/// Everything the window needs besides the cells.
fn state(app: &App, d: &Doc, s: u32) -> J {
    let b = &d.book; let s = if b.sheet(s).is_some() { s } else { first(b) }; let sh = b.sheet(s).unwrap(); let (ur, uc) = b.used(s);
    let mut names: Vec<J> = b.st.names.values().map(|x| json!([x.name, x.text])).collect(); names.sort_by_key(|x| x[0].as_str().unwrap_or("").to_lowercase());
    json!({ "rev": d.rev, "dirty": d.rev != d.saved, "path": d.path.as_ref().map(|p| p.display().to_string()), "file": d.path.as_ref().and_then(|p| p.file_name()).map(|x| x.to_string_lossy().to_string()).unwrap_or("Book1".into()),
        "undo": b.undo.last().map(|x| &x.label), "redo": b.redo.last().map(|x| &x.label), "manual": b.manual, "circular": b.last.circular, "ms": b.last.ms, "calculated": b.last.cells, "on_card": b.last.gpu_cells, "unfinished": b.st.unfinished, "card_off": !prefs::card(), "card": app.card.get().map_or(false, |c| c.0.is_some()), "card_note": app.card.get().map_or("Looking for a graphics card", |c| &c.1), "lost": d.lost, "frozen": d.frozen,
        "sheets": b.order().iter().map(|i| { let x = b.sheet(*i).unwrap(); json!([i, x.name, x.hidden, x.tab]) }).collect::<Vec<_>>(), "names": names,
        "sheet": { "id": s, "used": [ur, uc], "widths": sh.widths.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(), "heights": sh.heights.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(), "hr": runs(&sh.hidden_rows), "hc": runs(&sh.hidden_cols),
            "merges": sh.merges.iter().map(out).collect::<Vec<_>>(), "locks": protect::json(b, s), "hints": choices::hints(b, s), "tables": tables::json(b, s), "freeze": [sh.freeze.0, sh.freeze.1], "grid": !sh.gridlines_off, "rtl": sh.rtl, "talk": talk::spots(b, s), "page": setup::page_json(&sh.page), "lr": setup::levels_json(&sh.levels_rows), "lc": setup::levels_json(&sh.levels_cols), "above": sh.sum_above, "left": sh.sum_left, "shut_r": sh.shut_rows.iter().collect::<Vec<_>>(), "shut_c": sh.shut_cols.iter().collect::<Vec<_>>(), "filter": sh.filter.as_ref().map(out), "picked": sh.picks.iter().map(|p| p.0).chain(sh.conds.iter().map(|p| p.0)).collect::<Vec<_>>(), "conds": sh.conds.iter().map(|(c, k)| json!([c, filters::to_json(k)])).collect::<Vec<_>>(), "rules": sh.rules.iter().map(|r| json!({"area": out(&r.area), "kind": r.kind, "a": r.a, "b": r.b})).collect::<Vec<_>>(), "spills": sh.spills.iter().map(out).collect::<Vec<_>>(), "charts": charts::list(sh) } })
}
fn hex(c: Option<u32>) -> J { c.map_or(J::Null, |c| json!(format!("#{c:06x}"))) }
fn style(x: &Style) -> J { json!({ "font": x.font, "size": x.size as f64 / 10.0, "b": x.bold, "i": x.italic, "u": x.underline, "k": x.strike, "color": hex(x.color), "fill": hex(x.fill), "h": x.h, "v": x.v, "wrap": x.wrap, "indent": x.indent, "rot": x.turn, "fmt": x.fmt, "border": x.border.iter().map(|(k, c)| json!([k, format!("#{c:06x}")])).collect::<Vec<_>>() }) }
fn color(v: &J) -> Option<u32> { v.as_str().and_then(|x| u32::from_str_radix(x.trim_start_matches('#'), 16).ok()) }

fn view(app: &App, d: &mut Doc, a: &J) -> Res<J> {
    let s = n(a, "s")?; let mut cells = vec![]; let mut used: BTreeSet<u32> = BTreeSet::new(); if d.book.sheet(s).is_none() { return Err("That sheet is gone.".into()); }
    let areas = rects(s, &a["areas"])?; look::prepare(d, s); let b = &d.book; let sh = b.sheet(s).unwrap(); let has_ai = b.has_ai(); let ai = app.ai.get(); let formulas = on(a, "formulas");
    let mut lists = vec![]; let live: Vec<(usize, &CondRule)> = sh.rules.iter().enumerate().filter(|(_, r)| areas.iter().any(|q| q.meet(&r.area).is_some())).collect();
    for q in &areas { if q.rows() * q.cols() > 60_000 { return Err("too large a view".into()); } for r in q.r0..=q.r1 { for c in q.c0..=q.c1 {
        let (k, v) = sh.raw(r, c); let st = sh.style(r, c); let f = sh.form(r, c); let mut flag = 0u32; let mut note = None;
        if has_ai && f != 0 { if let Some((p, known)) = engine::ai::question(b, s, r, c) { flag |= if known { 4 } else { 8 }; if ai.asking.contains(&p) || ai.queue.contains(&(s, r, c)) { flag |= 16 } if let Some(e) = ai.failed.get(&p) { flag |= 32; note = Some(e.clone()) } } }
        let mut paint = look::paint(b, d, s, r, c, &live); if !sh.tables.is_empty() { if let Some(J::Object(tp)) = tables::paint(sh, s, r, c, &b.styles[st as usize]) { let p = paint.get_or_insert_with(|| json!({})); for (k, v) in tp { if p.get(&k).is_none() { p[k] = v } } } } if !sh.choices.is_empty() { flag |= choices::flags(b, s, r, c, &mut lists) } if !sh.notes.is_empty() && sh.notes.contains_key(&(r, c)) { flag |= 1 } if !sh.threads.is_empty() && sh.threads.contains_key(&(r, c)) { flag |= 128 } if !sh.links.is_empty() && sh.links.contains_key(&(r, c)) { flag |= 2 }
        if k == T_EMPTY && st == 0 && flag == 0 && paint.is_none() && !(formulas && f != 0) { continue; }
        used.insert(st); let sty = &b.styles[st as usize]; if k == T_NUM && sty.fmt == "General" { flag |= 64 } let kind = match k { T_NUM => 1, T_BOOL | T_ERR => 2, _ => 0 };
        let (txt, col, kind) = if formulas && f != 0 { (Some(b.formula(s, r, c).unwrap()), None, 0) } else if k == T_EMPTY { (Some(String::new()), None, 0) } else { let _ = v; let (x, y) = b.shown(s, r, c); (x, y, kind) };
        let mut x = vec![json!(r), json!(c), json!(txt), json!(st), json!(kind), json!(flag)]; if col.is_some() || paint.is_some() || note.is_some() { x.push(json!(col)); x.push(paint.unwrap_or(J::Null)); x.push(json!(note)) } cells.push(J::Array(x));
    } } }
    Ok(json!({ "rev": d.rev, "sparks": charts::sparks(b, s, &areas), "cells": cells, "styles": used.iter().map(|i| (i.to_string(), style(&b.styles[*i as usize]))).collect::<serde_json::Map<_, _>>() }))
}
fn places(f: &str, by: i32) -> String {
    if f == "General" { return if by > 0 { "0.0".into() } else { "0".into() }; }
    f.split(';').map(|p| { let ch: Vec<char> = p.chars().collect(); let mut q = false; let mut last = None; let mut dot = None; for (i, c) in ch.iter().enumerate() { if *c == '"' { q = !q } if q { continue; } if matches!(c, '0' | '#' | '?') { if last.map_or(true, |_| true) && !(i > 0 && matches!(ch[i - 1], 'E' | '+')) { last = Some(i) } } if *c == '.' { dot = Some(i) } }
        let Some(l) = last else { return p.to_string() }; let mut o: Vec<char> = ch.clone(); if by > 0 { if dot.is_some() { o.insert(l + 1, '0') } else { o.splice(l + 1..l + 1, ['.', '0']); } } else if let Some(d) = dot { if l > d { o.remove(l); if l == d + 1 { o.remove(d); } } } o.into_iter().collect::<String>() }).collect::<Vec<_>>().join(";")
}
fn patch(x: &mut Style, p: &J, q: &Rect, r: u32, c: u32) {
    let b = |k: &str, f: &mut bool| if let Some(v) = p[k].as_bool() { *f = v }; b("b", &mut x.bold); b("i", &mut x.italic); b("u", &mut x.underline); b("k", &mut x.strike); b("wrap", &mut x.wrap);
    if let Some(v) = p["font"].as_str() { x.font = v.into() } if let Some(v) = p["size"].as_f64() { x.size = (v.clamp(1.0, 409.0) * 10.0) as u32 } if let Some(v) = p["fmt"].as_str() { x.fmt = v.into() } if let Some(v) = p["h"].as_u64() { x.h = v as u8; if v != 1 { x.indent = 0 } } if let Some(v) = p["v"].as_u64() { x.v = v as u8 } if let Some(v) = p["rot"].as_u64() { x.turn = if v <= 180 || v == 255 { v as u8 } else { 0 } } if let Some(v) = p["indent"].as_i64() { x.indent = (x.indent as i64 + v).clamp(0, 15) as u8; if x.indent > 0 && x.h == 0 { x.h = 1 } }
    if p.get("color").is_some() { x.color = color(&p["color"]) } if p.get("fill").is_some() { x.fill = color(&p["fill"]) } if let Some(v) = p["places"].as_i64() { x.fmt = places(&x.fmt, v as i32) }
    if let Some(k) = p["border"].as_str() {
        let line = (p["line"].as_u64().unwrap_or(1) as u8, color(&p["ink"]).unwrap_or(0)); let edge = [c == q.c0, c == q.c1, r == q.r0, r == q.r1];
        match k { "none" => x.border = [(0, 0); 4], "all" => x.border = [line; 4], "outline" => for i in 0..4 { if edge[i] { x.border[i] = line } }, "inside" => for i in 0..4 { if !edge[i] { x.border[i] = line } }, "left" => if edge[0] { x.border[0] = line }, "right" => if edge[1] { x.border[1] = line }, "top" => if edge[2] { x.border[2] = line }, "bottom" => if edge[3] { x.border[3] = line },
            "total" => { if edge[2] { x.border[2] = (1, line.1) } if edge[3] { x.border[3] = (4, line.1) } } _ => {} }
    }
}
fn tsv(b: &Book, q: &Rect) -> String {
    let Some(k) = b.within(*q) else { return String::new() }; let sh = b.sheet(q.s).unwrap(); let mut o = String::new();
    for r in k.r0..=k.r1 { if sh.filter.is_some() && sh.hidden_rows.contains(&r) { continue; } for c in k.c0..=k.c1 { if c > k.c0 { o.push('\t') } let x = shown(b, q.s, r, c); if x.contains(['\t', '\n', '"']) { o.push('"'); o.push_str(&x.replace('"', "\"\"")); o.push('"') } else { o.push_str(&x) } } o.push_str("\r\n") } o
}
fn grid(x: &str) -> Vec<Vec<String>> {
    let mut rows = vec![vec![String::new()]]; let mut q = false; let mut it = x.chars().peekable();
    while let Some(c) = it.next() { let cur = rows.last_mut().unwrap(); let f = cur.last_mut().unwrap(); if q { if c == '"' { if it.peek() == Some(&'"') { it.next(); f.push('"') } else { q = false } } else { f.push(c) } } else { match c { '"' if f.is_empty() => q = true, '\t' => cur.push(String::new()), '\r' => {} '\n' => rows.push(vec![String::new()]), c => f.push(c) } } }
    if rows.last().map_or(false, |r| r.len() == 1 && r[0].is_empty()) && rows.len() > 1 { rows.pop(); } rows
}
/// Hide the rows a filter leaves out.
fn refilter(b: &mut Book, s: u32) {
    let sh = b.sheet(s).unwrap(); let Some(q) = sh.filter else { return }; let picks: Vec<(u32, HashSet<String>)> = sh.picks.iter().map(|(c, v)| (*c, v.iter().cloned().collect())).collect(); let end = q.r1.min(b.used(s).0.max(1) - 1); let mut hid = (*sh.hidden_rows).clone();
    let tests: Vec<(u32, Box<dyn Fn(u32) -> bool + '_>)> = sh.conds.iter().map(|(c, k)| (*c, filters::test(b, s, q.c0 + c, q.r0 + 1, end, k))).collect();
    for r in q.r0 + 1..=end { if picks.iter().all(|(c, v)| v.contains(&shown(b, s, r, q.c0 + c))) && tests.iter().all(|(_, f)| f(r)) { hid.remove(&r); } else { hid.insert(r); } } drop(tests); b.sheet_mut(s).hidden_rows = Arc::new(hid); b.after_hiding(vec![q])
}
fn region(b: &Book, s: u32, r: u32, c: u32) -> Rect {
    let (h, w) = b.used(s); let sh = b.sheet(s).unwrap(); let mut q = Rect::cell(s, r, c); let full = |r: u32, c: u32| sh.raw(r, c).0 != T_EMPTY || sh.form(r, c) != 0;
    loop { let o = q; let (c0, c1) = (q.c0.saturating_sub(1), (q.c1 + 1).min(w.max(1) - 1).max(q.c1)); let (r0, r1) = (q.r0.saturating_sub(1), (q.r1 + 1).min(h.max(1) - 1).max(q.r1));
        while q.r1 + 1 < h && (c0..=c1).any(|c| full(q.r1 + 1, c)) { q.r1 += 1 } while q.r0 > 0 && (c0..=c1).any(|c| full(q.r0 - 1, c)) { q.r0 -= 1 }
        if q.c1 + 1 < w && (r0..=r1.max(q.r1)).any(|r| full(r, q.c1 + 1)) { q.c1 += 1 } if q.c0 > 0 && (r0..=r1.max(q.r1)).any(|r| full(r, q.c0 - 1)) { q.c0 -= 1 } if q == o { return q; } }
}
fn edge(b: &Book, s: u32, r: u32, c: u32, dr: i32, dc: i32) -> (u32, u32) {
    let sh = b.sheet(s).unwrap(); let (h, w) = b.used(s); let full = |r: u32, c: u32| sh.raw(r, c).0 != T_EMPTY || sh.form(r, c) != 0; let step = |r: u32, c: u32| -> Option<(u32, u32)> { let (a, z) = (r as i64 + dr as i64, c as i64 + dc as i64); (a >= 0 && z >= 0 && a < MAX_ROW as i64 && z < MAX_COL as i64).then_some((a as u32, z as u32)) };
    let last = if dr > 0 { (MAX_ROW - 1, c) } else if dr < 0 { (0, c) } else if dc > 0 { (r, MAX_COL - 1) } else { (r, 0) }; let Some(mut p) = step(r, c) else { return (r, c) }; let run = full(r, c) && full(p.0, p.1);
    loop { if (dr > 0 && p.0 >= h) || (dc > 0 && p.1 >= w) { return if run { (p.0 - (dr > 0) as u32, p.1 - (dc > 0) as u32) } else { last }; } let Some(x) = step(p.0, p.1) else { return p }; if run { if !full(x.0, x.1) { return p; } } else if full(p.0, p.1) { return p; } p = x }
}
/// The chart pictures the window drew for saving.
fn pics(a: &J) -> files::Pics { a["pics"].as_array().map_or(HashMap::new(), |v| v.iter().filter_map(|x| Some(((n(x, "s").ok()?, n(x, "id").ok()?), files::charts::unbase64(t(x, "png"))?))).collect()) }
fn save(app: &App, d: &mut Doc, p: PathBuf, sure: bool, s: u32, pics: &files::Pics) -> Res<Option<J>> {
    let _ = app; let is = |x: &str| p.extension().map_or(false, |e| e.eq_ignore_ascii_case(x)); let csv = is("csv"); let same = d.path.as_ref() == Some(&p);
    if !sure {
        if same && !d.lost.is_empty() { return Ok(Some(json!({ "warn": "lost", "what": d.lost }))); }
        if same { if let (Some(a), Ok(b)) = (d.stamp, std::fs::metadata(&p).and_then(|m| m.modified())) { if a != b { return Ok(Some(json!({ "warn": "changed" }))); } } }
        if csv && !same && d.book.order().len() > 1 { return Ok(Some(json!({ "warn": "csv" }))); }
    }
    let data = if csv { files::save_csv(&d.book, s) } else if is("xls") { let (data, lost) = files::save_xls(&d.book)?; if !sure && !lost.is_empty() && lost != d.told { return Ok(Some(json!({ "warn": "xls", "what": lost, "path": p }))); } d.told = lost; data } else { files::save_with(&d.book, pics)? };
    // Written beside the old file, then swapped in, so a failure part way never damages it.
    let tmp = p.with_extension("saving~"); let fail = |e: std::io::Error| { let _ = std::fs::remove_file(&tmp); format!("{} could not be saved: {e}. Your work is still open here.", p.display()) }; std::fs::write(&tmp, &data).map_err(fail)?; std::fs::rename(&tmp, &p).map_err(fail)?;
    prefs::recent(&p); d.stamp = std::fs::metadata(&p).and_then(|m| m.modified()).ok(); d.path = Some(p); d.saved = d.rev; if sure || !same { d.lost.clear(); d.frozen = 0 } Ok(None)
}

/// Requests that change the workbook. `true` means something changed.
fn change(app: &Arc<App>, d: &mut Doc, cmd: &str, a: &J, s: u32, extra: &mut J) -> Res<bool> {
    let q = || rect(s, &a["q"]); let b = &mut d.book; let ask = |b: &Book, q: &[Rect]| q.iter().flat_map(|q| engine::ai::within(b, *q)).collect::<Vec<_>>(); let mut todo = vec![];
    if let Some(r) = charts::change(b, cmd, a, s, extra) { return r; }
    if let Some(r) = setup::change(b, cmd, a, s) { return r; }
    if let Some(r) = talk::change(b, cmd, a, s) { return r; }
    if let Some(r) = choices::change(b, cmd, a, s) { return r; }
    if let Some(r) = protect::change(b, cmd, a, s) { return r; }
    if let Some(r) = tables::change(b, cmd, a, s) { return r; }
    match cmd {
        "enter" => { let v: Vec<(u32, u32, String)> = a["cells"].as_array().ok_or("missing cells")?.iter().map(|x| Ok((x[0].as_u64().ok_or("row")? as u32, x[1].as_u64().ok_or("column")? as u32, x[2].as_str().ok_or("text")?.to_string()))).collect::<Res<_>>()?; for (r, c, x) in &v { if let Some(e) = choices::refuse(b, s, *r, *c, x) { return Err(e); } } b.enter_many(s, &v, "Typing")?; for (r, c, _) in &v { if let Some(e) = choices::broken(b, s, *r, *c) { b.undo(); b.redo.pop(); return Err(e); } } for (r, c, x) in &v { if x.starts_with('{') { todo.push((s, *r, *c)) } } }
        // Ctrl+Enter: the same entry in every selected cell, adjusted like a copy.
        "enter_all" => { let all = rects(s, &a["areas"])?; let x = t(a, "text").to_string(); let (r, c) = (n(a, "r")?, n(a, "c")?); for q in &all { for (i, j) in [(q.r0, q.c0), (q.r1, q.c1)] { if let Some(e) = choices::refuse(b, s, i, j, &x) { return Err(e); } } } if x.starts_with('=') { b.parse(&x, r, c)?; } b.group("Typing", |b| { b.enter(s, r, c, &x)?; for q in &all { b.paste(&Clip { from: Rect::cell(s, r, c), cut: false }, *q, "formulas", false)?; } Ok(()) })?; for q in &all { if let Some(e) = choices::broken(b, s, q.r0, q.c0) { b.undo(); b.redo.pop(); return Err(e); } } todo = ask(b, &all) }
        "clear" => { let all = rects(s, &a["areas"])?; let w = t(a, "what").to_string(); b.group("Clear", |b| { for q in all { if w == "notes" { let sh = b.sheet_mut(s); sh.notes.retain(|k, _| !q.has(s, k.0, k.1)); sh.threads.retain(|k, _| !q.has(s, k.0, k.1)); continue; } if w == "links" { b.sheet_mut(s).links.retain(|k, _| !q.has(s, k.0, k.1)); continue; } b.clear(q, w != "formats", w != "contents"); if w == "all" { let sh = b.sheet_mut(s); sh.notes.retain(|k, _| !q.has(s, k.0, k.1)); sh.links.retain(|k, _| !q.has(s, k.0, k.1)); sh.sparks.retain(|k, _| !q.has(s, k.0, k.1)) } } Ok(()) })? }
        "format" => { let all = rects(s, &a["areas"])?; let p = a["p"].clone(); b.group("Formatting", |b| { for q in all { b.format(q, |x, r, c| patch(x, &p, &q, r, c)); if let Some(z) = p["size"].as_f64() { let h = (z * 4.0 / 3.0 * 1.3).ceil() as f32; if q.rows() < 5000 { for r in q.r0..=q.r1 { let old = b.sheet(s).unwrap().heights.get(&r).copied().unwrap_or(20.0); if h > old { b.sheet_mut(s).heights.insert(r, h); } } } } } Ok(()) })? }
        "copy" => { let q = q()?; let x = tsv(b, &q); *extra = json!({ "text": x }); d.clip = Some((Clip { from: q, cut: on(a, "cut") }, x)); return Ok(false); }
        "paste" => {
            let to = q()?; let x = t(a, "text"); let what = if a["what"].is_string() { t(a, "what") } else { "all" }; let own = d.clip.clone().filter(|c| x.is_empty() || c.1.replace("\r\n", "\n").trim_end() == x.replace("\r\n", "\n").trim_end());
            let done = if let Some((c, _)) = own { let done = b.paste(&c, to, what, on(a, "transpose"))?; if c.cut { d.clip = None } done } else { let g = grid(x); let v: Vec<(u32, u32, String)> = g.iter().enumerate().flat_map(|(i, r)| r.iter().enumerate().map(move |(j, x)| (to.r0 + i as u32, to.c0 + j as u32, if x.starts_with('=') { format!("'{x}") } else { x.clone() }))).collect(); let w = g.iter().map(|r| r.len()).max().unwrap_or(1) as u32; b.enter_many(s, &v, "Paste")?; Rect::new(s, to.r0, to.c0, to.r0 + g.len() as u32 - 1, to.c0 + w - 1) };
            *extra = json!({ "area": out(&done) }); if what != "formats" { todo = ask(b, &[done]) }
        }
        "fill" => { let to = rect(s, &a["to"])?; b.fill(q()?, to, on(a, "copy")); todo = ask(b, &[to]) }
        "splice" => { let (at, k) = (n(a, "at")?, a["n"].as_i64().ok_or("n")?); b.splice(s, on(a, "rows"), at, k)? }
        "shift" => { let q = q()?; let (h, w) = b.used(s); let down = t(a, "way") == "down"; let ins = on(a, "insert"); b.group(if ins { "Insert cells" } else { "Delete cells" }, |b| {
            let from = if ins { q } else if down { Rect { r0: q.r1 + 1, r1: MAX_ROW - 1, ..q } } else { Rect { c0: q.c1 + 1, c1: MAX_COL - 1, ..q } }; let from = if down { Rect { r1: h.max(1) - 1, ..from } } else { Rect { c1: w.max(1) - 1, ..from } };
            if !ins { b.clear(q, true, true) } if from.r1 >= from.r0 && from.c1 >= from.c0 { let to = match (ins, down) { (true, true) => Rect::cell(s, q.r1 + 1, q.c0), (true, false) => Rect::cell(s, q.r0, q.c1 + 1), _ => Rect::cell(s, q.r0, q.c0) }; b.paste(&Clip { from, cut: true }, to, "all", false)?; } Ok(()) })? }
        "sort" => { let keys: Vec<(u32, bool)> = a["keys"].as_array().ok_or("missing keys")?.iter().map(|k| (k[0].as_u64().unwrap_or(0) as u32, k[1].as_bool().unwrap_or(false))).collect(); b.sort(q()?, &keys, on(a, "header"))? }
        "size" => { b.checkpoint("Resize"); let px = a["px"].as_f64().ok_or("px")? as f32; let rows = on(a, "rows"); for x in a["runs"].as_array().ok_or("runs")? { let (p, z) = (x[0].as_u64().unwrap_or(0) as u32, x[1].as_u64().unwrap_or(0) as u32); let z = z.min(p + 100_000); let sh = b.sheet_mut(s); for i in p..=z { if rows { sh.heights.insert(i, px.clamp(2.0, 546.0)); Arc::make_mut(&mut sh.hidden_rows).remove(&i); } else { sh.widths.insert(i, px.clamp(2.0, 1790.0)); Arc::make_mut(&mut sh.hidden_cols).remove(&i); } } } }
        "sizes" => { b.checkpoint("AutoFit"); let rows = on(a, "rows"); let sh = b.sheet_mut(s); for x in a["v"].as_array().ok_or("v")? { let (i, p) = (x[0].as_u64().unwrap_or(0) as u32, x[1].as_f64().unwrap_or(20.0) as f32); if rows { sh.heights.insert(i, p); } else { sh.widths.insert(i, p); } } }
        "hide" => { b.checkpoint(if on(a, "on") { "Hide" } else { "Unhide" }); let (p, z) = (n(a, "from")?, n(a, "to")?); let rows = on(a, "rows"); let hide = on(a, "on"); let z = z.min(if rows { b.used(s).0.max(1000) } else { MAX_COL - 1 }).max(p); let sh = b.sheet_mut(s); let k = Arc::make_mut(if rows { &mut sh.hidden_rows } else { &mut sh.hidden_cols }); for i in p..=z { if hide { k.insert(i); } else { k.remove(&i); } } }
        "merge" => { let q = q()?; let m = t(a, "how").to_string(); b.group("Merge cells", |b| { match m.as_str() { "across" => for r in q.r0..=q.r1 { b.merge(Rect { r0: r, r1: r, ..q }, true) }, "off" => b.merge(q, false), k => { b.merge(q, true); if k == "center" { b.format(Rect::cell(s, q.r0, q.c0), |x, _, _| x.h = 2) } } } Ok(()) })? }
        "freeze" => { b.checkpoint("Freeze panes"); b.sheet_mut(s).freeze = (n(a, "r")?, n(a, "c")?) }
        "grid" => { b.checkpoint("Gridlines"); b.sheet_mut(s).gridlines_off = !on(a, "on") }
        // Excel's Fill, Series: each line of the selection carries on from its first cell.
        "series" => { let q = q()?; let down = on(a, "down"); let kind = t(a, "type").to_string(); let step = a["step"].as_f64().ok_or("The step must be a number.")?; let stop = a["stop"].as_f64();
            let len = if down { q.rows() } else { q.cols() }; if len < 2 && stop.is_none() { return Err("Select the cells to fill, or give a value to stop at.".into()); } let most = if len > 1 { len as u32 } else { 100_000 };
            let mut cells = vec![]; let mut spans = vec![];
            for l in if down { q.c0..=q.c1 } else { q.r0..=q.r1 } { let (r, c) = if down { (q.r0, l) } else { (l, q.c0) }; let Val::Num(x0) = b.get(s, r, c) else { continue }; let mut x = x0; let mut i = 1u32;
                while i < most { let k = step * i as f64; let ask = |f: String| match b.try_formula(s, r, c, &f) { Ok(Val::Num(v)) => Ok(v), _ => Err("Dates could not be worked out from that first cell.".to_string()) };
                    x = match kind.as_str() { "growth" => x * step, "weekday" => ask(format!("=WORKDAY({x0},{})", k.round()))?, "month" => ask(format!("=EDATE({x0},{})", k.round()))?, "year" => ask(format!("=EDATE({x0},{})", (k * 12.0).round()))?, _ => x0 + k };
                    if !x.is_finite() || stop.map_or(false, |z| if x >= x0 { x > z + z.abs() * 1e-12 } else { x < z - z.abs() * 1e-12 }) { break; }
                    let (rr, cc) = if down { (r + i, c) } else { (r, c + i) }; if rr >= engine::value::MAX_ROW || cc >= engine::value::MAX_COL { break; } cells.push((rr, cc, format!("{x}"))); i += 1 }
                if i > 1 { spans.push((Rect { s, r0: r, c0: c, r1: r, c1: c }, if down { Rect { s, r0: r, c0: c, r1: r + i - 1, c1: c } } else { Rect { s, r0: r, c0: c, r1: r, c1: c + i - 1 } })) } }
            if cells.is_empty() { return Err("Nothing to fill: put the number or date to start from in the first cell.".into()); }
            b.group("Fill series", |b| { for (from, to) in &spans { b.fill(*from, *to, true) } b.enter_many(s, &cells, "Fill series") })?; let z = spans.iter().fold(q, |k, (_, t)| Rect { r1: k.r1.max(t.r1), c1: k.c1.max(t.c1), ..k }); *extra = json!({ "area": out(&z) }) }
        "hide_sheet" => { let o = b.order().to_vec(); let p = o.iter().position(|i| *i == s).unwrap(); let shown = |i: &&u32| !b.sheet(**i).unwrap().hidden;
            let Some(go) = o[p + 1..].iter().find(shown).or_else(|| o[..p].iter().rev().find(shown)).copied() else { return Err("Not now: a workbook needs at least one sheet showing.".into()) }; b.checkpoint("Hide sheet"); b.sheet_mut(s).hidden = true; *extra = json!({ "go": go }) }
        "unhide_sheet" => { b.checkpoint("Unhide sheet"); b.sheet_mut(s).hidden = false; *extra = json!({ "go": s }) }
        "tab_colour" => { let c = a["colour"].as_str().map(|x| x.trim_start_matches('#').to_uppercase()); if c.as_ref().map_or(false, |x| x.len() != 6 || !x.chars().all(|k| k.is_ascii_hexdigit())) { return Err("That is not a colour.".into()); } b.checkpoint("Tab colour"); b.sheet_mut(s).tab = c }
        // Excel's Goal Seek: change one cell until a formula gives the value asked for.
        "goal" => { let (fr, fc, xr, xc) = (n(a, "r")?, n(a, "c")?, n(a, "xr")?, n(a, "xc")?); let want = a["to"].as_f64().ok_or("The value to reach must be a number.")?;
            if b.sheet(s).unwrap().form(fr, fc) == 0 { return Err("The cell to set must hold a formula.".into()); } if b.sheet(s).unwrap().form(xr, xc) != 0 { return Err("The cell to change must hold a number, not a formula.".into()); }
            let x0 = match b.get(s, xr, xc) { Val::Num(x) => x, Val::Empty => 0.0, _ => return Err("The cell to change must hold a number.".into()) };
            let found = b.group("Goal seek", |b| {
                let f = |b: &mut Book, x: f64| -> Res<f64> { b.enter_many(s, &[(xr, xc, format!("{x}"))], "Goal seek")?; match b.get(s, fr, fc) { Val::Num(y) => Ok(y - want), _ => Err("The formula stopped giving a number on the way, so no answer was found.".into()) } };
                let tol = 1e-9 * want.abs().max(1.0); let (mut a0, mut y0) = (x0, f(b, x0)?); if y0.abs() <= tol { return Ok(a0); } let mut a1 = if x0 == 0.0 { 0.01 } else { x0 * 1.01 }; let mut y1 = f(b, a1)?;
                // An answer a hair off a round number is given as the round number when that is at least as good.
                let neat = |b: &mut Book, x: f64, y: f64| -> Res<f64> { let n: f64 = format!("{x:.11e}").parse().unwrap_or(x); if n != x { if f(b, n)?.abs() <= y.abs() { return Ok(n); } f(b, x)?; } Ok(x) };
                for _ in 0..200 { if y1.abs() <= tol { return neat(b, a1, y1); } if engine::calc::STOP.load(std::sync::atomic::Ordering::Relaxed) { break; } let d = y1 - y0; let mut a2 = if d == 0.0 { a1 + (a1 - a0).abs().max(1e-3) * 7.0 } else { a1 - y1 * (a1 - a0) / d };
                    if !a2.is_finite() { break; } let lim = (a1.abs() + 1.0) * 1e3; if (a2 - a1).abs() > lim { a2 = a1 + lim.copysign(a2 - a1) } (a0, y0) = (a1, y1); a1 = a2; y1 = f(b, a1)? }
                Err("No value was found that gives that result. Nothing has been changed.".to_string()) })?;
            *extra = json!({ "found": found }) }
        "respell" => { let (r, c) = (n(a, "r")?, n(a, "c")?); let x = spell::fixed(b, s, r, c, n(a, "at")? as usize, n(a, "n")? as usize, t(a, "with"))?; b.enter_many(s, &[(r, c, x)], "Spelling")? }
        "rtl" => { b.checkpoint(if on(a, "on") { "Sheet right to left" } else { "Sheet left to right" }); b.sheet_mut(s).rtl = on(a, "on") }
        "note" => { let k = (n(a, "r")?, n(a, "c")?); if b.sheet(s).unwrap().threads.contains_key(&k) && !t(a, "text").is_empty() { return Err("This cell has a comment. A cell holds a comment or a note, not both.".into()) } b.checkpoint("Note"); let x = t(a, "text").to_string(); let sh = b.sheet_mut(s); if x.is_empty() { sh.notes.remove(&k); } else { sh.notes.insert(k, x); } }
        "link" => { let k = (n(a, "r")?, n(a, "c")?); let u = t(a, "url").trim().to_string(); if !u.is_empty() && !["https://", "http://", "mailto:"].iter().any(|p| u.to_lowercase().starts_with(p)) { return Err("A link starts with https://, http:// or mailto:".into()); } b.group("Link", |b| { if u.is_empty() { b.sheet_mut(s).links.remove(&k); b.format(Rect::cell(s, k.0, k.1), |x, _, _| { x.underline = false; x.color = None }) } else { if matches!(b.get(s, k.0, k.1), Val::Empty) { b.enter(s, k.0, k.1, &format!("'{u}"))? } b.sheet_mut(s).links.insert(k, u); b.format(Rect::cell(s, k.0, k.1), |x, _, _| { x.underline = true; x.color = Some(0x0000FF) }) } Ok(()) })? }
        "rule" => { b.checkpoint("Conditional formatting"); let area = q()?; let r = &a["rule"]; b.sheet_mut(s).rules.push(CondRule { area, kind: t(r, "kind").into(), a: t(r, "a").into(), b: t(r, "b").into(), fill: color(&r["fill"]), color: color(&r["color"]) }) }
        // Alternating colours: a header row, if there is one, and every other row under it.
        "bands" => { let q = q()?; let k = if q.is_cell() { region(b, s, q.r0, q.c0) } else { b.within(q).unwrap_or(q) }; b.checkpoint("Alternating colours"); let sh = b.sheet_mut(s); sh.rules.retain(|r| r.kind != "band" || r.area.meet(&k).is_none());
            if !a["off"].as_bool().unwrap_or(false) { let head = match a["head"].as_bool() { Some(h) => h, None => k.rows() > 1 && (k.c0..=k.c1).all(|c| matches!(b.get(s, k.r0, c), Val::Str(_) | Val::Empty)) && (k.c0..=k.c1).any(|c| matches!(b.get(s, k.r0, c), Val::Str(_))) && (k.c0..=k.c1).any(|c| !matches!(b.get(s, k.r0 + 1, c), Val::Str(_) | Val::Empty)) };
                let skip = if head { "1" } else { "0" }; let sh = b.sheet_mut(s);
                if head { sh.rules.push(CondRule { area: k, kind: "band".into(), a: "head".into(), b: skip.into(), fill: color(&a["head_fill"]), color: color(&a["head_color"]) }) }
                sh.rules.push(CondRule { area: k, kind: "band".into(), a: "1".into(), b: skip.into(), fill: color(&a["fill"]), color: None }) }
            extra["area"] = json!([k.r0, k.c0, k.r1, k.c1]) }
        "unrule" => { b.checkpoint("Clear rules"); if a["q"].is_null() { b.sheet_mut(s).rules.clear() } else { let q = q()?; b.sheet_mut(s).rules.retain(|r| r.area.meet(&q).is_none()) } }
        "filter" => { let q = q()?; let was = b.sheet(s).unwrap().filter; b.checkpoint("Filter"); if let Some(old) = was { let sh = b.sheet_mut(s); let h: BTreeSet<u32> = sh.hidden_rows.iter().filter(|r| **r <= old.r0 || **r > old.r1).copied().collect(); sh.hidden_rows = Arc::new(h); sh.filter = None; sh.picks.clear(); sh.conds.clear(); b.after_hiding(vec![old]) } else { let k = if q.is_cell() { region(b, s, q.r0, q.c0) } else { b.within(q).unwrap_or(q) };
            // One row, or a whole row, is the heading row: the table is everything under it.
            let k = if k.rows() == 1 { b.within(Rect { r1: u32::MAX, ..k }).unwrap_or(k) } else { k }; if k.rows() < 2 { b.undo.pop(); return Err("Select a table with a heading row and at least one row under it, then filter.".into()); } b.sheet_mut(s).filter = Some(k) } }
        "cond" => { let c = n(a, "col")?; let k = if a["rule"].is_null() { None } else { Some(filters::from_json(&a["rule"])?) }; b.checkpoint("Filter"); let sh = b.sheet_mut(s); sh.picks.retain(|p| p.0 != c); sh.conds.retain(|p| p.0 != c); if let Some(k) = k { sh.conds.push((c, k)) } refilter(b, s) }
        "unfilter_all" => { b.checkpoint("Clear filters"); let sh = b.sheet_mut(s); sh.picks.clear(); sh.conds.clear(); refilter(b, s) }
        "refilter" => { b.checkpoint("Reapply filter"); refilter(b, s) }
        "pick" => { b.checkpoint("Filter"); let c = n(a, "col")?; let sh = b.sheet_mut(s); sh.picks.retain(|p| p.0 != c); sh.conds.retain(|p| p.0 != c); if let Some(v) = a["keep"].as_array() { sh.picks.push((c, v.iter().filter_map(|x| x.as_str().map(|x| x.to_string())).collect())) } refilter(b, s) }
        "add_sheet" => { let at = a["at"].as_u64().map(|x| x as usize); let i = b.add_sheet(at); *extra = json!({ "go": i }) }
        "rename_sheet" => b.rename_sheet(s, t(a, "name"))?, "delete_sheet" => { b.delete_sheet(s)?; *extra = json!({ "go": first(b) }) } "copy_sheet" => { let i = b.copy_sheet(s); *extra = json!({ "go": i }) } "move_sheet" => b.move_sheet(s, n(a, "to")? as usize),
        "define" => b.define(t(a, "name").trim(), t(a, "text"), s)?, "undefine" => b.undefine(t(a, "name")),
        "undo" => { let k = b.undo(); if k.is_none() { return Ok(false); } } "redo" => { let k = b.redo(); if k.is_none() { return Ok(false); } }
        #[cfg(debug_assertions)] "crash" => { b.enter(s, 0, 0, "99")?; panic!("a test of recovery") }
        "calc" => { b.calc_now(); } "manual" => { b.manual = on(a, "on"); if !b.manual { b.calc_now(); } }
        "replace" => { let (find, with) = (t(a, "find").to_string(), t(a, "with").to_string()); if find.is_empty() { return Err("Type what to look for.".into()); } let case = on(a, "case"); let whole = on(a, "whole"); let areas = if a["areas"].is_array() { rects(s, &a["areas"])? } else { vec![Rect::new(s, 0, 0, MAX_ROW - 1, MAX_COL - 1)] }; let mut v = vec![];
            for q in areas { if let Some(k) = b.within(q) { for r in k.r0..=k.r1 { for c in k.c0..=k.c1 { if b.sheet(s).unwrap().spills.iter().any(|p| p.has(s, r, c) && (p.r0, p.c0) != (r, c)) { continue; } let x = b.input(s, r, c); if x.is_empty() { continue; } if let Some(y) = swap(&x, &find, &with, case, whole) { v.push((r, c, y)) } } } } } *extra = json!({ "count": v.len() }); if v.is_empty() { return Ok(false); } b.enter_many(s, &v, "Replace")? }
        "dedupe" => { let q0 = q()?; let Some(q) = b.within(q0) else { return Ok(false) }; let head = on(a, "header") as u32; let cols: Vec<u32> = a["cols"].as_array().map(|v| v.iter().filter_map(|x| x.as_u64().map(|x| x as u32)).collect()).unwrap_or_else(|| (0..q.cols() as u32).collect()); let mut seen = HashSet::new(); let mut keep = vec![];
            for r in q.r0 + head..=q.r1 { let k: Vec<String> = cols.iter().map(|c| shown(b, s, r, q.c0 + c).to_lowercase()).collect(); if seen.insert(k) { keep.push(r) } } let gone = q.rows() as u32 - head - keep.len() as u32; *extra = json!({ "gone": gone, "left": keep.len() }); if gone == 0 { return Ok(false); }
            b.group("Remove duplicates", |b| { for (i, r) in keep.iter().enumerate() { let to = q.r0 + head + i as u32; if to != *r { b.paste(&Clip { from: Rect { r0: *r, r1: *r, ..q }, cut: false }, Rect::cell(s, to, q.c0), "all", false)?; } } b.clear(Rect { r0: q.r1 + 1 - gone, ..q }, true, false); Ok(()) })? }
        "split" => { let q = q()?; let q = b.within(Rect { c1: q.c0, ..q }).ok_or("There is nothing to split there.")?; let sep = t(a, "by").to_string(); let mut v = vec![]; for r in q.r0..=q.r1 { let x = shown(b, s, r, q.c0); if x.is_empty() { continue; } let p: Vec<&str> = if sep == " " { x.split_whitespace().collect() } else { x.split(sep.as_str()).map(|x| x.trim()).collect() }; for (i, k) in p.iter().enumerate() { v.push((r, q.c0 + i as u32, if k.starts_with('=') { format!("'{k}") } else { k.to_string() })) } }
            let w = v.iter().map(|x| x.1).max().unwrap_or(q.c0); if w > q.c0 && !on(a, "sure") && (q.r0..=q.r1).any(|r| (q.c0 + 1..=w).any(|c| !matches!(b.get(s, r, c), Val::Empty))) { *extra = json!({ "warn": "over" }); return Ok(false); } b.enter_many(s, &v, "Text to columns")? }
        _ => return Err(format!("unknown request {cmd}")),
    }
    if !todo.is_empty() { ai::want(app, &d.book, todo) } Ok(true)
}
fn swap(x: &str, find: &str, with: &str, case: bool, whole: bool) -> Option<String> {
    if whole { return (if case { x == find } else { x.to_lowercase() == find.to_lowercase() }).then(|| with.to_string()); } if case { return x.contains(find).then(|| x.replace(find, with)); }
    let (h, f): (Vec<char>, Vec<char>) = (x.chars().collect(), find.chars().collect()); let same = |i: usize| i + f.len() <= h.len() && (0..f.len()).all(|k| h[i + k].to_lowercase().eq(f[k].to_lowercase())); let mut o = String::new(); let mut i = 0; let mut hit = false; while i < h.len() { if same(i) { o.push_str(with); i += f.len(); hit = true } else { o.push(h[i]); i += 1 } } hit.then_some(o)
}

/// Answers a request. If a fault in this program stops one part way, the workbook goes back to how it was.
pub fn handle(app: &Arc<App>, cmd: &str, a: &J) -> Res<J> {
    // Esc during a long calculation: this must not wait for the workbook, which the calculation holds.
    if cmd == "stop" { engine::calc::STOP.store(true, std::sync::atomic::Ordering::Relaxed); return Ok(json!({})); }
    if cmd == "progress" { let (done, total, running) = engine::calc::progress(); return Ok(json!({ "done": done, "total": total, "running": running })); }
    // An Esc holds for the whole of the request it lands in, however many calculations that makes; the next request to start alone begins afresh.
    static BUSY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0); struct Leave; impl Drop for Leave { fn drop(&mut self) { BUSY.fetch_sub(1, std::sync::atomic::Ordering::SeqCst); } }
    if BUSY.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 { engine::calc::STOP.store(false, std::sync::atomic::Ordering::Relaxed) } let _leave = Leave;
    // Every other request waits here until a file named at start is open.
    { let mut l = app.later.get(); if let Some(p) = l.take() { let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.open(&p))).unwrap_or_else(|_| Err(format!("{} could not be opened: something went wrong while reading it.", p.display()))); if let Err(e) = r { app.ai.get().notice = Some(e) } } }
    let (was, rev) = { let d = app.doc.get(); (d.book.st.clone(), d.rev) };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| answer(app, cmd, a))).unwrap_or_else(|_| {
        let mut d = app.doc.get(); if d.rev == rev { d.book.st = was; d.book.graph = None; d.book.caches = Default::default(); d.book.dyn_reads.clear(); d.book.blocked.clear(); d.book.refresh_extent(); d.rev += 1; }
        Err(format!("Something went wrong inside the program ({cmd}), so that step was not done. Your workbook is as it was."))
    })
}
fn answer(app: &Arc<App>, cmd: &str, a: &J) -> Res<J> {
    if let Some(r) = ai::handle(app, cmd, a) { return r; } if let Some(r) = prefs::handle(app, cmd, a) { return r; } if let Some(r) = history::handle(app, cmd, a) { return r; } if let Some(r) = web::handle(app, cmd, a) { return r; } if let Some(r) = update::handle(app, cmd, a) { return r; }
    if cmd == "open" { let p = match a["path"].as_str() { Some(p) => PathBuf::from(p), None => match prefs::dialog().add_filter("Workbooks and text files", &["xlsx", "xlsm", "xls", "csv", "txt", "tsv"]).pick_file() { Some(p) => p, None => return Ok(json!({ "cancelled": true })) } }; 
        // One workbook to a window, unless this one is untouched.
        { let d = app.doc.get(); if d.rev != d.saved || d.path.is_some() { if !on(a, "here") { drop(d); return std::env::current_exe().and_then(|e| std::process::Command::new(e).arg(&p).spawn()).map(|_| json!({ "elsewhere": true })).map_err(|e| format!("A new window could not be opened: {e}")); } } }
        app.open(&p)?; let d = app.doc.get(); return Ok(json!({ "state": state(app, &d, first(&d.book)) })); }
    if cmd == "save_picture" { let Some(p) = rfd::FileDialog::new().add_filter("Picture", &["png"]).add_filter("Drawing that stays sharp at any size", &["svg"]).set_file_name(format!("{}.png", t(a, "name"))).save_file() else { return Ok(json!({ "cancelled": true })) }; let svg = p.extension().map_or(false, |e| e.eq_ignore_ascii_case("svg")); let d = if svg { t(a, "svg").as_bytes().to_vec() } else { files::charts::unbase64(t(a, "data")).ok_or("The picture could not be made.")? }; return std::fs::write(&p, d).map(|_| json!({ "saved": true })).map_err(|e| format!("{} could not be saved: {e}", p.display())); }
    if cmd == "pdf_path" { return Ok(match rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(format!("{}.pdf", t(a, "name"))).save_file() { Some(p) => json!({ "path": p }), None => json!({ "cancelled": true }) }); }
    if cmd == "new" { return std::env::current_exe().and_then(|e| std::process::Command::new(e).spawn()).map(|_| json!({})).map_err(|e| format!("A new window could not be opened: {e}")); }
    if cmd == "save" {
        let s = n(a, "s")?; let known = app.doc.get().path.clone(); let p = match a["path"].as_str() { Some(p) => PathBuf::from(p), None => match known.clone().filter(|_| !on(a, "as")) { Some(p) if !p.extension().map_or(false, |e| e.eq_ignore_ascii_case("xlsm")) => p, _ => {
            let mut kinds = vec![("Excel workbook", "xlsx"), ("Excel 97-2003 workbook", "xls"), ("Comma-separated text", "csv"), ("PDF", "pdf")]; if known.is_none() { let k = prefs::all(); if let Some(i) = kinds.iter().position(|x| Some(x.1) == k["format"].as_str()) { let x = kinds.remove(i); kinds.insert(0, x) } }
            let mut f = prefs::dialog(); for (n, e) in &kinds { f = f.add_filter(*n, &[*e]) } if let Some(p) = &known { if let Some(d) = p.parent() { f = f.set_directory(d) } f = f.set_file_name(p.with_extension("xlsx").file_name().unwrap().to_string_lossy()) } else { f = f.set_file_name(format!("Book1.{}", kinds[0].1)) } match f.save_file() { Some(p) => p, None => return Ok(json!({ "cancelled": true })) } } } };
        if p.extension().map_or(false, |e| e.eq_ignore_ascii_case("pdf")) { return Ok(json!({ "pdf": p })); }
        // The window draws the charts Excel cannot, then asks again with the pictures.
        let mut d = app.doc.get(); let xl = !p.extension().map_or(false, |e| e.eq_ignore_ascii_case("csv") || e.eq_ignore_ascii_case("xls")); if xl && a["pics"].is_null() && on(a, "draws") { let v = charts::shots(&d.book); if v.as_array().map_or(false, |v| !v.is_empty()) { return Ok(json!({ "draw": v, "path": p })); } }
        let pics = pics(a); if let Some(w) = save(app, &mut d, p, on(a, "sure"), s, &pics)? { return Ok(w); } if xl { let _ = history::keep(&mut d, &pics); } return Ok(json!({ "state": state(app, &d, s) }));
    }
    let mut d = app.doc.get(); let d = &mut *d; let s = a["s"].as_u64().map(|x| x as u32).unwrap_or(first(&d.book)); if d.book.sheet(s).is_none() && cmd != "state" { return Err("That sheet is no longer there.".into()); }
    let b = &d.book;
    Ok(match cmd {
        "state" => json!({ "state": state(app, d, s) }), "choice_list" => choices::handle(b, cmd, a, s).unwrap()?, "spell" | "spell_add" => spell::handle(b, cmd, a, s).unwrap()?, "view" => view(app, d, a)?, "charts" => charts::all(b, s, a), "chart_data" => charts::data(b, t(a, "kind"), &a["opts"], &charts::refs(&a["refs"])?),
        // The cells whose formulas read this one directly.
        "users" => { let at = (n(a, "r")?, n(a, "c")?); let mut v = vec![]; let mut more = 0; for o in b.order() { let sh = b.sheet(*o).unwrap(); let (h, w) = sh.used(); for c in 0..w { for r in 0..h { let f = sh.form(r, c); if f == 0 { continue; } let mut hit = false; b.form(f).walk(&mut |x| if let engine::ast::Expr::Ref(x) = x { hit |= x.at(*o, r, c).map_or(false, |q| q.has(s, at.0, at.1)) }); if hit { if v.len() < 500 { v.push(json!([o, r, c])) } else { more += 1 } } } } } json!({ "cells": v, "more": more }) }
        "comments" => talk::all(b, s),
        "cell" => { let (r, c) = (n(a, "r")?, n(a, "c")?); let sh = b.sheet(s).unwrap(); let anchor = sh.spills.iter().find(|q| q.has(s, r, c) && (q.r0, q.c0) != (r, c)); let input = match anchor { Some(q) => b.formula(s, q.r0, q.c0).unwrap_or_default(), None => b.input(s, r, c) }; json!({ "input": input, "from": anchor.map(|q| [q.r0, q.c0]), "style": style(b.style_of(s, r, c)), "note": sh.notes.get(&(r, c)), "link": sh.links.get(&(r, c)), "ai": engine::ai::question(b, s, r, c).map(|q| q.1) }) }
        "sum" => { let mut g = engine::eval::Agg::ZERO; let mut count = 0u64; for q in rects(s, &a["areas"])? { let Some(k) = b.within(q) else { continue }; let sh = b.sheet(s).unwrap(); let hid = sh.filter.is_some() && !sh.hidden_rows.is_empty(); for c in k.c0..=k.c1 { let Some(col) = sh.col(c) else { continue }; for r in k.r0..=k.r1 { let (t, v) = col.raw(r); if t == T_EMPTY || hid && sh.hidden_rows.contains(&r) { continue; } count += 1; if t == T_NUM { g.add(v) } } } }
            json!({ "count": count, "n": g.n, "sum": numfmt::general_cell(g.sum), "avg": numfmt::general_cell(if g.n > 0 { g.sum / g.n as f64 } else { 0.0 }), "min": numfmt::general_cell(g.min), "max": numfmt::general_cell(g.max) }) }
        "edge" => { let (r, c) = edge(b, s, n(a, "r")?, n(a, "c")?, a["dr"].as_i64().unwrap_or(0) as i32, a["dc"].as_i64().unwrap_or(0) as i32); json!([r, c]) }
        "region" => out(&region(b, s, n(a, "r")?, n(a, "c")?)),
        "special" => special(b, s, &rects(s, &a["areas"])?, t(a, "what"))?,
        // The text entries above and below a cell, up to the first gap each way: what typing there can complete to.
        "words" => { let (r, c) = (n(a, "r")?, n(a, "c")?); let mut v: Vec<String> = vec![]; let mut add = |x: Val| -> bool { match x { Val::Empty => return false, Val::Str(t) => if !t.is_empty() && t.len() < 256 && !v.iter().any(|k| **k == *t) { v.push(t.to_string()) }, _ => {} } v.len() < 2000 };
            for i in (r.saturating_sub(20_000)..r).rev() { if !add(b.get(s, i, c)) { break; } } for i in r + 1..r.saturating_add(20_000).min(engine::value::MAX_ROW) { if !add(b.get(s, i, c)) { break; } } json!(v) }
        "try" => match b.try_formula(s, n(a, "r")?, n(a, "c")?, t(a, "text")) { Ok(v) => { let v = match v { Val::Arr(x) => x.v[0].clone(), v => v }; json!({ "value": engine::eval::text(&v).map(|x| x.to_string()).unwrap_or_else(|e| e.text().into()) }) } Err(e) => json!({ "problem": e }) },
        "functions" => json!(engine::funcs::list().iter().filter(|f| !f.cat.is_empty()).map(|f| json!([f.name, f.sig, f.cat, f.desc])).collect::<Vec<_>>()),
        "autosum" => { let (r, c) = (n(a, "r")?, n(a, "c")?); let sh = b.sheet(s).unwrap(); let is = |r: u32, c: u32| sh.raw(r, c).0 == T_NUM; let mut k = r; while k > 0 && is(k - 1, c) { k -= 1 } if k < r { json!(format!("{}:{}", a1(k, c), a1(r - 1, c))) } else { let mut k = c; while k > 0 && is(r, k - 1) { k -= 1 } if k < c { json!(format!("{}:{}", a1(r, k), a1(r, c - 1))) } else { json!("") } } }
        "choices" => { let c = n(a, "col")?; let q = b.sheet(s).unwrap().filter.ok_or("There is no filter here.")?; let mut m: HashMap<String, (u32, f64)> = HashMap::new(); let end = q.r1.min(b.used(s).0.max(1) - 1); for r in q.r0 + 1..=end { let k = match b.get(s, r, q.c0 + c) { Val::Num(x) => x, Val::Empty => f64::INFINITY, _ => f64::MAX }; m.entry(shown(b, s, r, q.c0 + c)).or_insert((0, k)).0 += 1; }
            let mut v: Vec<(String, (u32, f64))> = m.into_iter().collect(); v.sort_by(|a, b| a.1 .1.total_cmp(&b.1 .1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))); let more = v.len() > 5000; v.truncate(5000); json!({ "v": v.iter().map(|(t, (n, _))| json!([t, n])).collect::<Vec<_>>(), "more": more, "keep": b.sheet(s).unwrap().picks.iter().find(|p| p.0 == c).map(|p| &p.1), "rule": b.sheet(s).unwrap().conds.iter().find(|p| p.0 == c).map(|p| filters::to_json(&p.1)), "kind": filters::kind(b, s, q.c0 + c, q.r0 + 1, end), "fills": filters::colours(b, s, q.c0 + c, q.r0 + 1, end, false), "inks": filters::colours(b, s, q.c0 + c, q.r0 + 1, end, true) }) }
        "find" => { let x = t(a, "find"); if x.is_empty() { return Err("Type what to look for.".into()); } let (case, whole, by_formula) = (on(a, "case"), on(a, "whole"), on(a, "formulas")); let (r0, c0) = (n(a, "r")?, n(a, "c")?); let back = on(a, "back"); let (h, w) = b.used(s); let total = h as u64 * w as u64; if total == 0 { return Ok(J::Null); } let from = if r0 >= h { total } else { r0 as u64 * w as u64 + c0.min(w) as u64 };
            for i in 1..=total { let k = if back { (from + total * 2 - i) % total } else { (from + i) % total }; let (r, c) = ((k / w as u64) as u32, (k % w as u64) as u32); if b.sheet(s).unwrap().raw(r, c).0 == T_EMPTY { continue; } let y = if by_formula { b.input(s, r, c) } else { shown(b, s, r, c) }; if swap(&y, x, "", case, whole).is_some() { return Ok(json!([r, c])); } } J::Null }
        "print" => { let sh = b.sheet(s).unwrap(); let mut q = b.within(Rect::new(s, 0, 0, MAX_ROW - 1, MAX_COL - 1)).map(|q| (q.r1, q.c1)); let d = sh.dressed(|i| { let y = &b.styles[i as usize]; y.fill.is_some() || y.border.iter().any(|b| b.0 != 0) }); if d.0 > 0 { let p = q.unwrap_or((0, 0)); q = Some((p.0.max(d.0 - 1), p.1.max(d.1 - 1))) } for k in sh.sparks.keys() { let p = q.unwrap_or((0, 0)); q = Some((p.0.max(k.0), p.1.max(k.1))) } q.map_or(J::Null, |q| json!([0, 0, q.0, q.1])) }
        cmd => { let mut extra = J::Null; let was = protect::before(&d.book, cmd, s); let steps = d.book.undo.len();
            // A cut that is pasted empties the cells it came from, which may be on another sheet.
            let others = if cmd == "paste" { protect::before_all(&d.book) } else { vec![] };
            let on = change(app, d, cmd, a, s, &mut extra)?; if on { tables::after(&mut d.book, cmd, a, s) } if let Some(w) = was { protect::after(&mut d.book, s, w, steps)? } for (k, w) in others { if k != s { protect::after(&mut d.book, k, w, steps)? } } if on { d.rev += 1 } let go = extra["go"].as_u64().map(|x| x as u32).unwrap_or(s); json!({ "state": state(app, d, go), "extra": extra }) }
    })
}
