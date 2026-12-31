//! Every answer here came from Excel itself (tools/ask_excel.py).
use engine::*;
use serde_json::Value as J;

fn same(a: &Val, b: &J) -> bool {
    match (a, b) {
        (Val::Num(x), J::Number(y)) => { let y = y.as_f64().unwrap(); (x - y).abs() <= 1e-9 * y.abs().max(1e-3) }
        (Val::Str(x), J::String(y)) => **x == *y, (Val::Bool(x), J::Bool(y)) => x == y, (Val::Empty, J::Null) => true, (Val::Num(x), J::Null) => *x == 0.0,
        (Val::Err(e), J::Object(o)) => o.get("err").and_then(|x| x.as_str()) == Some(e.text()),
        (Val::Arr(a), J::Object(o)) => o.get("arr").and_then(|x| x.as_array()).map_or(false, |r| r.len() == a.rows && r.iter().enumerate().all(|(i, r)| { let r = r.as_array().unwrap(); r.len() == a.cols && r.iter().enumerate().all(|(j, v)| same(a.at(i, j), v)) })),
        _ => false,
    }
}
#[test]
fn matches_excel() {
    let data: serde_json::Map<String, J> = serde_json::from_str(include_str!("../../../tools/data.json")).unwrap();
    let want: Vec<(String, J)> = serde_json::from_str(include_str!("excel_answers.json")).unwrap();
    let mut b = Book::empty(); let s = b.new_sheet("Data");
    for (k, v) in &data { let (r, c) = parse_a1(k).unwrap(); match v { J::Object(o) => { b.set_text(s, r, c, o["f"].as_str().unwrap()).unwrap(); } J::Number(n) => b.put(s, r, c, &Val::Num(n.as_f64().unwrap())), J::Bool(x) => b.put(s, r, c, &Val::Bool(*x)), J::String(x) => b.put(s, r, c, &Val::str(x)), _ => {} } }
    b.recalc(None);
    // Excel's own series for these stop at about 8 digits; ours go further.
    let rough = |f: &str| f.starts_with("=XIRR") || f.starts_with("=BESSEL");
    let mut bad = vec![];
    for (f, w) in &want { let got = b.try_formula(s, 19, 26, f); if !got.as_ref().map_or(false, |g| same(g, w) || matches!((g, w.as_f64()), (Val::Num(x), Some(y)) if rough(f) && (x - y).abs() < 2e-7)) { bad.push(format!("{f}\n      ours  {}\n      Excel {w}", match got { Ok(g) => format!("{g:?}"), Err(e) => e })) } }
    assert!(bad.is_empty(), "{} of {} differ:\n  {}", bad.len(), want.len(), bad.join("\n  "));
}
