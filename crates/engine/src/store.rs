//! Cells, held by column in blocks of 1,024 rows. Blocks are shared between undo
//! steps and copied only when they change.
use crate::value::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

pub const N: usize = 1024;
pub const T_EMPTY: u8 = 0;
pub const T_NUM: u8 = 1;
pub const T_BOOL: u8 = 2;
pub const T_STR: u8 = 4;
pub const T_ERR: u8 = 8;

/// Values of 1,024 rows. `mask` has a bit for every kind of value that may be present. An empty cell holds 0.
#[derive(Clone)]
pub struct Chunk { pub mask: u8, pub t: [u8; N], pub v: [f64; N] }
impl Chunk { fn empty() -> Chunk { Chunk { mask: 0, t: [0; N], v: [0.0; N] } } }
type Ids = [u32; N];

static VER: AtomicU64 = AtomicU64::new(1);
pub fn next_ver() -> u64 { VER.fetch_add(1, Ordering::Relaxed) }

#[derive(Clone, Default)]
pub struct Column {
    pub vals: Vec<Option<Arc<Chunk>>>,
    /// Formula of each cell: 0 for none, else an index into the workbook's formulas.
    pub forms: Vec<Option<Arc<Ids>>>,
    pub styles: Vec<Option<Arc<Ids>>>,
    /// Changes whenever a value does, and is never reused: it names this exact content.
    pub ver: u64,
}
fn slot<T>(v: &mut Vec<Option<Arc<T>>>, k: usize) -> &mut Option<Arc<T>> { if v.len() <= k { v.resize_with(k + 1, || None) } &mut v[k] }

impl Column {
    pub fn chunk(&self, k: usize) -> Option<&Chunk> { self.vals.get(k).and_then(|c| c.as_deref()) }
    pub fn raw(&self, r: u32) -> (u8, f64) { match self.chunk(r as usize / N) { Some(c) => (c.t[r as usize % N], c.v[r as usize % N]), None => (0, 0.0) } }
    pub fn form(&self, r: u32) -> u32 { self.forms.get(r as usize / N).and_then(|c| c.as_ref()).map_or(0, |c| c[r as usize % N]) }
    pub fn style(&self, r: u32) -> u32 { self.styles.get(r as usize / N).and_then(|c| c.as_ref()).map_or(0, |c| c[r as usize % N]) }
    pub fn set_raw(&mut self, r: u32, t: u8, v: f64) {
        let k = r as usize / N;
        if t == 0 && self.chunk(k).is_none() { return; }
        let c = Arc::make_mut(slot(&mut self.vals, k).get_or_insert_with(|| Arc::new(Chunk::empty())));
        c.t[r as usize % N] = t; c.v[r as usize % N] = v; c.mask |= t; self.ver = next_ver();
    }
    /// Many numbers at once, the usual result of a filled formula.
    pub fn set_nums(&mut self, r: u32, x: &[f64]) {
        let mut i = 0;
        while i < x.len() {
            let (k, o) = ((r as usize + i) / N, (r as usize + i) % N);
            let n = (N - o).min(x.len() - i);
            let s = slot(&mut self.vals, k);
            if n == N { *s = Some(Arc::new(Chunk { mask: T_NUM, t: [T_NUM; N], v: x[i..i + N].try_into().unwrap() })) }
            else {
                let c = Arc::make_mut(s.get_or_insert_with(|| Arc::new(Chunk::empty())));
                c.t[o..o + n].fill(T_NUM); c.v[o..o + n].copy_from_slice(&x[i..i + n]); c.mask |= T_NUM;
            }
            i += n;
        }
        self.ver = next_ver();
    }
    pub fn set_form(&mut self, r: u32, f: u32) { set_id(&mut self.forms, r, f) }
    pub fn set_style(&mut self, r: u32, f: u32) { set_id(&mut self.styles, r, f) }
    /// One past the last row that holds a value or formula.
    pub fn end(&self) -> u32 {
        for k in (0..self.vals.len().max(self.forms.len())).rev() {
            let (v, f) = (self.chunk(k), self.forms.get(k).and_then(|c| c.as_ref()));
            if v.is_none() && f.is_none() { continue; }
            for i in (0..N).rev() { if v.map_or(false, |c| c.t[i] != 0) || f.map_or(false, |c| c[i] != 0) { return (k * N + i + 1) as u32; } }
        }
        0
    }
}
fn set_id(v: &mut Vec<Option<Arc<Ids>>>, r: u32, f: u32) {
    let k = r as usize / N;
    if f == 0 && v.get(k).map_or(true, |c| c.is_none()) { return; }
    let c = slot(v, k).get_or_insert_with(|| Arc::new([0; N]));
    if c[r as usize % N] != f { Arc::make_mut(c)[r as usize % N] = f }
}

