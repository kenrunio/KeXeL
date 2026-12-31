//! Looks once a week for a newer KeXeL on GitHub and offers to install it.
//!
//! Nothing is asked in the first week after the program first starts, and then at most once a week. The only
//! address ever fetched is this program's own releases page; the only file ever run is its own installer from there.
use crate::{prefs, t, App, Held, Res};
use serde_json::{json, Value as J};
use std::sync::Arc;

const WEEK: u64 = 7 * 24 * 3600;
const LATEST: &str = "https://api.github.com/repos/kenrunio/KeXeL/releases/latest";
const FROM: &str = "https://github.com/kenrunio/KeXeL/releases/download/";
pub const MINE: &str = env!("CARGO_PKG_VERSION");
pub struct Found { pub version: String, pub url: String, pub sha256: Option<String> }

/// `first` is when the program first started on this computer, `last` when it last looked.
pub fn due(now: u64, first: Option<u64>, last: Option<u64>) -> bool { let Some(first) = first else { return false }; now.saturating_sub(first) >= WEEK && last.map_or(true, |l| now.saturating_sub(l) >= WEEK) }
fn numbers(v: &str) -> Option<Vec<u64>> { let v = v.trim().trim_start_matches(['v', 'V']); let n: Option<Vec<u64>> = v.split('.').map(|p| p.parse().ok()).collect(); n.filter(|n| (2..=4).contains(&n.len())) }
pub fn newer(found: &str, mine: &str) -> bool { match (numbers(found), numbers(mine)) { (Some(a), Some(b)) => a > b, _ => false } }
/// The installer of a published release, and only from this program's own releases.
pub fn pick(j: &J) -> Option<Found> {
    if j["draft"] == true || j["prerelease"] == true { return None } let version = t(j, "tag_name").trim_start_matches(['v', 'V']).to_string(); numbers(&version)?;
    let a = j["assets"].as_array()?.iter().find(|a| t(a, "name").ends_with("-setup.exe"))?; let url = t(a, "browser_download_url").to_string();
    if !url.starts_with(FROM) || !url.ends_with("-setup.exe") || url.contains(['"', ' ', '\n', '\r', '?', '#', '%']) || url.contains("..") { return None }
    Some(Found { version, url, sha256: t(a, "digest").strip_prefix("sha256:").map(|h| h.to_lowercase()) })
}
fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
fn curl(args: &[&str]) -> Res<Vec<u8>> {
    let mut c = std::process::Command::new("curl.exe"); c.args(["-sS", "-L", "--fail", "--proto", "=https", "--proto-redir", "=https", "-A", "KeXeL"]).args(args);
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
    let o = c.output().map_err(|e| format!("The web could not be reached: {e}"))?; if !o.status.success() { return Err(String::from_utf8_lossy(&o.stderr).trim().trim_start_matches("curl: ").to_string()); } Ok(o.stdout)
}
/// No release published yet is the same as nothing newer.
fn latest() -> Res<Option<Found>> { let d = match curl(&["--max-time", "20", "--max-filesize", "2000000", "-H", "Accept: application/vnd.github+json", "--", LATEST]) { Err(e) if e.contains("error: 404") => return Ok(None), r => r? }; let j: J = serde_json::from_slice(&d).map_err(|_| "GitHub's answer could not be read.")?; Ok(pick(&j).filter(|f| newer(&f.version, MINE))) }
#[cfg(windows)] fn sha256(p: &std::path::Path) -> Option<String> { use std::os::windows::process::CommandExt; let o = std::process::Command::new("certutil.exe").arg("-hashfile").arg(p).arg("SHA256").creation_flags(0x0800_0000).output().ok()?; String::from_utf8_lossy(&o.stdout).lines().map(|l| l.replace(' ', "").to_lowercase()).find(|l| l.len() == 64 && l.chars().all(|c| c.is_ascii_hexdigit())) }
#[cfg(not(windows))] fn sha256(_: &std::path::Path) -> Option<String> { None }
/// How many KeXeL windows are open, this one included. Each window is its own program, and the installer closes them all.
#[cfg(windows)] fn windows_open() -> usize { use std::os::windows::process::CommandExt; std::process::Command::new("tasklist.exe").args(["/FI", "IMAGENAME eq kexel.exe", "/FO", "CSV", "/NH"]).creation_flags(0x0800_0000).output().map_or(1, |o| String::from_utf8_lossy(&o.stdout).lines().filter(|l| l.to_lowercase().starts_with("\"kexel.exe\"")).count()) }
#[cfg(not(windows))] fn windows_open() -> usize { 1 }

/// Fetches the installer, checks it is the file GitHub describes, and starts it. The window then closes itself.
fn install(app: &Arc<App>, a: &J) -> Res<J> {
    let dirty = { let d = app.doc.get(); d.rev != d.saved }; if dirty && a["anyway"] != true { return Ok(json!({ "unsaved": true })); }
    if windows_open() > 1 { return Err("Close your other KeXeL windows first: installing closes them all, and they may have work that is not saved.".into()); }
    let f = latest()?.ok_or("There is no newer version to install.")?; let dir = std::env::temp_dir().join("KeXeL update"); std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?; let p = dir.join(format!("KeXeL_{}_x64-setup.exe", f.version)); let _ = std::fs::remove_file(&p);
    const BAD: &str = "The download did not arrive whole, so nothing was installed. Try again later.";
    curl(&["--max-time", "600", "--max-filesize", "200000000", "-o", &p.to_string_lossy(), "--", &f.url]).map_err(|e| format!("The new version could not be downloaded: {e}"))?;
    let head = std::fs::read(&p).map_err(|_| BAD)?; if head.len() < 1_000_000 || !head.starts_with(b"MZ") { let _ = std::fs::remove_file(&p); return Err(BAD.into()); }
    if let Some(want) = &f.sha256 { if sha256(&p).as_deref() != Some(want.as_str()) { let _ = std::fs::remove_file(&p); return Err(BAD.into()); } }
    // /P shows only a progress bar, /R opens KeXeL again when it is done.
    std::process::Command::new(&p).args(["/P", "/R"]).spawn().map_err(|e| format!("The installer could not be started: {e}"))?; Ok(json!({ "started": true, "version": f.version }))
}
pub fn handle(app: &Arc<App>, cmd: &str, a: &J) -> Option<Res<J>> {
    Some(match cmd {
        // `now: true` is the button in Preferences: it looks whatever the date.
        "update_check" => (|| { let j = prefs::all(); let (n, asked) = (now(), a["now"] == true);
            let (mut first, mut last) = (j["first"].as_u64(), j["checked"].as_u64()); if first.map_or(true, |f| f > n) { first = Some(n); prefs::keep(&json!({ "first": n }))?; } if last.map_or(false, |l| l > n) { last = None }
            if !asked && (j["updates"] == false || !due(n, first, last)) { return Ok(json!({ "due": false, "mine": MINE })); }
            prefs::keep(&json!({ "checked": n }))?; let f = latest()?; Ok(json!({ "due": true, "mine": MINE, "version": f.as_ref().map(|f| f.version.clone()) })) })(),
        "update_install" => install(app, a),
        _ => return None,
    })
}
