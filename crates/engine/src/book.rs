//! A workbook, and everything a person can do to it.
use crate::ast::*;
use crate::calc::{Graph, Stats};
use crate::eval::Ev;
use crate::index::Caches;
use crate::numfmt;
use crate::store::*;
use crate::value::*;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Style {
    pub font: String, /** In tenths of a point. */ pub size: u32, pub bold: bool, pub italic: bool, pub underline: bool, pub strike: bool,
    pub color: Option<u32>, pub fill: Option<u32>,
    /// Across: 0 by kind, 1 left, 2 centre, 3 right. Up and down: 0 bottom, 1 middle, 2 top.
    pub h: u8, pub v: u8, pub wrap: bool, pub indent: u8, pub fmt: String,
    /// Left, right, top, bottom: line kind (0 none, 1 thin, 2 medium, 3 thick, 4 double, 5 dashed, 6 dotted) and colour.
    pub border: [(u8, u32); 4],
    /// Turned text, as Excel counts it: 1 to 90 degrees upwards, 91 to 180 for 1 to 90 downwards, 255 for letters stacked.
    pub turn: u8,
}
impl Default for Style { fn default() -> Self { Style { font: "Calibri".into(), size: 110, bold: false, italic: false, underline: false, strike: false, color: None, fill: None, h: 0, v: 0, wrap: false, indent: 0, fmt: "General".into(), border: [(0, 0); 4], turn: 0 } } }
#[derive(Clone, Debug, PartialEq)]
pub struct CondRule { pub area: Rect, /** "gt", "lt", "eq", "between", "text", "dup", "top", "scale", "bar" */ pub kind: String, pub a: String, pub b: String, pub fill: Option<u32>, pub color: Option<u32> }
#[derive(Clone)]
pub struct NameDef { pub name: String, pub expr: Arc<Expr>, pub text: String }

/// What undo puts back. Copying it is cheap: the cells themselves are shared.
#[derive(Clone, Default)]
pub struct State { pub sheets: Vec<Option<Arc<Sheet>>>, pub order: Vec<u32>, pub names: BTreeMap<String, NameDef>,
    /// What each table reference in a formula stands for now, such as sales[amount]. Worked out again whenever a table changes.
    pub trefs: BTreeMap<String, Arc<Expr>>,
    /// A calculation was stopped part way, so some cells still show earlier answers. Kept here so undo and redo carry it with the cells.
    pub unfinished: bool }
pub struct Step { pub label: String, st: State }
#[derive(Clone)]
pub struct Clip { pub from: Rect, pub cut: bool }

pub struct Book {
    pub st: State, pub pool: Pool,
    forms: Vec<Expr>, fmap: HashMap<String, u32>, raw: Vec<bool>,
    pub styles: Vec<Style>, smap: HashMap<Style, u32>,
    pub undo: Vec<Step>, pub redo: Vec<Step>,
    pub graph: Option<Graph>, pub graph_stale: bool, pub caches: Caches,
    pub dyn_reads: HashMap<(u32, u32, u32), Vec<Rect>>, pub blocked: HashMap<(u32, u32, u32), Rect>, pub circles: std::collections::BTreeSet<(u32, u32, u32)>,
    /// Answers already given, by the full question asked.
    pub answers: HashMap<String, Val>,
    /// Pages fetched for the web functions.
    pub web: crate::web::Web,
    pub accel: Option<Arc<dyn crate::accel::Accel>>, pub ranked: std::sync::Mutex<HashMap<u64, Arc<crate::accel::Ranked>>>,
    ext: Vec<(u32, u32)>, pub last: Stats, pub manual: bool, pending: Vec<Rect>,
    /// Every table reference a formula has used, as written.
    twant: std::collections::BTreeSet<String>,
}
type Res<T> = Result<T, String>;

impl Default for Book { fn default() -> Self { Self::new() } }
impl Book {
    pub fn empty() -> Book {
        let mut b = Book { st: State::default(), pool: Pool::default(), forms: vec![Expr::Missing], fmap: HashMap::new(), raw: vec![false], styles: vec![], smap: HashMap::new(), undo: vec![], redo: vec![], graph: None, graph_stale: false, caches: Caches::default(), dyn_reads: HashMap::new(), blocked: HashMap::new(), circles: Default::default(), answers: HashMap::new(), web: Default::default(), accel: None, ranked: Default::default(), ext: vec![], last: Stats::default(), manual: false, pending: vec![], twant: Default::default() };
        b.style_id(&Style::default()); b
    }
    pub fn new() -> Book { let mut b = Book::empty(); for i in 1..=3 { b.new_sheet(&format!("Sheet{i}")); } b }

