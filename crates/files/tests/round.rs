use engine::book::CondRule;
use engine::*;
fn set(b: &mut Book, s: u32, a: &str, t: &str) { let (r, c) = parse_a1(a).unwrap(); b.enter(s, r, c, t).unwrap() }
fn sample() -> (Book, u32, u32) {
    let mut b = Book::empty(); let s = b.new_sheet("Main & more"); let t = b.new_sheet("It's data");
    for r in 1..=20 { set(&mut b, t, &format!("A{r}"), &(r * 3).to_string()); set(&mut b, t, &format!("B{r}"), ["red", "blue"][r % 2]) }
    b.define("Rate", "='It''s data'!$A$2", s).unwrap();
    for (a, f) in [("A1", "Hello <b> \"q\" & more"), ("A2", "12.5%"), ("A3", "3/2/2024"), ("A4", "=SUM('It''s data'!A1:A20)*Rate"), ("A5", "=XLOOKUP(9,'It''s data'!A1:A20,'It''s data'!B1:B20)"), ("A6", "=1/0"), ("A7", "true"), ("A8", "=\"a\"&CHAR(10)&\"b\""), ("C1", "=SEQUENCE(3,2)"), ("C5", "=SUM(C1#)"), ("F1", "=SUMPRODUCT(('It''s data'!A1:A20>9)*1)"), ("F2", "=LET(x,5,x*2)"), ("F3", "=MAX(('It''s data'!B1:B20=\"red\")*'It''s data'!A1:A20)"), ("F4", "'007"), ("F5", "=LAMBDA(Qty,Price,Qty*Price)(3,4)"), ("F6", "=1.5E-7*2")] { set(&mut b, s, a, f) }
    set(&mut b, t, "D1", "{Say A1 in words}"); let q = engine::ai::question(&b, t, 0, 3).unwrap().0; b.answers.insert(q, Val::str("three")); b.after(vec![Rect::cell(t, 0, 3)], false);
    b.sheet_mut(t).filter = Some(Rect::new(t, 0, 0, 19, 1)); b.sheet_mut(t).picks = vec![(1, vec!["red".into()])];
    b.format(Rect::new(s, 0, 0, 1, 2), |x, _, _| { x.bold = true; x.fill = Some(0xFFCC00); x.color = Some(0x123456); x.h = 2; x.border[3] = (1, 0) });
    b.merge(Rect::new(s, 20, 0, 21, 2), true);
    let sh = b.sheet_mut(s); sh.freeze = (1, 1); sh.widths.insert(1, 121.0); sh.heights.insert(4, 40.0); sh.notes.insert((0, 0), "A note".into()); sh.links.insert((1, 0), "https://example.com/?a=1&b=2".into());
    sh.rules.push(CondRule { area: Rect::new(s, 0, 2, 4, 3), kind: "gt".into(), a: "3".into(), b: String::new(), fill: Some(0xFFC7CE), color: Some(0x9C0006) }); std::sync::Arc::make_mut(&mut sh.hidden_rows).insert(30);
    (b, s, t)
}
#[test] fn our_own_files_come_back_the_same() {
    let (b, _, _) = sample(); let bytes = files::save_xlsx(&b).unwrap(); std::fs::write(std::env::temp_dir().join("kexel_test.xlsx"), &bytes).unwrap();
    let o = files::open_xlsx(&bytes).unwrap(); let k = o.book; assert!(o.lost.is_empty(), "{:?}", o.lost); assert_eq!(o.frozen, 0); assert_eq!(k.order().len(), 2);
    for (s, t) in b.order().iter().zip(k.order()) {
        let (x, y) = (b.sheet(*s).unwrap(), k.sheet(*t).unwrap()); assert_eq!(x.name, y.name);
        for r in 0..25 { for c in 0..8 { assert_eq!(format!("{:?}", b.get(*s, r, c)), format!("{:?}", k.get(*t, r, c)), "{}", a1(r, c)); assert_eq!(b.formula(*s, r, c), k.formula(*t, r, c)); assert_eq!(b.style_of(*s, r, c), k.style_of(*t, r, c), "{}", a1(r, c)); } }
        assert_eq!((x.filter, &x.picks), (y.filter, &y.picks)); assert_eq!((x.freeze, &x.merges, &x.notes, &x.links, &x.rules, &x.hidden_rows, &x.heights, &x.widths), (y.freeze, &y.merges, &y.notes, &y.links, &y.rules, &y.hidden_rows, &y.heights, &y.widths));
    }
    let t = k.order()[1]; assert_eq!(k.formula(t, 0, 3).unwrap(), "{Say A1 in words}"); assert!(engine::ai::question(&k, t, 0, 3).unwrap().1, "an answered cell is still answered");
}
#[test] fn a_file_made_by_excel_opens_right() {
    let o = files::open_xlsx(include_bytes!("made_by_excel.xlsx")).unwrap(); let b = o.book; let s = b.order()[0]; assert_eq!(o.frozen, 0);
    assert!(o.lost.is_empty(), "{:?}", o.lost); let ch = &b.sheet(s).unwrap().choices; assert_eq!(ch.len(), 1, "the drop-down list in H1 is kept"); assert_eq!((ch[0].area.r0, ch[0].area.c0), (0, 7));
    let f = |a: &str| { let (r, c) = parse_a1(a).unwrap(); b.formula(s, r, c).unwrap_or_default() }; let v = |a: &str| { let (r, c) = parse_a1(a).unwrap(); b.shown(s, r, c).0.unwrap_or_default() };
    assert_eq!(f("B3"), "=A3*2"); assert_eq!(v("B3"), "6"); assert_eq!(f("D1"), "=SEQUENCE(3)"); assert_eq!(v("D3"), "3"); assert_eq!(f("E1"), "=SUM(D1#)"); assert_eq!(f("F1"), "=XLOOKUP(2,A1:A5,B1:B5)"); assert_eq!(v("G1"), "1,234.50"); assert_eq!(v("G2"), "05/03/2024");
    let st = b.style_of(s, 0, 6); assert!(st.bold); assert_eq!(st.fill, Some(0xFF0000)); assert_eq!(b.sheet(s).unwrap().freeze, (1, 0)); assert_eq!(b.sheet(s).unwrap().merges, [Rect::new(s, 7, 0, 7, 2)]); assert_eq!(b.sheet(s).unwrap().notes[&(0, 0)], "Check this");
}
#[test] fn csv_is_data_not_formulas() {
    let o = files::open_csv(b"name,amount,date\r\n\"Green, K\",\"1,250.50\",05/03/2024\r\n=1+1,-3,\"say \"\"hi\"\"\"\r\n", "x"); let b = o.unwrap().book; let s = b.order()[0];
    assert!(matches!(b.get(s, 1, 1), Val::Num(x) if x == 1250.5)); assert_eq!(b.shown(s, 1, 2).0.unwrap(), "05/03/2024"); assert!(matches!(b.get(s, 2, 0), Val::Str(x) if &*x == "=1+1")); assert_eq!(b.formula(s, 2, 0), None); assert!(matches!(b.get(s, 2, 2), Val::Str(x) if &*x == "say \"hi\""));
    let out = String::from_utf8(files::save_csv(&b, s)).unwrap(); assert!(out.contains("\"Green, K\",1250.5,05/03/2024") || out.contains("\"Green, K\",\"1,250.50\",05/03/2024"), "{out}");
}
#[test] fn damaged_and_old_files_say_so() { assert!(files::open_xlsx(b"nonsense").err().unwrap().contains("damaged")); assert!(files::open_xlsx(&[0xD0, 0xCF, 0x11, 0xE0, 0, 0]).err().unwrap().contains("damaged")); }
#[test] fn add_in_formulas_keep_the_figures_excel_left() {
    let mut b = Book::empty(); let s = b.new_sheet("S"); set(&mut b, s, "A1", "AAPL"); set(&mut b, s, "B1", "=_xll.FDS(A1,\"P_PRICE\")"); set(&mut b, s, "C1", "=B1*2");
    // Typed here, there is no figure to show.
    assert!(matches!(b.get(s, 0, 1), Val::Err(E::Name))); b.put(s, 0, 1, &Val::Num(190.5)); let bytes = files::save_xlsx(&b).unwrap();
    let o = files::open_xlsx(&bytes).unwrap(); let mut k = o.book; let s = k.order()[0]; assert_eq!(o.frozen, 1); k.calc_now();
    assert!(matches!(k.get(s, 0, 1), Val::Num(x) if x == 190.5)); assert!(matches!(k.get(s, 0, 2), Val::Num(x) if x == 381.0)); assert_eq!(k.formula(s, 0, 1).unwrap(), "=_xll.FDS(A1,\"P_PRICE\")");
    // Copied somewhere else it asks about something else, so the old figure would be wrong.
    set(&mut k, s, "A2", "MSFT"); k.paste(&engine::book::Clip { from: Rect::cell(s, 0, 1), cut: false }, Rect::cell(s, 1, 1), "all", false).unwrap(); assert!(matches!(k.get(s, 1, 1), Val::Err(E::Name)));
    k.fill(Rect::cell(s, 0, 1), Rect::new(s, 0, 1, 3, 1), true); assert!(matches!(k.get(s, 2, 1), Val::Err(E::Name))); assert!(matches!(k.get(s, 0, 1), Val::Num(x) if x == 190.5));
}
#[test] fn the_ordinary_font_is_the_files_own() {
    let mut b = Book::empty(); b.normal("Arial", 100); let s = b.new_sheet("S"); set(&mut b, s, "A1", "x");
    for data in [files::save_xlsx(&b).unwrap(), files::save_xls(&b).unwrap().0] { let k = files::open_xlsx(&data).unwrap().book; let s = k.order()[0]; for at in [(0, 0), (7, 7)] { let y = k.style_of(s, at.0, at.1); assert_eq!((y.font.as_str(), y.size), ("Arial", 100)); } }
}
#[test] fn page_setup_groups_and_right_to_left_come_back() {
    let mut b = Book::empty(); let s = b.new_sheet("גיליון 1"); for r in 0..40 { set(&mut b, s, &format!("A{}", r + 1), &r.to_string()) }
    { let sh = b.sheet_mut(s); sh.rtl = true; sh.sum_above = true;
      let p = &mut sh.page; p.paper = 9; p.wide = true; p.margins = [0.25, 0.25, 0.5, 0.5, 0.2, 0.2]; p.fit = Some((1, 0)); p.area = Some(Rect::new(s, 0, 0, 39, 3)); p.title_rows = Some((0, 1)); p.title_cols = Some((0, 0));
      p.breaks_rows = vec![20, 30]; p.breaks_cols = vec![2]; p.grid = true; p.heads = true; p.centre_h = true; p.header = "&L&A&RPage &P of &N".into(); p.footer = "&C&F".into(); p.first = Some(3); p.across_first = true;
      let lv = std::sync::Arc::make_mut(&mut sh.levels_rows); for r in 2..=6 { lv.insert(r, 1); } for r in 3..=4 { lv.insert(r, 2); } std::sync::Arc::make_mut(&mut sh.levels_cols).insert(1, 1);
      let h = std::sync::Arc::make_mut(&mut sh.hidden_rows); for r in 3..=4 { h.insert(r); } std::sync::Arc::make_mut(&mut sh.shut_rows).insert(2); }
    let k = files::open_xlsx(&files::save_xlsx(&b).unwrap()).unwrap().book; let (x, y) = (b.sheet(s).unwrap(), k.sheet(k.order()[0]).unwrap());
    assert!(y.rtl); assert_eq!(x.page, y.page); assert_eq!((&x.levels_rows, &x.levels_cols, x.sum_above, &x.hidden_rows, &x.shut_rows), (&y.levels_rows, &y.levels_cols, y.sum_above, &y.hidden_rows, &y.shut_rows));
    let xls = files::open_xls(&files::save_xls(&b).unwrap().0).unwrap().book; assert!(xls.sheet(xls.order()[0]).unwrap().rtl);
}
#[test] fn filter_rules_come_back() {
    use engine::store::FilterRule as F;
    let mut b = Book::empty(); let s = b.new_sheet("Data"); for r in 0..10 { set(&mut b, s, &format!("A{}", r + 1), &r.to_string()); set(&mut b, s, &format!("B{}", r + 1), "x"); set(&mut b, s, &format!("C{}", r + 1), "y"); set(&mut b, s, &format!("D{}", r + 1), "z") }
    let rules = vec![(0, F::Custom { and: true, a: ("greaterThan".into(), "2".into()), b: Some(("lessThan".into(), "8".into())) }), (1, F::Top { top: false, percent: true, n: 25.0 }), (2, F::Average { above: true }), (3, F::Colour { font: false, color: Some(0xFFFF00) })];
    { let sh = b.sheet_mut(s); sh.filter = Some(Rect::new(s, 0, 0, 9, 3)); sh.conds = rules.clone(); }
    let k = files::open_xlsx(&files::save_xlsx(&b).unwrap()).unwrap().book; assert_eq!(k.sheet(k.order()[0]).unwrap().conds, rules);
}
#[test] fn comment_threads_come_back_beside_notes() {
    use engine::store::{Post, Thread};
    let mut b = Book::empty(); let s = b.new_sheet("Data"); set(&mut b, s, "A1", "1");
    let p = |w: &str, t: &str| Post { who: w.into(), when: "2026-12-29T10:15:00".into(), text: t.into(), id: String::new() };
    { let sh = b.sheet_mut(s); sh.notes.insert((0, 0), "A plain note".into()); sh.threads.insert((2, 1), Thread { posts: vec![p("Robin", "Check this <total> & tax"), p("Dana", "שלום, done")], done: true }); sh.threads.insert((4, 0), Thread { posts: vec![p("Robin", "Second")], done: false }); }
    let bytes = files::save_xlsx(&b).unwrap(); let k = files::open_xlsx(&bytes).unwrap(); let y = k.book.sheet(k.book.order()[0]).unwrap();
    assert!(k.lost.is_empty(), "{:?}", k.lost); assert_eq!(y.notes.len(), 1); assert_eq!(y.notes[&(0, 0)], "A plain note");
    let t = &y.threads[&(2, 1)]; assert!(t.done); assert_eq!(t.posts.iter().map(|p| (p.who.as_str(), p.text.as_str())).collect::<Vec<_>>(), [("Robin", "Check this <total> & tax"), ("Dana", "שלום, done")]); assert_eq!(t.posts[0].when, "2026-12-29T10:15:00.00");
    assert_eq!(y.threads[&(4, 0)].posts.len(), 1);
    // Saved again, the ids stay the same.
    let again = files::open_xlsx(&files::save_xlsx(&k.book).unwrap()).unwrap(); assert_eq!(again.book.sheet(again.book.order()[0]).unwrap().threads[&(2, 1)].posts[1].id, t.posts[1].id);
}
#[test] fn named_functions_are_kept_as_lambda_names() {
    let mut b = Book::empty(); let s = b.new_sheet("S"); b.define("Tax", "=LAMBDA(amount,rate,ROUND(amount*rate,2))", s).unwrap(); set(&mut b, s, "A1", "=Tax(99.99,0.17)");
    let bytes = files::save_xlsx(&b).unwrap(); let x = String::from_utf8_lossy(&bytes); let _ = x;
    let o = files::open_xlsx(&bytes).unwrap(); let k = o.book; assert!(o.lost.is_empty(), "{:?}", o.lost); assert_eq!(k.formula(k.order()[0], 0, 0).unwrap(), "=Tax(99.99,0.17)"); assert_eq!(k.shown(k.order()[0], 0, 0).0.unwrap(), "17");
    assert_eq!(k.st.names.get("tax").map(|n| n.text.clone()), Some("=LAMBDA(amount,rate,ROUND(amount*rate,2))".to_string()));
}
