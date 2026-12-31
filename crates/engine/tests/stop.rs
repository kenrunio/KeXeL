//! Esc stops a long calculation part way; the workbook remembers to finish it.
use engine::*;
use std::sync::atomic::Ordering;
#[test]
fn a_long_calculation_stops_when_asked() {
    let mut b = Book::empty(); let s = b.new_sheet("S"); let n = 20_000u32;
    for r in 0..n { b.put(s, r, 0, &Val::Num((r * 7919 % 5000) as f64)); b.put(s, r, 1, &Val::Num((r * 104729 % 997) as f64)) }
    // Each formula builds two 20,000-row lists: minutes of work in all.
    let e = b.parse("=SUMPRODUCT(($A$1:$A$20000<A1)*($B$1:$B$20000>B1))", 0, 2).unwrap(); let id = b.intern(e); let col = b.sheet_mut(s).col_mut(2); for r in 0..n { col.set_form(r, id) }
    std::thread::spawn(|| { std::thread::sleep(std::time::Duration::from_millis(300)); calc::STOP.store(true, Ordering::Relaxed) });
    let t = std::time::Instant::now(); let st = b.calc_now();
    assert!(st.stopped && b.st.unfinished, "the calculation should have stopped");
    let (done, total, _) = calc::progress(); assert!(total == n as u64 && done > 0 && done < total, "progress should show part of {n} done: {done} of {total}");
    assert!(t.elapsed().as_secs_f64() < 5.0, "it took {:?} to stop", t.elapsed());
    // Undo and redo carry the mark with the rest of the workbook, so going back to a half-worked state says so.
    b.checkpoint("Typing"); b.st.unfinished = false; b.undo(); assert!(b.st.unfinished, "the state gone back to was unfinished");
    // Once the slow formulas are gone, a whole calculation finishes and the workbook is complete again.
    calc::STOP.store(false, Ordering::Relaxed); for r in 0..n { b.put(s, r, 2, &Val::Num(1.0)) } let st = b.calc_now();
    assert!(!st.stopped && !b.st.unfinished);
}
