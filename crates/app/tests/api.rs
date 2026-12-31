//! The requests the window makes, without the window.
use serde_json::{json, Value as J};
use sheets::{ai, handle, App};
use std::sync::Arc;
fn app() -> (Arc<App>, u64) { std::env::set_var("KEXEL_SETTINGS", std::env::temp_dir().join("kexel_test_settings.json")); if std::env::var_os("KEXEL_VERSIONS").is_none() { std::env::set_var("KEXEL_VERSIONS", std::env::temp_dir().join(format!("kexel_test_versions_{}", std::process::id()))) } let a = App::new(None); let s = handle(&a, "state", &json!({})).unwrap()["state"]["sheet"]["id"].as_u64().unwrap(); (a, s) }
/// Tests run side by side but share one settings file, so those that change settings take turns.
static SETTINGS: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn turn() -> std::sync::MutexGuard<'static, ()> { SETTINGS.lock().unwrap_or_else(|e| e.into_inner()) }
fn go(a: &Arc<App>, c: &str, x: J) -> J { handle(a, c, &x).unwrap_or_else(|e| panic!("{c}: {e}")) }
fn put(a: &Arc<App>, s: u64, r: u64, rows: &[&[&str]]) { let v: Vec<J> = rows.iter().enumerate().flat_map(|(i, x)| x.iter().enumerate().map(move |(j, t)| json!([r + i as u64, j, t]))).collect(); go(a, "enter", json!({ "s": s, "cells": v })); }
fn col(a: &Arc<App>, s: u64, c: u64, n: u64) -> Vec<String> { let v = go(a, "view", json!({ "s": s, "areas": [[0, c, n - 1, c]] })); (0..n).map(|r| v["cells"].as_array().unwrap().iter().find(|x| x[0] == r).map(|x| x[2].as_str().unwrap_or("#").to_string()).unwrap_or_default()).collect() }

