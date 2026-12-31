//! What someone has set for this program, kept in one small file for every window.
use crate::{t, App, Held, Res};
use serde_json::{json, Value as J};
use std::path::PathBuf;
use std::sync::Arc;

/// The program's own folder under `%APPDATA%` or `%LOCALAPPDATA%`. The program was called Kenny Sheets, then Kexcel,
/// before it was named KeXeL: a folder of an earlier name is moved over the first time, and used as it is if it cannot be moved.
pub fn home(var: &str) -> PathBuf { let base = PathBuf::from(std::env::var(var).unwrap_or(".".into())); let new = base.join("KeXeL"); if new.exists() { return new } for old in ["Kexcel", "Kenny Sheets"] { let old = base.join(old); if old.exists() { return if std::fs::rename(&old, &new).is_ok() { new } else { old } } } new }
fn file() -> PathBuf { std::env::var("KEXEL_SETTINGS").map(PathBuf::from).unwrap_or_else(|_| home("APPDATA").join("settings.json")) }
/// Read afresh each time, because another window may have changed it.
pub fn all() -> J { std::fs::read(file()).ok().and_then(|d| serde_json::from_slice(&d).ok()).filter(J::is_object).unwrap_or(json!({})) }
/// Changes only what is named. Something set to nothing goes back to how the program comes.
pub fn keep(new: &J) -> Res<J> {
    // One change at a time: each reads the file, changes it and puts it back.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(()); let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut j = all(); for (k, v) in new.as_object().into_iter().flatten() { if v.is_null() { j.as_object_mut().unwrap().remove(k); } else { j[k] = v.clone() } }
    let p = file(); let bad = |e: std::io::Error| format!("Your preferences could not be saved: {e}"); if let Some(d) = p.parent() { std::fs::create_dir_all(d).map_err(bad)? } let tmp = p.with_extension(format!("{}~", std::process::id())); std::fs::write(&tmp, j.to_string()).map_err(bad)?; std::fs::rename(&tmp, &p).map_err(bad)?; Ok(j)
}
/// The name put on comments: the one chosen here, else the one Office uses, else the Windows user name.
pub fn author() -> String { all()["name"].as_str().map(str::trim).filter(|x| !x.is_empty()).map(String::from).or_else(office_name).or_else(|| std::env::var("USERNAME").ok()).unwrap_or_else(|| "Me".into()) }
#[cfg(windows)] fn office_name() -> Option<String> { winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey("Software\\Microsoft\\Office\\Common\\UserInfo").ok()?.get_value::<String, _>("UserName").ok().filter(|x| !x.trim().is_empty()) }
#[cfg(not(windows))] fn office_name() -> Option<String> { None }
/// Puts a workbook at the head of File's list of recent ones.
pub fn recent(p: &std::path::Path) { let me = p.to_string_lossy().to_string(); let mut v: Vec<String> = all()["recent"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).filter(|x| !x.eq_ignore_ascii_case(&me)).collect(); v.insert(0, me); v.truncate(12); let _ = keep(&json!({ "recent": v })); }
pub fn card() -> bool { all()["card"].as_bool().unwrap_or(true) }
/// The folder Excel is set to start in, if it is on this computer.
#[cfg(windows)] fn excel_folder() -> Option<PathBuf> { winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey("Software\\Microsoft\\Office\\16.0\\Excel\\Options").ok()?.get_value::<String, _>("DefaultPath").ok().map(PathBuf::from).filter(|p| p.is_dir()) }
#[cfg(not(windows))] fn excel_folder() -> Option<PathBuf> { None }
/// A file window that starts in the chosen folder, or where Excel does.
pub fn dialog() -> rfd::FileDialog { let f = rfd::FileDialog::new(); match all()["folder"].as_str().map(PathBuf::from).filter(|p| p.is_dir()).or_else(excel_folder) { Some(p) => f.set_directory(p), None => f } }

fn check(k: &str, v: &J) -> Res<()> {
    let ok = v.is_null() || match k {
        "rc" | "card" | "autosave" | "versions" | "complete" | "updates" => v.is_boolean(),
        "enter" => matches!(v.as_str(), Some("down" | "right" | "up" | "left" | "stay")),
        "font" => v.as_str().map_or(false, |x| !x.trim().is_empty() && x.len() < 64 && !x.contains(['"', '\\'])),
        "size" => v.as_f64().map_or(false, |x| (6.0..=72.0).contains(&x)),
        "format" => matches!(v.as_str(), Some("xlsx" | "xls" | "csv")),
        "name" => v.as_str().map_or(false, |x| x.trim().chars().count() <= 64),
        "folder" => { if !v.as_str().map_or(false, |p| PathBuf::from(p).is_dir()) { return Err("That folder is not there.".into()); } true }
        _ => return Err(format!("There is no preference called {k}.")),
    };
    if ok { Ok(()) } else { Err(match k { "size" => "Choose a size from 6 to 72.", _ => "That cannot be used here." }.into()) }
}
/// The settings with what the window needs to describe them.
fn shown() -> J { let mut j = all(); j["excel_folder"] = json!(excel_folder()); j["office_name"] = json!(office_name()); j["author"] = json!(author()); j["version"] = json!(crate::update::MINE); j["cores"] = json!(std::thread::available_parallelism().map_or(1, |n| n.get())); j }
pub fn handle(app: &Arc<App>, cmd: &str, a: &J) -> Option<Res<J>> {
    Some(match cmd {
        "prefs" => Ok(shown()),
        "prefs_set" => (|| { for (k, v) in a.as_object().ok_or("Nothing to set.")? { check(k, v)? } let j = keep(a)?;
            // Turning the card back on sends null (the default), so any mention of it counts.
            if a.get("card").is_some() { app.doc.get().book.accel = app.card.get().and_then(|c| c.0.clone()).filter(|_| card()) } let _ = j; Ok(shown()) })(),
        "pick_folder" => Ok(match dialog().set_title(t(a, "title")).pick_folder() { Some(p) => json!({ "path": p }), None => json!({ "cancelled": true }) }),
        _ => return None,
    })
}
