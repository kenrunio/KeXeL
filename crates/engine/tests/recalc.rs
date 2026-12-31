//! Recalculation: right order, nothing stale, nothing lost.
use engine::*;
use engine::book::Clip;

fn book() -> (Book, u32) { let mut b = Book::empty(); let s = b.new_sheet("S"); (b, s) }
fn set(b: &mut Book, s: u32, a: &str, t: &str) { let (r, c) = parse_a1(a).unwrap(); b.enter(s, r, c, t).unwrap() }
fn show(b: &Book, s: u32, a: &str) -> String { let (r, c) = parse_a1(a).unwrap(); match b.get(s, r, c) { Val::Err(e) => e.text().into(), v => engine::eval::text(&v).unwrap().to_string() } }
fn f(b: &Book, s: u32, a: &str) -> String { let (r, c) = parse_a1(a).unwrap(); b.formula(s, r, c).unwrap_or_default() }
fn area(s: u32, a: &str) -> Rect { let (x, y) = a.split_once(':').unwrap_or((a, a)); let (p, q) = (parse_a1(x).unwrap(), parse_a1(y).unwrap()); Rect::new(s, p.0, p.1, q.0, q.1) }

#[test] fn an_edit_reaches_everything_that_depends_on_it() {
    let (mut b, s) = book(); for (a, t) in [("A1", "2"), ("B1", "=A1*3"), ("C1", "=B1+A1"), ("D1", "=SUM(A1:C1)")] { set(&mut b, s, a, t) }
    assert_eq!(show(&b, s, "D1"), "16"); set(&mut b, s, "A1", "10"); assert_eq!(show(&b, s, "D1"), "80");
}
#[test] fn a_running_balance_over_100_000_rows() {
    let (mut b, s) = book(); let n = 100_000; for r in 0..n { b.put(s, r, 0, &Val::Num(1.0)) }
    set(&mut b, s, "B1", "=A1"); set(&mut b, s, "B2", "=B1+A2"); b.fill(area(s, "B2:B2"), Rect::new(s, 1, 1, n - 1, 1), false);
    assert_eq!(show(&b, s, "B100000"), "100000"); set(&mut b, s, "A50000", "11"); assert_eq!(show(&b, s, "B100000"), "100010"); assert_eq!(show(&b, s, "B49999"), "49999");
}
#[test] fn two_columns_that_feed_each_other_row_by_row() {
    let (mut b, s) = book(); set(&mut b, s, "A1", "100"); set(&mut b, s, "B1", "=A1*0.1"); set(&mut b, s, "A2", "=A1+B1"); b.fill(area(s, "A2:A2"), area(s, "A2:A5000"), false); b.fill(area(s, "B1:B1"), area(s, "B1:B5000"), false);
    let want = 100.0 * 1.1f64.powi(19); let Val::Num(x) = b.get(s, 19, 0) else { panic!() }; assert!((x - want).abs() < 1e-6, "{x} {want}");
}
#[test] fn upward_chains_and_tangled_chains() {
    let (mut b, s) = book(); set(&mut b, s, "A500", "1"); set(&mut b, s, "A499", "=A500+1"); b.fill(area(s, "A499:A499"), area(s, "A1:A499"), false); assert_eq!(show(&b, s, "A1"), "500");
    // B reads C above, C reads B below: no single direction works.
    for r in 1..=50 { set(&mut b, s, &format!("B{r}"), if r % 2 == 0 { "7" } else { "=1" }) } set(&mut b, s, "D1", "=E2"); set(&mut b, s, "D2", "=E3"); set(&mut b, s, "E3", "5"); set(&mut b, s, "E2", "=D2*2"); assert_eq!(show(&b, s, "D1"), "10");
}
#[test] fn circles_are_reported_not_guessed() {
    let (mut b, s) = book(); set(&mut b, s, "A1", "=B1+1"); set(&mut b, s, "B1", "=A1+1"); set(&mut b, s, "C1", "=5"); assert_eq!(show(&b, s, "A1"), "#CIRC!"); assert_eq!(show(&b, s, "C1"), "5"); assert!(b.last.circular > 0);
    set(&mut b, s, "B1", "4"); assert_eq!(show(&b, s, "A1"), "5"); assert_eq!(b.last.circular, 0);
}
#[test] fn arrays_spill_shrink_and_stop_at_obstacles() {
    let (mut b, s) = book(); set(&mut b, s, "A1", "3"); set(&mut b, s, "C1", "=SEQUENCE(A1)"); set(&mut b, s, "E1", "=SUM(C1:C10)"); set(&mut b, s, "F1", "=SUM(C1#)");
    assert_eq!((show(&b, s, "C3").as_str(), show(&b, s, "E1").as_str(), show(&b, s, "F1").as_str()), ("3", "6", "6"));
    set(&mut b, s, "A1", "2"); assert_eq!((show(&b, s, "C3").as_str(), show(&b, s, "E1").as_str(), show(&b, s, "F1").as_str()), ("", "3", "3"));
    set(&mut b, s, "A1", "4"); set(&mut b, s, "C2", "x"); assert_eq!(show(&b, s, "C1"), "#SPILL!"); assert_eq!(show(&b, s, "C3"), "");
    set(&mut b, s, "C2", ""); assert_eq!(show(&b, s, "C4"), "4"); set(&mut b, s, "C1", ""); assert_eq!(show(&b, s, "C4"), "");
}
#[test] fn indirect_and_offset_follow_their_targets() {
    let (mut b, s) = book(); set(&mut b, s, "A1", "=INDIRECT(\"C\"&B1)"); set(&mut b, s, "B1", "2"); set(&mut b, s, "C2", "=D1*2"); set(&mut b, s, "D1", "4"); assert_eq!(show(&b, s, "A1"), "8");
    set(&mut b, s, "D1", "5"); assert_eq!(show(&b, s, "A1"), "10"); set(&mut b, s, "C3", "99"); set(&mut b, s, "B1", "3"); assert_eq!(show(&b, s, "A1"), "99");
    set(&mut b, s, "E1", "=SUM(OFFSET(C1,0,0,B1,1))"); assert_eq!(show(&b, s, "E1"), "109"); set(&mut b, s, "C1", "1"); assert_eq!(show(&b, s, "E1"), "110");
}
#[test] fn inserting_and_deleting_rows_keeps_formulas_pointing_right() {
    let (mut b, s) = book(); for r in 1..=5 { set(&mut b, s, &format!("A{r}"), &r.to_string()); set(&mut b, s, &format!("B{r}"), &format!("=A{r}*2")) } set(&mut b, s, "C1", "=SUM(A1:A5)"); set(&mut b, s, "C2", "=$A$4"); set(&mut b, s, "C3", "=SUM(A:A)");
    b.splice(s, true, 2, 2).unwrap(); assert_eq!(f(&b, s, "C1"), "=SUM(A1:A7)"); assert_eq!(f(&b, s, "C2"), "=$A$6"); assert_eq!(f(&b, s, "B5"), "=A5*2"); assert_eq!(show(&b, s, "B5"), "6"); assert_eq!(show(&b, s, "C1"), "15"); assert_eq!(f(&b, s, "C5"), "=SUM(A:A)");
    b.splice(s, true, 2, -2).unwrap(); assert_eq!(f(&b, s, "C1"), "=SUM(A1:A5)"); assert_eq!(show(&b, s, "C1"), "15");
    b.splice(s, true, 3, -1).unwrap(); assert_eq!(f(&b, s, "C1"), "=SUM(A1:A4)"); assert_eq!(show(&b, s, "C1"), "11"); assert_eq!(show(&b, s, "C2"), "#REF!"); assert_eq!(f(&b, s, "B4"), "=A4*2");
    b.splice(s, false, 0, 1).unwrap(); assert_eq!(f(&b, s, "D1"), "=SUM(B1:B4)"); assert_eq!(f(&b, s, "C4"), "=B4*2");
    for _ in 0..4 { b.undo(); } assert_eq!(f(&b, s, "C2"), "=$A$4"); assert_eq!(show(&b, s, "C2"), "4"); set(&mut b, s, "A4", "40"); assert_eq!(show(&b, s, "C1"), "51");
}
#[test] fn copying_moves_references_and_cutting_does_not() {
    let (mut b, s) = book(); set(&mut b, s, "A1", "1"); set(&mut b, s, "A2", "2"); set(&mut b, s, "B1", "=A1+$A$1"); set(&mut b, s, "C1", "=B1");
    b.paste(&Clip { from: area(s, "B1"), cut: false }, area(s, "B2:B3"), "all", false).unwrap(); assert_eq!(f(&b, s, "B2"), "=A2+$A$1"); assert_eq!(show(&b, s, "B2"), "3"); assert_eq!(f(&b, s, "B3"), "=A3+$A$1");
    b.paste(&Clip { from: area(s, "B1"), cut: true }, area(s, "E5"), "all", false).unwrap(); assert_eq!(f(&b, s, "E5"), "=A1+$A$1"); assert_eq!(f(&b, s, "C1"), "=E5"); assert_eq!(show(&b, s, "C1"), "2");
    b.paste(&Clip { from: area(s, "B2"), cut: false }, area(s, "F1"), "values", false).unwrap(); assert_eq!(f(&b, s, "F1"), ""); assert_eq!(show(&b, s, "F1"), "3");
}
#[test] fn fill_continues_patterns() {
    let (mut b, s) = book(); for (a, t) in [("A1", "1"), ("A2", "3"), ("B1", "Mon"), ("C1", "Item 9"), ("D1", "31/01/2024"), ("D2", "29/02/2024"), ("E1", "5"), ("F1", "15/01/2024"), ("F2", "15/02/2024")] { set(&mut b, s, a, t) }
    b.fill(area(s, "A1:A2"), area(s, "A1:A5"), false); b.fill(area(s, "B1"), area(s, "B1:B8"), false); b.fill(area(s, "C1"), area(s, "C1:C3"), false); b.fill(area(s, "E1"), area(s, "E1:E3"), false); b.fill(area(s, "F1:F2"), area(s, "F1:F4"), false);
    assert_eq!((show(&b, s, "A5").as_str(), show(&b, s, "B8").as_str(), show(&b, s, "C3").as_str(), show(&b, s, "E3").as_str()), ("9", "Mon", "Item 11", "5")); assert_eq!(b.shown(s, 3, 5).0.unwrap(), "15/04/2024");
}
#[test] fn sort_moves_whole_rows_with_blanks_last() {
    let (mut b, s) = book(); for (i, (x, y)) in [("Name", "N"), ("b", "2"), ("", "9"), ("a", "3"), ("C", "1")].iter().enumerate() { set(&mut b, s, &format!("A{}", i + 1), x); set(&mut b, s, &format!("B{}", i + 1), y); if i > 0 { set(&mut b, s, &format!("C{}", i + 1), &format!("=B{}*10", i + 1)) } }
    b.sort(area(s, "A1:C5"), &[(0, false)], true).unwrap(); let col = |c: &str| (1..=5).map(|r| show(&b, s, &format!("{c}{r}"))).collect::<Vec<_>>().join(","); assert_eq!(col("A"), "Name,a,b,C,"); assert_eq!(col("B"), "N,3,2,1,9"); assert_eq!(col("C"), ",30,20,10,90");
}
#[test] fn names_and_sheets() {
    let (mut b, s) = book(); let t = b.new_sheet("My Data"); set(&mut b, t, "A1", "7"); b.define("Rate", "='My Data'!$A$1", s).unwrap(); set(&mut b, s, "A1", "=Rate*2"); set(&mut b, s, "A2", "='My Data'!A1+1"); assert_eq!(show(&b, s, "A1"), "14");
    set(&mut b, t, "A1", "8"); assert_eq!(show(&b, s, "A1"), "16"); b.rename_sheet(t, "New").unwrap(); assert_eq!(f(&b, s, "A2"), "=New!A1+1"); b.delete_sheet(t).unwrap(); assert_eq!(show(&b, s, "A2"), "#REF!"); b.undo(); assert_eq!(show(&b, s, "A2"), "9");
}
#[test] fn typing_understands_what_was_typed() {
    let (mut b, s) = book(); for (t, shown) in [("5%", "5%"), ("1,234", "1,234"), ("3/2/2024", "03/02/2024"), ("2:30 pm", "14:30"), ("'007", "007"), ("true", "TRUE"), ("₪5.50", "₪5.50"), ("12 apples", "12 apples"), ("-4", "-4"), ("1e3", "1.00E+03")] { set(&mut b, s, "A1", ""); b.clear(area(s, "A1"), true, true); set(&mut b, s, "A1", t); assert_eq!(b.shown(s, 0, 0).0.unwrap(), shown, "typed {t}") }
    assert!(b.enter(s, 0, 0, "=SUM(").is_err()); assert!(b.enter(s, 0, 0, "=VLOOKUP(1)").is_err());
}
/// Random sheets and random edits: the quick recalculation must equal a full one, and both must equal one cell at a time.
#[test] fn quick_recalculation_equals_full_recalculation() {
    let mut z = 88172645463325252u64; let mut rnd = |n: u64| { z ^= z << 13; z ^= z >> 7; z ^= z << 17; z % n };
    for round in 0..60 {
        let (mut b, s) = book(); let (rows, cols) = (30u32, 6u32);
        let cell = |rnd: &mut dyn FnMut(u64) -> u64| format!("{}{}{}{}", ["", "$"][rnd(4).min(1) as usize ^ 1], col_name(rnd(cols as u64) as u32), ["", "$"][(rnd(4) == 0) as usize], rnd(rows as u64) + 1);
        for step in 0..60 {
            let (r, c) = (rnd(rows as u64) as u32, rnd(cols as u64) as u32);
            let t = match rnd(12) { 0 => String::new(), 1 => "word".into(), 2..=4 => rnd(100).to_string(), 5 => format!("=SUM({}:{})", cell(&mut rnd), cell(&mut rnd)), 6 => format!("=IF({}>40,{},{}*2)", cell(&mut rnd), cell(&mut rnd), cell(&mut rnd)), 7 => format!("=COUNTIF({}:{},\">\"&{})", cell(&mut rnd), cell(&mut rnd), cell(&mut rnd)), 8 => format!("=OFFSET({},{},0)+1", cell(&mut rnd), rnd(3)), 9 => format!("=MAX({}:{})-{}", cell(&mut rnd), cell(&mut rnd), cell(&mut rnd)), _ => format!("={}+{}/7", cell(&mut rnd), cell(&mut rnd)) };
            match rnd(8) { 0 => { let e = (r + 1 + rnd(12) as u32).min(rows - 1); if e > r { b.fill(Rect::cell(s, r, c), Rect::new(s, r, c, e, c), false) } } 1 if step % 9 == 0 => b.splice(s, rnd(2) == 0, r.min(c), if rnd(2) == 0 { 1 } else { -1 }).unwrap(), 2 => { b.undo(); } _ => b.enter(s, r, c, &t).unwrap() }
            let snap = |b: &Book| (0..rows + 5).flat_map(|r| (0..cols + 3).map(move |c| (r, c))).map(|(r, c)| format!("{:?}", b.get(s, r, c))).collect::<Vec<_>>();
            let quick = snap(&b); b.graph = None; b.calc_now(); let full = snap(&b);
            for (i, (q, f)) in quick.iter().zip(&full).enumerate() { let (r, c) = (i as u32 / (cols + 3), i as u32 % (cols + 3)); assert_eq!(q, f, "round {round} step {step}: {} holds {:?}", a1(r, c), b.formula(s, r, c)); }
            for r in 0..rows { for c in 0..cols { if let Some(t) = b.formula(s, r, c) { if matches!(b.get(s, r, c), Val::Err(E::Circ)) { continue; } let v = b.try_formula(s, r, c, &t).unwrap(); let (p, q) = (format!("{v:?}"), format!("{:?}", b.get(s, r, c))); if let (Val::Num(x), Val::Num(y)) = (&v, b.get(s, r, c)) { assert!((x - y).abs() <= 1e-9 * x.abs().max(1.0), "{} {t}: {p} {q}", a1(r, c)) } else if !matches!(b.get(s, r, c), Val::Err(E::Circ)) { assert_eq!(p, q, "round {round} step {step}: {} {t}", a1(r, c)) } } } }
        }
    }
}
#[test] fn an_instruction_in_braces_waits_for_its_answer() {
    let (mut b, s) = book(); set(&mut b, s, "B2", "Pfizer"); set(&mut b, s, "B3", "Nvidia"); set(&mut b, s, "C2", "{Classify B2 for the Q4 report}"); set(&mut b, s, "D2", "=LEN(C2)");
    assert_eq!(f(&b, s, "C2"), "{Classify B2 for the Q4 report}"); assert_eq!(show(&b, s, "C2"), "");
    let ask = |b: &Book, r| engine::ai::question(b, s, r, 2).unwrap(); let (q, known) = ask(&b, 1); assert!(!known); assert_eq!(q, "Classify B2 for the Q4 report\n\nB2: Pfizer");
    b.answers.insert(q, Val::str("health")); b.after(vec![area(s, "C2")], false); assert_eq!(show(&b, s, "C2"), "health"); assert_eq!(show(&b, s, "D2"), "6"); assert!(ask(&b, 1).1);
    // Filled down: the cell moves, the words do not.
    b.fill(area(s, "C2"), area(s, "C2:C3"), false); assert_eq!(f(&b, s, "C3"), "{Classify B3 for the Q4 report}"); assert!(!ask(&b, 2).1);
    // A changed input leaves the old answer showing, out of date. Changing it back finds the answer again.
    set(&mut b, s, "B2", "Intel"); assert_eq!(show(&b, s, "C2"), "health"); assert!(!ask(&b, 1).1); set(&mut b, s, "B2", "Pfizer"); assert!(ask(&b, 1).1);
    b.splice(s, true, 0, 1).unwrap(); assert_eq!(f(&b, s, "C3"), "{Classify B3 for the Q4 report}"); assert_eq!(show(&b, s, "C3"), "health");
    set(&mut b, s, "E1", "{Total of A1:B9 and 'S'!B3}"); assert_eq!(engine::ai::question(&b, s, 0, 4).unwrap().0.lines().next().unwrap(), "Total of A1:B9 and B3");
}
#[test] fn compiled_chains_give_exactly_the_careful_answers() {
    let build = |careful: bool| {
        engine::chain::CAREFUL.with(|c| c.set(careful)); let (mut b, s) = book(); let n = 3000u32;
        for r in 0..n { let t = match r % 211 { 50 => "text".into(), 90 => "".into(), 130 => "0".into(), 170 => "TRUE".into(), 200 if r > 2000 => "=1/0".into(), _ => format!("{}", (r * 7919 % 1000) as f64 / 8.0 - 40.0) }; if !t.is_empty() { b.enter(s, r, 0, &t).unwrap() } }
        // Each column restarts now and then, so one odd row does not hide the rest.
        let f = ["=IF(MOD(ROW(),100)=0,1,B1+A2)", "=C1*0.99+A2/8-1%", "=IF(D1>500,-D1,MAX(D1+A2,0,A2))", "=G1", "=ROUND(E2*0.05/12,2)", "=E2+F2-MIN(E2,50)", "=ABS(H1-A2)", "=IF($A$1>H2,I1,-(I1+1))", "=J1+0.1-0.1", "=SUM(K1,A2,1)", "=A2+0*L1", "=IF(A2<0,M1,A2)"];
        for (i, t) in f.iter().enumerate() { let c = i as u32 + 1; b.enter(s, 0, c, if c == 7 { "1000" } else { "3" }).unwrap(); b.enter(s, 1, c, t).unwrap(); b.fill(Rect::cell(s, 1, c), Rect::new(s, 1, c, n - 1, c), false) }
        b.enter(s, 700, 0, "12.5").unwrap(); b.enter(s, 1500, 2, "44").unwrap(); engine::chain::CAREFUL.with(|c| c.set(false)); (b, s, n, f.len() as u32)
    };
    let ((x, s, n, k), (y, ..)) = (build(false), build(true)); let mut numbers = 0;
    for c in 1..=k { for r in 0..n { let (p, q) = (x.get(s, r, c), y.get(s, r, c)); assert_eq!(format!("{p:?}"), format!("{q:?}"), "{}", a1(r, c)); numbers += matches!(p, Val::Num(_)) as u32 } } assert!(numbers > 8000, "{numbers}");
}
