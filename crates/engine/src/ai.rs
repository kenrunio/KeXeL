//! `{Classify the company in B2}`: a cell whose value is an answer to an instruction.
//!
//! Asking costs time and money, so recalculating never asks. It looks for an answer already given
//! to exactly this instruction with exactly these cell values. If there is none, the cell keeps
//! what it shows and counts as out of date until someone asks again.
use crate::ast::*;
use crate::book::Book;
use crate::eval::Ev;
use crate::funcs::{self, Reg};
use crate::value::*;

/// Not a name anyone can type, so it can only be made by `{ }`.
pub const NAME: &str = "{AI}";
const MOST: usize = 4000;

pub(crate) fn register(r: &mut Reg) {
    r.e("{AI}(instruction,...)", 0, |ev, a| Ok(match ev.wb.answers.get(&prompt(ev, a)) { Some(v) => v.clone(), None => match ev.wb.get(ev.s, ev.row, ev.col) { Val::Empty => Val::str(""), v => v } }), "The answer to an instruction written in { }.");
}
pub fn is_ai(e: &Expr) -> bool { matches!(e, Expr::Func(id, _) if funcs::get(*id).name == NAME) }

/// Reads an instruction. Something shaped like an address counts as one if it is written like a
/// reference ($A$1, A1:B9, Sheet2!A1) or if that cell has something in it, so "Q4 results" stays words.
pub fn parse(wb: &Book, t: &str, s: u32, r: u32, c: u32) -> Expr {
    let ch: Vec<char> = t.chars().collect(); let mut out = vec![]; let mut lit = String::new(); let mut i = 0;
    let word = |c: char| c.is_alphanumeric() || c == '_';
    while i < ch.len() {
        let start = i > 0 && (word(ch[i - 1]) || matches!(ch[i - 1], '$' | '!' | '.')); let mut j = i;
        if !start {
            // A sheet name in front, plain or in quotes.
            if ch[i] == '\'' { if let Some(k) = (i + 1..ch.len()).find(|k| ch[*k] == '\'' && ch.get(k + 1) == Some(&'!')) { j = k + 2 } }
            else { let k = (i..ch.len()).find(|k| !word(ch[*k])).unwrap_or(ch.len()); if k > i && ch.get(k) == Some(&'!') { j = k + 1 } }
            let from = j;
            while j < ch.len() && (ch[j].is_ascii_uppercase() || ch[j].is_ascii_digit() || matches!(ch[j], '$' | ':')) { j += 1 }
            while j > from && ch[j - 1] == ':' { j -= 1 }
            let body: String = ch[i..j].iter().collect(); let ends = j >= ch.len() || !word(ch[j]);
            if j > from && ends && ch[from..j].iter().any(|c| c.is_ascii_uppercase()) && !matches!(ch[from], ':') {
                if let Ok(e @ Expr::Ref(x)) = wb.parse(&body, r, c) {
                    let sure = body.contains(['$', ':', '!']); let full = x.at(s, r, c).map_or(false, |q| !matches!(wb.get(q.s, q.r0, q.c0), Val::Empty));
                    if sure || full { out.push(Expr::Lit(Val::str(&std::mem::take(&mut lit)))); out.push(e); i = j; continue; }
                }
            }
        }
        lit.push(ch[i]); i += 1;
    }
    out.push(Expr::Lit(Val::str(&lit))); Expr::Func(funcs::find(NAME).unwrap(), out)
}
/// The instruction as typed, with its references where they now point.
pub fn show(wb: &Book, e: &Expr, r: u32, c: u32) -> String {
    let Expr::Func(_, v) = e else { return String::new() }; let mut o = String::from("{");
    for x in v { match x { Expr::Lit(Val::Str(t)) => o.push_str(t), x => o.push_str(&wb.print(x, r, c, Style::Screen)) } } o.push('}'); o
}
fn prompt(ev: &Ev, a: &[Val]) -> String {
    let wb = ev.wb; let mut o = String::new(); let mut data = String::new(); let mut seen = vec![];
    let shown = |s, r, c| wb.shown(s, r, c).0.unwrap_or_default().split('\u{1}').next().unwrap_or("").to_string();
    for v in a { match v {
        Val::Str(t) => o.push_str(t),
        Val::Ref(q) => {
            let place = format!("{}{}", if q.s == ev.s { String::new() } else { format!("{}!", quote_sheet(&wb.sheet(q.s).map_or(String::new(), |x| x.name.clone()))) }, if q.is_cell() { a1(q.r0, q.c0) } else { format!("{}:{}", a1(q.r0, q.c0), a1(q.r1, q.c1)) });
            o.push_str(&place); if seen.contains(q) { continue; } seen.push(*q);
            if q.is_cell() { data.push_str(&format!("\n{place}: {}", shown(q.s, q.r0, q.c0))); continue; }
            let (h, w) = wb.used(q.s); let (r1, c1) = (q.r1.min(h.max(1) - 1), q.c1.min(w.max(1) - 1)); data.push_str(&format!("\n{place}:")); let mut n = 0;
            for r in q.r0..=r1 { if n > MOST { data.push_str(&format!("\n(the remaining {} rows are left out)", r1 - r + 1)); break; } data.push('\n'); for c in q.c0..=c1 { if c > q.c0 { data.push('\t') } data.push_str(&shown(q.s, r, c)); n += 1 } }
        }
        v => o.push_str(&crate::eval::text(v).map(|x| x.to_string()).unwrap_or_default()),
    } }
    if data.is_empty() { o } else { format!("{o}\n{data}") }
}
/// What would be asked for this cell now, and whether that has been answered.
pub fn question(wb: &Book, s: u32, r: u32, c: u32) -> Option<(String, bool)> {
    let Expr::Func(_, v) = wb.form_at(s, r, c)? else { return None }; if !is_ai(wb.form_at(s, r, c)?) { return None; }
    let mut ev = Ev::new(wb, &wb.caches, s); ev.row = r; ev.col = c; let a: Vec<Val> = v.iter().map(|x| ev.eval(x, &vec![])).collect();
    let p = prompt(&ev, &a); let known = wb.answers.contains_key(&p); Some((p, known))
}
/// Every AI cell inside an area.
pub fn within(wb: &Book, q: Rect) -> Vec<(u32, u32, u32)> {
    let mut o = vec![]; let Some(sh) = wb.sheet(q.s) else { return o }; if !wb.has_ai() { return o; }
    let (h, w) = sh.used(); for r in q.r0..=q.r1.min(h.max(1) - 1) { for c in q.c0..=q.c1.min(w.max(1) - 1) { let f = sh.form(r, c); if f != 0 && is_ai(wb.form(f)) { o.push((q.s, r, c)) } } } o
}