    // ------------------------------------------------------------ reading
    pub fn sheet(&self, s: u32) -> Option<&Sheet> { self.st.sheets.get(s as usize).and_then(|x| x.as_deref()) }
    pub fn sheet_mut(&mut self, s: u32) -> &mut Sheet { Arc::make_mut(self.st.sheets[s as usize].as_mut().unwrap()) }
    pub fn order(&self) -> &[u32] { &self.st.order }
    pub fn sheet_id(&self, n: &str) -> Option<u32> { self.st.order.iter().copied().find(|s| self.sheet(*s).unwrap().name.to_lowercase() == n.to_lowercase()) }
    pub fn name(&self, n: &str) -> Option<&Expr> { let k = n.to_lowercase(); self.st.names.get(&k).map(|d| &*d.expr).or_else(|| self.st.trefs.get(&k).map(|e| &**e)) }
    pub fn table(&self, n: &str) -> Option<(u32, &Table)> { self.st.order.iter().find_map(|s| self.sheet(*s).unwrap().tables.iter().find(|t| t.name.eq_ignore_ascii_case(n)).map(|t| (*s, t))) }
    pub fn free_table_name(&self) -> String { (1..).map(|k| format!("Table{k}")).find(|n| self.table(n).is_none() && !self.st.names.contains_key(&n.to_lowercase())).unwrap() }
    pub fn table_at(&self, s: u32, r: u32, c: u32) -> Option<&Table> { self.sheet(s)?.tables.iter().find(|t| t.area.has(s, r, c)) }
    /// The cells a table reference names, as a reference: Sales, Sales[Amount], Sales[@Amount], Sales[[#Headers],[Amount]], Sales[[Jan]:[Mar]], Sales[#All].
    pub fn table_ref(&self, spec: &str) -> Option<Expr> {
        let (name, inner) = match spec.find('[') { Some(i) => (&spec[..i], spec.get(i + 1..spec.len() - 1)?), None => (spec, "") }; let (s, t) = self.table(name)?;
        // The parts between commas that are not inside brackets of their own.
        let mut parts = vec![]; let (mut deep, mut from, mut skip) = (0, 0, false);
        for (i, c) in inner.char_indices() { if skip { skip = false; continue; } match c { '\'' => skip = true, '[' => deep += 1, ']' => deep -= 1, ',' if deep == 0 => { parts.push(&inner[from..i]); from = i + 1 } _ => {} } } parts.push(&inner[from..]);
        let (mut all, mut heads, mut data, mut totals, mut this) = (false, false, false, false, false); let mut cols: Option<(u32, u32)> = None;
        let col = |n: &str| -> Option<u32> { let n = n.trim().trim_start_matches('[').trim_end_matches(']').replace("''", "\u{1}").replace('\'', "").replace('\u{1}', "'"); t.cols.iter().position(|x| x.eq_ignore_ascii_case(&n)).map(|i| t.area.c0 + i as u32) };
        for p in parts { let mut p = p.trim(); if p.is_empty() { continue; } if let Some(x) = p.strip_prefix('@') { this = true; p = x.trim(); if p.is_empty() { continue; } }
            let bare = p.trim_start_matches('[').trim_end_matches(']'); if bare.starts_with('#') { match bare.to_lowercase().as_str() { "#all" => all = true, "#headers" => heads = true, "#data" => data = true, "#totals" => totals = true, "#this row" => this = true, _ => return None } continue; }
            cols = Some(match p.split_once("]:[") { Some((a, z)) => { let (a, z) = (col(a)?, col(z)?); (a.min(z), a.max(z)) } None => { let k = col(p)?; (k, k) } }) }
        let (c0, c1) = cols.unwrap_or((t.area.c0, t.area.c1)); let fixed = |v: u32| Ax { abs: true, v: v as i32 };
        let (r0, r1) = if this { (Ax { abs: false, v: 0 }, Ax { abs: false, v: 0 }) } else {
            let d = t.data(); let a = if all || heads { t.area.r0 } else if data || !totals { d?.r0 } else { t.area.r1 }; let z = if all || totals { t.area.r1 } else if data || !heads { d?.r1 } else { t.area.r0 };
            if (heads && !all && !t.head) || (totals && !all && !t.totals) { return None; } (fixed(a), fixed(z)) };
        Some(Expr::Ref(RefE { sheet: Some(s), r0, r1, c0: fixed(c0), c1: fixed(c1), area: !(this && c0 == c1) }))
    }
    /// Works out afresh what every table reference stands for. Returns whether any of them changed.
    pub fn retable(&mut self) -> bool {
        let mut m = BTreeMap::new(); let names: Vec<String> = self.st.order.iter().flat_map(|s| self.sheet(*s).unwrap().tables.iter().map(|t| t.name.clone())).collect();
        for k in names.iter().chain(self.twant.iter()) { if let Some(e) = self.table_ref(k) { m.insert(k.to_lowercase(), Arc::new(e)); } }
        let key = |m: &BTreeMap<String, Arc<Expr>>| m.iter().map(|(k, e)| format!("{k}={}", self.print(e, 0, 0, crate::ast::Style::Key))).collect::<Vec<_>>(); let changed = key(&m) != key(&self.st.trefs);
        if changed { self.st.trefs = m; self.graph = None } changed
    }
    /// Keeps each table's column names the same as its heading cells, which hold text, and then its references. Returns whether anything changed.
    pub fn sync_tables(&mut self) -> bool {
        let mut changed = false;
        for s in self.st.order.clone() { for i in 0..self.sheet(s).unwrap().tables.len() {
            let t = self.sheet(s).unwrap().tables[i].clone(); let mut cols = t.cols.clone(); cols.resize(t.area.cols() as usize, String::new());
            for j in 0..cols.len() { let (r, c) = (t.area.r0, t.area.c0 + j as u32); let mut n = std::mem::take(&mut cols[j]);
                // A heading that is a number or a date becomes the text it shows, as Excel makes it.
                if t.head && self.sheet(s).unwrap().form(r, c) == 0 { n = match self.get(s, r, c) { Val::Str(x) => x.to_string(), Val::Empty => String::new(), _ => { let x = self.shown(s, r, c).0.unwrap_or_default(); let v = Val::str(&x); self.put(s, r, c, &v); x } } }
                if n.is_empty() { n = (1..).map(|k| format!("Column{k}")).find(|x| !cols.iter().any(|y| y.eq_ignore_ascii_case(x))).unwrap(); }
                if t.head && matches!(self.get(s, r, c), Val::Empty) { let x = Val::str(&n); self.put(s, r, c, &x) } cols[j] = n }
            if cols != t.cols { self.sheet_mut(s).tables[i].cols = cols; changed = true } } }
        self.retable() | changed
    }
    /// After a table is made, changed or removed: its references are worked out and everything that reads them recalculates.
    pub fn tables_changed(&mut self) { self.sync_tables(); self.graph = None; self.refresh_extent(); self.recalc(None); }
    /// A table's new name, in every formula that calls it.
    pub fn rename_table(&mut self, old: &str, new: &str) { let ol = old.to_lowercase(); self.rewrite_names(&|n| { let l = n.to_lowercase(); let rest = l.strip_prefix(ol.as_str())?; (rest.is_empty() || rest.starts_with('[')).then(|| Expr::Name(Arc::from(format!("{new}{}", &n[old.len()..])))) }) }
    /// A table column's new name, in every formula that calls it.
    pub fn rename_col(&mut self, table: &str, old: &str, new: &str) {
        let (tl, ol) = (table.to_lowercase(), old.to_lowercase()); let plain = new.chars().all(|c| c.is_alphanumeric() || c == '_');
        self.rewrite_names(&|n| { let i = n.find('[')?; if n[..i].to_lowercase() != tl { return None; } let inner = &n[i + 1..n.len() - 1]; let low = inner.to_lowercase(); if low.len() != inner.len() { return None; }
            let out = if low == ol { new.to_string() } else if low.strip_prefix('@').map_or(false, |x| x == ol) { if plain { format!("@{new}") } else { format!("@[{new}]") } } else { let k = format!("[{ol}]"); if !low.contains(&k) { return None; } let mut o = String::new(); let mut at = 0; while let Some(p) = low[at..].find(&k) { o.push_str(&inner[at..at + p]); o.push('['); o.push_str(new); o.push(']'); at += p + k.len() } o.push_str(&inner[at..]); o };
            Some(Expr::Name(Arc::from(format!("{}[{out}]", &n[..i])))) })
    }
    /// Makes a table ordinary cells again: formulas that called its columns by name get plain references.
    pub fn untable(&mut self, s: u32, i: usize) {
        let name = self.sheet(s).unwrap().tables[i].name.to_lowercase(); let pre = format!("{name}["); let map: HashMap<String, Expr> = self.st.trefs.iter().filter(|(k, _)| **k == name || k.starts_with(&pre)).map(|(k, e)| (k.clone(), (**e).clone())).collect();
        self.rewrite_names(&|n| map.get(&n.to_lowercase()).cloned()); let sh = self.sheet_mut(s); let t = sh.tables.remove(i); if sh.filter == Some(Rect { r1: t.area.r1 - t.totals as u32, ..t.area }) && sh.picks.is_empty() && sh.conds.is_empty() { sh.filter = None } self.tables_changed();
    }
    /// Writes every use of the names for which `f` gives something else, in every formula.
    pub fn rewrite_names(&mut self, f: &dyn Fn(&str) -> Option<Expr>) {
        let mut memo: HashMap<u32, u32> = HashMap::new();
        for s in self.st.order.clone() { for c in 0..self.sheet(s).unwrap().cols.len() as u32 { let col = self.sheet(s).unwrap().cols[c as usize].clone();
            for (k, ch) in col.forms.iter().enumerate() { let Some(ch) = ch else { continue }; for (i, id) in ch.iter().enumerate() { if *id == 0 { continue; }
                let n = match memo.get(id) { Some(n) => *n, None => { let mut hit = false; self.forms[*id as usize].walk(&mut |x| if let Expr::Name(x) = x { hit |= f(x).is_some() }); let n = if hit { let mut e = self.forms[*id as usize].clone(); e.map_names(&mut |x| f(x)); self.intern(e) } else { *id }; memo.insert(*id, n); n } };
                if n != *id { self.sheet_mut(s).col_mut(c).set_form((k * N + i) as u32, n) } } } } }
        self.graph = None;
    }
    pub fn val(&self, t: u8, v: f64) -> Val { match t { T_EMPTY => Val::Empty, T_NUM => Val::Num(v), T_BOOL => Val::Bool(v != 0.0), T_STR => Val::Str(self.pool.get(v).clone()), _ => Val::Err(E::from_code(v as u8)) } }
    pub fn get(&self, s: u32, r: u32, c: u32) -> Val { self.sheet(s).map_or(Val::Empty, |x| { let (t, v) = x.raw(r, c); self.val(t, v) }) }
    pub fn form(&self, f: u32) -> &Expr { &self.forms[f as usize] }
    pub fn form_at(&self, s: u32, r: u32, c: u32) -> Option<&Expr> { let f = self.sheet(s)?.form(r, c); (f != 0).then(|| &self.forms[f as usize]) }
    pub fn has_ai(&self) -> bool { self.forms.iter().any(crate::ai::is_ai) }
    pub fn is_raw(&self, f: u32) -> bool { self.raw[f as usize] }
    pub fn used(&self, s: u32) -> (u32, u32) { self.ext.get(s as usize).copied().unwrap_or((0, 0)) }
    pub fn extent(&self, s: u32) -> (u32, u32) { self.used(s) }
    pub fn refresh_extent(&mut self) { self.ext = self.st.sheets.iter().map(|s| s.as_ref().map_or((0, 0), |s| s.used())).collect() }
    pub fn is_subtotal(&self, s: u32, r: u32, c: u32) -> bool { let f = self.sheet(s).map_or(0, |x| x.form(r, c)); f != 0 && matches!(self.form(f), Expr::Func(id, _) if matches!(crate::funcs::get(*id).name, "SUBTOTAL" | "AGGREGATE")) }
    pub fn print(&self, e: &Expr, r: u32, c: u32, style: crate::ast::Style) -> String { Printer { row: r, col: c, names: &|s| self.sheet(s).map_or("#REF".into(), |x| x.name.clone()), style }.print(e) }
    pub fn formula(&self, s: u32, r: u32, c: u32) -> Option<String> { let f = self.sheet(s)?.form(r, c); (f != 0).then(|| if crate::ai::is_ai(self.form(f)) { crate::ai::show(self, self.form(f), r, c) } else { format!("={}", self.print(self.form(f), r, c, crate::ast::Style::Screen)) }) }
    pub fn style_of(&self, s: u32, r: u32, c: u32) -> &Style { &self.styles[self.sheet(s).map_or(0, |x| x.style(r, c)) as usize] }
    /// What the formula bar shows.
    pub fn input(&self, s: u32, r: u32, c: u32) -> String {
        if let Some(f) = self.formula(s, r, c) { return f; }
        match self.get(s, r, c) {
            Val::Num(x) => {
                let f = &self.style_of(s, r, c).fmt;
                if numfmt::is_date(f) && x >= 0.0 { let d = if numfmt::locale().day_first { "dd/mm/yyyy" } else { "m/d/yyyy" }; let k = if x < 1.0 { "hh:mm:ss".to_string() } else if x.fract() == 0.0 { d.into() } else { format!("{d} hh:mm:ss") }; return numfmt::format(&k, &Val::Num(x), false).0.unwrap_or_default(); }
                if f.contains('%') { return format!("{}%", numfmt::general(numfmt::round_dec(x * 100.0, 10))); }
                numfmt::general(x)
            }
            Val::Str(t) => if t.starts_with(['=', '\'']) || (numfmt::parse_number(&t).is_some() && self.style_of(s, r, c).fmt != "@") { format!("'{t}") } else { t.to_string() },
            v => crate::eval::text(&v).map(|x| x.to_string()).unwrap_or_else(|e| e.text().into()),
        }
    }
    /// Text for the grid, and a colour if the format gives one. `None` means it cannot be shown at any width.
    pub fn shown(&self, s: u32, r: u32, c: u32) -> (Option<String>, Option<String>) {
        let (f, v) = (&self.style_of(s, r, c).fmt, self.get(s, r, c));
        // Dates down the first column of a share's price history are shown as dates.
        if f == "General" && matches!(v, Val::Num(_)) { if let Some(q) = self.sheet(s).and_then(|sh| sh.spills.iter().find(|q| q.has(s, r, c) && q.c0 == c && q.r0 < r)) {
            if let Some(id) = self.sheet(s).map(|sh| sh.form(q.r0, q.c0)).filter(|i| *i != 0) { if let Expr::Func(fid, a) = self.form(id) { let n = crate::funcs::get(*fid).name; if n == "STOCKHISTORY" || (n == "GOOGLEFINANCE" && a.len() >= 3) {
                return numfmt::format(if numfmt::locale().day_first { "dd/mm/yyyy" } else { "m/d/yyyy" }, &v, true); } } } } }
        numfmt::format(f, &v, true)
    }