#[test] fn filter_hides_rows_and_subtotal_follows() {
    let (a, s) = app(); put(&a, s, 0, &[&["Kind", "N"], &["a", "1"], &["b", "2"], &["a", "3"]]); put(&a, s, 6, &[&["=SUBTOTAL(9,B2:B4)", "=SUM(B2:B4)"]]);
    go(&a, "filter", json!({ "s": s, "q": [0, 0, 0, 0] })); let ch = go(&a, "choices", json!({ "s": s, "col": 0 })); assert_eq!(ch["v"], json!([["a", 2], ["b", 1]]));
    let st = go(&a, "pick", json!({ "s": s, "col": 0, "keep": ["a"] })); assert_eq!(st["state"]["sheet"]["hr"], json!([[2, 1]])); assert_eq!(col(&a, s, 0, 7)[6], "4"); assert_eq!(col(&a, s, 1, 7)[6], "6");
    go(&a, "undo", json!({ "s": s })); assert_eq!(col(&a, s, 0, 7)[6], "6"); let st = go(&a, "filter", json!({ "s": s, "q": [0, 0, 0, 0] })); assert_eq!(st["state"]["sheet"]["hr"], json!([]));
}
#[test] fn duplicates_and_splitting() {
    let (a, s) = app(); put(&a, s, 0, &[&["x", "1"], &["y", "2"], &["X", "1"], &["z", "3"]]); let r = go(&a, "dedupe", json!({ "s": s, "q": [0, 0, 3, 1], "header": false })); assert_eq!(r["extra"], json!({ "gone": 1, "left": 3 })); assert_eq!(col(&a, s, 0, 4), ["x", "y", "z", ""]);
    let (a, s) = app(); put(&a, s, 0, &[&["Ann, 5"], &["Bo, 6"]]); go(&a, "split", json!({ "s": s, "q": [0, 0, 1, 0], "by": "," })); assert_eq!((col(&a, s, 0, 2), col(&a, s, 1, 2)), (vec!["Ann".into(), "Bo".into()], vec!["5".into(), "6".into()]));
}
/// Excel's own test workbook, with an icon-set rule added, a kind of conditional formatting that is not kept.
fn with_icon_set_rule() -> Vec<u8> {
    use std::io::{Read, Write}; let src = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../files/tests/made_by_excel.xlsx")).unwrap(); let mut z = zip::ZipArchive::new(std::io::Cursor::new(src)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(vec![])); for i in 0..z.len() { let mut f = z.by_index(i).unwrap(); let name = f.name().to_string(); let mut b = vec![]; f.read_to_end(&mut b).unwrap(); if name == "xl/worksheets/sheet1.xml" { b = String::from_utf8(b).unwrap().replace("</sheetData>", "</sheetData><conditionalFormatting sqref=\"H1:H3\"><cfRule type=\"iconSet\" priority=\"9\"><iconSet><cfvo type=\"percent\" val=\"0\"/><cfvo type=\"percent\" val=\"50\"/></iconSet></cfRule></conditionalFormatting>").into_bytes(); } out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap(); out.write_all(&b).unwrap(); }
    out.finish().unwrap().into_inner()
}
#[test] fn saving_warns_before_it_drops_anything() {
    let (a, _) = app(); let dir = std::env::temp_dir().join("kexel_save"); std::fs::create_dir_all(&dir).unwrap(); let p = dir.join("x.xlsx"); std::fs::write(&p, with_icon_set_rule()).unwrap(); let before = std::fs::read(&p).unwrap();
    let r = go(&a, "open", json!({ "path": p })); let s = r["state"]["sheet"]["id"].as_u64().unwrap(); assert_eq!(r["state"]["lost"][0], "some conditional formatting"); assert_eq!(r["state"]["sheet"]["charts"][0]["kind"], "col"); put(&a, s, 9, &[&["new"]]);
    assert_eq!(go(&a, "save", json!({ "s": s }))["warn"], "lost"); assert_eq!(std::fs::read(&p).unwrap(), before, "nothing written without a yes"); let r = go(&a, "save", json!({ "s": s, "sure": true })); assert_eq!(r["state"]["dirty"], false);
    let b = files::open_xlsx(&std::fs::read(&p).unwrap()).unwrap().book; assert_eq!(b.input(b.order()[0], 9, 0), "new"); std::fs::write(&p, &before).unwrap(); let f = std::fs::File::options().write(true).open(&p).unwrap(); f.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000)).unwrap(); assert_eq!(go(&a, "save", json!({ "s": s }))["warn"], "changed");
}
#[test] fn formats_places_and_rules() {
    let (a, s) = app(); put(&a, s, 0, &[&["1.234"], &["5"], &["9"]]); let f = |p: J| go(&a, "format", json!({ "s": s, "areas": [[0, 0, 2, 0]], "p": p }));
    f(json!({ "fmt": "#,##0.00" })); assert_eq!(col(&a, s, 0, 3), ["1.23", "5.00", "9.00"]); f(json!({ "places": 1 })); assert_eq!(col(&a, s, 0, 1), ["1.234"]); for _ in 0..3 { f(json!({ "places": -1 })); } assert_eq!(col(&a, s, 0, 3), ["1", "5", "9"]);
    go(&a, "rule", json!({ "s": s, "q": [0, 0, 2, 0], "rule": { "kind": "gt", "a": "=A2", "fill": "#ff0000" } })); let v = go(&a, "view", json!({ "s": s, "areas": [[0, 0, 2, 0]] })); let hit: Vec<bool> = v["cells"].as_array().unwrap().iter().map(|c| c[7]["fill"] == "#ff0000").collect(); assert_eq!(hit, [false, false, true]);
}
#[test] fn ai_changes_are_one_undo_step_and_all_or_nothing() {
    let (a, s) = app(); put(&a, s, 0, &[&["2"], &["3"]]); let plan = json!({ "new_sheets": ["Notes"], "changes": [{ "sheet": "Sheet1", "range": "B1:B2", "input": "=A1*10" }, { "sheet": "Notes", "range": "A1", "input": "=SUM(Sheet1!B:B)" }], "formats": [{ "sheet": "Sheet1", "range": "B1:B2", "bold": true, "italic": null, "fill": "#ffff00", "color": null, "number_format": "0.0" }] });
    ai::apply(&a, &plan).unwrap(); assert_eq!(col(&a, s, 1, 2), ["20.0", "30.0"]); let st = go(&a, "undo", json!({ "s": s })); assert_eq!(st["state"]["sheets"].as_array().unwrap().len(), 3); assert_eq!(col(&a, s, 1, 2), ["", ""]);
    let bad = json!({ "changes": [{ "sheet": "Sheet1", "range": "C1", "input": "5" }, { "sheet": "Sheet1", "range": "C2", "input": "=SUM(" }] }); assert!(ai::apply(&a, &bad).is_err()); assert_eq!(col(&a, s, 2, 2), ["", ""]);
}
#[test] fn copying_out_and_in_and_moving_cells() {
    let (a, s) = app(); put(&a, s, 0, &[&["1", "=A1+1"], &["2", "=A2+1"]]); let t = go(&a, "copy", json!({ "s": s, "q": [0, 0, 1, 1] }))["extra"]["text"].clone(); assert_eq!(t, "1\t2\r\n2\t3\r\n"); go(&a, "paste", json!({ "s": s, "q": [4, 0, 4, 0], "text": t })); assert_eq!(go(&a, "cell", json!({ "s": s, "r": 5, "c": 1 }))["input"], "=A6+1");
    go(&a, "paste", json!({ "s": s, "q": [8, 0, 8, 0], "text": "x\t\"two\nlines\"\n=1+1\t5%" })); assert_eq!(col(&a, s, 0, 10)[9], "=1+1"); assert_eq!(col(&a, s, 1, 10)[8..], ["two\nlines".to_string(), "5%".into()]);
    go(&a, "shift", json!({ "s": s, "q": [0, 0, 0, 0], "way": "down", "insert": true })); assert_eq!(go(&a, "cell", json!({ "s": s, "r": 0, "c": 1 }))["input"], "=A2+1"); assert_eq!(go(&a, "edge", json!({ "s": s, "r": 1, "c": 0, "dr": 1, "dc": 0 })), json!([2, 0]));
}
#[test] fn adding_up_a_selection_without_numbers() { let (a, s) = app(); put(&a, s, 0, &[&["x"], &["y"]]); let v = go(&a, "sum", json!({ "s": s, "areas": [[0, 0, 1, 0]] })); assert_eq!((v["count"].as_u64(), v["n"].as_u64()), (Some(2), Some(0))); }
#[test] fn an_internal_fault_costs_one_step_not_the_workbook() {
    let (a, s) = app(); put(&a, s, 0, &[&["5", "=A1*2"]]); let e = handle(&a, "crash", &json!({ "s": s })).unwrap_err(); assert!(e.contains("as it was"), "{e}");
    assert_eq!(col(&a, s, 0, 2), ["5", ""]); put(&a, s, 0, &[&["6"]]); assert_eq!(col(&a, s, 1, 1), ["12"]);
}
#[test] fn ai_changes_report_what_they_replaced_and_undo_in_one_step() {
    let (a, s) = app(); put(&a, s, 0, &[&["1", "2"], &["3"]]); let name = a.doc.lock().unwrap().book.sheet(s as u32).unwrap().name.clone();
    let did = sheets::ai::apply(&a, &json!({ "changes": [{ "sheet": name, "range": "B1:B3", "input": "=A1*10" }], "formats": [], "new_sheets": [] })).unwrap();
    assert_eq!((did["cells"].as_u64(), did["over"].as_u64()), (Some(3), Some(1))); assert_eq!(col(&a, s, 1, 3), ["10", "30", "0"]); go(&a, "undo", json!({ "s": s })); assert_eq!(col(&a, s, 1, 2), ["2", ""]);
}
#[test] fn charts_follow_their_cells_and_undo() {
    let (a, s) = app(); put(&a, s, 0, &[&["Region", "Sales"], &["North", "5"], &["South", "7"], &["East", "x"]]); let r = go(&a, "chart_add", json!({ "s": s, "kind": "col", "refs": [[s, 0, 0, 3, 1]], "opts": { "title": "T" }, "x": 200, "y": 10, "w": 400, "h": 200 })); let id = r["extra"]["id"].clone(); assert_eq!(r["state"]["sheet"]["charts"][0]["opts"]["title"], "T");
    let c = go(&a, "charts", json!({ "s": s })); let k = &c[id.to_string()]; assert_eq!((&k["d"]["labels"][0]["t"], &k["d"]["series"][0]["v"], &k["d"]["series"][0]["name"]), (&json!(["North", "South", "East"]), &json!([5.0, 7.0, null]), &json!("Sales")));
    let same = go(&a, "charts", json!({ "s": s, "have": { id.to_string(): k["h"] } })); assert!(same[id.to_string()]["d"].is_null(), "not sent twice"); go(&a, "enter", json!({ "s": s, "cells": [[1, 1, "9"]] })); assert_eq!(go(&a, "charts", json!({ "s": s, "have": { id.to_string(): k["h"] } }))[id.to_string()]["d"]["series"][0]["v"][0], 9.0);
    go(&a, "filter", json!({ "s": s, "q": [0, 0, 0, 0] })); go(&a, "pick", json!({ "s": s, "col": 0, "keep": ["South"] })); assert_eq!(go(&a, "charts", json!({ "s": s }))[id.to_string()]["d"]["labels"][0]["t"], json!(["South"]), "filtered rows are left out");
    let r = go(&a, "chart_set", json!({ "s": s, "id": id, "kind": "pie", "opts": { "title": null, "legend": "right" } })); let k = &r["state"]["sheet"]["charts"][0]; assert_eq!((&k["kind"], &k["opts"]), (&json!("pie"), &json!({ "legend": "right" }))); let r = go(&a, "undo", json!({ "s": s })); assert_eq!(r["state"]["sheet"]["charts"][0]["opts"], json!({ "title": "T" }));
    go(&a, "chart_del", json!({ "s": s, "id": id })); assert!(handle(&a, "chart_set", &json!({ "s": s, "id": id, "x": 1 })).is_err());
}
#[test] fn sparklines_take_a_row_each() {
    let (a, s) = app(); put(&a, s, 0, &[&["1", "2", "3"], &["4", "", "6"]]); go(&a, "spark", json!({ "s": s, "to": [0, 3, 1, 3], "data": [s, 0, 0, 1, 2], "kind": "line" })); let v = go(&a, "view", json!({ "s": s, "areas": [[0, 0, 5, 5]] })); let mut k = v["sparks"].as_array().unwrap().clone(); k.sort_by_key(|x| x[0].as_u64()); assert_eq!(k, [json!([0, 3, "line", "#0067a2", [1.0, 2.0, 3.0]]), json!([1, 3, "line", "#0067a2", [4.0, null, 6.0]])]);
    assert!(handle(&a, "spark", &json!({ "s": s, "to": [0, 3, 3, 3], "data": [s, 0, 0, 1, 2], "kind": "line" })).is_err()); go(&a, "clear", json!({ "s": s, "areas": [[0, 3, 0, 3]], "what": "all" })); assert_eq!(go(&a, "view", json!({ "s": s, "areas": [[0, 0, 5, 5]] }))["sparks"].as_array().unwrap().len(), 1);
}
#[test] fn ai_can_add_a_chart_in_the_same_undo_step() {
    let (a, s) = app(); put(&a, s, 0, &[&["a", "1"], &["b", "2"]]); let r = ai::apply(&a, &json!({ "changes": [{ "sheet": "Sheet1", "range": "A3", "input": "c" }], "charts": [{ "sheet": "Sheet1", "range": "A1:B3", "kind": "bar", "title": "Hi" }] })).unwrap(); assert_eq!(r["charts"], 1);
    let c = go(&a, "state", json!({ "s": s })); assert_eq!(c["state"]["sheet"]["charts"][0]["refs"], json!([[s, 0, 0, 2, 1]])); assert!(c["state"]["sheet"]["charts"][0]["x"].as_f64().unwrap() > 128.0); go(&a, "undo", json!({ "s": s })); assert_eq!(col(&a, s, 0, 3)[2], ""); assert_eq!(go(&a, "state", json!({ "s": s }))["state"]["sheet"]["charts"], json!([]));
}
#[test] fn charts_excel_lacks_are_asked_for_as_pictures() {
    let (a, s) = app(); put(&a, s, 0, &[&["Name", "N"], &["a", "1"], &["b", "2"]]); let p = std::env::temp_dir().join("kexel_save"); std::fs::create_dir_all(&p).unwrap(); let p = p.join("pictures.xlsx"); for k in ["col", "gauge"] { go(&a, "chart_add", json!({ "s": s, "kind": k, "opts": {}, "refs": [[s, 0, 0, 2, 1]] })); }
    let r = go(&a, "save", json!({ "s": s, "path": p, "draws": true })); let d = r["draw"].as_array().unwrap(); assert_eq!((d.len(), &d[0]["kind"]), (1, &json!("gauge"))); let r = go(&a, "save", json!({ "s": s, "path": p, "pics": [{ "s": s, "id": d[0]["id"], "png": "aGVsbG8=" }] })); assert_eq!(r["state"]["dirty"], false);
    let r = go(&a, "open", json!({ "path": p, "here": true })); let c = r["state"]["sheet"]["charts"].as_array().unwrap(); assert_eq!((c.len(), &c[1]["kind"]), (2, &json!("gauge"))); let f = std::fs::read(&p).unwrap(); assert!(String::from_utf8_lossy(&f).contains("xl/media/chart2.png"));
}
#[test] fn printing_reaches_bordered_blanks_below_the_data() { let (a, s) = app(); assert!(go(&a, "print", json!({ "s": s })).is_null()); put(&a, s, 0, &[&["x", "1"]]); assert_eq!(go(&a, "print", json!({ "s": s })), json!([0, 0, 0, 1])); go(&a, "format", json!({ "s": s, "areas": [[5, 3, 9, 4]], "p": { "fill": "#ffee00" } })); go(&a, "format", json!({ "s": s, "areas": [[20, 6, 20, 6]], "p": { "b": true } })); assert_eq!(go(&a, "print", json!({ "s": s })), json!([0, 0, 9, 4])); }
#[test] fn older_excel_files_warn_once_about_what_they_cannot_hold() {
    let (a, s) = app(); put(&a, s, 0, &[&["Name", "N"], &["a", "1"], &["b", "=B2*2"]]); let p = std::env::temp_dir().join("kexel_save"); std::fs::create_dir_all(&p).unwrap(); let p = p.join("old.xls"); let _ = std::fs::remove_file(&p);
    assert!(go(&a, "save", json!({ "s": s, "path": p, "draws": true }))["state"].is_object()); go(&a, "chart_add", json!({ "s": s, "kind": "col", "opts": {}, "refs": [[s, 0, 0, 2, 1]] })); let r = go(&a, "save", json!({ "s": s, "path": p, "draws": true })); assert_eq!((&r["warn"], &r["what"]), (&json!("xls"), &json!(["charts"])));
    assert!(go(&a, "save", json!({ "s": s, "path": p, "sure": true }))["state"].is_object()); put(&a, s, 3, &[&["c", "5"]]); assert!(go(&a, "save", json!({ "s": s, "path": p }))["state"].is_object(), "asked twice about the same loss");
    let b = files::open_xlsx(&std::fs::read(&p).unwrap()).unwrap().book; let k = b.order()[0]; assert_eq!((b.input(k, 2, 1), b.input(k, 3, 0)), ("=B2*2".into(), "c".into())); assert_eq!(go(&a, "save", json!({ "s": s, "path": p.with_extension("pdf") }))["pdf"], json!(p.with_extension("pdf")));
}
#[test] fn preferences_are_kept_beside_the_ai_choice() { let _turn = turn();
    let (a, _) = app(); go(&a, "ai_set", json!({ "with": "claude" })); go(&a, "ai_set", json!({ "model": "opus" })); go(&a, "prefs_set", json!({ "rc": true, "enter": "right" }));
    let p = go(&a, "prefs", json!({})); assert_eq!((&p["rc"], &p["enter"], &p["model"]), (&json!(true), &json!("right"), &json!("opus")));
    go(&a, "ai_set", json!({ "model": "haiku" })); assert_eq!(go(&a, "prefs", json!({}))["rc"], true); go(&a, "prefs_set", json!({ "rc": null, "enter": null })); assert!(go(&a, "prefs", json!({}))["rc"].is_null());
    for bad in [json!({ "enter": "sideways" }), json!({ "size": 900 }), json!({ "nonsense": 1 }), json!({ "folder": "Z:/not/there" })] { assert!(handle(&a, "prefs_set", &bad).is_err(), "{bad}"); } go(&a, "ai_set", json!({ "model": "" }));
}
#[test] fn the_model_that_did_the_work_is_named() {
    let j = json!({ "modelUsage": { "claude-haiku-5-5": { "outputTokens": 9 }, "claude-sonnet-5-6": { "outputTokens": 240 } } }); assert_eq!(ai::exact(&j), "claude-sonnet-5-6"); assert_eq!(ai::exact(&json!({})), "");
}
#[test] fn the_cells_that_use_a_cell() {
    let (a, s) = app(); put(&a, s, 0, &[&["1", "=A1*2", "=SUM(A1:A9)"], &["2", "=B1", "=A2"]]); let v = go(&a, "users", json!({ "s": s, "r": 0, "c": 0 })); assert_eq!(v["cells"], json!([[s, 0, 1], [s, 0, 2]]));
}
#[test] fn codex_inside_the_chatgpt_app_is_found() {
    let d = std::env::temp_dir().join(format!("kexel_codex_{}", std::process::id())); let new = d.join("b1"); std::fs::create_dir_all(&new).unwrap(); std::fs::create_dir_all(d.join("empty")).unwrap(); assert_eq!(ai::newest_codex(&d), None);
    // The copy at the top is the oldest one.
    let old = std::fs::File::create(d.join("codex.exe")).unwrap(); old.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(9_000_000)).unwrap(); std::fs::write(new.join("codex.exe"), "").unwrap(); assert_eq!(ai::newest_codex(&d), Some(new.join("codex.exe")));
    std::fs::write(d.join("models_cache.json"), r#"{"models":[{"slug":"gpt-a","visibility":"list"},{"slug":"gpt-b","visibility":"hide"}]}"#).unwrap(); assert_eq!(ai::codex_models(&d), ["gpt-a"]); assert!(ai::codex_models(&new).is_empty()); drop(old); std::fs::remove_dir_all(&d).unwrap();
}
#[test] fn groups_open_and_close_and_keep_inner_groups_closed() {
    let (a, s) = app(); let st = |r: &J| (r["state"]["sheet"]["hr"].clone(), r["state"]["sheet"]["shut_r"].clone());
    // Rows 2 to 9 are one group, totalled on row 10; rows 3 and 4 are a group inside it, totalled on row 5.
    go(&a, "group", json!({ "s": s, "rows": true, "from": 1, "to": 8 })); let r = go(&a, "group", json!({ "s": s, "rows": true, "from": 2, "to": 3 })); assert_eq!(r["state"]["sheet"]["lr"], json!([[1, 1, 1], [2, 3, 2], [4, 8, 1]]));
    let r = go(&a, "fold", json!({ "s": s, "rows": true, "at": 4, "open": false })); assert_eq!(st(&r), (json!([[2, 2]]), json!([4])));
    let r = go(&a, "fold", json!({ "s": s, "rows": true, "at": 9, "open": false })); assert_eq!(st(&r), (json!([[1, 8]]), json!([4, 9])));
    let r = go(&a, "fold", json!({ "s": s, "rows": true, "at": 9, "open": true })); assert_eq!(st(&r), (json!([[2, 2]]), json!([4])), "the inner group stays closed");
    let r = go(&a, "outline_level", json!({ "s": s, "rows": true, "level": 3 })); assert_eq!(st(&r), (json!([]), json!([])));
    let r = go(&a, "outline_level", json!({ "s": s, "rows": true, "level": 1 })); assert_eq!(st(&r), (json!([[1, 8]]), json!([4, 9])));
    assert!(handle(&a, "group", &json!({ "s": s, "rows": true, "from": 20, "to": 20 })).is_ok()); assert!(handle(&a, "ungroup", &json!({ "s": s, "rows": true, "from": 30, "to": 31 })).is_err());
    let r = go(&a, "ungroup", json!({ "s": s, "rows": true, "from": 1, "to": 8 })); assert_eq!(r["state"]["sheet"]["lr"], json!([[2, 3, 1], [20, 20, 1]])); assert_eq!(r["state"]["sheet"]["hr"], json!([[2, 2]]), "rows still in a group stay as they were");
    let r = go(&a, "page", json!({ "s": s, "set": { "wide": true, "fit": [1, 0], "brows": [30, 10, 10], "header": "&CHello" } })); let p = &r["state"]["sheet"]["page"]; assert_eq!((p["wide"].clone(), p["fit"].clone(), p["brows"].clone(), p["scale"].clone()), (json!(true), json!([1, 0]), json!([10, 30]), json!(100)));
    assert!(handle(&a, "page", &json!({ "s": s, "set": { "scale": 5 } })).is_err()); let r = go(&a, "rtl", json!({ "s": s, "on": true })); assert_eq!(r["state"]["sheet"]["rtl"], true);
}
#[test] fn subtotals_total_each_run_and_group_it() {
    let (a, s) = app(); put(&a, s, 0, &[&["Region", "Sales"], &["East", "1"], &["East", "2"], &["West", "5"]]);
    let r = go(&a, "subtotal", json!({ "s": s, "q": [0, 0, 3, 1], "by": 0, "fn": 9, "cols": [1] }));
    assert_eq!(col(&a, s, 0, 7), ["Region", "East", "East", "East Total", "West", "West Total", "Grand Total"]); assert_eq!(col(&a, s, 1, 7), ["Sales", "1", "2", "3", "5", "5", "8"]);
    assert_eq!(r["state"]["sheet"]["lr"], json!([[1, 2, 2], [3, 3, 1], [4, 4, 2], [5, 5, 1]]));
    // Asking again replaces the totals rather than adding more.
    go(&a, "subtotal", json!({ "s": s, "q": [0, 0, 6, 1], "by": 0, "fn": 4, "cols": [1] })); assert_eq!(col(&a, s, 0, 8), ["Region", "East", "East", "East Max", "West", "West Max", "Grand Max", ""]); assert_eq!(col(&a, s, 1, 7)[6], "5");
    let r = go(&a, "unsubtotal", json!({ "s": s, "q": [0, 0, 6, 1] })); assert_eq!(col(&a, s, 0, 5), ["Region", "East", "East", "West", ""]); assert_eq!(r["state"]["sheet"]["lr"], json!([]));
    go(&a, "undo", json!({ "s": s })); assert_eq!(col(&a, s, 0, 7)[6], "Grand Max");
}
#[test] fn filter_rules_keep_only_matching_rows() {
    let (a, s) = app(); put(&a, s, 0, &[&["Name", "Sales"], &["Anna", "5"], &["Ben", "50"], &["Bella", "20"], &["Carl", "90"], &["Dov", "1"]]);
    go(&a, "filter", json!({ "s": s, "q": [0, 0, 5, 1] }));
    let hid = |r: &J| r["state"]["sheet"]["hr"].clone();
    let r = go(&a, "cond", json!({ "s": s, "col": 0, "rule": { "kind": "custom", "a": ["equal", "b*"] } })); assert_eq!(hid(&r), json!([[1, 1], [4, 2]]));
    let r = go(&a, "cond", json!({ "s": s, "col": 1, "rule": { "kind": "custom", "and": true, "a": ["greaterThanOrEqual", "20"], "b": ["lessThan", "60"] } })); assert_eq!(hid(&r), json!([[1, 1], [4, 2]]));
    let r = go(&a, "cond", json!({ "s": s, "col": 0, "rule": null })); assert_eq!(hid(&r), json!([[1, 1], [4, 2]]));
    let r = go(&a, "cond", json!({ "s": s, "col": 1, "rule": { "kind": "top", "top": true, "percent": false, "n": 2 } })); assert_eq!(hid(&r), json!([[1, 1], [3, 1], [5, 1]]));
    let r = go(&a, "cond", json!({ "s": s, "col": 1, "rule": { "kind": "average", "above": false } })); assert_eq!(hid(&r), json!([[2, 1], [4, 1]]));
    assert_eq!(r["state"]["sheet"]["conds"][0][1]["kind"], "average");
    let r = go(&a, "unfilter_all", json!({ "s": s })); assert_eq!(hid(&r), json!([])); assert_eq!(r["state"]["sheet"]["filter"], json!([0, 0, 5, 1]));
    assert!(handle(&a, "cond", &json!({ "s": s, "col": 1, "rule": { "kind": "top", "n": 0 } })).is_err());
}
#[test] fn comments_take_replies_resolve_and_keep_apart_from_notes() {
    let (a, s) = app(); let w = "2026-12-29T10:00:00";
    let r = go(&a, "comment", json!({ "s": s, "r": 1, "c": 1, "text": "Is this right?", "who": "Robin", "when": w })); assert_eq!(r["state"]["sheet"]["talk"], json!([[1, 1, false, 1]]));
    go(&a, "comment", json!({ "s": s, "r": 1, "c": 1, "text": "Yes", "who": "Dana", "when": w }));
    let r = go(&a, "comment_resolve", json!({ "s": s, "r": 1, "c": 1, "done": true })); assert_eq!(r["state"]["sheet"]["talk"], json!([[1, 1, true, 2]]));
    go(&a, "comment_edit", json!({ "s": s, "r": 1, "c": 1, "i": 1, "text": "Yes, checked" }));
    let v = go(&a, "comments", json!({ "s": s })); assert_eq!(v[0]["posts"][1], json!({ "who": "Dana", "when": w, "text": "Yes, checked" }));
    assert!(handle(&a, "note", &json!({ "s": s, "r": 1, "c": 1, "text": "x" })).is_err());
    go(&a, "note", json!({ "s": s, "r": 3, "c": 0, "text": "Old note" })); assert!(handle(&a, "comment", &json!({ "s": s, "r": 3, "c": 0, "text": "x" })).is_err());
    let r = go(&a, "notes_to_comments", json!({ "s": s, "who": "Robin", "when": w })); assert_eq!(r["state"]["sheet"]["talk"], json!([[1, 1, true, 2], [3, 0, false, 1]]));
    // Rows put in above move the comments down with their cells.
    go(&a, "splice", json!({ "s": s, "at": 0, "n": 1, "rows": true }));
    let r = go(&a, "comment_delete", json!({ "s": s, "r": 2, "c": 1, "i": 1 })); assert_eq!(r["state"]["sheet"]["talk"], json!([[2, 1, true, 1], [4, 0, false, 1]]));
    let r = go(&a, "comment_delete", json!({ "s": s, "cells": [[2, 1], [4, 0]] })); assert_eq!(r["state"]["sheet"]["talk"], json!([]));
    let r = go(&a, "undo", json!({ "s": s })); assert_eq!(r["state"]["sheet"]["talk"].as_array().unwrap().len(), 2);
}
#[test] fn keeps_versions_and_saves_as_it_goes() { let _turn = turn();
    let dir = std::env::temp_dir().join(format!("kexel_versions_{}", std::process::id())); let _ = std::fs::remove_dir_all(&dir); std::fs::create_dir_all(&dir).unwrap(); std::env::set_var("KEXEL_VERSIONS", dir.join("kept"));
    // Nothing is kept until it is turned on.
    let (a, s) = app(); go(&a, "prefs_set", json!({ "versions": null })); put(&a, s, 0, &[&["first"]]); assert_eq!(go(&a, "autosave", json!({ "s": s }))["pending"], false); assert_eq!(go(&a, "versions", json!({}))["versions"], json!([]));
    go(&a, "prefs_set", json!({ "versions": true })); put(&a, s, 0, &[&["first"]]);
    // A workbook that was never saved is kept, and so can be got back.
    let r = go(&a, "autosave", json!({ "s": s })); assert_eq!(r["saved"], false); assert_eq!(r["pending"], false);
    let v = go(&a, "versions", json!({})); assert_eq!(v["versions"].as_array().unwrap().len(), 1); let first = v["versions"][0]["at"].as_u64().unwrap();
    // A second change straight after is not copied yet: copies are a minute apart while typing.
    put(&a, s, 0, &[&["second"]]); assert_eq!(go(&a, "autosave", json!({ "s": s }))["pending"], true);
    let st = go(&a, "version_open", json!({ "at": first })); assert_eq!(col(&a, s, 0, 1), ["first"]); assert_eq!(st["state"]["dirty"], true);
    // Another window can see it as an unsaved workbook.
    let (b, _) = app(); let u = go(&b, "versions", json!({})); assert!(u["unsaved"].as_array().unwrap().iter().any(|x| x["at"] == first));
    // A workbook with an .xlsx file is saved into it, and a copy kept.
    let p = dir.join("Book.xlsx"); go(&a, "save", json!({ "s": s, "path": p })); put(&a, s, 1, &[&["more"]]); assert_eq!(go(&a, "state", json!({}))["state"]["dirty"], true);
    let r = go(&a, "autosave", json!({ "s": s })); assert_eq!(r["saved"], true); assert_eq!(r["state"]["dirty"], false);
    let o = files::open_xlsx(&std::fs::read(&p).unwrap()).unwrap(); assert_eq!(o.book.shown(o.book.order()[0], 1, 0).0.as_deref(), Some("more"));
    // One copy when it was first saved, one when it saved itself.
    assert_eq!(go(&a, "versions", json!({}))["versions"].as_array().unwrap().len(), 2);
    go(&a, "prefs_set", json!({ "versions": null })); let _ = std::fs::remove_dir_all(&dir);
}
#[test] fn drop_down_lists_and_tick_boxes() {
    let (a, s) = app(); put(&a, s, 0, &[&["", "", "", "Red"], &["", "", "", "Blue"]]);
    go(&a, "choice_set", json!({ "s": s, "areas": [[0, 0, 4, 0]], "list": ["Open", "Done", " "], "strict": true }));
    go(&a, "choice_set", json!({ "s": s, "areas": [[0, 1, 4, 1]], "from": "$D$1:$D$9" }));
    go(&a, "choice_set", json!({ "s": s, "areas": [[0, 2, 1, 2]], "tick": true }));
    assert_eq!(go(&a, "choice_list", json!({ "s": s, "r": 2, "c": 0 }))["list"], json!(["Open", "Done"]));
    assert_eq!(go(&a, "choice_list", json!({ "s": s, "r": 2, "c": 1 }))["list"], json!(["Red", "Blue"]));
    // A strict list refuses anything else; the other lets it in and marks it.
    assert!(handle(&a, "enter", &json!({ "s": s, "cells": [[0, 0, "Maybe"]] })).unwrap_err().contains("not one of the choices"));
    put(&a, s, 0, &[&["done", "Green"]]); let v = go(&a, "view", json!({ "s": s, "areas": [[0, 0, 1, 2]] })); let fl = |r: u64, c: u64| v["cells"].as_array().unwrap().iter().find(|x| x[0] == r && x[1] == c).map(|x| x[5].as_u64().unwrap()).unwrap();
    assert_eq!(fl(0, 0), 512 | (2 << 12)); assert_eq!(fl(0, 1) & 256, 256); assert_eq!(fl(1, 0), 512); assert_eq!(fl(0, 2), 1024);
    // Tick boxes start unticked, and a click ticks them all.
    assert_eq!(col(&a, s, 2, 2), ["FALSE", "FALSE"]); go(&a, "tick", json!({ "s": s, "areas": [[0, 2, 1, 2]] })); assert_eq!(col(&a, s, 2, 2), ["TRUE", "TRUE"]);
    assert!(handle(&a, "enter", &json!({ "s": s, "cells": [[0, 2, "yes"]] })).is_err());
    // Inserting a row moves them; they survive saving as .xlsx.
    go(&a, "splice", json!({ "s": s, "rows": true, "at": 0, "n": 1 })); assert_eq!(go(&a, "choice_list", json!({ "s": s, "r": 0, "c": 0 }))["none"], true);
    let p = std::env::temp_dir().join(format!("kexel_choices_{}.xlsx", std::process::id())); go(&a, "save", json!({ "s": s, "path": p }));
    let o = files::open_xlsx(&std::fs::read(&p).unwrap()).unwrap(); let _ = std::fs::remove_file(&p); let sh = o.book.sheet(o.book.order()[0]).unwrap(); assert!(o.lost.is_empty(), "{:?}", o.lost);
    let ch: Vec<_> = sh.choices.iter().map(|c| (c.area.r0, c.area.c0, c.area.r1, c.list.clone(), c.from.clone(), c.tick, c.strict)).collect();
    assert_eq!(ch, vec![(1, 0, 5, vec!["Open".to_string(), "Done".into()], None, false, true), (1, 1, 5, vec![], Some("=$D$2:$D$10".into()), false, false), (1, 2, 2, vec![], None, true, true)]);
}
#[test] fn sparkline_formulas_draw_in_their_cell() {
    let (a, s) = app(); put(&a, s, 0, &[&["3", "-1", "4", r##"=SPARKLINE(A1:C1,{"charttype","column";"color","red";"negcolor","#000000"})"##], &["7", "", "", "=SPARKLINE(A2:B2*2)"]]);
    let v = go(&a, "view", json!({ "s": s, "areas": [[0, 0, 5, 5]] })); let k = v["sparks"].as_array().unwrap();
    let d1 = k.iter().find(|x| x[0] == 0 && x[1] == 3).unwrap(); assert_eq!((&d1[2], &d1[3], &d1[4], &d1[5]["neg"]), (&json!("col"), &json!("#d13438"), &json!([3.0, -1.0, 4.0]), &json!("#000000")));
    let d2 = k.iter().find(|x| x[0] == 1 && x[1] == 3).unwrap(); assert_eq!((&d2[2], &d2[4]), (&json!("line"), &json!([14.0, 0.0])));
    // The cell itself holds nothing, so a total over it is not upset.
    assert_eq!(col(&a, s, 3, 1), [""]);
}
#[test] fn web_functions_fetch_in_the_background() {
    // A small site on this computer.
    let srv = tiny_http::Server::http("127.0.0.1:0").unwrap(); let port = srv.server_addr().to_ip().unwrap().port();
    std::thread::spawn(move || for q in srv.incoming_requests() { let body = match q.url() { "/a.csv" => "Name,Qty\nApple,3\n\"Pear, green\",5\n", "/p.html" => "<html><h1>Hi</h1><table><tr><th>A<th>B</tr><tr><td>1<td>2</tr></table></html>", _ => "" }; let code = if body.is_empty() { 404 } else { 200 }; let _ = q.respond(tiny_http::Response::from_string(body).with_status_code(code)); });
    let (a, s) = app(); let u = format!("http://127.0.0.1:{port}");
    put(&a, s, 0, &[&[&format!("=IMPORTDATA(\"{u}/a.csv\")"), "", &format!("=IMPORTHTML(\"{u}/p.html\",\"table\",1)"), "", &format!("=IMPORTXML(\"{u}/p.html\",\"//h1\")"), &format!("=IMPORTDATA(\"{u}/gone.csv\")")]]);
    assert_eq!(col(&a, s, 0, 1), ["Loading…"]);
    let mut r = json!({}); for _ in 0..100 { r = go(&a, "web", json!({})); if r["pending"] == 0 && col(&a, s, 0, 1) != ["Loading…"] && col(&a, s, 5, 1) != ["Loading…"] { break } std::thread::sleep(std::time::Duration::from_millis(50)) }
    assert_eq!(col(&a, s, 0, 3), ["Name", "Apple", "Pear, green"]); assert_eq!(col(&a, s, 1, 3), ["Qty", "3", "5"]); assert_eq!(col(&a, s, 2, 2), ["A", "1"]); assert_eq!(col(&a, s, 3, 2), ["B", "2"]); assert_eq!(col(&a, s, 4, 1), ["Hi"]);
    assert_eq!(col(&a, s, 5, 1), ["#N/A"]); assert_eq!(r["failed"][0]["why"], "The site answered 404."); assert_eq!(r["has"], true);
    // Addresses other than http and https are never fetched.
    put(&a, s, 9, &[&["=IMPORTDATA(\"file:///C:/Windows/win.ini\")"]]); assert_eq!(col(&a, s, 0, 10)[9], "#VALUE!");
}
#[test] fn alternating_colours_band_a_table_and_survive_saving() {
    let (a, s) = app(); put(&a, s, 0, &[&["Name", "Qty"], &["A", "1"], &["B", "2"], &["C", "3"], &["D", "4"]]);
    let r = go(&a, "bands", json!({ "s": s, "q": [1, 0, 1, 0], "head_fill": "#2f5597", "head_color": "#ffffff", "fill": "#ddebf7" })); assert_eq!(r["extra"]["area"], json!([0, 0, 4, 1]), "a single cell grows to its table");
    let fill = |a: &Arc<App>, r: u64| { let v = go(a, "view", json!({ "s": s, "areas": [[0, 0, 5, 1]] })); let c = v["cells"].as_array().unwrap().iter().find(|x| x[0] == r && x[1] == 0).cloned().unwrap_or(json!([])); c.get(7).cloned().unwrap_or(J::Null) };
    let looks: Vec<J> = (0..5).map(|r| fill(&a, r)["fill"].clone()).collect(); assert_eq!(looks, [json!("#2f5597"), J::Null, json!("#ddebf7"), J::Null, json!("#ddebf7")]); assert_eq!(fill(&a, 0)["color"], "#ffffff");
    // Saved as Excel's own formula rules, and read back the same.
    let p = std::env::temp_dir().join(format!("kexel_bands_{}.xlsx", std::process::id())); go(&a, "save", json!({ "s": s, "path": p }));
    let (b, _) = app(); let st = go(&b, "open", json!({ "path": p })); let t = st["state"]["sheet"]["id"].as_u64().unwrap(); assert_eq!(st["state"]["lost"], json!([]));
    let v = go(&b, "view", json!({ "s": t, "areas": [[0, 0, 5, 1]] })); let row2 = v["cells"].as_array().unwrap().iter().find(|x| x[0] == 2 && x[1] == 1).unwrap().clone(); assert_eq!(row2[7]["fill"], "#ddebf7");
    let _ = std::fs::remove_file(&p);
    go(&a, "bands", json!({ "s": s, "q": [0, 0, 0, 0], "off": true })); assert_eq!(fill(&a, 2), J::Null);
}
#[test] fn protected_ranges_refuse_changes_until_unprotected() {
    let (a, s) = app(); put(&a, s, 0, &[&["Rate", "0.17"], &["Fee", "5"], &["x", "y"]]);
    go(&a, "protect", json!({ "s": s, "areas": [[0, 0, 1, 1]], "note": "Prices" }));
    let no = |cmd: &str, x: J| handle(&a, cmd, &x).err().unwrap_or_default();
    assert!(no("enter", json!({ "s": s, "cells": [[0, 1, "0.2"]] })).starts_with("A1:B2 is protected: Prices"), "typing is refused"); assert_eq!(col(&a, s, 1, 2), ["0.17", "5"]);
    assert!(!no("clear", json!({ "s": s, "areas": [[0, 0, 5, 5]], "what": "all" })).is_empty()); assert_eq!(col(&a, s, 0, 3), ["Rate", "Fee", "x"], "a refused change leaves nothing behind, outside the area too");
    assert!(!no("format", json!({ "s": s, "areas": [[1, 1, 1, 1]], "p": { "b": true } })).is_empty());
    assert!(!no("sort", json!({ "s": s, "q": [0, 0, 2, 1], "keys": [[0, true]] })).is_empty());
    put(&a, s, 2, &[&["z"]]); assert_eq!(col(&a, s, 0, 3)[2], "z", "cells outside can be changed");
    // Inserting rows above moves the area with its cells; deleting one of its rows is refused.
    go(&a, "splice", json!({ "s": s, "rows": true, "at": 0, "n": 1 })); let st = go(&a, "state", json!({ "s": s })); assert_eq!(st["state"]["sheet"]["locks"][0]["q"], json!([1, 0, 2, 1]));
    assert!(!no("splice", json!({ "s": s, "rows": true, "at": 2, "n": -1 })).is_empty()); assert_eq!(col(&a, s, 0, 3), ["", "Rate", "Fee"]);
    // Saved, and back.
    let p = std::env::temp_dir().join(format!("kexel_locks_{}.xlsx", std::process::id())); go(&a, "save", json!({ "s": s, "path": p })); let (b, _) = app(); let st = go(&b, "open", json!({ "path": p })); assert_eq!(st["state"]["sheet"]["locks"][0]["note"], "Prices"); assert_eq!(st["state"]["sheet"]["locks"][0]["name"], "A2:B3"); let _ = std::fs::remove_file(&p);
    go(&a, "unprotect", json!({ "s": s, "areas": [[2, 1, 2, 1]] })); put(&a, s, 1, &[&["Tax"]]); assert_eq!(col(&a, s, 0, 2)[1], "Tax");
}

