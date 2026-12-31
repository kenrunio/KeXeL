//! Esc also stops cells that read one another: a running balance, and a true circle.
use engine::*;
use std::sync::atomic::Ordering;
fn stopped_early(forms: &[(u32, &str)], what: &str) {
    let mut b = Book::empty(); let s = b.new_sheet("S"); let n = 20_000u32;
    for r in 0..n { b.put(s, r, 0, &Val::Num((r * 7919 % 5000) as f64)) }
    for (c, t) in forms { let e = b.parse(t, 1, *c).unwrap(); let id = b.intern(e); let col = b.sheet_mut(s).col_mut(*c); for r in 1..n { col.set_form(r, id) } }
    calc::STOP.store(false, Ordering::Relaxed);
    let h = std::thread::spawn(|| { std::thread::sleep(std::time::Duration::from_millis(300)); calc::STOP.store(true, Ordering::Relaxed) });
    let t = std::time::Instant::now(); let st = b.calc_now(); h.join().unwrap();
    assert!(st.stopped && b.st.unfinished, "{what}: the calculation should have stopped");
    assert!(t.elapsed().as_secs_f64() < 5.0, "{what}: it took {:?} to stop", t.elapsed());
    // Nothing half done is written: the cells are as they were, not marked as a circle.
    for (c, _) in forms { assert!(matches!(b.get(s, n - 1, *c), Val::Empty), "{what}: {:?}", b.get(s, n - 1, *c)) }
    assert!(b.circles.is_empty(), "{what}: no circle should be reported");
}
#[test]
fn groups_of_cells_that_read_one_another_stop_when_asked() {
    // Each row adds a slow count to the row above: minutes of work, one row after another.
    stopped_early(&[(1, "=B1+SUMPRODUCT(--($A$1:$A$20000<A2))")], "running balance");
    // Two columns that read each other on the same row.
    stopped_early(&[(2, "=D2+SUMPRODUCT(--($A$1:$A$20000<A2))"), (3, "=C2")], "circle");
}