    // ------------------------------------------------------------ writing
    pub fn style_id(&mut self, s: &Style) -> u32 { if let Some(i) = self.smap.get(s) { return *i; } let i = self.styles.len() as u32; self.styles.push(s.clone()); self.smap.insert(s.clone(), i); i }
    /// The font of cells nobody has formatted. Only for a workbook that has no cells yet.
    pub fn normal(&mut self, font: &str, size: u32) { let s = Style { font: font.into(), size, ..Style::default() }; self.smap.retain(|_, i| *i != 0); self.styles[0] = s.clone(); self.smap.insert(s, 0); }
    pub fn intern(&mut self, e: Expr) -> u32 {
        let k = self.print(&e, 0, 0, crate::ast::Style::Key);
        // A table reference is looked up by its text; the first formula to use one has it worked out.
        if k.contains('[') { let mut v = vec![]; e.walk(&mut |x| if let Expr::Name(n) = x { if n.contains('[') { v.push(n.to_string()) } }); for n in v { if !self.st.trefs.contains_key(&n.to_lowercase()) { if let Some(x) = self.table_ref(&n) { self.st.trefs.insert(n.to_lowercase(), Arc::new(x)); } } self.twant.insert(n); } }
        if let Some(i) = self.fmap.get(&k) { return *i; }
        let i = self.forms.len() as u32; self.raw.push(matches!(e, Expr::Raw(_)) || e.supplied()); self.forms.push(e); self.fmap.insert(k, i); i
    }
    pub fn put(&mut self, s: u32, r: u32, c: u32, v: &Val) {
        let (t, x) = match v { Val::Empty => (T_EMPTY, 0.0), Val::Num(x) => (T_NUM, *x), Val::Bool(b) => (T_BOOL, *b as u8 as f64), Val::Str(k) => (T_STR, f64::from_bits(self.pool.add(k) as u64)), Val::Err(e) => (T_ERR, *e as u8 as f64), Val::Arr(a) => return self.put(s, r, c, &a.v[0].clone()), _ => (T_ERR, E::Calc as u8 as f64) };
        self.sheet_mut(s).col_mut(c).set_raw(r, t, x)
    }
    pub fn new_sheet(&mut self, name: &str) -> u32 { let i = self.st.sheets.len() as u32; self.st.sheets.push(Some(Arc::new(Sheet { name: name.into(), ..Default::default() }))); self.st.order.push(i); self.graph = None; i }
    pub fn parse(&self, t: &str, r: u32, c: u32) -> Res<Expr> { parse(t, r, c, &|n| self.sheet_id(n)) }
    pub fn checkpoint(&mut self, label: &str) { self.undo.push(Step { label: label.into(), st: self.st.clone() }); if self.undo.len() > 100 { self.undo.remove(0); } self.redo.clear() }
    fn swap(&mut self, back: bool) -> Option<String> {
        let s = if back { self.undo.pop() } else { self.redo.pop() }?; let old = std::mem::replace(&mut self.st, s.st); let step = Step { label: s.label.clone(), st: old };
        if back { self.redo.push(step) } else { self.undo.push(step) } self.graph = None; self.refresh_extent(); Some(s.label)
    }
    pub fn undo(&mut self) -> Option<String> { self.swap(true) }
    pub fn redo(&mut self) -> Option<String> { self.swap(false) }
    /// After a change: recalculate, or remember to when calculation is by hand.
    pub fn after(&mut self, q: Vec<Rect>, formulas: bool) {
        if formulas { self.graph = None }
        let mut q = q;
        // A spill that was in the way, or one that has just been typed over, has to be laid out again.
        let hit: Vec<Rect> = self.blocked.iter().filter(|(_, b)| q.iter().any(|x| x.meet(b).is_some())).map(|(k, _)| Rect::cell(k.0, k.1, k.2)).collect(); q.extend(hit);
        let sp: Vec<Rect> = self.st.order.iter().flat_map(|s| self.sheet(*s).unwrap().spills.iter().copied()).filter(|p| q.iter().any(|x| x.meet(p).map_or(false, |m| m != Rect::cell(p.s, p.r0, p.c0)))).collect();
        for p in sp { q.push(Rect::cell(p.s, p.r0, p.c0)) }
        self.refresh_extent();
        if self.manual { self.pending.extend(q) } else if self.st.unfinished { self.recalc(None); } else { self.recalc(Some(q)); }
    }
    /// After rows are hidden or shown by a filter. Only SUBTOTAL and AGGREGATE can tell, so a workbook without them has nothing to work out.
    pub fn after_hiding(&mut self, q: Vec<Rect>) {
        let sees = |e: &Expr| { let mut hit = false; e.walk(&mut |x| match x { Expr::Func(id, _) => hit |= matches!(crate::funcs::get(*id).name, "SUBTOTAL" | "AGGREGATE"), Expr::Name(_) | Expr::Call(..) => hit = true, _ => {} }); hit };
        if self.forms.iter().any(sees) { self.after(q, false) }
    }
    pub fn calc_now(&mut self) -> Stats { self.pending.clear(); self.recalc(None) }
    /// Set a cell without recalculating. Returns whether a formula came or went.
    pub fn set_text(&mut self, s: u32, r: u32, c: u32, t: &str) -> Res<bool> {
        let had = self.sheet(s).map_or(0, |x| x.form(r, c)) != 0;
        let fmt = self.style_of(s, r, c).fmt.clone();
        if t.len() > 1 && t.starts_with('=') && fmt != "@" {
            let mut e = self.parse(t, r, c)?;
            // Inside a table, [@Amount] means this table's column.
            if t.contains('[') { if let Some(tn) = self.table_at(s, r, c).map(|t| t.name.clone()) { e.map_names(&mut |n| n.starts_with('[').then(|| Expr::Name(Arc::from(format!("{tn}{n}"))))) } }
            let f = self.hint(&e, s, r, c); let id = self.intern(e);
            self.release(s, r, c); if self.is_raw(id) { self.put(s, r, c, &Val::Err(E::Name)) } self.sheet_mut(s).col_mut(c).set_form(r, id);
            if fmt == "General" { if let Some(f) = f { self.restyle(s, r, c, |x| x.fmt = f.clone()) } }
            return Ok(true);
        }
        if t.len() > 2 && t.starts_with('{') && t.trim_end().ends_with('}') && fmt != "@" {
            let e = crate::ai::parse(self, &t.trim_end()[1..t.trim_end().len() - 1], s, r, c); let id = self.intern(e);
            self.release(s, r, c); self.put(s, r, c, &Val::Empty); self.sheet_mut(s).col_mut(c).set_form(r, id); return Ok(true);
        }
        self.release(s, r, c); if had { self.sheet_mut(s).col_mut(c).set_form(r, 0) }
        let v = if t.is_empty() { Val::Empty } else if fmt == "@" { Val::str(t) } else if let Some(x) = t.strip_prefix('\'') { Val::str(x) }
            else if let Some((x, f)) = numfmt::parse_number(t) { if let (Some(f), "General") = (f, fmt.as_str()) { self.restyle(s, r, c, |x| x.fmt = f.clone()) } Val::Num(x) }
            else if t.eq_ignore_ascii_case("true") { Val::Bool(true) } else if t.eq_ignore_ascii_case("false") { Val::Bool(false) } else if let Some(e) = E::parse(t) { Val::Err(e) } else { Val::str(t) };
        self.put(s, r, c, &v); Ok(had)
    }
    /// If the cell belongs to a spill, take the spill away first.
    fn release(&mut self, s: u32, r: u32, c: u32) { let hit: Vec<Rect> = self.sheet(s).unwrap().spills.iter().filter(|q| q.has(s, r, c)).copied().collect(); for q in hit { self.clear_spill(q); if (q.r0, q.c0) != (r, c) { self.blocked.insert((s, q.r0, q.c0), q); } } }
    fn hint(&self, e: &Expr, s: u32, r: u32, c: u32) -> Option<String> {
        match e {
            Expr::Func(id, a) => match crate::funcs::get(*id).name { "TODAY" | "DATE" | "EDATE" | "EOMONTH" | "WORKDAY" | "WORKDAY.INTL" | "DATEVALUE" => Some(if numfmt::locale().day_first { "dd/mm/yyyy" } else { "m/d/yyyy" }.into()), "NOW" => Some(if numfmt::locale().day_first { "dd/mm/yyyy hh:mm" } else { "m/d/yyyy h:mm" }.into()), "TIME" | "TIMEVALUE" => Some("hh:mm".into()),
                "SUM" | "AVERAGE" | "MAX" | "MIN" | "ROUND" | "ABS" | "SUMIF" | "SUMIFS" => a.first().and_then(|x| self.hint(x, s, r, c)), "PMT" | "PV" | "FV" | "NPV" => Some(format!("\"{}\"#,##0.00", numfmt::locale().currency)), _ => None },
            Expr::Ref(x) => { let q = x.at(s, r, c)?; let f = &self.style_of(q.s, q.r0, q.c0).fmt; (f != "General" && f != "@").then(|| f.clone()) }
            Expr::Bin(Op::Add | Op::Sub, a, b) => { let (x, y) = (self.hint(a, s, r, c), self.hint(b, s, r, c)); if matches!(e, Expr::Bin(Op::Sub, ..)) && x.as_deref().map_or(false, numfmt::is_date) && y.as_deref().map_or(false, numfmt::is_date) { None } else { x.or(y) } }
            Expr::Bin(Op::Mul, a, b) => self.hint(a, s, r, c).filter(|f| !f.contains('%') && !numfmt::is_date(f)).or_else(|| self.hint(b, s, r, c).filter(|f| !f.contains('%') && !numfmt::is_date(f))),
            Expr::Paren(a) | Expr::Neg(a) => self.hint(a, s, r, c), _ => None,
        }
    }
    /// Type into a cell.
    pub fn enter(&mut self, s: u32, r: u32, c: u32, t: &str) -> Res<()> { self.enter_many(s, &[(r, c, t.to_string())], "Typing") }
    /// Set several cells as one step that undoes together.
    pub fn enter_many(&mut self, s: u32, v: &[(u32, u32, String)], label: &str) -> Res<()> {
        for (r, c, t) in v { if t.len() > 1 && t.starts_with('=') { self.parse(t, *r, *c)?; } if *r >= MAX_ROW || *c >= MAX_COL { return Err("That is past the edge of the sheet.".into()); } }
        self.checkpoint(label); let mut f = false; let mut q: Vec<Rect> = vec![];
        for (r, c, t) in v { f |= self.set_text(s, *r, *c, t)?; if v.len() < 200 { q.push(Rect::cell(s, *r, *c)) } else { match q.first_mut() { Some(k) => *k = k.hull(&Rect::cell(s, *r, *c)), None => q.push(Rect::cell(s, *r, *c)) } } }
        self.after(q, f); Ok(())
    }
    pub fn restyle(&mut self, s: u32, r: u32, c: u32, f: impl Fn(&mut Style)) { let mut x = self.style_of(s, r, c).clone(); f(&mut x); let id = self.style_id(&x); self.sheet_mut(s).col_mut(c).set_style(r, id) }
    /// Change the look of a range. Whole columns are limited to the rows in use, and at least 1,000.
    pub fn format(&mut self, q: Rect, f: impl Fn(&mut Style, u32, u32)) {
        self.checkpoint("Formatting"); let (ur, uc) = self.used(q.s);
        let q = Rect { r1: if q.r1 == MAX_ROW - 1 { q.r1.min(ur.max(1000)).max(q.r0) } else { q.r1 }, c1: if q.c1 == MAX_COL - 1 { q.c1.min(uc.max(100)).max(q.c0) } else { q.c1 }, ..q };
        let mut memo: HashMap<(u32, u8), u32> = HashMap::new();
        for c in q.c0..=q.c1 { for r in q.r0..=q.r1 {
            let old = self.sheet(q.s).unwrap().style(r, c); let edge = (r == q.r0) as u8 | ((r == q.r1) as u8) << 1 | ((c == q.c0) as u8) << 2 | ((c == q.c1) as u8) << 3;
            let id = match memo.get(&(old, edge)) { Some(i) => *i, None => { let mut x = self.styles[old as usize].clone(); f(&mut x, r, c); let i = self.style_id(&x); memo.insert((old, edge), i); i } };
            self.sheet_mut(q.s).col_mut(c).set_style(r, id)
        } }
    }
    pub fn within(&self, q: Rect) -> Option<Rect> { let (r, c) = self.sheet(q.s)?.used(); if q.r0 >= r || q.c0 >= c { None } else { Some(Rect { r1: q.r1.min(r - 1), c1: q.c1.min(c - 1), ..q }) } }
    pub fn clear(&mut self, q: Rect, contents: bool, formats: bool) {
        self.checkpoint("Clear"); let mut f = false;
        if contents { if let Some(k) = self.within(q) { for c in k.c0..=k.c1 { for r in k.r0..=k.r1 { f |= self.wipe(k.s, r, c) } } } }
        if formats { let w = self.sheet(q.s).unwrap().cols.len() as u32; for c in q.c0..=q.c1.min(w.max(1) - 1) { let n = self.sheet(q.s).unwrap().col(c).map_or(0, |x| x.styles.len() * N) as u32; for r in q.r0..=q.r1.min(n.max(1) - 1) { if n > 0 { self.sheet_mut(q.s).col_mut(c).set_style(r, 0) } } } }
        self.after(vec![q], f)
    }
    fn wipe(&mut self, s: u32, r: u32, c: u32) -> bool { let f = self.sheet(s).unwrap().form(r, c) != 0; if f { self.release(s, r, c); self.sheet_mut(s).col_mut(c).set_form(r, 0) } if self.sheet(s).unwrap().raw(r, c).0 != 0 { self.put(s, r, c, &Val::Empty) } f }

