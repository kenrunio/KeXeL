//! What a selection means as a chart, and charts keeping up with their cells.
use engine::*; use engine::chart::*;
fn book(rows: &[&[&str]]) -> (Book, u32) { let mut b = Book::empty(); let s = b.new_sheet("S"); for (r, x) in rows.iter().enumerate() { for (c, t) in x.iter().enumerate() { if !t.is_empty() { b.enter(s, r as u32, c as u32, t).unwrap() } } } (b, s) }
fn q(s: u32, a: (u32, u32, u32, u32)) -> Option<Rect> { Some(Rect::new(s, a.0, a.1, a.2, a.3)) }
fn names(t: &Table) -> Vec<&str> { t.series.iter().map(|s| s.name.as_str()).collect() }
#[test] fn names_and_headings_are_recognised() {
    let (b, s) = book(&[&["Region", "Sales", "Cost"], &["North", "5", "2"], &["South", "7", "3"], &["East", "1", "1"], &["West", "2", "1"]]); let t = read(&b, &[q(s, (0, 0, 4, 2))], &Ask::default()).unwrap();
    assert_eq!(names(&t), ["Sales", "Cost"]); assert_eq!(t.labels.len(), 1); assert_eq!(t.series[0].vals, [Rect::new(s, 1, 1, 4, 1)]); assert_eq!(t.labels[0].at, [Rect::new(s, 1, 0, 4, 0)]);
}
#[test] fn years_across_the_top_or_down_the_side_are_names_not_figures() {
    let (b, s) = book(&[&["", "2022", "2023", "2024", "2025"], &["Rent", "5", "2", "4", "4"], &["Food", "7", "3", "4", "4"]]); let t = read(&b, &[q(s, (0, 0, 2, 4))], &Ask::default()).unwrap(); assert_eq!(names(&t), ["Rent", "Food"]); assert_eq!(t.series[1].vals, [Rect::new(s, 2, 1, 2, 4)]);
    let (b, s) = book(&[&["Year", "Profit"], &["2022", "5"], &["2023", "6"], &["2024", "9"]]); let t = read(&b, &[q(s, (0, 0, 3, 1))], &Ask::default()).unwrap(); assert_eq!((names(&t), t.labels.len()), (vec!["Profit"], 1));
    let t = read(&b, &[q(s, (0, 0, 3, 1))], &Ask { xy: true, ..Default::default() }).unwrap(); assert_eq!((names(&t), t.labels.len()), (vec!["Year", "Profit"], 0));
}
#[test] fn a_heading_over_nothing_is_not_a_series() { let (b, s) = book(&[&["Name", "A", "Trend"], &["x", "1"], &["y", "4"]]); assert_eq!(names(&read(&b, &[q(s, (0, 0, 2, 2))], &Ask::default()).unwrap()), ["A"]); }
#[test] fn separate_columns_can_be_picked_and_bare_numbers_work() {
    let (b, s) = book(&[&["Name", "A", "B", "C"], &["x", "1", "2", "3"], &["y", "4", "5", "6"], &["z", "7", "8", "9"], &["w", "7", "8", "9"]]);
    let t = read(&b, &[q(s, (0, 0, 4, 0)), q(s, (0, 3, 4, 3))], &Ask::default()).unwrap(); assert_eq!(names(&t), ["C"]); assert_eq!(t.labels.len(), 1);
    let t = read(&b, &[q(s, (1, 1, 4, 2))], &Ask::default()).unwrap(); assert_eq!((names(&t), t.labels.len(), t.head), (vec!["Series 1", "Series 2"], 0, false));
    let t = read(&b, &[q(s, (0, 0, MAX_ROW - 1, 1))], &Ask::default()).unwrap(); assert_eq!(t.series[0].vals, [Rect::new(s, 1, 1, 4, 1)]);
}
#[test] fn charts_and_sparklines_follow_inserted_rows_and_undo() {
    let (mut b, s) = book(&[&["a", "1", "2"], &["b", "3", "4"]]); b.checkpoint("Chart"); b.sheet_mut(s).charts.push(Chart { id: 1, kind: "col".into(), opts: "{}".into(), refs: vec![q(s, (0, 0, 1, 1))], x: 200.0, y: 100.0, w: 300.0, h: 200.0 }); b.sheet_mut(s).sparks.insert((1, 4), Spark { kind: "line".into(), data: Rect::new(s, 1, 1, 1, 2), color: 0 });
    b.splice(s, true, 1, 2).unwrap(); let c = &b.sheet(s).unwrap().charts[0]; assert_eq!((c.refs[0], c.y), (q(s, (0, 0, 3, 1)), 140.0)); assert_eq!(b.sheet(s).unwrap().sparks[&(3, 4)].data, Rect::new(s, 3, 1, 3, 2));
    b.splice(s, true, 0, -4).unwrap(); let c = &b.sheet(s).unwrap().charts[0]; assert_eq!((c.refs[0], c.y), (None, 60.0)); b.undo(); b.undo(); assert_eq!(b.sheet(s).unwrap().charts[0].y, 100.0); b.undo(); assert!(b.sheet(s).unwrap().charts.is_empty());
    b.redo(); let k = b.copy_sheet(s); assert_eq!(b.sheet(k).unwrap().charts[0].refs[0].unwrap().s, k);
}
#[test] fn charts_and_sparklines_follow_moved_cells_and_lost_sheets() {
    let (mut b, s) = book(&[&["a", "1", "2"], &["b", "3", "4"]]); let k = b.add_sheet(None); b.sheet_mut(k).charts.push(Chart { id: 1, kind: "col".into(), opts: "{}".into(), refs: vec![q(s, (0, 0, 1, 1)), q(k, (0, 0, 1, 1))], x: 0.0, y: 0.0, w: 300.0, h: 200.0 }); b.sheet_mut(s).sparks.insert((0, 3), Spark { kind: "line".into(), data: Rect::new(s, 0, 1, 0, 2), color: 0 });
    b.paste(&engine::book::Clip { from: Rect::new(s, 0, 0, 1, 3), cut: true }, Rect::cell(s, 5, 0), "all", false).unwrap(); assert_eq!(b.sheet(k).unwrap().charts[0].refs[0], q(s, (5, 0, 6, 1))); assert_eq!(b.sheet(s).unwrap().sparks[&(5, 3)].data, Rect::new(s, 5, 1, 5, 2));
    b.paste(&engine::book::Clip { from: Rect::new(s, 5, 3, 5, 3), cut: false }, Rect::cell(s, 6, 3), "all", false).unwrap(); assert_eq!(b.sheet(s).unwrap().sparks[&(6, 3)].data, Rect::new(s, 6, 1, 6, 2));
    b.delete_sheet(s).unwrap(); assert_eq!(b.sheet(k).unwrap().charts[0].refs, [None, q(k, (0, 0, 1, 1))]);
}