#[test]
fn filtering_from_a_whole_row_takes_the_table_under_it() {
    let (a, s) = app(); put(&a, s, 0, &[&["Name", "n"], &["a", "1"], &["b", "2"], &["a", "3"]]);
    go(&a, "filter", json!({ "s": s, "q": [0, 0, 0, 16383] }));
    assert_eq!(go(&a, "choices", json!({ "s": s, "col": 0 }))["v"], json!([["a", 2], ["b", 1]]));
    // A few heading cells picked by hand do the same.
    go(&a, "filter", json!({ "s": s, "q": [0, 0, 0, 0] })); go(&a, "filter", json!({ "s": s, "q": [0, 0, 0, 1] }));
    assert_eq!(go(&a, "choices", json!({ "s": s, "col": 1 }))["v"], json!([["1", 1], ["2", 1], ["3", 1]]));
}

#[test]
fn filtering_updates_subtotal_and_leaves_other_formulas_alone() {
    let (a, s) = app(); put(&a, s, 0, &[&["Name", "n", "=SUBTOTAL(9,B2:B4)", "=SUM(B2:B4)"], &["a", "1"], &["b", "2"], &["a", "3"]]);
    go(&a, "filter", json!({ "s": s, "q": [0, 0, 0, 1] })); go(&a, "pick", json!({ "s": s, "col": 0, "keep": ["a"] }));
    let v = go(&a, "view", json!({ "s": s, "areas": [[0, 2, 0, 3]] })); assert_eq!((v["cells"][0][2].as_str(), v["cells"][1][2].as_str()), (Some("4"), Some("6")));
    // Without SUBTOTAL nothing is worked out again when rows are hidden: a random number would change if it were.
    let (a, s) = app(); put(&a, s, 0, &[&["Name", "n", "=RAND()"], &["a", "1"], &["b", "2"], &["a", "3"]]); go(&a, "filter", json!({ "s": s, "q": [0, 0, 0, 1] }));
    let rand = |a: &Arc<App>| go(a, "view", json!({ "s": s, "areas": [[0, 2, 0, 2]] }))["cells"][0][2].clone(); let was = rand(&a);
    let st = go(&a, "pick", json!({ "s": s, "col": 0, "keep": ["a"] })); assert_eq!(st["state"]["sheet"]["hr"], json!([[2, 1]])); assert_eq!(rand(&a), was);
    go(&a, "unfilter_all", json!({ "s": s })); assert_eq!(rand(&a), was);
}