    // ----------------------------------------------------- copying and filling
    /// Copy one block over another, repeating it to fill. `what`: "all", "values", "formulas", "formats".
    pub fn paste(&mut self, clip: &Clip, to: Rect, what: &str, transpose: bool) -> Res<Rect> {
        let f = clip.from; let src = Rect { r1: if f.r1 == MAX_ROW - 1 { self.used(f.s).0.max(1) - 1 } else { f.r1 }, c1: if f.c1 == MAX_COL - 1 { self.used(f.s).1.max(1) - 1 } else { f.c1 }, ..f };
        let src = Rect { r1: src.r1.max(src.r0), c1: src.c1.max(src.c0), ..src };
        let (h, w) = if transpose { (src.cols() as u32, src.rows() as u32) } else { (src.rows() as u32, src.cols() as u32) };
        let (nr, nc) = if clip.cut { (1, 1) } else { ((to.rows() as u32 / h).max(1), (to.cols() as u32 / w).max(1)) };
        let (nr, nc) = if to.rows() as u32 % h != 0 || to.cols() as u32 % w != 0 { (1, 1) } else { (nr, nc) };
        let dst = Rect { s: to.s, r0: to.r0, c0: to.c0, r1: to.r0 + h * nr - 1, c1: to.c0 + w * nc - 1 };
        if dst.r1 >= MAX_ROW || dst.c1 >= MAX_COL { return Err("The copied cells do not fit there.".into()); }
        self.checkpoint(if clip.cut { "Move" } else { "Paste" });
        if clip.cut { self.shift_cells(src, dst); return Ok(dst); }
        let cells: Vec<(Val, u32, u32)> = (src.r0..=src.r1).flat_map(|r| (src.c0..=src.c1).map(move |c| (r, c))).map(|(r, c)| { let s = self.sheet(src.s).unwrap(); (self.get(src.s, r, c), s.form(r, c), s.style(r, c)) }).collect();
        let sw = src.cols();
        for r in dst.r0..=dst.r1 { for c in dst.c0..=dst.c1 {
            let (i, j) = (((r - dst.r0) % h) as usize, ((c - dst.c0) % w) as usize); let (v, fm, st) = &cells[if transpose { j * sw + i } else { i * sw + j }];
            if what != "formats" {
                self.wipe(dst.s, r, c); let mut fm = *fm;
                if fm != 0 && transpose { let (or, oc) = (src.r0 + j as u32, src.c0 + i as u32); let mut e = self.form(fm).clone(); e.map_refs(&mut |x| { let q = x.at(src.s, or, oc)?; let _ = q; let mut y = *x; y.r0 = Ax { abs: x.c0.abs, v: x.c0.v }; y.c0 = Ax { abs: x.r0.abs, v: x.r0.v }; y.r1 = Ax { abs: x.c1.abs, v: x.c1.v }; y.c1 = Ax { abs: x.r1.abs, v: x.r1.v }; Some(y) }); fm = self.intern(e) }
                if fm != 0 && what != "values" { self.sheet_mut(dst.s).col_mut(c).set_form(r, fm) } self.put(dst.s, r, c, if fm != 0 && what != "values" && self.is_raw(fm) && (dst.s, r, c) != (src.s, src.r0 + i as u32, src.c0 + j as u32) { &Val::Err(E::Name) } else { v })
            }
            if what == "all" || what == "formats" { self.sheet_mut(dst.s).col_mut(c).set_style(r, *st) }
        } }
        // A copied sparkline draws the cells the same distance from it.
        if what == "all" && !transpose { let sp = self.sheet(src.s).unwrap().sparks.clone(); if !sp.is_empty() { for r in dst.r0..=dst.r1 { for c in dst.c0..=dst.c1 { let from = (src.r0 + (r - dst.r0) % h, src.c0 + (c - dst.c0) % w); let Some(p) = sp.get(&from) else { continue }; let (dr, dc) = (r as i64 - from.0 as i64, c as i64 - from.1 as i64); let q = p.data; if q.r0 as i64 + dr < 0 || q.c0 as i64 + dc < 0 || q.r1 as i64 + dr >= MAX_ROW as i64 || q.c1 as i64 + dc >= MAX_COL as i64 { continue; } let go = |a: u32, d: i64| (a as i64 + d) as u32; let data = Rect { s: if q.s == src.s { dst.s } else { q.s }, r0: go(q.r0, dr), c0: go(q.c0, dc), r1: go(q.r1, dr), c1: go(q.c1, dc) }; self.sheet_mut(dst.s).sparks.insert((r, c), crate::chart::Spark { data, ..p.clone() }); } } } }
        if what == "all" && !transpose { let m: Vec<Rect> = self.sheet(src.s).unwrap().merges.iter().filter(|m| src.meet(m) == Some(**m)).copied().collect(); for m in m { let k = Rect::new(dst.s, m.r0 - src.r0 + dst.r0, m.c0 - src.c0 + dst.c0, m.r1 - src.r0 + dst.r0, m.c1 - src.c0 + dst.c0); let sh = self.sheet_mut(dst.s); sh.merges.retain(|x| x.meet(&k).is_none()); sh.merges.push(k) } }
        self.after(vec![dst], true); Ok(dst)
    }
    /// Move cells, and point every formula that used them at the new place.
    fn shift_cells(&mut self, src: Rect, dst: Rect) {
        let old: Vec<(Val, u32, u32)> = (src.r0..=src.r1).flat_map(|r| (src.c0..=src.c1).map(move |c| (r, c))).map(|(r, c)| { let s = self.sheet(src.s).unwrap(); (self.get(src.s, r, c), s.form(r, c), s.style(r, c)) }).collect();
        let (dr, dc) = (dst.r0 as i64 - src.r0 as i64, dst.c0 as i64 - src.c0 as i64);
        let mv = |q: Rect| if src.meet(&q) == Some(q) { Some(Rect { s: dst.s, r0: (q.r0 as i64 + dr) as u32, r1: (q.r1 as i64 + dr) as u32, c0: (q.c0 as i64 + dc) as u32, c1: (q.c1 as i64 + dc) as u32 }) } else { Some(q) };
        for r in src.r0..=src.r1 { for c in src.c0..=src.c1 { self.wipe(src.s, r, c); self.sheet_mut(src.s).col_mut(c).set_style(r, 0) } }
        self.remap(&mv, None);
        let sp: Vec<_> = self.sheet(src.s).unwrap().sparks.iter().filter(|(k, _)| src.has(src.s, k.0, k.1)).map(|(k, v)| (*k, v.clone())).collect(); for (k, _) in &sp { self.sheet_mut(src.s).sparks.remove(k); } for (k, v) in sp { self.sheet_mut(dst.s).sparks.insert(((k.0 as i64 + dr) as u32, (k.1 as i64 + dc) as u32), v); }
        for (i, (v, f, st)) in old.iter().enumerate() {
            let (i, j) = ((i / src.cols()) as u32, (i % src.cols()) as u32); let (r, c) = (dst.r0 + i, dst.c0 + j);
            self.wipe(dst.s, r, c); if *f != 0 { let e = rebase(self.form(*f), (src.s, src.r0 + i, src.c0 + j), (dst.s, r, c), &mv); let id = self.intern(e); self.sheet_mut(dst.s).col_mut(c).set_form(r, id) }
            self.put(dst.s, r, c, v); self.sheet_mut(dst.s).col_mut(c).set_style(r, *st);
        }
        self.after(vec![src, dst], true)
    }
    /// Rewrite the references in every formula and name. `moved` gives a formula cell's new position.
    fn remap(&mut self, f: &dyn Fn(Rect) -> Option<Rect>, edge: Option<(u32, bool, u32, i64)>) {
        for s in self.st.order.clone() {
            let ncol = self.sheet(s).unwrap().cols.len() as u32;
            for c in 0..ncol {
                let col = self.sheet(s).unwrap().cols[c as usize].clone(); let mut memo: HashMap<(u32, Vec<i8>), u32> = HashMap::new();
                for (k, ch) in col.forms.iter().enumerate() { let Some(ch) = ch else { continue }; for (i, id) in ch.iter().enumerate() {
                    if *id == 0 { continue; } let r = (k * N + i) as u32; let e = &self.forms[*id as usize];
                    // Rows whose references all fall on the same side of the change get the same new formula.
                    let mut sig = vec![]; let mut exact = false;
                    if let Some((es, rows, at, n)) = edge {
                        e.walk(&mut |x| if let Expr::Ref(x) = x { if x.sheet.unwrap_or(s) == es { for a in if rows { [x.r0, x.r1] } else { [x.c0, x.c1] } { let p = a.at(if rows { r } else { c }); let z = if p < at as i64 { 0 } else if n < 0 && p < at as i64 - n { exact = true; 1 } else { 2 }; sig.push(z) } } });
                        if s == es { let p = if rows { r } else { c }; sig.push(if p < at { 0 } else { 2 }) }
                        if sig.iter().all(|x| *x == 0) { continue; }
                    }
                    let key = (*id, sig); if edge.is_some() && !exact { if let Some(n) = memo.get(&key) { if n != id { self.sheet_mut(s).col_mut(c).set_form(r, *n) } continue; } }
                    let new = match edge { Some((es, rows, at, n)) if s == es => { let p = if rows { r } else { c }; if p < at { (s, r, c) } else if rows { (s, (r as i64 + n).max(0) as u32, c) } else { (s, r, (c as i64 + n).max(0) as u32) } } _ => (s, r, c) };
                    let ne = rebase(e, (s, r, c), new, f); let n = self.intern(ne); if edge.is_some() && !exact { memo.insert(key, n); }
                    if n != *id { self.sheet_mut(s).col_mut(c).set_form(r, n) }
                } }
            }
        }
        let names: Vec<String> = self.st.names.keys().cloned().collect();
        for k in names { let d = self.st.names[&k].clone(); let e = rebase(&d.expr, (0, 0, 0), (0, 0, 0), f); let text = format!("={}", self.print(&e, 0, 0, crate::ast::Style::Screen)); self.st.names.insert(k, NameDef { expr: Arc::new(e), text, ..d }); }
        for i in self.st.order.clone() { let k = self.sheet(i).unwrap(); if k.charts.is_empty() && k.sparks.is_empty() { continue; } let k = self.sheet_mut(i); for c in &mut k.charts { for q in &mut c.refs { *q = q.and_then(f) } } k.sparks.retain(|_, p| match f(p.data) { Some(q) => { p.data = q; true } None => false }) }
    }
    /// Insert (`n` above zero) or delete (below zero) rows or columns at `at`.
    pub fn splice(&mut self, s: u32, rows: bool, at: u32, n: i64) -> Res<()> {
        let (ur, uc) = self.sheet(s).unwrap().used(); let max = if rows { MAX_ROW } else { MAX_COL };
        if n > 0 && (if rows { ur } else { uc }) as i64 + n > max as i64 { return Err("Not now: cells at the far edge would be pushed off the sheet.".into()); }
        self.checkpoint(if n > 0 { "Insert" } else { "Delete" });
        for q in self.sheet(s).unwrap().spills.clone() { self.clear_spill(q) }
        let gone = |a: u32| n < 0 && a >= at && (a as i64) < at as i64 - n; let mv = |a: u32| if a >= at { (a as i64 + n) as u32 } else { a };
        let mv_ref = |q: Rect| -> Option<Rect> {
            if q.s != s { return Some(q); } let (a, b) = if rows { (q.r0, q.r1) } else { (q.c0, q.c1) }; if a == 0 && b == max - 1 { return Some(q); }
            let (a, b) = if n < 0 { let a2 = if gone(a) { at } else { mv(a) }; let b2 = if gone(b) { at as i64 - 1 } else { mv(b) as i64 }; if b2 < a2 as i64 { return None; } (a2, b2 as u32) } else { let (a, b) = (mv(a), mv(b)); if a >= max { return None; } (a, b.min(max - 1)) };
            Some(if rows { Rect { r0: a, r1: b, ..q } } else { Rect { c0: a, c1: b, ..q } }) };
        // Charts below or to the right move with the cells under them.
        let base = if rows { 20.0f32 } else { 64.0 }; let (edge, gap) = { let x = self.sheet(s).unwrap(); let (m, hid) = if rows { (&x.heights, &x.hidden_rows) } else { (&x.widths, &x.hidden_cols) }; let to = |i: u32| { let mut t = i as f32 * base; for (k, v) in m { if *k < i { t += v - base } } for k in hid.range(..i) { t -= m.get(k).copied().unwrap_or(base) } t }; let e = to(at); (e, if n < 0 { to((at as i64 - n) as u32) - e } else { 0.0 }) };
        self.remap(&mv_ref, Some((s, rows, at, n)));
        // The cells a drop-down list takes its choices from move too, wherever the list is.
        for k in self.st.order.clone() {
            let fixed: Vec<Option<String>> = self.sheet(k).unwrap().choices.iter().map(|x| { let f = x.from.as_ref()?; let o = (k, x.area.r0, x.area.c0); let e = self.parse(f, o.1, o.2).ok()?; let nq = if k == s { mv_ref(x.area)? } else { x.area };
                let t = self.print(&rebase(&e, o, (k, nq.r0, nq.c0), &mv_ref), nq.r0, nq.c0, crate::ast::Style::File); Some(if t.starts_with('=') { t } else { format!("={t}") }) }).collect();
            if fixed.iter().any(Option::is_some) { let sh = self.sheet_mut(k); for (x, f) in sh.choices.iter_mut().zip(fixed) { if let Some(f) = f { x.from = Some(f) } } }
        }
        let sh = self.sheet_mut(s);
        if rows {
            for c in &mut sh.cols { let old = c.clone(); let end = (old.vals.len().max(old.forms.len()).max(old.styles.len()) * N) as u32; if end <= at { continue; }
                let mut k = Column { vals: old.vals.clone(), forms: old.forms.clone(), styles: old.styles.clone(), ver: next_ver() };
                for r in at..(end as i64 + n.max(0)).min(MAX_ROW as i64) as u32 { let from = if n > 0 && (r as i64) < at as i64 + n { None } else { Some((r as i64 - n) as u32) }; let (t, v, f, st) = match from { Some(p) if p < end => { let (t, v) = old.raw(p); (t, v, old.form(p), old.style(p)) } Some(_) => (0, 0.0, 0, 0), None => (0, 0.0, 0, if at > 0 { old.style(at - 1) } else { 0 }) }; k.set_raw(r, t, v); k.set_form(r, f); k.set_style(r, st) }
                *c = Arc::new(k) }
        } else {
            let a = at as usize; if n > 0 { let st = if a > 0 { sh.cols.get(a - 1).map(|c| c.styles.clone()).unwrap_or_default() } else { vec![] }; if sh.cols.len() > a { for _ in 0..n { sh.cols.insert(a, Arc::new(Column { styles: st.clone(), ..Default::default() })) } } } else { let z = (a + (-n) as usize).min(sh.cols.len()); if a < z { sh.cols.drain(a..z); } }
        }
        let keys = |m: &HashMap<u32, f32>| m.iter().filter(|x| !gone(*x.0)).map(|x| (mv(*x.0), *x.1)).collect::<HashMap<_, _>>();
        if rows { sh.heights = keys(&sh.heights); sh.hidden_rows = Arc::new(sh.hidden_rows.iter().filter(|r| !gone(**r)).map(|r| mv(*r)).collect()) } else { sh.widths = keys(&sh.widths); sh.hidden_cols = Arc::new(sh.hidden_cols.iter().filter(|r| !gone(**r)).map(|r| mv(*r)).collect()) }
        sh.merges = sh.merges.iter().filter_map(|m| mv_ref(*m)).filter(|m| !m.is_cell()).collect(); sh.filter = sh.filter.and_then(mv_ref);
        sh.rules = sh.rules.iter().filter_map(|x| mv_ref(x.area).map(|a| CondRule { area: a, ..x.clone() })).collect();
        sh.tables = sh.tables.iter().filter_map(|x| mv_ref(x.area).map(|a| Table { area: a, ..x.clone() })).collect();
        sh.choices = sh.choices.iter().filter_map(|x| mv_ref(x.area).map(|a| Choice { area: a, ..x.clone() })).collect(); sh.locks = sh.locks.iter().filter_map(|x| mv_ref(x.area).map(|a| Lock { area: a, ..x.clone() })).collect();
        let at2 = |k: &(u32, u32)| if rows { (!gone(k.0)).then(|| (mv(k.0), k.1)) } else { (!gone(k.1)).then(|| (k.0, mv(k.1))) };
        sh.links = sh.links.iter().filter_map(|(k, v)| at2(k).map(|k| (k, v.clone()))).collect(); sh.notes = sh.notes.iter().filter_map(|(k, v)| at2(k).map(|k| (k, v.clone()))).collect();
        sh.threads = std::mem::take(&mut sh.threads).into_iter().filter_map(|(k, v)| at2(&k).map(|k| (k, v))).collect();
        { let lv = if rows { &mut sh.levels_rows } else { &mut sh.levels_cols }; *lv = Arc::new(lv.iter().filter(|x| !gone(*x.0)).map(|(k, v)| (mv(*k), *v)).filter(|x| x.0 < max).collect());
          let sh2 = if rows { &mut sh.shut_rows } else { &mut sh.shut_cols }; *sh2 = Arc::new(sh2.iter().filter(|x| !gone(**x)).map(|x| mv(*x)).filter(|x| *x < max).collect()); }
        { let p = &mut sh.page; let br = if rows { &mut p.breaks_rows } else { &mut p.breaks_cols }; *br = br.iter().filter(|x| !gone(**x)).map(|x| mv(*x)).filter(|x| *x > 0 && *x < max).collect(); br.dedup(); p.area = p.area.and_then(mv_ref);
          let t = if rows { &mut p.title_rows } else { &mut p.title_cols }; *t = t.and_then(|(a, b)| { let q = if rows { Rect::new(s, a, 0, b, 0) } else { Rect::new(s, 0, a, 0, b) }; mv_ref(q).map(|q| if rows { (q.r0, q.r1) } else { (q.c0, q.c1) }) }); }
        let sh = self.sheet_mut(s); sh.sparks = std::mem::take(&mut sh.sparks).into_iter().filter_map(|(k, v)| at2(&k).map(|k| (k, v))).collect();
        for c in &mut sh.charts { let p = if rows { &mut c.y } else { &mut c.x }; if n > 0 { if *p >= edge { *p += n as f32 * base } } else if *p > edge { *p = (*p - gap).max(edge) } }
        self.sync_tables(); self.graph = None; self.dyn_reads.clear(); self.blocked.clear(); self.refresh_extent(); self.recalc(None); Ok(())
    }
    /// Drag the fill handle from `src` out to `to`.
    pub fn fill(&mut self, src: Rect, to: Rect, copy_only: bool) {
        self.checkpoint("Fill"); let down = to.c0 == src.c0 && to.c1 == src.c1; let back = if down { to.r0 < src.r0 } else { to.c0 < src.c0 };
        let (len, lanes) = if down { (src.rows(), src.cols()) } else { (src.cols(), src.rows()) }; let count = if down { to.rows() } else { to.cols() } - len;
        for l in 0..lanes as u32 {
            let at = |i: i64| -> (u32, u32) { if down { ((src.r0 as i64 + i) as u32, src.c0 + l) } else { (src.r0 + l, (src.c0 as i64 + i) as u32) } };
            let vals: Vec<Val> = (0..len as i64).map(|i| { let (r, c) = at(i); self.get(src.s, r, c) }).collect(); let forms: Vec<u32> = (0..len as i64).map(|i| { let (r, c) = at(i); self.sheet(src.s).unwrap().form(r, c) }).collect(); let styles: Vec<u32> = (0..len as i64).map(|i| { let (r, c) = at(i); self.sheet(src.s).unwrap().style(r, c) }).collect();
            let date = numfmt::is_date(&self.styles[styles[0] as usize].fmt);
            let run = if copy_only || forms.iter().any(|f| *f != 0) { None } else { series(&vals, date) };
            for k in 0..count as i64 {
                let i = if back { -1 - k } else { len as i64 + k }; let m = i.rem_euclid(len as i64) as usize; let (r, c) = at(i);
                self.wipe(src.s, r, c); if forms[m] != 0 { self.sheet_mut(src.s).col_mut(c).set_form(r, forms[m]) }
                let v = match &run { Some(f) => f(i), None if forms[m] != 0 && self.is_raw(forms[m]) => Val::Err(E::Name), None => vals[m].clone() }; self.put(src.s, r, c, &v); self.sheet_mut(src.s).col_mut(c).set_style(r, styles[m]);
            }
        }
        self.after(vec![to], true)
    }
    /// Sort whole rows of a range. Keys are column offsets and whether to go from high to low.
    pub fn sort(&mut self, q: Rect, keys: &[(u32, bool)], header: bool) -> Res<()> {
        let Some(q) = self.within(q) else { return Ok(()) }; let q = Rect { r0: q.r0 + header as u32, ..q }; if q.r0 >= q.r1 { return Ok(()); }
        if self.sheet(q.s).unwrap().merges.iter().any(|m| m.meet(&q).is_some()) { return Err("Not now: the range has merged cells. Unmerge them, then sort.".into()); }
        self.checkpoint("Sort"); let sh = self.sheet(q.s).unwrap().clone();
        let ks: Vec<(Vec<Val>, bool)> = keys.iter().map(|(c, d)| ((q.r0..=q.r1).map(|r| self.get(q.s, r, q.c0 + c)).collect(), *d)).collect();
        let mut ix: Vec<usize> = (0..q.rows()).collect();
        use std::cmp::Ordering::*;
        ix.sort_by(|a, b| { for (k, d) in &ks { let o = match (&k[*a], &k[*b]) { (Val::Empty, Val::Empty) => Equal, (Val::Empty, _) => return Greater, (_, Val::Empty) => return Less, (x, y) => crate::eval::order(x, y) }; let o = if *d { o.reverse() } else { o }; if o != Equal { return o; } } Equal });
        let mut any = false;
        for c in q.c0..=q.c1 { let Some(old) = sh.cols.get(c as usize) else { continue }; let col = self.sheet_mut(q.s).col_mut(c); for (i, from) in ix.iter().enumerate() { let (r, p) = (q.r0 + i as u32, q.r0 + *from as u32); if r == p { continue; } let (t, v) = old.raw(p); col.set_raw(r, t, v); let f = old.form(p); any |= f != 0; col.set_form(r, f); col.set_style(r, old.style(p)) } }
        let _ = any; self.after(vec![q], true); Ok(())
    }

