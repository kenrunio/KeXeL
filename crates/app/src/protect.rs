//! Protected ranges: areas whose cells cannot be changed by mistake, until the protection is taken off.
//!
//! Rather than teach every command about them, the protected cells are noted before a change and
//! compared after it. If any was typed over, cleared, pasted on, reformatted or deleted, the change is
//! undone and refused. Moving with inserted rows is not a change: the area moves with its cells.
use crate::{rects, t, Res};
use engine::store::Lock;
use engine::{Book, Rect};
use serde_json::{json, Value as J};

fn name(q: &Rect) -> String { let a = engine::value::a1(q.r0, q.c0); if q.is_cell() { a } else { format!("{a}:{}", engine::value::a1(q.r1, q.c1)) } }
/// What each protected area holds: every cell's entry and look, in order.
/// Empty, unstyled cells are left out, so a sheet that grows elsewhere still compares equal. Places are counted from the area's corner, so an area that is moved whole compares equal too.
pub struct Snap(Vec<(Rect, Vec<((u32, u32), (String, u32))>)>);
fn take(b: &Book, s: u32) -> Snap {
    let Some(sh) = b.sheet(s) else { return Snap(vec![]) };
    Snap(sh.locks.iter().map(|l| { let mut v = vec![]; if let Some(q) = b.within(l.area) { for r in q.r0..=q.r1 { for c in q.c0..=q.c1 { let k = (b.input(s, r, c), sh.style(r, c)); if !k.0.is_empty() || k.1 != 0 { v.push(((r - l.area.r0, c - l.area.c0), k)) } } } } (l.area, v) }).collect())
}
/// Before a change. Nothing is noted for commands that cannot touch cells, or on sheets with nothing protected.
pub fn before(b: &Book, cmd: &str, s: u32) -> Option<Snap> {
    if matches!(cmd, "protect" | "unprotect" | "undo" | "redo" | "calc" | "freeze" | "grid" | "size" | "sizes" | "hide" | "filter" | "cond" | "unfilter_all" | "refilter" | "pick" | "add_sheet" | "rename_sheet" | "define" | "undefine") { return None; }
    b.sheet(s).filter(|sh| !sh.locks.is_empty()).map(|_| take(b, s))
}
/// Before a change that can reach any sheet, such as one the AI makes.
pub fn before_all(b: &Book) -> Vec<(u32, Snap)> { b.order().iter().filter(|s| b.sheet(**s).map_or(false, |sh| !sh.locks.is_empty())).map(|s| (*s, take(b, *s))).collect() }
/// After a change: undoes it and says why if it touched a protected cell.
pub fn after(b: &mut Book, s: u32, was: Snap, stepped: usize) -> Res<()> {
    let now = take(b, s); let hit = was.0.iter().zip(&now.0).find(|(x, y)| x.1 != y.1).map(|x| x.1 .0).or_else(|| (was.0.len() != now.0.len()).then(|| was.0[0].0));
    let Some(q) = hit else { return Ok(()) };
    // The list of steps stops growing at 100, where any change still added one.
    if b.undo.len() > stepped || stepped >= 100 { b.undo(); b.redo.pop(); }
    let note = b.sheet(s).and_then(|sh| sh.locks.iter().find(|l| l.area == q).map(|l| l.note.clone())).unwrap_or_default();
    Err(format!("{} is protected{}. To change it, take the protection off first (Review, Protected ranges).", name(&q), if note.is_empty() { String::new() } else { format!(": {note}") }))
}
pub fn change(b: &mut Book, cmd: &str, a: &J, s: u32) -> Option<Res<bool>> {
    Some((|| match cmd {
        "protect" => { let all = rects(s, &a["areas"])?; let note = t(a, "note").trim().chars().take(200).collect::<String>(); b.checkpoint("Protect range"); for q in all { b.sheet_mut(s).locks.retain(|l| l.area != q); b.sheet_mut(s).locks.push(Lock { area: q, note: note.clone() }) } Ok(true) }
        "unprotect" => { let all = rects(s, &a["areas"])?; b.checkpoint("Remove protection"); let sh = b.sheet_mut(s); let n = sh.locks.len(); sh.locks.retain(|l| !all.iter().any(|q| l.area.meet(q).is_some())); if sh.locks.len() == n { b.undo.pop(); return Err("Nothing in the selection is protected.".into()); } Ok(true) }
        _ => Err(String::new()),
    })()).filter(|r| !matches!(r, Err(e) if e.is_empty()))
}
pub fn json(b: &Book, s: u32) -> J { json!(b.sheet(s).map_or(vec![], |sh| sh.locks.iter().map(|l| json!({ "q": [l.area.r0, l.area.c0, l.area.r1, l.area.c1], "name": name(&l.area), "note": l.note })).collect())) }
