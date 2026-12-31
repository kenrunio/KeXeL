//! Saving as you go, and the earlier versions of a workbook.
//!
//! Every so often while someone works, a copy of the workbook is kept in a folder of its own, so any
//! earlier state can be opened again, and a new workbook that was never saved can be got back after a
//! crash. A workbook that already has an .xlsx file is also saved into that file as changes are made.
use crate::{n, prefs, save, state, t, App, Doc, Held, Res};
use serde_json::{json, Value as J};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// How long, at least, between two kept copies while someone is typing.
const EVERY: u64 = 60;

/// Where earlier versions are kept: beside the settings. They used to be under `%LOCALAPPDATA%`, in a folder with the
/// program's name, which is where the installer puts the program itself; versions found there are moved over once.
pub fn base() -> PathBuf {
    if let Ok(p) = std::env::var("KEXEL_VERSIONS") { return PathBuf::from(p) } let new = crate::prefs::home("APPDATA").join("Versions"); if new.exists() { return new }
    let local = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or(".".into())); for old in ["KeXeL", "Kexcel", "Kenny Sheets"] { let old = local.join(old).join("Versions"); if old.exists() { if let Some(up) = new.parent() { let _ = std::fs::create_dir_all(up); } return if std::fs::rename(&old, &new).is_ok() { new } else { old } } } new
}
pub fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
/// A number for a new workbook's folder: the time in milliseconds, never the same twice.
pub fn fresh() -> u64 { static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0); let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64); let p = LAST.fetch_max(t, std::sync::atomic::Ordering::SeqCst); if p >= t { LAST.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1 } else { t } }
fn fnv(s: &str) -> u32 { let mut h: u32 = 0x811c9dc5; for b in s.bytes() { h ^= b as u32; h = h.wrapping_mul(0x01000193) } h }
/// The folder for this workbook: named after its file, or after when an unsaved one was started.
pub fn folder(d: &Doc) -> PathBuf {
    base().join(match &d.path { Some(p) => format!("{} {:08x}", p.file_stem().map_or("Book".into(), |x| x.to_string_lossy().to_string()), fnv(&p.to_string_lossy().to_lowercase())), None => format!("Unsaved {}", d.born) })
}
/// Whether the setting to save into the file as changes are made is on. It is unless turned off.
pub fn on() -> bool { prefs::all()["autosave"].as_bool().unwrap_or(true) }
/// Whether earlier versions are kept. They are not unless turned on in Preferences.
pub fn keeping() -> bool { prefs::all()["versions"].as_bool().unwrap_or(false) }

/// Keeps a copy of the workbook as it is now, unless the last one was of this same state.
pub fn keep(d: &mut Doc, pics: &files::Pics) -> Res<()> {
    if d.kept.0 == d.rev || !keeping() { return Ok(()); }
    // Once it has a file, the copies kept while it had none are not needed.
    if d.path.is_some() { let u = base().join(format!("Unsaved {}", d.born)); if u.is_dir() { let _ = std::fs::remove_dir_all(u); } }
    let dir = folder(d); let bad = |e: std::io::Error| format!("A copy could not be kept: {e}"); std::fs::create_dir_all(&dir).map_err(bad)?;
    std::fs::write(dir.join("book.txt"), d.path.as_ref().map_or(String::new(), |p| p.display().to_string())).map_err(bad)?;
    let data = files::save_with(&d.book, pics)?; let at = now().max(d.kept.1 + 1); let tmp = dir.join(format!("{at}.saving~")); std::fs::write(&tmp, &data).map_err(bad)?; std::fs::rename(&tmp, dir.join(format!("{at}.xlsx"))).map_err(bad)?;
    d.kept = (d.rev, at); thin(&dir); Ok(())
}
fn stamps(dir: &Path) -> Vec<(u64, u64)> {
    let mut v: Vec<(u64, u64)> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| { let p = e.path(); (p.extension()? == "xlsx").then_some(())?; Some((p.file_stem()?.to_str()?.parse().ok()?, e.metadata().ok()?.len())) }).collect(); v.sort_by(|a, b| b.0.cmp(&a.0)); v
}
/// Which copies to keep, newest first: every one from the last hour, one in each ten minutes of the last
/// day, one a day before that, and no more than 300 in all.
pub fn chosen(at: &[u64], now: u64) -> Vec<u64> {
    let mut seen = std::collections::HashSet::new(); let mut o = vec![];
    for &t in at { let age = now.saturating_sub(t); let slot = if age < 3600 { (0, t) } else if age < 86_400 { (1, t / 600) } else { (2, t / 86_400) }; if seen.insert(slot) && o.len() < 300 { o.push(t) } } o
}
/// The most the copies of one workbook may take, and of all workbooks together. Past it the oldest go.
const ONE: u64 = 500 << 20; const ALL: u64 = 2 << 30;
fn thin(dir: &Path) {
    let all = stamps(dir); let keep = chosen(&all.iter().map(|x| x.0).collect::<Vec<_>>(), now()); let mut used = 0;
    // Newest first: the newest copy is always kept, however big.
    for (i, (t, z)) in all.iter().enumerate() { if keep.contains(t) && (i == 0 || used + z <= ONE) { used += z } else { let _ = std::fs::remove_file(dir.join(format!("{t}.xlsx"))); } }
    let mut every: Vec<(u64, u64, PathBuf)> = std::fs::read_dir(base()).into_iter().flatten().flatten().flat_map(|e| { let p = e.path(); stamps(&p).into_iter().enumerate().map(move |(i, (t, z))| (if i == 0 { u64::MAX } else { t }, z, p.join(format!("{t}.xlsx")))) }).collect();
    every.sort_by(|a, b| b.0.cmp(&a.0)); let mut used = 0; for (_, z, p) in every { used += z; if used > ALL { let _ = std::fs::remove_file(p); } }
}
fn safe(x: &str) -> Res<&str> { if x.is_empty() || x.contains(['/', '\\', ':']) || x.contains("..") { Err("That version is not there.".into()) } else { Ok(x) } }

