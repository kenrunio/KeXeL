use engine::chart::{Chart, Spark};
use engine::*;
fn sample() -> (Book, u32) {
    let mut b = Book::empty(); let s = b.new_sheet("Sales & costs"); let rows = ["Month,Sales,Budget,Costs", "Jan,42,45,30", "Feb,38,45,29", "Mar,55,50,35", "Apr,61,55,38", "May,58,60,37", "Total,254,255,169"];
    for (r, l) in rows.iter().enumerate() { for (c, t) in l.split(',').enumerate() { b.enter(s, r as u32, c as u32, t).unwrap() } } (b, s)
}
const KINDS: [&str; 41] = ["col", "colstack", "col100", "combo", "combo2", "line", "linemark", "smooth", "linestack", "bar", "barstack", "bar100", "area", "areastack", "area100", "pie", "donut", "scatter", "scatterline", "scattersmooth", "bubble", "radar", "radarfill", "candle", "ohlc", "hlc", "waterfall", "treemap", "sunburst", "funnel", "hist", "pareto", "box", "heatmap", "gauge", "sankey", "bullet", "violin", "cards", "lollipop", "step"];
fn add(b: &mut Book, s: u32, kind: &str, i: usize, q: (u32, u32, u32, u32)) { let id = i as u32 + 1; b.sheet_mut(s).charts.push(Chart { id, kind: kind.into(), opts: format!("{{\"title\":\"A <{kind}> & more\",\"target\":50}}"), refs: vec![Some(Rect::new(s, q.0, q.1, q.2, q.3))], x: 300.0 + (i % 4) as f32 * 500.0, y: 20.0 + (i / 4) as f32 * 300.0, w: 480.0, h: 288.0 }) }
#[test] fn every_chart_comes_back_the_same() {
    let (mut b, s) = sample(); for (i, k) in KINDS.iter().enumerate() { add(&mut b, s, k, i, (0, 0, 5, 3)) }
    b.sheet_mut(s).sparks.insert((1, 4), Spark { kind: "col".into(), data: Rect::new(s, 1, 1, 1, 3), color: 0x336699 }); b.sheet_mut(s).sparks.insert((2, 4), Spark { kind: "win".into(), data: Rect::new(s, 2, 1, 2, 3), color: 0x336699 });
    let bytes = files::save_xlsx(&b).unwrap(); std::fs::write(std::env::temp_dir().join("kexel_charts.xlsx"), &bytes).unwrap(); let o = files::open_xlsx(&bytes).unwrap(); assert!(o.lost.is_empty(), "{:?}", o.lost); let t = o.book.order()[0]; let (x, y) = (b.sheet(s).unwrap(), o.book.sheet(t).unwrap()); assert_eq!(x.charts.len(), y.charts.len());
    for (p, q) in x.charts.iter().zip(&y.charts) { assert_eq!((&p.kind, files::charts::opts(p), &p.refs), (&q.kind, files::charts::opts(q), &q.refs)); assert!((p.x - q.x).abs() < 0.1 && (p.y - q.y).abs() < 0.1 && (p.w - q.w).abs() < 0.1 && (p.h - q.h).abs() < 0.1, "{p:?} {q:?}"); }
    assert_eq!(x.sparks, y.sparks);
}
/// Read back as Excel's own chart, without our copy beside it.
#[test] fn excels_own_charts_become_ours() {
    let (mut b, s) = sample(); for k in KINDS { if !files::charts::native(k) || matches!(k, "candle" | "ohlc") { continue; }
        b.sheet_mut(s).charts.clear(); add(&mut b, s, k, 0, if matches!(k, "pie" | "donut" | "waterfall" | "treemap" | "sunburst" | "funnel" | "pareto") { (0, 0, 5, 1) } else if k == "hist" { (0, 1, 5, 1) } else { (0, 0, 5, 3) }); let c = b.sheet(s).unwrap().charts[0].clone();
        let x = files::charts::xml(&b, &c).unwrap_or_else(|| panic!("{k} not written")); let f = files::charts::parse(&x, &[]).unwrap_or_else(|| panic!("{k} not read")); let (kind, o, refs) = f.build(&b).unwrap_or_else(|| panic!("{k} not built")); assert_eq!((kind.as_str(), o["title"].as_str()), (k, Some(&*format!("A <{k}> & more"))));
        let t = files::charts::table(&b, &kind, &o, &refs).unwrap(); let w = files::charts::table(&b, k, &files::charts::opts(&c), &c.refs).unwrap(); let vals = |t: &engine::chart::Table| t.series.iter().map(|s| (s.name.clone(), s.vals.clone())).collect::<Vec<_>>(); if !k.starts_with("scatter") && k != "bubble" { assert_eq!(vals(&t), vals(&w), "{k}"); assert_eq!(refs, c.refs, "{k}: one tidy block") }
    }
}
/// Excel changed the figures: its version wins, but keeps what only we have.
#[test] fn a_chart_changed_in_excel_is_not_put_back() {
    let (mut b, s) = sample(); add(&mut b, s, "col", 0, (0, 0, 5, 3)); let c = b.sheet(s).unwrap().charts[0].clone(); let x = files::charts::xml(&b, &c).unwrap(); let f = |x: &str| files::charts::settle(&b, Some(&c), files::charts::parse(x, &[]).as_ref(), &[]).unwrap();
    assert_eq!(f(&x).2, c.refs); let (k, o, refs) = f(&x.replace("$6", "$5")); assert_eq!((k.as_str(), &o["target"]), ("col", &serde_json::json!(50))); assert_eq!(refs, [Some(Rect::new(s, 0, 0, 4, 3))]); assert_eq!(f(&x.replace("A &lt;col", "New &lt;col")).1["title"], "New <col> & more");
}
/// One file for each kind, for Excel to try: `KEXEL_KINDS=folder cargo test -p files --test charts -- --ignored`, then tools/excel_kinds.py.
#[test] #[ignore] fn a_file_for_each_kind() {
    let d = std::path::PathBuf::from(std::env::var("KEXEL_KINDS").expect("a folder")); for k in KINDS { let (mut b, s) = sample(); add(&mut b, s, k, 0, if matches!(k, "waterfall" | "treemap" | "sunburst" | "funnel" | "pareto") { (0, 0, 5, 1) } else { (0, 0, 5, 3) }); std::fs::write(d.join(format!("{k}.xlsx")), files::save_xlsx(&b).unwrap()).unwrap(); }
    let (mut b, s) = sample(); b.sheet_mut(s).sparks.insert((1, 4), Spark { kind: "col".into(), data: Rect::new(s, 1, 1, 1, 3), color: 0x336699 }); std::fs::write(d.join("spark.xlsx"), files::save_xlsx(&b).unwrap()).unwrap(); let (b, _) = sample(); std::fs::write(d.join("plain.xlsx"), files::save_xlsx(&b).unwrap()).unwrap();
}
/// Our workbook after Excel put a row in at 3, changed B2 and saved it.
#[test] fn charts_follow_what_excel_did() {
    let o = files::open_xlsx(include_bytes!("charts_saved_by_excel.xlsx")).unwrap(); assert!(o.lost.is_empty(), "{:?}", o.lost); let b = o.book; let s = b.order()[0]; let v = &b.sheet(s).unwrap().charts; assert_eq!(v.iter().map(|c| c.kind.as_str()).collect::<Vec<_>>(), KINDS);
    for c in v { assert_eq!(c.refs, [Some(Rect::new(s, 0, 0, 6, 3))], "{}", c.kind); let o = files::charts::opts(c); assert_eq!((o["title"].as_str().unwrap(), &o["target"]), (&*format!("A <{}> & more", c.kind), &serde_json::json!(50))); assert!((c.w - 480.0).abs() < 2.0 && (c.h - 288.0).abs() < 2.0 || c.y < 40.0, "{c:?}"); }
    let k = &b.sheet(s).unwrap().sparks; assert_eq!(k[&(3, 4)].data, Rect::new(s, 3, 1, 3, 3)); assert_eq!(k.len(), 3, "Excel gives the new row one too");
}
#[test] fn excels_newer_charts_open() {
    let o = files::open_xlsx(include_bytes!("new_charts_by_excel.xlsx")).unwrap(); assert!(o.lost.is_empty(), "{:?}", o.lost); let s = o.book.order()[0]; let v = &o.book.sheet(s).unwrap().charts; assert_eq!(v.iter().map(|c| c.kind.as_str()).collect::<Vec<_>>(), ["waterfall", "treemap", "sunburst", "hist", "pareto", "box", "funnel"]);
    for c in v { assert!(files::charts::table(&o.book, &c.kind, &files::charts::opts(c), &c.refs).unwrap().series[0].name == "Amount", "{c:?}"); assert_eq!(c.refs.len(), 1, "{c:?}"); }
}
#[test] fn an_ordinary_excel_chart_opens() { let o = files::open_xlsx(include_bytes!("made_by_excel.xlsx")).unwrap(); let s = o.book.order()[0]; let c = &o.book.sheet(s).unwrap().charts[0]; assert_eq!(c.kind, "col"); println!("{c:?}"); }