#[test]
fn protection_leaves_cells_outside_it_alone_as_the_sheet_grows() {
    let (a, s) = app(); put(&a, s, 0, &[&["Price", "1"], &["Cost", "2"]]);
    go(&a, "protect", json!({ "s": s, "areas": [[0, 0, 99, 0]], "note": "" }));
    // Typing far below and to the right makes the sheet bigger; the protected column has not changed.
    go(&a, "enter", json!({ "s": s, "cells": [[49, 5, "new"]] })); assert_eq!(col(&a, s, 5, 50)[49], "new");
    assert!(handle(&a, "enter", &json!({ "s": s, "cells": [[40, 0, "no"]] })).unwrap_err().contains("protected"));
    // Past the hundredth step a refused change is still taken back.
    for i in 0..105 { go(&a, "enter", json!({ "s": s, "cells": [[60, 6, i.to_string()]] })); }
    assert!(handle(&a, "enter", &json!({ "s": s, "cells": [[0, 0, "no"]] })).is_err()); assert_eq!(col(&a, s, 0, 1)[0], "Price");
}
#[test]
fn excel_everyday_commands() {
    let (a, s) = app(); put(&a, s, 0, &[&["Name", "N"], &["Apple", "1"], &["Pear", ""], &["apple pie", "=B2*2"], &["", "=1/0"]]);
    // AutoComplete reads the text entries around a cell, up to the first gap.
    assert_eq!(go(&a, "words", json!({ "s": s, "r": 2, "c": 0 })), json!(["Apple", "Name", "apple pie"]));
    assert_eq!(go(&a, "words", json!({ "s": s, "r": 1, "c": 1 })), json!(["N"]), "numbers are not offered");
    // Go To Special.
    let sp = |what: &str, areas: J| go(&a, "special", json!({ "s": s, "areas": areas, "what": what }))["areas"].clone(); let all = json!([[0, 0, 1048575, 16383]]);
    assert_eq!(sp("blanks", all.clone()), json!([[4, 0, 4, 0], [2, 1, 2, 1]])); assert_eq!(sp("formulas", all.clone()), json!([[3, 1, 4, 1]])); assert_eq!(sp("errors", all.clone()), json!([[4, 1, 4, 1]]));
    assert_eq!(sp("constants", all.clone()), json!([[0, 0, 3, 0], [0, 1, 1, 1]])); assert_eq!(sp("last", all.clone()), json!([[4, 1, 4, 1]]));
    go(&a, "hide", json!({ "s": s, "rows": true, "on": true, "from": 1, "to": 2 })); assert_eq!(sp("visible", json!([[0, 0, 4, 1]])), json!([[0, 0, 0, 1], [3, 0, 4, 1]])); go(&a, "undo", json!({ "s": s }));
    // Clearing only notes leaves the cells.
    go(&a, "note", json!({ "s": s, "r": 1, "c": 0, "text": "ripe" })); assert_eq!(sp("notes", all.clone()), json!([[1, 0, 1, 0]])); go(&a, "clear", json!({ "s": s, "areas": [[0, 0, 4, 1]], "what": "notes" })); assert_eq!(sp("notes", all), json!([])); assert_eq!(col(&a, s, 0, 2)[1], "Apple");
}
#[test]
fn fill_series_and_goal_seek() {
    let (a, s) = app(); put(&a, s, 0, &[&["2", "3", "1"]]);
    go(&a, "series", json!({ "s": s, "q": [0, 0, 4, 1], "down": true, "type": "linear", "step": 2.5, "stop": null })); assert_eq!(col(&a, s, 0, 6), ["2", "4.5", "7", "9.5", "12", ""]); assert_eq!(col(&a, s, 1, 5)[4], "13");
    go(&a, "series", json!({ "s": s, "q": [0, 2, 0, 2], "down": true, "type": "growth", "step": 2, "stop": 40 })); assert_eq!(col(&a, s, 2, 7), ["1", "2", "4", "8", "16", "32", ""], "one cell and a stop value is enough");
    go(&a, "undo", json!({ "s": s })); assert_eq!(col(&a, s, 2, 2), ["1", ""], "one undo takes the whole series back");
    assert!(handle(&a, "series", &json!({ "s": s, "q": [0, 2, 0, 2], "down": true, "type": "linear", "step": 1, "stop": null })).is_err(), "one cell with no stop value has nowhere to go");
    put(&a, s, 9, &[&["31/01/2024"]]); go(&a, "series", json!({ "s": s, "q": [9, 0, 11, 0], "down": true, "type": "month", "step": 1, "stop": null })); assert_eq!(col(&a, s, 0, 12)[10..], ["29/02/2024", "31/03/2024"], "months keep to the month's end, and the date format comes along");
    // Goal seek: the price at which 40 units bring in 1,000 after a 50 fee.
    let (a, s) = app(); put(&a, s, 0, &[&["10", "=A1*40-50"], &["3", "=A2^3"]]); let r = go(&a, "goal", json!({ "s": s, "r": 0, "c": 1, "xr": 0, "xc": 0, "to": 1000 })); assert!((r["extra"]["found"].as_f64().unwrap() - 26.25).abs() < 1e-6); assert_eq!(col(&a, s, 1, 1), ["1000"]);
    go(&a, "goal", json!({ "s": s, "r": 1, "c": 1, "xr": 1, "xc": 0, "to": 1000 })); assert_eq!(col(&a, s, 0, 2)[1].parse::<f64>().unwrap().round(), 10.0, "a curve is followed too");
    go(&a, "undo", json!({ "s": s })); assert_eq!(col(&a, s, 0, 2)[1], "3"); put(&a, s, 3, &[&["1", "=A4*0+5"]]);
    assert!(handle(&a, "goal", &json!({ "s": s, "r": 3, "c": 1, "xr": 3, "xc": 0, "to": 9 })).unwrap_err().contains("Nothing has been changed")); assert_eq!(col(&a, s, 0, 4)[3], "1", "a search that fails leaves the cell as it was");
    assert!(handle(&a, "goal", &json!({ "s": s, "r": 0, "c": 0, "xr": 1, "xc": 0, "to": 9 })).is_err(), "the cell to set must be a formula");
}
#[test]
fn sheets_hide_take_a_tab_colour_and_come_back_from_the_file() {
    let (a, s) = app(); let sheets = |st: &J| st["state"]["sheets"].clone(); let st = go(&a, "state", json!({ "s": s })); let ids: Vec<u64> = sheets(&st).as_array().unwrap().iter().map(|x| x[0].as_u64().unwrap()).collect(); assert_eq!(ids.len(), 3);
    let st = go(&a, "hide_sheet", json!({ "s": ids[0] })); assert_eq!(sheets(&st)[0][2], true); assert_eq!(st["state"]["sheet"]["id"], ids[1], "the next tab is shown");
    go(&a, "tab_colour", json!({ "s": ids[1], "colour": "#00b050" })); go(&a, "hide_sheet", json!({ "s": ids[2] }));
    assert!(handle(&a, "hide_sheet", &json!({ "s": ids[1] })).is_err(), "one sheet must stay"); assert!(handle(&a, "delete_sheet", &json!({ "s": ids[1] })).is_err(), "and the only one showing cannot be deleted");
    let dir = std::env::temp_dir().join(format!("kexel_tabs_{}", std::process::id())); std::fs::create_dir_all(&dir).unwrap(); let p = dir.join("t.xlsx"); go(&a, "save", json!({ "s": ids[1], "path": p }));
    let (b, _) = app(); let st = go(&b, "open", json!({ "path": p, "here": true })); let v = sheets(&st); assert_eq!((v[0][2].clone(), v[1][2].clone(), v[2][2].clone()), (json!(true), json!(false), json!(true))); assert_eq!(v[1][3], "00B050"); assert_eq!(st["state"]["sheet"]["id"], v[1][0], "it opens on a sheet that shows");
    let st = go(&b, "unhide_sheet", json!({ "s": v[0][0] })); assert_eq!(sheets(&st)[0][2], false); let st = go(&b, "tab_colour", json!({ "s": v[1][0], "colour": null })); assert_eq!(sheets(&st)[1][3], J::Null); let _ = std::fs::remove_dir_all(dir);
}
#[test]
fn a_cut_pasted_on_another_sheet_cannot_empty_a_protected_range() {
    let (a, s) = app(); put(&a, s, 0, &[&["Rate", "0.17"]]); go(&a, "protect", json!({ "s": s, "areas": [[0, 0, 0, 1]], "note": "Prices" }));
    let other = go(&a, "state", json!({ "s": s }))["state"]["sheets"][1][0].as_u64().unwrap(); go(&a, "copy", json!({ "s": s, "q": [0, 0, 0, 1], "cut": true }));
    assert!(handle(&a, "paste", &json!({ "s": other, "q": [0, 0, 0, 0], "text": "" })).unwrap_err().contains("protected")); assert_eq!(col(&a, s, 0, 1), ["Rate"]); assert_eq!(col(&a, other, 0, 1), [""], "nothing arrives either");
}

