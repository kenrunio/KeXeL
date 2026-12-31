//! The same window in an ordinary browser, for testing. Listens on this computer only.
use sheets::{handle, App};
fn main() {
    // Its own preferences, so testing never changes the real ones.
    if std::env::var_os("KEXEL_SETTINGS").is_none() { std::env::set_var("KEXEL_SETTINGS", std::env::temp_dir().join("kexel_dev_settings.json")) }
    if std::env::var_os("KEXEL_VERSIONS").is_none() { std::env::set_var("KEXEL_VERSIONS", std::env::temp_dir().join("kexel_dev_versions")) }
    let port = std::env::var("PORT").unwrap_or("8791".into()); let host = format!("127.0.0.1:{port}"); let app = App::new(std::env::args_os().nth(1).map(Into::into)); let srv = std::sync::Arc::new(tiny_http::Server::http(&host).unwrap()); println!("http://localhost:{port}");
    let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
    // Enough that Esc's stop still gets in while a calculation holds the workbook and other requests wait for it.
    let hands: Vec<_> = (0..32).map(|_| { let (srv, app, ui, port) = (srv.clone(), app.clone(), ui.clone(), port.clone()); std::thread::spawn(move || for mut q in srv.incoming_requests() {
        let head = |n: &'static str| q.headers().iter().find(|h| h.field.equiv(n)).map(|h| h.value.to_string()); let own = |x: &str| x == format!("localhost:{port}") || x == format!("127.0.0.1:{port}");
        // Another web page must not be able to reach this through the browser.
        if !head("Host").map_or(false, |h| own(&h)) || head("Origin").map_or(false, |o| !own(o.trim_start_matches("http://"))) { let _ = q.respond(tiny_http::Response::empty(403)); continue; }
        let url = q.url().split('?').next().unwrap().to_string(); let kind = |t: &str| tiny_http::Header::from_bytes("Content-Type", t).unwrap();
        if let Some(cmd) = url.strip_prefix("/api/") { let mut x = String::new(); let _ = q.as_reader().read_to_string(&mut x); let r = handle(&app, cmd, &serde_json::from_str(&x).unwrap_or_default()); let (c, j) = match r { Ok(j) => (200, j), Err(e) => (400, serde_json::json!(e)) }; let _ = q.respond(tiny_http::Response::from_string(j.to_string()).with_status_code(c).with_header(kind("application/json"))); continue; }
        let f = if url == "/" { "index.html" } else { &url[1..] }; let ok = f.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)); let t = match f.rsplit('.').next() { Some("css") => "text/css", Some("js") => "text/javascript", Some("svg") => "image/svg+xml", _ => "text/html; charset=utf-8" };
        let _ = match std::fs::read(ui.join(f)) { Ok(d) if ok => q.respond(tiny_http::Response::from_data(d).with_header(kind(t)).with_header(tiny_http::Header::from_bytes("Cache-Control", "no-store").unwrap())), _ => q.respond(tiny_http::Response::empty(404)) };
    }) }).collect(); for h in hands { let _ = h.join(); }
}
