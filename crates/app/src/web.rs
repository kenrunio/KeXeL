//! Fetches the pages the web functions ask for, in the background, and recalculates the cells that use them.
//!
//! Pages come with Windows' own curl. Only http and https addresses are fetched, at most a few at a time.
//! A workbook opened from a file asks first, as it could send its addresses anywhere.
use crate::{App, Doc, Held, Res};
use engine::web::Got;
use serde_json::{json, Value as J};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

static FLYING: Mutex<Option<HashSet<String>>> = Mutex::new(None);
const AT_ONCE: usize = 4;
/// Seconds before a page is fetched again: prices change by the minute, pages less often.
fn fresh_for(url: &str) -> u64 { if url.contains("finance.yahoo.com") && !url.contains("period1=") { 120 } else { 3600 } }
fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

fn fetch(url: &str) -> Result<String, String> {
    let mut c = std::process::Command::new("curl.exe");
    c.args(["-sS", "-L", "--compressed", "--max-time", "30", "--max-filesize", "20000000", "--proto", "=http,https", "--proto-redir", "=http,https", "-A", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) KeXeL", "-w", "\n%{http_code}", "--", url]);
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
    let o = c.output().map_err(|e| format!("The web could not be reached: {e}"))?;
    if !o.status.success() { return Err(String::from_utf8_lossy(&o.stderr).trim().trim_start_matches("curl: ").to_string()); }
    let mut body = String::from_utf8_lossy(&o.stdout).into_owned(); let code = body.rfind('\n').map(|i| body.split_off(i)).unwrap_or_default(); let code: u32 = code.trim().parse().unwrap_or(0);
    if !(200..300).contains(&code) { return Err(format!("The site answered {code}.")); } Ok(body)
}
fn hosts(urls: &[String]) -> Vec<String> { let mut h: Vec<String> = urls.iter().filter_map(|u| u.split("://").nth(1)).map(|r| r.split(['/', '?', '#']).next().unwrap_or("").to_lowercase()).collect(); h.sort(); h.dedup(); h }

/// Starts what is wanted or out of date. Returns how many pages are on their way, and the sites waiting for a yes.
fn start(app: &Arc<App>, d: &mut Doc) -> (usize, Vec<String>) {
    let mut want: Vec<String> = std::mem::take(&mut *d.book.web.want.lock().unwrap()).into_iter().collect();
    // Out-of-date pages are forgotten and the cells worked out again: those still in use ask for them anew,
    // showing what they showed meanwhile. Pages nothing uses any more are not fetched again.
    let t = now(); let old: Vec<String> = d.book.web.got.iter().filter(|(u, g)| t >= g.at + fresh_for(u)).map(|x| x.0.clone()).collect();
    if !old.is_empty() { for u in &old { d.book.web.got.remove(u); } let c = engine::web::cells(&d.book); d.book.after(c, false); want.extend(std::mem::take(&mut *d.book.web.want.lock().unwrap())); want.sort(); want.dedup(); }
    if want.is_empty() && FLYING.lock().unwrap().as_ref().map_or(true, |f| f.is_empty()) { return (0, vec![]); }
    if !d.web_ok { let ask = hosts(&want); d.book.web.want.lock().unwrap().extend(want); return (0, ask); }
    let mut held = FLYING.lock().unwrap(); let f = held.get_or_insert_with(HashSet::new); let mut left = vec![];
    for u in want { if f.contains(&u) { continue; } if f.len() >= AT_ONCE { left.push(u); continue; } f.insert(u.clone()); let app = app.clone();
        std::thread::spawn(move || { let r = fetch(&u); let mut d = app.doc.get(); d.book.web.got.insert(u.clone(), Got { body: r.map(Into::into), at: now() }); FLYING.lock().unwrap().as_mut().map(|f| f.remove(&u));
            let b = &mut d.book; let cells = engine::web::cells(b); b.after(cells, false); d.rev += 1; }); }
    let n = f.len(); drop(held); d.book.web.want.lock().unwrap().extend(left); (n, vec![])
}

pub fn handle(app: &Arc<App>, cmd: &str, a: &J) -> Option<Res<J>> {
    Some(match cmd {
        // Asked for by the window after a change, and now and then while web cells exist.
        "web" => { let mut d = app.doc.get(); if a["allow"].as_bool() == Some(true) { d.web_ok = true } if a["again"].as_bool() == Some(true) { d.book.web.got.clear(); let c = engine::web::cells(&d.book); d.book.after(c, false); d.rev += 1; }
            let (n, ask) = start(app, &mut d); let has = !d.book.web.got.is_empty() || n > 0 || !ask.is_empty();
            let failed: Vec<J> = d.book.web.got.iter().filter_map(|(u, g)| g.body.as_ref().err().map(|e| json!({ "url": u, "why": e }))).take(5).collect();
            Ok(json!({ "pending": n, "ask": ask, "rev": d.rev, "has": has, "failed": failed })) }
        _ => return None,
    })
}