#[test]
fn entry_rules_refuse_warn_and_come_back_from_the_file() {
    let (a, s) = app(); let enter = |a: &Arc<App>, r: u64, c: u64, x: &str| handle(a, "enter", &json!({ "s": s, "cells": [[r, c, x]] }));
    go(&a, "rule_set", json!({ "s": s, "areas": [[0, 0, 9, 0]], "kind": "whole", "op": "between", "a": "1", "b": "10", "strict": true, "prompt": ["", "From 1 to 10"], "alert": ["", ""] }));
    enter(&a, 0, 0, "5").unwrap(); assert!(enter(&a, 1, 0, "11").unwrap_err().contains("a whole number between 1 and 10")); assert!(enter(&a, 1, 0, "2.5").is_err()); assert!(enter(&a, 1, 0, "abc").is_err()); assert_eq!(col(&a, s, 0, 2), ["5", ""]);
    assert_eq!(go(&a, "state", json!({ "s": s }))["state"]["undo"], "Typing", "a refused entry leaves nothing to undo but the one that was let in"); enter(&a, 1, 0, "=5+50").unwrap();
    // A rule that only warns lets the entry in and marks it.
    go(&a, "rule_set", json!({ "s": s, "areas": [[0, 1, 9, 1]], "kind": "date", "op": "greaterThan", "a": "1/1/2026", "strict": false }));
    enter(&a, 0, 1, "5/6/2025").unwrap(); enter(&a, 1, 1, "5/6/2027").unwrap(); let v = go(&a, "view", json!({ "s": s, "areas": [[0, 1, 1, 1]] })); let flag = |r: u64| v["cells"].as_array().unwrap().iter().find(|x| x[0] == r).unwrap()[5].as_u64().unwrap() & 256; assert_eq!((flag(0), flag(1)), (256, 0));
    go(&a, "rule_set", json!({ "s": s, "areas": [[0, 2, 9, 2]], "kind": "textLength", "op": "lessThanOrEqual", "a": "3", "strict": true, "alert": ["", "Three letters at most."] })); assert_eq!(enter(&a, 0, 2, "abcd").unwrap_err(), "Three letters at most."); enter(&a, 0, 2, "abc").unwrap();
    // A formula of the cell's own: column D must be more than column C's length... here, more than column A.
    go(&a, "rule_set", json!({ "s": s, "areas": [[0, 3, 9, 3]], "kind": "custom", "a": "=D1>A1", "strict": true })); assert!(enter(&a, 0, 3, "4").is_err()); enter(&a, 0, 3, "6").unwrap(); assert!(handle(&a, "rule_set", &json!({ "s": s, "areas": [[0, 4, 0, 4]], "kind": "whole", "op": "between", "a": "1" })).is_err(), "between needs both ends");
    let st = go(&a, "state", json!({ "s": s })); assert_eq!(st["state"]["sheet"]["hints"], json!([[0, 0, 9, 0, "", "From 1 to 10"]]));
    let dir = std::env::temp_dir().join(format!("kexel_rules_{}", std::process::id())); std::fs::create_dir_all(&dir).unwrap(); let p = dir.join("r.xlsx"); go(&a, "save", json!({ "s": s, "path": p }));
    let (b, _) = app(); let st = go(&b, "open", json!({ "path": p, "here": true })); let s2 = st["state"]["sheet"]["id"].as_u64().unwrap(); assert_eq!(st["state"]["lost"], json!([])); assert_eq!(st["state"]["sheet"]["hints"], json!([[0, 0, 9, 0, "", "From 1 to 10"]]));
    let k = go(&b, "choice_list", json!({ "s": s2, "r": 3, "c": 0 })); assert_eq!((k["rule"]["kind"].as_str(), k["rule"]["a"].as_str(), k["rule"]["b"].as_str(), k["strict"].as_bool()), (Some("whole"), Some("1"), Some("10"), Some(true)));
    let k = go(&b, "choice_list", json!({ "s": s2, "r": 3, "c": 1 })); assert_eq!((k["rule"]["kind"].as_str(), k["strict"].as_bool()), (Some("date"), Some(false))); assert!(k["rule"]["a"].as_str().unwrap().contains("2026"), "the date limit reads as a date again: {}", k["rule"]["a"]);
    assert!(handle(&b, "enter", &json!({ "s": s2, "cells": [[4, 0, "99"]] })).is_err()); assert_eq!(handle(&b, "enter", &json!({ "s": s2, "cells": [[4, 2, "toolong"]] })).unwrap_err(), "Three letters at most."); let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn text_turns_and_keeps_its_angle_in_both_file_kinds() {
    let (a, s) = app(); put(&a, s, 0, &[&["Up", "Stack"]]); go(&a, "format", json!({ "s": s, "areas": [[0, 0, 0, 0]], "p": { "rot": 45 } })); go(&a, "format", json!({ "s": s, "areas": [[0, 1, 0, 1]], "p": { "rot": 255 } }));
    let rot = |a: &Arc<App>, s: u64| { let v = go(a, "view", json!({ "s": s, "areas": [[0, 0, 0, 1]] })); let of = |c: u64| { let k = v["cells"].as_array().unwrap().iter().find(|x| x[1] == c).unwrap()[3].as_u64().unwrap().to_string(); v["styles"][&k]["rot"].as_u64().unwrap() }; (of(0), of(1)) }; assert_eq!(rot(&a, s), (45, 255));
    let dir = std::env::temp_dir().join(format!("kexel_turn_{}", std::process::id())); std::fs::create_dir_all(&dir).unwrap();
    for ext in ["xlsx", "xls"] { let p = dir.join(format!("t.{ext}")); go(&a, "save", json!({ "s": s, "path": p, "sure": true })); let (b, _) = app(); let st = go(&b, "open", json!({ "path": p, "here": true })); assert_eq!(rot(&b, st["state"]["sheet"]["id"].as_u64().unwrap()), (45, 255), "{ext}"); } let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn a_table_names_its_columns_grows_and_comes_back_from_the_file() {
    let (a, s) = app(); put(&a, s, 0, &[&["Item", "Amount"], &["Pens", "10"], &["Ink", "20"]]); let st = go(&a, "table_new", json!({ "s": s, "q": [0, 0, 0, 0] }));
    let t = &st["state"]["sheet"]["tables"][0]; assert_eq!((t["name"].as_str(), t["q"].clone(), t["head"].as_bool(), t["cols"].clone()), (Some("Table1"), json!([0, 0, 2, 1]), Some(true), json!(["Item", "Amount"]))); assert_eq!(st["state"]["sheet"]["filter"], json!([0, 0, 2, 1]));
    put(&a, s, 0, &[&["Item", "Amount", "", "=SUM(Table1[Amount])"]]); assert_eq!(col(&a, s, 3, 1), ["30"]);
    // Typing under the last row takes the row into the table, and the total with it.
    let st = go(&a, "enter", json!({ "s": s, "cells": [[3, 0, "Paper"], [3, 1, "5"]] })); assert_eq!(st["state"]["sheet"]["tables"][0]["q"], json!([0, 0, 3, 1])); assert_eq!(st["state"]["sheet"]["filter"], json!([0, 0, 3, 1])); assert_eq!(col(&a, s, 3, 1), ["35"]);
    // Typing beside it adds a column, named by its heading; inside the table a column is called by its name alone.
    let st = go(&a, "enter", json!({ "s": s, "cells": [[0, 2, "Twice"]] })); assert_eq!(st["state"]["sheet"]["tables"][0]["cols"], json!(["Item", "Amount", "Twice"])); go(&a, "enter", json!({ "s": s, "cells": [[1, 2, "=[@Amount]*2"]] })); assert_eq!(col(&a, s, 2, 2)[1], "20");
    // The heading row is coloured and bold, and every other row is shaded.
    let v = go(&a, "view", json!({ "s": s, "areas": [[0, 0, 2, 0]] })); let paint = |r: u64| v["cells"].as_array().unwrap().iter().find(|x| x[0] == r).unwrap()[7].clone(); assert_eq!(paint(0), json!({ "fill": "#4472c4", "color": "#ffffff", "b": true })); assert_eq!(paint(1)["fill"], "#d9e1f2"); assert!(paint(2).is_null());
    // A heading typed over renames the column where formulas call it; so does renaming the table.
    go(&a, "enter", json!({ "s": s, "cells": [[0, 1, "Sum"]] })); assert_eq!(go(&a, "cell", json!({ "s": s, "r": 0, "c": 3 }))["input"], "=SUM(Table1[Sum])"); assert_eq!(col(&a, s, 3, 1), ["35"]); assert_eq!(go(&a, "cell", json!({ "s": s, "r": 1, "c": 2 }))["input"], "=Table1[@Sum]*2");
    assert!(handle(&a, "table_set", &json!({ "s": s, "r": 1, "c": 0, "name": "A1" })).is_err()); go(&a, "table_set", json!({ "s": s, "r": 1, "c": 0, "name": "Sales", "style": "TableStyleMedium7" })); assert_eq!(go(&a, "cell", json!({ "s": s, "r": 0, "c": 3 }))["input"], "=SUM(Sales[Sum])"); assert_eq!(col(&a, s, 3, 1), ["35"]);
    assert!(handle(&a, "table_new", &json!({ "s": s, "q": [1, 1, 5, 4] })).is_err(), "tables cannot overlap");
    let dir = std::env::temp_dir().join(format!("kexel_table_{}", std::process::id())); std::fs::create_dir_all(&dir).unwrap(); let p = dir.join("t.xlsx"); go(&a, "save", json!({ "s": s, "path": p }));
    { use std::io::Read; let mut z = zip::ZipArchive::new(std::fs::File::open(&p).unwrap()).unwrap(); let mut x = String::new(); z.by_name("xl/tables/table1.xml").unwrap().read_to_string(&mut x).unwrap(); assert!(x.contains("displayName=\"Sales\" ref=\"A1:C4\"") && x.contains("<autoFilter ref=\"A1:C4\"") && x.contains("<tableColumn id=\"2\" name=\"Sum\"/>"), "{x}");
      let mut x = String::new(); z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut x).unwrap(); assert!(!x.contains("<autoFilter") && x.contains("<tablePart r:id=\"t1\"/>") && x.contains("Sales[[#This Row],[Sum]]*2"), "the filter is the table's own, and this-row is written Excel's way"); }
    let (b, _) = app(); let st = go(&b, "open", json!({ "path": p, "here": true })); let s2 = st["state"]["sheet"]["id"].as_u64().unwrap(); let t = &st["state"]["sheet"]["tables"][0]; assert_eq!(st["state"]["lost"], json!([]));
    assert_eq!((t["name"].as_str(), t["q"].clone(), t["style"].as_str(), t["cols"].clone()), (Some("Sales"), json!([0, 0, 3, 2]), Some("TableStyleMedium7"), json!(["Item", "Sum", "Twice"]))); assert_eq!(st["state"]["sheet"]["filter"], json!([0, 0, 3, 2])); assert_eq!(col(&b, s2, 3, 1), ["35"]); assert_eq!(col(&b, s2, 2, 2)[1], "20");
    go(&b, "enter", json!({ "s": s2, "cells": [[1, 1, "100"]] })); assert_eq!(col(&b, s2, 3, 1), ["125"]); assert_eq!(col(&b, s2, 2, 2)[1], "200");
    // Back to ordinary cells: the formulas keep working on plain references, and undo brings the table back.
    let st = go(&b, "table_off", json!({ "s": s2, "r": 2, "c": 1 })); assert_eq!(st["state"]["sheet"]["tables"], json!([])); let f = go(&b, "cell", json!({ "s": s2, "r": 0, "c": 3 }))["input"].as_str().unwrap().to_string(); assert!(f.contains("$B$2:$B$4") && !f.contains('['), "{f}"); assert_eq!(col(&b, s2, 3, 1), ["125"]);
    let st = go(&b, "undo", json!({ "s": s2 })); assert_eq!(st["state"]["sheet"]["tables"][0]["name"], "Sales"); assert_eq!(go(&b, "cell", json!({ "s": s2, "r": 0, "c": 3 }))["input"], "=SUM(Sales[Sum])"); let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn spelling_finds_a_wrong_word_and_puts_it_right() {
    let (a, s) = app(); put(&a, s, 0, &[&["The quick brown fox"], &["A smal mistake in INVOICENO X12"], &["=\"wrng\""]]);
    let r = match handle(&a, "spell", &json!({ "s": s })) { Ok(r) => r, Err(e) => { eprintln!("no dictionary on this computer, so nothing to check: {e}"); return } };
    let w = r["wrong"].as_array().unwrap(); assert_eq!(w.len(), 1, "capitals, words with digits and formulas are passed over: {r}"); assert_eq!((w[0]["word"].as_str(), w[0]["r"].as_u64(), w[0]["at"].as_u64(), w[0]["n"].as_u64()), (Some("smal"), Some(1), Some(2), Some(4))); assert!(w[0]["try"].as_array().unwrap().iter().any(|x| x == "small"), "{r}");
    go(&a, "respell", json!({ "s": s, "r": 1, "c": 0, "at": 2, "n": 4, "with": "small" })); assert_eq!(col(&a, s, 0, 2)[1], "A small mistake in INVOICENO X12"); assert_eq!(go(&a, "spell", json!({ "s": s }))["wrong"], json!([])); assert_eq!(go(&a, "spell", json!({ "s": s, "ignore": [] }))["cells"], 2);
}