    // ------------------------------------------------------- sheets and names
    fn good_name(&self, n: &str, but: Option<u32>) -> Res<()> {
        if n.trim().is_empty() || n.chars().count() > 31 || n.contains(['\\', '/', '?', '*', '[', ']', ':']) { return Err("A sheet name needs 1 to 31 characters, without \\ / ? * [ ] or :".into()); }
        if self.sheet_id(n).map_or(false, |s| Some(s) != but) { return Err(format!("There is already a sheet called \"{n}\".")); } Ok(())
    }
    pub fn add_sheet(&mut self, before: Option<usize>) -> u32 { self.checkpoint("Insert sheet"); let mut i = self.st.order.len() + 1; while self.sheet_id(&format!("Sheet{i}")).is_some() { i += 1 } let id = self.new_sheet(&format!("Sheet{i}")); if let Some(p) = before { self.st.order.pop(); let p = p.min(self.st.order.len()); self.st.order.insert(p, id) } self.refresh_extent(); id }
    pub fn rename_sheet(&mut self, s: u32, n: &str) -> Res<()> { self.good_name(n, Some(s))?; self.checkpoint("Rename sheet"); self.sheet_mut(s).name = n.into(); Ok(()) }
    pub fn delete_sheet(&mut self, s: u32) -> Res<()> {
        if !self.st.order.iter().any(|x| *x != s && !self.sheet(*x).unwrap().hidden) { return Err("Not now: a workbook needs at least one sheet showing.".into()); }
        self.checkpoint("Delete sheet"); self.st.order.retain(|x| *x != s); self.st.sheets[s as usize] = None; self.remap(&|q| if q.s == s { None } else { Some(q) }, None); self.retable(); self.graph = None; self.refresh_extent(); self.recalc(None); Ok(())
    }
    pub fn copy_sheet(&mut self, s: u32) -> u32 {
        self.checkpoint("Copy sheet"); let mut x = self.sheet(s).unwrap().clone(); let base = x.name.clone(); let mut i = 2; loop { let n = format!("{} ({i})", base.chars().take(26).collect::<String>()); if self.sheet_id(&n).is_none() { x.name = n; break; } i += 1 } x.hidden = false;
        let id = self.st.sheets.len() as u32; x.merges.iter_mut().for_each(|m| m.s = id); x.spills.iter_mut().for_each(|m| m.s = id); x.rules.iter_mut().for_each(|m| m.area.s = id); x.choices.iter_mut().for_each(|m| m.area.s = id); { let mut k = 0; for t in x.tables.iter_mut() { t.area.s = id; t.name = loop { k += 1; let n = format!("Table{k}"); if self.table(&n).is_none() && !self.st.names.contains_key(&n.to_lowercase()) { break n; } } } } x.locks.iter_mut().for_each(|m| m.area.s = id); x.charts.iter_mut().for_each(|m| m.refs.iter_mut().flatten().for_each(|q| if q.s == s { q.s = id })); x.sparks.values_mut().for_each(|p| if p.data.s == s { p.data.s = id }); if let Some(f) = &mut x.filter { f.s = id }
        self.st.sheets.push(Some(Arc::new(x))); let p = self.st.order.iter().position(|k| *k == s).unwrap(); self.st.order.insert(p + 1, id); self.retable(); self.graph = None; self.refresh_extent(); id
    }
    pub fn move_sheet(&mut self, s: u32, to: usize) { self.checkpoint("Move sheet"); self.st.order.retain(|x| *x != s); let to = to.min(self.st.order.len()); self.st.order.insert(to, s) }
    pub fn define(&mut self, n: &str, text: &str, s: u32) -> Res<()> {
        let ok = n.chars().next().map_or(false, |c| c.is_alphabetic() || c == '_' || c == '\\') && n.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '\\')) && parse_a1(n).is_none() && n.len() < 256 && !matches!(n.to_lowercase().as_str(), "r" | "c" | "true" | "false");
        if !ok { return Err("A name starts with a letter, has no spaces, and does not look like a cell address.".into()); }
        // A plain name such as Rate may share a function's name, as in Excel; a named function may not, or it would never be called.
        if text.trim_start_matches(['=', ' ']).get(..7).map_or(false, |x| x.eq_ignore_ascii_case("LAMBDA(")) && crate::funcs::find(&n.to_uppercase()).is_some() { return Err(format!("{} is already a function. Choose another name.", n.to_uppercase())); }
        let mut e = self.parse(text, 0, 0)?; e.map_refs(&mut |r| Some(RefE { sheet: Some(r.sheet.unwrap_or(s)), ..*r }));
        let text = format!("={}", self.print(&e, 0, 0, crate::ast::Style::Screen)); self.checkpoint("Define name"); self.st.names.insert(n.to_lowercase(), NameDef { name: n.into(), expr: Arc::new(e), text }); self.graph = None; self.recalc(None); Ok(())
    }
    pub fn undefine(&mut self, n: &str) { self.checkpoint("Delete name"); self.st.names.remove(&n.to_lowercase()); self.graph = None; self.recalc(None); }
    pub fn merge(&mut self, q: Rect, on: bool) { self.checkpoint(if on { "Merge cells" } else { "Unmerge cells" }); self.sheet_mut(q.s).merges.retain(|m| m.meet(&q).is_none()); if on && !q.is_cell() { for r in q.r0..=q.r1 { for c in q.c0..=q.c1 { if (r, c) != (q.r0, q.c0) { self.wipe(q.s, r, c); } } } self.sheet_mut(q.s).merges.push(q); } self.after(vec![q], true) }
    /// Do several things as one step that undoes together. If one fails, none of them happened.
    pub fn group<T>(&mut self, label: &str, f: impl FnOnce(&mut Book) -> Res<T>) -> Res<T> {
        let st = self.st.clone(); let (undo, redo) = (std::mem::take(&mut self.undo), std::mem::take(&mut self.redo)); let r = f(self); self.undo = undo;
        if r.is_ok() { self.undo.push(Step { label: label.into(), st }); if self.undo.len() > 100 { self.undo.remove(0); } self.redo.clear() } else { self.st = st; self.redo = redo; self.graph = None; self.refresh_extent(); }
        r
    }
    pub fn eval_at(&self, e: &Expr, s: u32, r: u32, c: u32) -> Val { let mut ev = Ev::new(self, &self.caches, s); ev.row = r; ev.col = c; ev.finish(e) }
    /// Work out a formula as if it were typed in a cell, without changing anything.
    pub fn try_formula(&self, s: u32, r: u32, c: u32, t: &str) -> Res<Val> { let e = self.parse(t, r, c)?; let mut ev = Ev::new(self, &self.caches, s); ev.row = r; ev.col = c; Ok(ev.finish(&e)) }
}
fn rebase(e: &Expr, old: (u32, u32, u32), new: (u32, u32, u32), f: &dyn Fn(Rect) -> Option<Rect>) -> Expr {
    let mut e = e.clone();
    e.map_refs(&mut |x| {
        let q = f(x.at(old.0, old.1, old.2)?)?; let ax = |a: Ax, v: u32, base: u32| if a.abs { Ax { abs: true, v: v as i32 } } else { Ax { abs: false, v: v as i32 - base as i32 } };
        Some(RefE { sheet: if x.sheet.is_none() && q.s == new.0 { None } else { Some(q.s) }, r0: ax(x.r0, q.r0, new.1), r1: ax(x.r1, q.r1, new.1), c0: ax(x.c0, q.c0, new.2), c1: ax(x.c1, q.c1, new.2), area: x.area })
    }); e
}
/// The pattern in some cells, as a function of position. `None` when they should simply repeat.
fn series(v: &[Val], date: bool) -> Option<Box<dyn Fn(i64) -> Val>> {
    let n = v.len();
    if v.iter().all(|x| matches!(x, Val::Num(_))) {
        let x: Vec<f64> = v.iter().map(|v| if let Val::Num(x) = v { *x } else { 0.0 }).collect();
        if n == 1 { let a = x[0]; return if date { Some(Box::new(move |i| Val::Num(a + i as f64))) } else { None }; }
        if date && n >= 2 { let (p, q) = (numfmt::ymd(x[0]), numfmt::ymd(x[1])); let m = (q.0 - p.0) * 12 + q.1 as i32 - p.1 as i32; if p.2 == q.2 && m != 0 { let a = x[0]; return Some(Box::new(move |i| Val::Num(crate::funcs::textfn::add_months(a, m * i as i32)))); } }
        // The straight line through them, as Excel continues it.
        let mx = (n - 1) as f64 / 2.0; let my = x.iter().sum::<f64>() / n as f64; let b = x.iter().enumerate().map(|(i, y)| (i as f64 - mx) * (y - my)).sum::<f64>() / x.iter().enumerate().map(|(i, _)| (i as f64 - mx).powi(2)).sum::<f64>();
        return Some(Box::new(move |i| Val::Num(numfmt::round_dec(my + b * (i as f64 - mx), 10))));
    }
    let Val::Str(s) = &v[0] else { return None };
    for l in [&["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"][..], &["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"], &["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"], &["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"], &["Q1", "Q2", "Q3", "Q4"]] {
        let p = |x: &Val| if let Val::Str(s) = x { l.iter().position(|k| k.eq_ignore_ascii_case(s)) } else { None };
        if let Some(a) = p(&v[0]) { let d = if n > 1 { p(&v[1])? as i64 - a as i64 } else { 1 }; let l: Vec<String> = l.iter().map(|x| x.to_string()).collect(); return Some(Box::new(move |i| Val::str(&l[(a as i64 + i * d).rem_euclid(l.len() as i64) as usize]))); }
    }
    let cut = s.trim_end_matches(|c: char| c.is_ascii_digit()).len(); if cut == s.len() { return None; } let (head, a) = (s[..cut].to_string(), s[cut..].parse::<i64>().ok()?); let w = if s[cut..].starts_with('0') { s.len() - cut } else { 0 };
    let d = if n > 1 { let Val::Str(t) = &v[1] else { return None }; t.strip_prefix(head.as_str())?.parse::<i64>().ok()? - a } else { 1 };
    Some(Box::new(move |i| Val::from(format!("{head}{:0w$}", (a + d * i).abs(), w = w))))
}
