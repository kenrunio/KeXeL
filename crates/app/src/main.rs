#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use sheets::{handle, App, Held};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{Manager, WindowEvent};
static LEAVE: AtomicBool = AtomicBool::new(false);
#[tauri::command(async)]
fn call(app: tauri::State<'_, Arc<App>>, cmd: String, args: serde_json::Value) -> Result<serde_json::Value, String> { handle(&app, &cmd, &args) }
#[tauri::command]
fn leave(a: tauri::AppHandle) { LEAVE.store(true, Ordering::SeqCst); a.exit(0) }
#[tauri::command]
fn browse(url: String) -> Result<(), String> {
    if !["https://", "http://", "mailto:"].iter().any(|p| url.to_lowercase().starts_with(p)) || url.contains(['"', '\n', '\r', '\0']) { return Err("That link cannot be opened.".into()); }
    std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", &url]).spawn().map(|_| ()).map_err(|e| e.to_string())
}
/// Saves the pages laid out for printing as a PDF. The page is `wide` by `high` inches and has its own margins.
#[tauri::command(async)]
fn pdf(w: tauri::WebviewWindow, path: std::path::PathBuf, wide: f64, high: f64) -> Result<(), String> {
    use webview2_com::{Microsoft::Web::WebView2::Win32::*, PrintToPdfCompletedHandler}; use windows::core::{Interface, HSTRING};
    let tmp = path.with_extension("saving~"); let to = HSTRING::from(tmp.as_os_str()); let (tx, rx) = std::sync::mpsc::channel(); let end = tx.clone(); let bad = |e: String| format!("{} could not be saved: {e}", path.display());
    w.with_webview(move |v| { let go = || -> windows::core::Result<()> { unsafe {
        let s = v.environment().cast::<ICoreWebView2Environment6>()?.CreatePrintSettings()?; s.SetPageWidth(wide.min(high))?; s.SetPageHeight(wide.max(high))?; s.SetOrientation(if wide > high { COREWEBVIEW2_PRINT_ORIENTATION_LANDSCAPE } else { COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT })?; s.SetMarginTop(0.0)?; s.SetMarginBottom(0.0)?; s.SetMarginLeft(0.0)?; s.SetMarginRight(0.0)?; s.SetShouldPrintBackgrounds(true)?; s.SetShouldPrintHeaderAndFooter(false)?;
        v.controller().CoreWebView2()?.cast::<ICoreWebView2_7>()?.PrintToPdf(&to, &s, &PrintToPdfCompletedHandler::create(Box::new(move |r, ok| { let _ = tx.send(match r { Ok(()) if ok => Ok(()), Ok(()) => Err("the file could not be written. If it is open in another program, close it there first".to_string()), Err(e) => Err(e.message()) }); Ok(()) }))) } }; if let Err(e) = go() { let _ = end.send(Err(e.message())); } }).map_err(|e| bad(e.to_string()))?;
    let done = rx.recv_timeout(std::time::Duration::from_secs(300)).unwrap_or(Err("it took too long".into())).and_then(|_| std::fs::rename(&tmp, &path).map_err(|e| e.to_string())); if done.is_err() { let _ = std::fs::remove_file(&tmp); } done.map_err(bad)
}
fn main() {
    let open = std::env::args_os().nth(1).map(std::path::PathBuf::from).filter(|p| p.is_file());
    tauri::Builder::default().manage(App::new(open)).invoke_handler(tauri::generate_handler![call, leave, browse, pdf])
        .setup(|a| { tauri::WebviewWindowBuilder::new(a, "main", tauri::WebviewUrl::App("index.html".into())).title("KeXeL").inner_size(1280.0, 800.0).min_inner_size(640.0, 420.0).decorations(false).maximized(true).disable_drag_drop_handler().build()?; Ok(()) })
        .on_window_event(|w, e| if let WindowEvent::CloseRequested { api, .. } = e { let d = w.state::<Arc<App>>().inner().clone(); let dirty = { let d = d.doc.get(); d.rev != d.saved }; if dirty && !LEAVE.load(Ordering::SeqCst) { api.prevent_close(); if let Some(v) = w.get_webview_window("main") { let _ = v.eval("askToClose()"); } } })
        .run(tauri::generate_context!()).expect("the window could not be opened")
}