/// Text is stored once. Two texts that differ only in capitals share a `fold`, so matching compares numbers.
#[derive(Default)]
pub struct Pool { pub list: Vec<(Arc<str>, u32)>, map: HashMap<Arc<str>, u32> }
impl Pool {
    pub fn add(&mut self, s: &str) -> u32 {
        if let Some(i) = self.map.get(s) { return *i; }
        let low = s.to_lowercase();
        let fold = if low == s { self.list.len() as u32 } else { self.add(&low) };
        let a: Arc<str> = Arc::from(s);
        let i = self.list.len() as u32;
        self.list.push((a.clone(), fold)); self.map.insert(a, i); i
    }
    pub fn get(&self, bits: f64) -> &Arc<str> { &self.list[bits.to_bits() as usize].0 }
    pub fn fold(&self, bits: f64) -> u32 { self.list[bits.to_bits() as usize].1 }
    /// The fold of a text that may never have been stored in a cell.
    pub fn fold_of(&self, s: &str) -> Option<u32> { self.map.get(s).map(|i| self.list[*i as usize].1).or_else(|| self.map.get(s.to_lowercase().as_str()).copied()) }
}

#[derive(Clone, Default)]
pub struct Sheet {
    pub name: String,
    pub cols: Vec<Arc<Column>>,
    pub widths: HashMap<u32, f32>, pub heights: HashMap<u32, f32>,
    pub hidden_rows: Arc<std::collections::BTreeSet<u32>>, pub hidden_cols: Arc<std::collections::BTreeSet<u32>>,
    pub merges: Vec<Rect>, pub freeze: (u32, u32), pub gridlines_off: bool,
    pub filter: Option<Rect>, /** Column offset, and the shown texts that stay. */ pub picks: Vec<(u32, Vec<String>)>, /** Column offset, and a rule the rows that stay must meet. */ pub conds: Vec<(u32, FilterRule)>, pub links: HashMap<(u32, u32), String>,
    pub notes: HashMap<(u32, u32), String>,
    pub charts: Vec<crate::chart::Chart>, pub sparks: HashMap<(u32, u32), crate::chart::Spark>, pub rules: Vec<crate::book::CondRule>,
    /// Cells filled by an array formula in another cell: the area, and the formula's own cell.
    pub spills: Vec<Rect>,
    /// Column A on the right, as Hebrew and Arabic sheets are read.
    pub rtl: bool,
    pub page: Page,
    /// Grouping: the outline level of each grouped row and column, 1 to 7.
    pub levels_rows: Arc<std::collections::BTreeMap<u32, u8>>, pub levels_cols: Arc<std::collections::BTreeMap<u32, u8>>,
    /// Excel puts a group's total below it and to its right unless told otherwise.
    pub sum_above: bool, pub sum_left: bool,
    /// The total rows and columns whose group is closed.
    pub shut_rows: Arc<std::collections::BTreeSet<u32>>, pub shut_cols: Arc<std::collections::BTreeSet<u32>>,
    /// Comments with replies, by cell. A cell has a comment or a note, never both.
    pub threads: HashMap<(u32, u32), Thread>,
    /// Drop-down lists and tick boxes.
    pub choices: Vec<Choice>,
    /// Cells that cannot be changed until they are unlocked.
    pub locks: Vec<Lock>,
    /// Kept out of the row of tabs until it is unhidden.
    pub hidden: bool,
    /// The tab's colour, as RRGGBB.
    pub tab: Option<String>,
    /// Tables: blocks with a heading row that have a name, banded colours and columns formulas can call by name.
    pub tables: Vec<Table>,
}
/// A table. `area` takes in the heading row and the totals row where there are any; `cols` are the columns' names, which the
/// heading cells show; `style` is Excel's name for the look, such as TableStyleMedium2.
#[derive(Clone, Debug, PartialEq)]
pub struct Table { pub name: String, pub area: Rect, pub head: bool, pub totals: bool, pub style: String, pub stripes: bool, pub cols: Vec<String> }
impl Table {
    /// The rows of data, between the headings and the totals. None when there are none.
    pub fn data(&self) -> Option<Rect> { let (a, z) = (self.area.r0 + self.head as u32, self.area.r1.checked_sub(self.totals as u32)?); (a <= z).then_some(Rect { r0: a, r1: z, ..self.area }) }
}
/// A drop-down list or tick boxes on some cells: Excel's data validation of the list kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub area: Rect,
    /// The choices as typed, or `from`, a formula that gives them, such as =$A$1:$A$5.
    pub list: Vec<String>, pub from: Option<String>,
    /// A tick box: the cell holds TRUE or FALSE.
    pub tick: bool,
    /// Anything else typed in is refused; otherwise it is let in and marked.
    pub strict: bool,
    /// A rule the entry must meet, where there is no list: Excel's other kinds of data validation.
    pub rule: Option<Rule>,
    /// A title and a message shown when the cell is selected, and another pair for when an entry is refused.
    pub prompt: (String, String), pub alert: (String, String),
}
/// What an entry must be. `kind` is Excel's: whole, decimal, date, time, textLength or custom. `op` is Excel's too: between,
/// notBetween, equal, notEqual, greaterThan, lessThan, greaterThanOrEqual, lessThanOrEqual. The limits `a` and `b` are a
/// number, a date as typed, or a formula; for custom, `a` is a formula that must come out true.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Rule { pub kind: String, pub op: String, pub a: String, pub b: String }
/// Cells kept from change, with a word on why.
#[derive(Clone, Debug, PartialEq)]
pub struct Lock { pub area: Rect, pub note: String }
/// A filter on one column other than ticked values. Operators are Excel's: equal, notEqual, greaterThan,
/// greaterThanOrEqual, lessThan, lessThanOrEqual; with equal and notEqual a text may hold * and ? wildcards.
#[derive(Clone, Debug, PartialEq)]
pub enum FilterRule { Custom { and: bool, a: (String, String), b: Option<(String, String)> }, Top { top: bool, percent: bool, n: f64 }, Average { above: bool }, Colour { font: bool, color: Option<u32> } }
/// How a sheet goes on paper. Margins are in inches, as Excel keeps them.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    /// Excel's paper number: 1 Letter, 5 Legal, 8 A3, 9 A4, 11 A5. 0 is the computer's usual paper.
    pub paper: u16, pub wide: bool,
    /// Left, right, top, bottom, header, footer.
    pub margins: [f64; 6],
    /// Percent of full size, or fit to so many pages across and down (0 is as many as it takes).
    pub scale: u16, pub fit: Option<(u16, u16)>,
    pub area: Option<Rect>, pub title_rows: Option<(u32, u32)>, pub title_cols: Option<(u32, u32)>,
    /// The first row or column of each page that starts by hand.
    pub breaks_rows: Vec<u32>, pub breaks_cols: Vec<u32>,
    pub grid: bool, pub heads: bool, pub centre_h: bool, pub centre_v: bool, pub across_first: bool,
    /// In Excel's codes: &L, &C and &R begin the parts; &P page, &N pages, &D date, &T time, &F file, &A sheet.
    pub header: String, pub footer: String, pub first: Option<u32>,
}
impl Default for Page { fn default() -> Page { Page { paper: 0, wide: false, margins: [0.7, 0.7, 0.75, 0.75, 0.3, 0.3], scale: 100, fit: None, area: None, title_rows: None, title_cols: None, breaks_rows: vec![], breaks_cols: vec![], grid: false, heads: false, centre_h: false, centre_v: false, across_first: false, header: String::new(), footer: String::new(), first: None } } }
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Thread { pub posts: Vec<Post>, pub done: bool }
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Post { pub who: String, /** ISO 8601, as Excel writes it. */ pub when: String, pub text: String, /** Excel's own id, kept so a file goes back the same. */ pub id: String }
impl Sheet {
    pub fn col(&self, c: u32) -> Option<&Column> { self.cols.get(c as usize).map(|c| &**c) }
    pub fn col_mut(&mut self, c: u32) -> &mut Column {
        if self.cols.len() <= c as usize { self.cols.resize_with(c as usize + 1, Default::default) }
        Arc::make_mut(&mut self.cols[c as usize])
    }
    pub fn raw(&self, r: u32, c: u32) -> (u8, f64) { self.col(c).map_or((0, 0.0), |k| k.raw(r)) }
    pub fn form(&self, r: u32, c: u32) -> u32 { self.col(c).map_or(0, |k| k.form(r)) }
    pub fn style(&self, r: u32, c: u32) -> u32 { self.col(c).map_or(0, |k| k.style(r)) }
    /// Rows and columns reached by cells whose look passes `on`, as counts. Columns formatted all the way down are left out.
    pub fn dressed(&self, on: impl Fn(u32) -> bool) -> (u32, u32) {
        let mut e = (0, 0); for (i, c) in self.cols.iter().enumerate() { let last = c.styles.iter().enumerate().rev().find_map(|(k, v)| v.as_ref().and_then(|v| v.iter().rposition(|x| *x != 0 && on(*x)).map(|j| (k * N + j) as u32 + 1))); if let Some(r) = last { if r < MAX_ROW { e = (e.0.max(r), i as u32 + 1) } } } e
    }
    /// Rows and columns in use, as counts.
    pub fn used(&self) -> (u32, u32) {
        let mut r = 0; let mut n = 0;
        for (i, c) in self.cols.iter().enumerate() { let e = c.end(); if e > 0 { n = i as u32 + 1; r = r.max(e) } }
        (r, n)
    }
}
