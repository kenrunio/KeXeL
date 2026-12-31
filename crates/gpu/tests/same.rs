//! The card and the processor must give the same answers.
use engine::*;
use std::sync::Arc;
#[test]
fn card_matches_processor() {
    let card: Arc<dyn engine::accel::Accel> = Arc::new(gpu::Card::find().expect("a card"));
    let n = 30_000u32; let mix = |i: u32, m: u32| (i.wrapping_mul(2654435761) >> 7) % m;
    let build = |on: bool| { let mut b = Book::empty(); let s = b.new_sheet("S");
        for r in 0..n { b.put(s, r, 0, &Val::Num(mix(r, 9000) as f64 / 7.0)); if r % 11 == 0 { b.put(s, r, 1, &Val::str(["Red", "blue", "GREEN"][mix(r, 3) as usize])) } else if r % 5 > 0 { b.put(s, r, 1, &Val::Num(mix(r + 3, 40) as f64 - 20.0)) } if r % 13 > 0 { b.put(s, r, 2, &Val::Num(r as f64 / 3.0)) } else if r % 2 == 0 { b.put(s, r, 2, &Val::str("note")) } }
        let last = n - 1;
        for (c, t) in ["=SUMIFS($C$1:$C$30000,$A$1:$A$30000,\">=\"&A1,$B$1:$B$30000,\"<\"&B2)", "=COUNTIFS($A$1:$A$30000,\"<\"&A1,$B$1:$B$30000,\"red\")", "=2*AVERAGEIFS($C$1:$C$30000,$A$1:$A$30000,\">\"&A1,$B$1:$B$30000,\"<=5\")+COUNTIF($A$1:$A$30000,\"<=\"&A2)", "=SUMIF($A$1:$A$30000,\"<\"&A1,$C$1:$C$30000)", "=SUMIFS($C$1:$C$30000,$A$1:$A$30000,\">=\"&A1,$B$1:$B$30000,\"<\"&MOD(A2,20))", "=COUNTIFS($A$1:$A$30000,\">=99999\",$B$1:$B$30000,\"<0\")"].iter().enumerate() { let c = c as u32 + 4; let e = b.parse(t, 0, c).unwrap(); let id = b.intern(e); let col = b.sheet_mut(s).col_mut(c); for r in 0..3000.min(last) { col.set_form(r, id) } }
        if on { b.accel = Some(card.clone()) } let st = b.calc_now(); (b, s, st) };
    let ((x, s, _), (y, _, st)) = (build(false), build(true)); assert_eq!(st.gpu_cells, 3000 * 5, "every call belongs on the card but the first, whose conditions are sometimes text, and the one that asks for \"red\", a rare value the processor finds by itself");
    for c in 4..10 { for r in 0..3000 { match (x.get(s, r, c), y.get(s, r, c)) { (Val::Num(p), Val::Num(q)) => assert!((p - q).abs() <= 1e-12 * p.abs().max(1.0), "{} {p} {q}", a1(r, c)), (p, q) => assert_eq!(format!("{p:?}"), format!("{q:?}"), "{}", a1(r, c)) } } }
}

#[test]
fn largest_smallest_and_sumproduct_match_processor() {
    let card: Arc<dyn engine::accel::Accel> = Arc::new(gpu::Card::find().expect("a card"));
    let n = 30_000u32; let mix = |i: u32, m: u32| (i.wrapping_mul(2654435761) >> 7) % m;
    let build = |on: bool| { let mut b = Book::empty(); let s = b.new_sheet("S");
        for r in 0..n { b.put(s, r, 0, &Val::Num(mix(r, 9000) as f64 / 7.0)); b.put(s, r, 1, &Val::Num(mix(r + 3, 40) as f64 - 20.0)); if r % 13 > 0 { b.put(s, r, 2, &Val::Num(r as f64 / 3.0 - 5000.0)) } if r % 7 == 0 { b.put(s, r, 3, &Val::str("x")) } else { b.put(s, r, 3, &Val::Num(mix(r, 10) as f64)) } b.put(s, r, 20, &Val::Num(mix(r, 10) as f64 * 0.1)); b.put(s, r, 21, &Val::Num((r % 10) as f64 / 10.0)) }
        // The last one has text in column D, so SUMPRODUCT must stay on the processor, where text compares above any number.
        for (c, t) in ["=MAXIFS($C$1:$C$30000,$A$1:$A$30000,\">=\"&A1,$B$1:$B$30000,\"<\"&B2)", "=MINIFS($C$1:$C$30000,$A$1:$A$30000,\"<\"&A1,$B$1:$B$30000,\">=\"&B2)", "=SUMPRODUCT(($A$1:$A$30000<A1)*($B$1:$B$30000>B1))", "=SUMPRODUCT(--($A$1:$A$30000<A1),--($B$1:$B$30000>=B2),$C$1:$C$30000)", "=SUMPRODUCT(($A$1:$A$30000>A1)*$C$1:$C$30000)", "=SUMPRODUCT(($A$1:$A$30000<A1)*($D$1:$D$30000>5))", "=SUMPRODUCT(--($U$1:$U$30000<=V1))", "=SUMPRODUCT(--($U$1:$U$30000>V1))"].iter().enumerate() { let c = c as u32 + 5; let e = b.parse(t, 0, c).unwrap(); let id = b.intern(e); let col = b.sheet_mut(s).col_mut(c); for r in 0..3000 { col.set_form(r, id) } }
        if on { b.accel = Some(card.clone()) } let st = b.calc_now(); (b, s, st) };
    let ((x, s, _), (y, _, st)) = (build(false), build(true));
    for c in 5..13 { for r in 0..3000 { match (x.get(s, r, c), y.get(s, r, c)) { (Val::Num(p), Val::Num(q)) => assert!((p - q).abs() <= 1e-12 * p.abs().max(1.0), "{} {p} {q}", a1(r, c)), (p, q) => assert_eq!(format!("{p:?}"), format!("{q:?}"), "{}", a1(r, c)) } } }
    assert_eq!(st.gpu_cells, 3000 * 7, "all but the SUMPRODUCT over text go to the card");
}