/// The versions of this workbook, and unsaved workbooks that were left behind by other windows.
fn list(d: &Doc) -> J {
    let mine = folder(d); let v: Vec<J> = stamps(&mine).iter().map(|(t, z)| json!({ "at": t, "size": z })).collect();
    let others: Vec<J> = std::fs::read_dir(base()).into_iter().flatten().flatten().filter(|e| e.path() != mine && e.file_name().to_string_lossy().starts_with("Unsaved ")).filter_map(|e| { let s = stamps(&e.path()); let (t, z) = *s.first()?;
        // Unsaved workbooks are kept for a month.
        if now().saturating_sub(t) > 30 * 86_400 { let _ = std::fs::remove_dir_all(e.path()); return None; } Some(json!({ "folder": e.file_name().to_string_lossy(), "at": t, "size": z, "count": s.len() })) }).collect();
    json!({ "versions": v, "unsaved": others, "folder": mine, "autosave": on(), "keeping": keeping(), "to_file": d.path.as_ref().map_or(false, |p| p.extension().map_or(false, |e| e.eq_ignore_ascii_case("xlsx"))) })
}

pub fn handle(app: &Arc<App>, cmd: &str, a: &J) -> Option<Res<J>> {
    match cmd {
        "versions" => Some(Ok(list(&app.doc.get()))),
        // Puts an earlier version in place of what is open. The file on disk is changed only when it is next saved.
        "version_open" => Some((|| {
            let at = a["at"].as_u64().ok_or("missing at")?; let mut d = app.doc.get(); let from = if a["folder"].is_string() { base().join(safe(t(a, "folder"))?) } else { folder(&d) };
            let p = from.join(format!("{at}.xlsx")); if !p.is_file() { return Err("That version is not there any more.".into()); }
            if a["folder"].is_string() && (d.rev != d.saved || d.path.is_some()) { drop(d); return std::env::current_exe().and_then(|e| std::process::Command::new(e).arg(&p).spawn()).map(|_| json!({ "elsewhere": true })).map_err(|e| format!("A new window could not be opened: {e}")); }
            let o = files::with_card(d.book.accel.clone(), || files::open_xlsx(&std::fs::read(&p).map_err(|e| format!("That version could not be read: {e}"))?))?; let s = d.book.order()[0]; let old = std::mem::replace(&mut d.book, o.book); d.book.accel = old.accel.clone();
            d.rev += 1; d.lost = o.lost; d.frozen = o.frozen; d.rules.clear(); if let Some(b) = t(a, "folder").strip_prefix("Unsaved ").and_then(|x| x.parse().ok()) { d.born = b } let s = if d.book.sheet(s).is_some() { s } else { d.book.order()[0] }; Ok(json!({ "state": state(app, &d, s) }))
        })()),
        "version_forget" => Some((|| { let d = app.doc.get(); let dir = base().join(safe(t(a, "folder"))?); drop(d); if !dir.join("book.txt").is_file() { return Err("That is not a kept workbook.".into()); } std::fs::remove_dir_all(&dir).map(|_| json!({})).map_err(|e| format!("It could not be removed: {e}")) })()),
        // Called by the window a moment after each change.
        "autosave" => Some((|| {
            let s = n(a, "s")?; let mut d = app.doc.get(); let p = d.path.clone().filter(|p| p.extension().map_or(false, |e| e.eq_ignore_ascii_case("xlsx")));
            let unchanged = |d: &Doc, p: &Path| d.stamp.map_or(true, |a| std::fs::metadata(p).and_then(|m| m.modified()).map_or(true, |b| a == b));
            let to_file = on() && d.rev != d.saved && d.lost.is_empty() && p.as_ref().map_or(false, |p| unchanged(&d, p)); let copy = keeping() && d.kept.0 != d.rev && now() >= d.kept.1 + EVERY;
            if !to_file && !copy { return Ok(json!({ "pending": keeping() && d.kept.0 != d.rev })); }
            if a["pics"].is_null() && crate::on(a, "draws") { let v = crate::charts::shots(&d.book); if v.as_array().map_or(false, |v| !v.is_empty()) { return Ok(json!({ "draw": v })); } }
            let pics = crate::pics(a); let mut saved = false;
            // A file open in Excel cannot be written to: that is said once, and the copy is still kept.
            let mut note = None; if to_file { match save(app, &mut d, p.unwrap(), false, s, &pics) { Ok(w) => saved = w.is_none(), Err(e) => note = Some(e) } }
            if copy || saved { keep(&mut d, &pics)?; }
            Ok(json!({ "state": state(app, &d, s), "saved": saved, "note": note, "pending": (keeping() && d.kept.0 != d.rev) || note.is_some() }))
        })()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::chosen;
    #[test]
    fn keeps_fewer_as_they_age() {
        let now = 10 * 86_400;
        // Every minute for three days.
        let all: Vec<u64> = (0..3 * 1440).map(|i| now - i * 60).collect(); let k = chosen(&all, now);
        assert_eq!(k.iter().filter(|t| now - **t < 3600).count(), 60);
        assert!((138..=140).contains(&k.iter().filter(|t| (3600..86_400).contains(&(now - **t))).count()));
        assert!(k.iter().filter(|t| now - **t >= 86_400).count() <= 3);
        assert_eq!(k[0], now);
    }
}
