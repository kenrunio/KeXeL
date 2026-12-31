//! The weekly look for a newer version: when it is due, what counts as newer, and which download is trusted.
use serde_json::json;
use sheets::update::{due, newer, pick};
const DAY: u64 = 24 * 3600;

#[test]
fn nothing_is_checked_in_the_first_week_after_install() {
    let t0 = 1_800_000_000;
    assert!(!due(t0, None, None), "the very first start only notes the date");
    assert!(!due(t0 + 6 * DAY, Some(t0), None));
    assert!(due(t0 + 7 * DAY, Some(t0), None));
}
#[test]
fn after_a_check_the_next_is_a_week_later() {
    let t0 = 1_800_000_000; let last = t0 + 30 * DAY;
    assert!(!due(last + DAY, Some(t0), Some(last)));
    assert!(!due(last + 7 * DAY - 1, Some(t0), Some(last)));
    assert!(due(last + 7 * DAY, Some(t0), Some(last)));
}
#[test]
fn a_version_is_newer_by_its_numbers() {
    assert!(newer("v0.2.0", "0.1.0")); assert!(newer("0.1.1", "0.1.0")); assert!(newer("v1.0.0", "0.9.9")); assert!(newer("0.10.0", "0.9.0"));
    assert!(!newer("v0.1.0", "0.1.0")); assert!(!newer("0.0.9", "0.1.0")); assert!(!newer("nonsense", "0.1.0")); assert!(!newer("", "0.1.0"));
}
#[test]
fn only_this_programs_own_installer_on_github_is_offered() {
    let rel = |url: &str| json!({ "tag_name": "v0.2.0", "assets": [{ "name": "notes.txt", "browser_download_url": "https://github.com/kenrunio/KeXeL/releases/download/v0.2.0/notes.txt" }, { "name": "KeXeL_0.2.0_x64-setup.exe", "browser_download_url": url, "digest": "sha256:abc" }] });
    let good = "https://github.com/kenrunio/KeXeL/releases/download/v0.2.0/KeXeL_0.2.0_x64-setup.exe";
    let p = pick(&rel(good)).unwrap(); assert_eq!((p.version.as_str(), p.url.as_str(), p.sha256.as_deref()), ("0.2.0", good, Some("abc")));
    assert!(pick(&rel("https://example.com/KeXeL_0.2.0_x64-setup.exe")).is_none());
    assert!(pick(&rel("https://github.com/someone/else/releases/download/v0.2.0/KeXeL_0.2.0_x64-setup.exe")).is_none());
    assert!(pick(&json!({ "tag_name": "v0.2.0", "assets": [] })).is_none());
    assert!(pick(&json!({ "tag_name": "v0.2.0", "draft": true, "assets": rel(good)["assets"] })).is_none());
}
#[test]
fn a_fresh_install_is_not_checked_and_remembers_when_it_started() {
    let f = std::env::temp_dir().join(format!("kexel_update_settings_{}.json", std::process::id())); let _ = std::fs::remove_file(&f); std::env::set_var("KEXEL_SETTINGS", &f);
    let a = sheets::App::new(None); let r = sheets::handle(&a, "update_check", &json!({})).unwrap();
    assert_eq!(r["due"], json!(false)); assert!(sheets::prefs::all()["first"].as_u64().unwrap() > 1_700_000_000);
    // Switched off, it is never due, however long ago the install was.
    sheets::prefs::keep(&json!({ "first": 1_700_000_000u64, "updates": false })).unwrap(); assert_eq!(sheets::handle(&a, "update_check", &json!({})).unwrap()["due"], json!(false));
    let _ = std::fs::remove_file(&f);
}
