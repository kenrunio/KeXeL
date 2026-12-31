//! Charts and sparklines as part of a sheet, and what a block of cells means as a chart:
//! which cells are headings, which are names, and which are figures.
use crate::*;

/// `opts` is the window's own settings (titles, colours and so on). `refs` are the cells it draws; one that
/// has been deleted becomes `None` so the others keep their place.
#[derive(Clone, Debug, PartialEq)]
pub struct Chart { pub id: u32, pub kind: String, pub opts: String, pub refs: Vec<Option<Rect>>, pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
#[derive(Clone, Debug, PartialEq)]
pub struct Spark { /** "line", "col" or "win" */ pub kind: String, pub data: Rect, pub color: u32 }

/// How to read the cells. Unset choices are worked out from what is there.
#[derive(Clone, Debug, Default)]
pub struct Ask { pub byrow: Option<bool>, pub head: Option<bool>, pub labels: Option<usize>, /** Dates and years are figures, as on a scatter chart. */ pub xy: bool, /** Always read down columns. */ pub down: bool }
/// Kinds whose dates and years are figures, and kinds that always read down their columns.
pub fn habits(kind: &str) -> Ask { Ask { xy: matches!(kind, "scatter" | "scatterline" | "scattersmooth" | "bubble" | "quadrant" | "hexbin" | "hist" | "correlation" | "splom" | "parallel" | "gantt"), down: matches!(kind, "sankey" | "chord" | "network" | "org" | "words" | "gantt" | "timeline" | "calendar"), ..Ask::default() } }
#[derive(Clone, Debug)]
pub struct Line { pub name: String, pub name_at: Option<Rect>, pub vals: Vec<Rect>, /** Across values and sizes of its own, on some charts from Excel. */ pub x: Vec<Rect>, pub size: Vec<Rect> }
impl Line { pub fn cells(&self) -> impl Iterator<Item = (u32, u32, u32)> + '_ { self.vals.iter().flat_map(|q| (q.r0..=q.r1).flat_map(move |r| (q.c0..=q.c1).map(move |c| (q.s, r, c)))) } }
#[derive(Clone, Debug)]
pub struct Names { pub name: String, pub at: Vec<Rect> }
#[derive(Clone, Debug)]
pub struct Table { pub labels: Vec<Names>, pub series: Vec<Line>, pub head: bool, pub byrow: bool }

pub fn read(b: &Book, refs: &[Option<Rect>], ask: &Ask) -> Result<Table, String> {
    let q: Vec<Rect> = refs.iter().flatten().filter_map(|q| b.within(*q)).collect(); if q.is_empty() { return Err("The cells this chart used are empty or gone.".into()); }
    // Areas side by side share their rows; areas one above another share their columns.
    let (rows, cols): (Vec<(u32, u32)>, Vec<(u32, u32)>) = if q.iter().all(|k| k.r0 == q[0].r0) { let end = q.iter().map(|k| k.r1).max().unwrap(); ((q[0].r0..=end).map(|r| (q[0].s, r)).collect(), q.iter().flat_map(|k| (k.c0..=k.c1).map(|c| (k.s, c))).collect()) }
        else if q.iter().all(|k| (k.s, k.c0, k.c1) == (q[0].s, q[0].c0, q[0].c1)) { (q.iter().flat_map(|k| (k.r0..=k.r1).map(|r| (k.s, r))).collect(), (q[0].c0..=q[0].c1).map(|c| (q[0].s, c)).collect()) }
        else { return Err("Choose areas that start on the same row, or that use the same columns.".into()); };
    let byrow = ask.byrow.unwrap_or(!ask.down && cols.len() > rows.len()); let (h, w) = if byrow { (cols.len(), rows.len()) } else { (rows.len(), cols.len()) };
    let at = |i: usize, j: usize| if byrow { (cols[i].0, rows[j].1, cols[i].1) } else { (cols[j].0, rows[i].1, cols[j].1) };
    #[derive(PartialEq, Clone, Copy)] enum K { Blank, Num, Date, Text }
    let kind = |i: usize, j: usize| { let (s, r, c) = at(i, j); match b.get(s, r, c) { Val::Empty => K::Blank, Val::Num(_) | Val::Bool(_) => if numfmt::is_date(&b.style_of(s, r, c).fmt) { K::Date } else { K::Num }, Val::Err(_) => K::Blank, _ => K::Text } };
    let num = |i: usize, j: usize| { let (s, r, c) = at(i, j); if let Val::Num(x) = b.get(s, r, c) { x } else { f64::NAN } }; let year = |x: f64| x.fract() == 0.0 && (1900.0..=2200.0).contains(&x);
    let look = h.min(400); let first = |j: usize| (1..look).map(|i| kind(i, j)).find(|k| *k != K::Blank).unwrap_or(K::Blank);
    let head = ask.head.unwrap_or_else(|| h > 1 && ((0..w).any(|j| kind(0, j) == K::Text && matches!(first(j), K::Num | K::Date)) || w > 1 && kind(0, 0) == K::Blank && (1..w).all(|j| kind(0, j) != K::Blank) || w > 2 && kind(0, 0) == K::Text && (1..w).all(|j| kind(0, j) == K::Date || year(num(0, j))) && (2..w).all(|j| num(0, j) > num(0, j - 1))));
    let top = head as usize; let body = |j: usize| (top..h.min(top + 400)).map(|i| kind(i, j)).find(|k| *k != K::Blank).unwrap_or(K::Blank);
    let labels = ask.labels.unwrap_or_else(|| { let mut k = 0; while k < w { let t = body(k); let years = !ask.xy && k == 0 && w > 1 && t == K::Num && h > top + 1 && (top..h.min(top + 50)).all(|i| year(num(i, 0))) && (top + 1..h.min(top + 50)).all(|i| num(i, 0) > num(i - 1, 0)); let corner = !ask.xy && k == 0 && w > 1 && head && kind(0, 0) == K::Blank; if t == K::Text || t == K::Date && !ask.xy || years || corner { k += 1 } else { break } } k }).min(w);
    let run = |j: usize| { let mut v: Vec<Rect> = vec![]; for i in top..h { let (s, r, c) = at(i, j); match v.last_mut() { Some(k) if k.s == s && (byrow && k.r1 == r && k.c1 + 1 == c || !byrow && k.c1 == c && k.r1 + 1 == r) => { k.r1 = r; k.c1 = c } _ => v.push(Rect::cell(s, r, c)) } } v };
    let title = |j: usize| { let (s, r, c) = at(0, j); if head { b.shown(s, r, c).0.unwrap_or_default().trim().to_string() } else { String::new() } };
    Ok(Table { head, byrow, labels: (0..labels).map(|j| Names { name: title(j), at: run(j) }).collect(), series: (labels..w).filter(|j| !(*j > labels && (0..h).all(|i| i < top || kind(i, *j) == K::Blank))).map(|j| { let n = title(j); let (s, r, c) = at(0, j); Line { name: if n.is_empty() { format!("Series {}", j - labels + 1) } else { n }, name_at: (head && kind(0, j) != K::Blank).then(|| Rect::cell(s, r, c)), vals: run(j), x: vec![], size: vec![] } }).collect() })
}
