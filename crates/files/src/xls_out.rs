//! Writing .xls, the format of Excel 97 to 2003.
use crate::read::INDEXED;
use crate::xls::{ERRORS, FUNCS};
use crate::BUILTIN;
use engine::ast::{Expr, Op, RefE, Style as Print};
use engine::store::*;
use engine::*;
use std::collections::HashMap;
use std::io::Write;

const MOST: usize = 8224;
const LINK: [u8; 16] = [0xD0, 0xC9, 0xEA, 0x79, 0xF9, 0xBA, 0xCE, 0x11, 0x8C, 0x82, 0, 0xAA, 0, 0x4B, 0xA9, 0x0B];
const URL: [u8; 16] = [0xE0, 0xC9, 0xEA, 0x79, 0xF9, 0xBA, 0xCE, 0x11, 0x8C, 0x82, 0, 0xAA, 0, 0x4B, 0xA9, 0x0B];
/// Little-endian bytes, built up a piece at a time.
#[derive(Default, Clone)]
struct B(Vec<u8>);
impl B {
    fn b(mut self, x: u8) -> B { self.0.push(x); self } fn w(mut self, x: impl TryInto<u16>) -> B { self.0.extend(x.try_into().unwrap_or(u16::MAX).to_le_bytes()); self } fn d(mut self, x: u32) -> B { self.0.extend(x.to_le_bytes()); self } fn f(mut self, x: f64) -> B { self.0.extend(x.to_le_bytes()); self } fn v(mut self, x: &[u8]) -> B { self.0.extend(x); self }
    /// The width flag and the characters.
    fn t(mut self, s: &str) -> B { let u: Vec<u16> = s.encode_utf16().collect(); if u.iter().all(|c| *c < 256) { self.0.push(0); self.0.extend(u.iter().map(|c| *c as u8)) } else { self.0.push(1); for c in u { self.0.extend(c.to_le_bytes()) } } self }
    fn short(self, s: &str) -> B { let s = cut(s, 255); self.b(s.encode_utf16().count() as u8).t(&s) } fn long(self, s: &str) -> B { self.w(s.encode_utf16().count()).t(s) }
}
fn b() -> B { B::default() }
fn cut(s: &str, n: usize) -> String { let mut k = 0; s.chars().take_while(|c| { k += c.len_utf16(); k <= n }).collect() }
fn rec(o: &mut Vec<u8>, id: u16, d: B) { let mut id = id; let mut d = &d.0[..]; loop { let n = d.len().min(MOST); o.extend(id.to_le_bytes()); o.extend((n as u16).to_le_bytes()); o.extend(&d[..n]); d = &d[n..]; id = 0x3C; if d.is_empty() { return; } } }
/// Text that may run past one record: each new record states its width again.
struct Long { v: Vec<Vec<u8>> }
impl Long {
    fn text(&mut self, s: &str) { let u: Vec<u16> = s.encode_utf16().collect(); let wide = u.iter().any(|c| *c > 255); if self.v.last().unwrap().len() + 5 > MOST { self.v.push(vec![]) } let l = self.v.last_mut().unwrap(); l.extend((u.len() as u16).to_le_bytes()); l.push(wide as u8); let k = 1 + wide as usize; for c in u { if self.v.last().unwrap().len() + k > MOST { self.v.push(vec![wide as u8]) } let l = self.v.last_mut().unwrap(); if wide { l.extend(c.to_le_bytes()) } else { l.push(c as u8) } } }
    fn put(self, o: &mut Vec<u8>, id: u16) { for (i, d) in self.v.into_iter().enumerate() { rec(o, if i == 0 { id } else { 0x3C }, B(d)) } }
}

#[derive(Clone, Copy, PartialEq)]
enum Way { Ref, One, All }
use Way::*;
impl Way { fn of(self, t: u8) -> u8 { t & 0x1F | match self { Ref => 0x20, One => 0x40, All => 0x60 } } }
/// Functions that work through whole lists wherever they are used.
fn lists(n: &str) -> bool { matches!(n, "SUMPRODUCT" | "MMULT" | "MDETERM" | "MINVERSE" | "TRANSPOSE" | "SUMXMY2" | "SUMX2MY2" | "SUMX2PY2" | "CORREL" | "COVAR" | "PEARSON" | "RSQ" | "SLOPE" | "INTERCEPT" | "STEYX" | "FTEST" | "CHITEST" | "PROB" | "TTEST" | "MODE" | "FORECAST" | "MODE.SNGL" | "MODE.MULT" | "COVARIANCE.S" | "COVARIANCE.P" | "T.TEST" | "F.TEST" | "CHISQ.TEST" | "FORECAST.LINEAR" | "UNIQUE" | "SORT" | "SORTBY") }
fn param(f: &engine::funcs::Def, i: usize) -> Way { let k = i.min(9); match f.name { "IF" | "CHOOSE" | "SUBTOTAL" => if i == 0 { One } else { Ref }, "ROW" | "COLUMN" | "ROWS" | "COLUMNS" | "AREAS" | "ISREF" | "FORMULATEXT" | "SHEET" => Ref, "INDEX" | "OFFSET" => if i == 0 { Ref } else { One }, "INDIRECT" => One, "MATCH" => if i == 1 { Ref } else { One }, n if lists(n) => All, _ => if f.lift >> k & 1 == 1 { One } else { Ref } } }
/// Whether a formula must be entered as an array for old Excel to work through every cell.
fn whole(e: &Expr, inside: bool) -> bool {
    let area = |k: &Expr| matches!(k, Expr::Ref(r) if r.area) || matches!(k, Expr::Lit(Val::Arr(_))); match e {
        Expr::Bin(_, p, q) => !inside && (area(p) || area(q)) || whole(p, inside) || whole(q, inside), Expr::Neg(a) | Expr::Pct(a) | Expr::Plus(a) => !inside && area(a) || whole(a, inside), Expr::Paren(a) => whole(a, inside), Expr::At(_) => false,
        Expr::Func(id, v) => { let f = engine::funcs::get(*id); v.iter().enumerate().any(|(i, k)| { let l = inside || lists(f.name); !l && param(f, i) == One && area(k) && f.lift != 0 || whole(k, l) }) } _ => false }
}
/// Formulas that may answer with a range or a list, which old Excel keeps as one-cell arrays.
fn many(e: &Expr) -> bool { match e { Expr::At(_) => false, Expr::Inter(..) | Expr::Hash(_) | Expr::Call(..) => true, Expr::Func(id, v) => matches!(engine::funcs::get(*id).name, "INDIRECT" | "IFS" | "SWITCH" | "OFFSET") || v.iter().any(many), Expr::Bin(_, p, q) => many(p) || many(q), Expr::Neg(a) | Expr::Plus(a) | Expr::Pct(a) | Expr::Paren(a) => many(a), _ => false } }
struct Code<'a> { bk: &'a Book, sheets: HashMap<u32, usize>, funcs: HashMap<&'static str, usize>, names: Vec<(String, String)>, own: usize, addins: Vec<String>, near: bool }
type Bytes = Option<Vec<u8>>;
impl Code<'_> {
    fn spot(r: Ax2, base: u32, most: i64) -> Option<(u32, bool)> { let v = r.0.at(base); (v >= 0 && v < most).then_some((v as u32, !r.0.abs)) }
    fn place(&self, r: &RefE, at: (u32, u32), sheet: Option<u32>, way: Way) -> Bytes {
        let (r0, r1) = if r.full_rows() { ((0, false), (65535, false)) } else { (Self::spot(Ax2(r.r0), at.0, 65536)?, Self::spot(Ax2(r.r1), at.0, 65536)?) }; let (c0, c1) = if r.full_cols() { ((0, false), (255, false)) } else { (Self::spot(Ax2(r.c0), at.1, 256)?, Self::spot(Ax2(r.c1), at.1, 256)?) }; let c = |c: (u32, bool), r: (u32, bool)| c.0 as u16 | (c.1 as u16) << 14 | (r.1 as u16) << 15;
        // Rules hold how far away a cell is, not where it is.
        if self.near { let row = |a: engine::ast::Ax| a.v as i64 as u16; let col = |a: engine::ast::Ax, r: engine::ast::Ax| (a.v as i64 as u16 & 0xFF) | (!a.abs as u16) << 14 | (!r.abs as u16) << 15; return Some(if r.area { b().b(way.of(0x2D)).w(row(r.r0)).w(row(r.r1)).w(col(r.c0, r.r0)).w(col(r.c1, r.r1)) } else { b().b(way.of(0x2C)).w(row(r.r0)).w(col(r.c0, r.r0)) }.0); }
        let s = r.sheet.or(sheet); let mut o = b().b(way.of(match (s.is_some(), r.area) { (false, false) => 0x24, (false, true) => 0x25, (true, false) => 0x3A, _ => 0x3B })); if let Some(s) = s { o = o.w(*self.sheets.get(&s)? as u16) } Some(if r.area { o.w(r0.0).w(r1.0).w(c(c0, r0)).w(c(c1, r1)) } else { o.w(r0.0).w(c(c0, r0)) }.0)
    }
    /// A function that old Excel knows only by name: newer ones by a hidden name, the analysis add-in's by that add-in.
    fn named(&mut self, n: &str) -> Vec<u8> { if n.starts_with("_xl") || !engine::funcs::find(n).is_some() { let i = self.own + self.names[self.own..].iter().position(|x| x.0 == n).unwrap_or_else(|| { self.names.push((n.into(), String::new())); self.names.len() - 1 - self.own }); b().b(0x23).w(i + 1).w(0).0 } else { let i = self.addins.iter().position(|x| x == n).unwrap_or_else(|| { self.addins.push(n.into()); self.addins.len() - 1 }); b().b(0x39).w(self.sheets.len()).w(i + 1).w(0).0 } }
    fn go(&mut self, e: &Expr, at: (u32, u32), sheet: Option<u32>, way: Way, arr: bool, x: &mut Vec<u8>) -> Bytes {
        let one = if arr || way == All { All } else { One }; let val = if way == Ref { one } else { way }; Some(match e {
            Expr::Lit(Val::Num(n)) => if n.fract() == 0.0 && *n >= 0.0 && *n < 65536.0 && !(*n == 0.0 && n.is_sign_negative()) { b().b(0x1E).w(*n as u16).0 } else { b().b(0x1F).f(*n).0 }, Expr::Lit(Val::Str(s)) => { if s.encode_utf16().count() > 255 { return None; } b().b(0x17).short(s).0 } Expr::Lit(Val::Bool(k)) => vec![0x1D, *k as u8], Expr::Lit(Val::Err(k)) => vec![0x1C, ERRORS.iter().find(|x| x.1 == *k)?.0],
            Expr::Lit(Val::Arr(a)) => { if a.cols > 256 || a.rows > 65535 { return None; } let mut o = b().b(a.cols as u8 - 1).w(a.rows - 1); for v in &a.v { o = match v { Val::Num(n) => o.b(1).f(*n), Val::Str(s) => o.b(2).long(&cut(s, 255)), Val::Bool(k) => o.b(4).b(*k as u8).v(&[0; 7]), Val::Err(k) => o.b(16).b(ERRORS.iter().find(|x| x.1 == *k)?.0).v(&[0; 7]), _ => o.b(0).v(&[0; 8]) } } x.extend(o.0); b().b(if way == Ref { All } else { val }.of(0x20)).v(&[0; 7]).0 }
            Expr::Missing => vec![0x16], Expr::Ref(r) => self.place(r, at, sheet, way)?, Expr::RefErr => b().b(way.of(0x2A)).d(0).0, Expr::Name(n) => { let i = self.names[..self.own].iter().position(|x| x.0.eq_ignore_ascii_case(n))?; b().b(way.of(0x23)).w(i + 1).w(0).0 }
            Expr::Bin(o, p, q) => { let mut v = self.go(p, at, sheet, val, arr, x)?; v.extend(self.go(q, at, sheet, val, arr, x)?); v.push(match o { Op::Add => 3, Op::Sub => 4, Op::Mul => 5, Op::Div => 6, Op::Pow => 7, Op::Cat => 8, Op::Lt => 9, Op::Le => 10, Op::Eq => 11, Op::Ge => 12, Op::Gt => 13, Op::Ne => 14 }); v }
            Expr::Neg(a) | Expr::Plus(a) | Expr::Pct(a) => { let mut v = self.go(a, at, sheet, val, arr, x)?; v.push(match e { Expr::Neg(_) => 0x13, Expr::Plus(_) => 0x12, _ => 0x14 }); v } Expr::Paren(a) => { let mut v = self.go(a, at, sheet, way, arr, x)?; v.push(0x15); v } Expr::At(a) => self.go(a, at, sheet, One, false, x)?,
            Expr::Hash(a) => { let mut v = self.named("_xlfn.ANCHORARRAY"); v.extend(self.go(a, at, sheet, Ref, arr, x)?); b().v(&v).b(one.of(0x22)).b(2).w(255).0 }
            Expr::Union(p) => { let mut v = vec![]; for (i, k) in p.iter().enumerate() { v.extend(self.go(k, at, sheet, Ref, arr, x)?); if i > 0 { v.push(0x10) } } b().b(0x29).w(v.len()).v(&v).b(0x15).0 } Expr::Inter(p, q) | Expr::Range(p, q) => { let mut v = self.go(p, at, sheet, Ref, arr, x)?; v.extend(self.go(q, at, sheet, Ref, arr, x)?); v.push(if matches!(e, Expr::Inter(..)) { 0x0F } else { 0x11 }); b().b(way.of(0x29)).w(v.len()).v(&v).0 }
            Expr::Func(id, a) => {
                let f = engine::funcs::get(*id); if a.len() > 29 || f.cat.is_empty() || matches!(f.name, "LET" | "LAMBDA" | "MAP" | "REDUCE" | "SCAN" | "BYROW" | "BYCOL" | "MAKEARRAY" | "ISOMITTED") { return None; } let refs = matches!(f.name, "INDEX" | "OFFSET" | "INDIRECT" | "CHOOSE" | "IF"); let out = if way == Ref && refs { Ref } else { one }; let num = self.funcs.get(f.name).copied();
                let mut p = vec![]; for (i, k) in a.iter().enumerate() { let w = param(f, i); let deep = arr || w == All || way == All && !refs; p.push(self.go(k, at, sheet, if w == One && deep { All } else { w }, deep, x)?) }
                let mut v = if f.volatile && num.is_some() { vec![0x19, 1, 0, 0] } else { vec![] };
                match num { Some(1) => { let mut p = p.into_iter(); v.extend(p.next()?); let yes = p.next()?; let no = p.next(); let n = 2 + no.is_some() as u8; v = b().v(&v).b(0x19).b(2).w(yes.len() + 4).v(&yes).b(0x19).b(8).w(no.as_ref().map_or(3, |k| k.len() + 7)).0; if let Some(k) = no { v = b().v(&v).v(&k).b(0x19).b(8).w(3).0 } b().v(&v).b(out.of(0x22)).b(n).w(1).0 }
                    Some(n) => { for k in p { v.extend(k) } if f.min == f.max { b().v(&v).b(out.of(0x21)).w(n).0 } else { b().v(&v).b(out.of(0x22)).b(a.len() as u8).w(n).0 } }
                    None => { let mut t = self.bk.print(&Expr::Func(*id, vec![]), 0, 0, Print::File); t.truncate(t.find('(')?); if !t.starts_with("_xl") && matches!(f.name, "IFERROR" | "SUMIFS" | "COUNTIFS" | "AVERAGEIF" | "AVERAGEIFS" | "NETWORKDAYS.INTL" | "WORKDAY.INTL") { t = format!("_xlfn.{t}") } let mut v = self.named(&t); for k in p { v.extend(k) } b().v(&v).b(out.of(0x22)).b(a.len() as u8 + 1).w(255).0 } }
            }
            Expr::Call(n, a) => { let Expr::Name(n) = &**n else { return None }; if a.len() > 29 || self.names[..self.own].iter().any(|x| x.0.eq_ignore_ascii_case(n)) { return None; } let mut v = self.named(n); for k in a { v.extend(self.go(k, at, sheet, Ref, arr, x)?) } b().v(&v).b(one.of(0x22)).b(a.len() as u8 + 1).w(255).0 }
            _ => return None })
    }
    /// Code, then what follows it. `None` when old Excel has no way to say it.
    fn whole(&mut self, e: &Expr, at: (u32, u32), sheet: Option<u32>, way: Way, arr: bool) -> Option<(Vec<u8>, Vec<u8>)> { let (n, k) = (self.names.len(), self.addins.len()); let mut x = vec![]; match self.go(e, at, sheet, way, arr, &mut x) { Some(v) if v.len() < 1800 => Some((v, x)), _ => { self.names.truncate(n); self.addins.truncate(k); None } } }
}
struct Ax2(engine::ast::Ax);

/// Drawing records nest: each holds its length.
fn nest(ver: u16, ty: u16, d: &[u8]) -> Vec<u8> { b().w(ver).w(ty).d(d.len() as u32).v(d).0 }
/// The notes on a sheet, as shapes with text. `n` is the drawing's number in the workbook, from 1.
fn notes(o: &mut Vec<u8>, n: u32, v: &[(&(u32, u32), &String)]) {
    let base = n * 1024; let shapes: Vec<Vec<u8>> = v.iter().enumerate().map(|(i, ((r, c), _))| { let (r, c) = (*r as u16, *c as u16); let mut s = nest(0xCA2, 0xF00A, &b().d(base + 1 + i as u32).d(0xA00).0); s.extend(nest(0x53, 0xF00B, &b().w(0x80).d(0).w(0xBF).d(0x80008).w(0x181).d(0xE1FFFF).w(0x1BF).d(0x110010).w(0x3BF).d(0xA0002).0)); s.extend(nest(0, 0xF010, &b().w(3).w((c + 1).min(253)).w(240).w(r).w(30).w((c + 3).min(255)).w(500).w(r.saturating_add(4)).w(16).0)); s.extend(nest(0, 0xF011, &[])); s }).collect();
    let total: usize = shapes.iter().map(|s| s.len() + 16).sum(); let root = nest(15, 0xF004, &[nest(1, 0xF009, &[0; 16]), nest(2, 0xF00A, &b().d(base).d(5).0)].concat());
    for (i, (s, ((r, c), t))) in shapes.iter().zip(v).enumerate() {
        let mut d = vec![]; if i == 0 { let group = root.len() + total; d = b().w(15).w(0xF002).d((group + 8 + 16) as u32).v(&nest((n as u16) << 4, 0xF008, &b().d(v.len() as u32 + 1).d(base + v.len() as u32).0)).w(15).w(0xF003).d(group as u32).v(&root).0 }
        d.extend(b().w(15).w(0xF004).d(s.len() as u32 + 8).v(s).0); rec(o, 0xEC, B(d)); rec(o, 0x5D, b().w(0x15).w(18).w(25).w(i + 1).w(0x4011).v(&[0; 12]).w(0x0D).w(22).v(&[0; 22]).d(0)); rec(o, 0xEC, B(nest(0, 0xF00D, &[])));
        let t = cut(t, 8000); let k = t.encode_utf16().count(); rec(o, 0x1B6, b().w(0x212).w(0).v(&[0; 6]).w(k).w(16).d(0)); if k > 0 { let u: Vec<u16> = t.encode_utf16().collect(); for p in u.chunks(4000) { rec(o, 0x3C, p.iter().fold(b().b(1), |a, c| a.w(*c))) } rec(o, 0x3C, b().w(0).w(0).d(0).w(k).w(0).d(0)); } let _ = (r, c);
    }
    for (i, ((r, c), _)) in v.iter().enumerate() { rec(o, 0x1C, b().w(*r).w(*c).w(0).w(i + 1).long(" ").b(0)) }
}

/// The file, and what it could not hold, in plain words.
pub fn save_xls(bk: &Book) -> Result<(Vec<u8>, Vec<String>), String> {
    let order = bk.order(); for s in order { let sh = bk.sheet(*s).unwrap(); let (r, c) = sh.used(); if r > 65536 || c > 256 { return Err(format!("{} goes past what an .xls file can hold (65,536 rows and 256 columns). Save it as .xlsx instead.", sh.name)); } }
    let mut lost: Vec<String> = vec![]; let mut flat = 0; let any = |f: &dyn Fn(&Sheet) -> bool| order.iter().any(|s| f(bk.sheet(*s).unwrap())); if any(&|s| !s.charts.is_empty()) { lost.push("charts".into()) } if any(&|s| !s.tables.is_empty()) { lost.push("tables (their cells are kept; the table and its colours are not)".into()) } if any(&|s| !s.choices.is_empty()) { lost.push("drop-down lists, tick boxes and validation rules".into()) } if any(&|s| !s.sparks.is_empty()) { lost.push("sparklines".into()) } if any(&|s| s.rules.iter().any(|r| !matches!(r.kind.as_str(), "gt" | "lt" | "eq" | "between"))) { lost.push("some conditional formatting".into()) } if any(&|s| s.notes.len() > 1000) { lost.push("notes after the first 1,000 on a sheet".into()) }
    // Old files hold 56 colours. Those in use go in; past 56, the nearest is used.
    let mut pal: Vec<u32> = INDEXED[8..].to_vec(); let mut used: Vec<u32> = vec![]; for s in &bk.styles { used.extend(s.color.iter().chain(&s.fill).chain(s.border.iter().filter(|b| b.0 != 0).map(|b| &b.1))) } for s in order { for r in &bk.sheet(*s).unwrap().rules { used.extend(r.fill.iter().chain(&r.color)) } } used.sort_unstable(); used.dedup();
    let mut free: Vec<usize> = (0..56).filter(|i| !used.contains(&pal[*i]) || pal[..*i].contains(&pal[*i])).collect(); for c in &used { if !pal.contains(c) { if let Some(i) = free.pop() { pal[i] = *c } } } let near = |c: u32| -> u16 { let d = |x: u32| (0..3).map(|k| { let k = k * 8; ((x >> k & 255) as i32 - (c >> k & 255) as i32).pow(2) }).sum::<i32>(); (0..56).min_by_key(|i| d(pal[*i])).unwrap() as u16 + 8 };
    let mut names: Vec<(String, String)> = bk.st.names.values().map(|n| (n.name.clone(), n.name.to_lowercase())).collect(); names.sort(); let own = names.len(); let mut code = Code { bk, sheets: order.iter().enumerate().map(|(i, s)| (*s, i)).collect(), funcs: FUNCS.split(' ').enumerate().filter(|x| x.1 != "-").map(|(i, n)| (n, i)).collect(), names, own, addins: vec![], near: false };
    let bof = |o: &mut Vec<u8>, t: u16| rec(o, 0x809, b().w(0x600).w(t).w(0x2775).w(1997).d(0x100C1).d(0x606)); let mut texts: HashMap<u64, u32> = HashMap::new(); let mut list = Long { v: vec![vec![0; 8]] }; let mut uses = 0u32; let mut pages: Vec<Vec<u8>> = vec![]; let mut drawn: Vec<u32> = vec![]; let mut asked = false;
    for (n, s) in order.iter().enumerate() {
        let sh = bk.sheet(*s).unwrap(); let mut o = vec![]; bof(&mut o, 0x10); rec(&mut o, 0x0D, b().w(!bk.manual as u16)); rec(&mut o, 0x225, b().w(0).w(300)); rec(&mut o, 0x55, b().w(8)); let mut wide: Vec<u32> = sh.widths.keys().chain(sh.hidden_cols.iter()).copied().filter(|c| *c < 256).collect(); wide.sort_unstable(); wide.dedup(); for c in wide { rec(&mut o, 0x7D, b().w(c).w(c).w((sh.widths.get(&c).copied().unwrap_or(64.0) / 7.0 * 256.0) as u32).w(16).w(2 | sh.hidden_cols.contains(&c) as u16).w(0)) }
        if let Some(q) = &sh.filter { rec(&mut o, 0x9D, b().w(q.cols())); for (c, v) in &sh.picks { if v.len() > 2 || v.iter().any(|t| t.is_empty() || t.encode_utf16().count() > 255) { continue; } let mut d = b().w(*c).w(if v.len() == 2 { 5 } else { 4 }); for k in 0..2 { d = match v.get(k) { Some(t) => d.b(6).b(2).d(0).b(t.encode_utf16().count() as u8).v(&[0; 3]), None => d.v(&[0; 10]) } } for t in v { d = d.t(t) } rec(&mut o, 0x9E, d) } }
        let (h, w) = sh.used(); let d = sh.dressed(|_| true); let (h, w) = (h.max(d.0.min(65536)), w.max(d.1.min(256))); let h = h.max(sh.heights.keys().chain(sh.hidden_rows.iter()).copied().filter(|r| *r < 65536).max().map_or(0, |r| r + 1)); rec(&mut o, 0x200, b().d(0).d(h).w(0).w(w).w(0));
        let mut fills: HashMap<(u32, u32), (Rect, bool)> = HashMap::new(); for q in &sh.spills { let e = sh.form(q.r0, q.c0); if e == 0 || engine::ai::is_ai(bk.form(e)) { continue; } let ok = q.r1 < 65536 && q.c1 < 256 && code.whole(bk.form(e), (q.r0, q.c0), None, All, true).is_some(); if ok { for r in q.r0..=q.r1 { for c in q.c0..=q.c1 { fills.insert((r, c), (*q, true)); } } } }
        for top in (0..h).step_by(32) {
            let end = (top + 32).min(h); let (mut heads, mut cells) = (vec![], vec![]);
            for r in top..end {
                let (mut a, mut z) = (None, 0); for (c, col) in sh.cols.iter().enumerate().map(|(c, k)| (c as u32, k)).take(256) {
                    let ((t, v), f, st) = (col.raw(r), col.form(r), col.style(r)); if t == T_EMPTY && f == 0 && st == 0 { continue; } a.get_or_insert(c); z = c + 1; let head = |d: B| d.w(r).w(c).w(16 + st); let e = (f != 0).then(|| bk.form(f)); let ai = e.map_or(false, engine::ai::is_ai); asked |= ai; let fill = fills.get(&(r, c));
                    let work = if let Some((q, _)) = fill { Some((b().b(1).w(q.r0).w(q.c0).0, vec![], (q.r0, q.c0) == (r, c), *q)) } else if let Some(e) = e.filter(|_| !ai) { let arr = whole(e, false); let list = arr || many(e); match code.whole(e, (r, c), None, if arr { All } else { One }, arr) { Some((v, x)) => Some(if list { (b().b(1).w(r).w(c).0, vec![], true, Rect::cell(*s, r, c)) } else { (v, x, false, Rect::cell(*s, r, c)) }), None => { flat += 1; None } } } else { None };
                    let error = |v: f64| { let e = E::from_code(v as u8); ERRORS.iter().find(|x| x.1 == e).map_or(0x0F, |x| x.0) };
                    if let Some((c1, x, arr, q)) = work {
                        let d = head(b()); let d = match t { T_NUM => d.f(v), T_BOOL => d.b(1).b(0).b(v as u8).v(&[0, 0, 0, 0xFF, 0xFF]), T_ERR => d.b(2).b(0).b(error(v)).v(&[0, 0, 0, 0xFF, 0xFF]), T_STR => d.b(if bk.pool.get(v).is_empty() { 3 } else { 0 }).v(&[0, 0, 0, 0, 0, 0xFF, 0xFF]), _ => d.f(0.0) }; rec(&mut cells, 6, d.w(0).d(0).w(c1.len()).v(&c1).v(&x));
                        if arr { let e = e.unwrap(); let all = !q.is_cell() || whole(e, false); let (v, x) = code.whole(e, (r, c), None, if all { All } else { One }, all).unwrap(); rec(&mut cells, 0x221, b().w(q.r0).w(q.r1).b(q.c0 as u8).b(q.c1 as u8).w(0).d(0).w(v.len()).v(&v).v(&x)) } if t == T_STR && !bk.pool.get(v).is_empty() { let mut l = Long { v: vec![vec![]] }; l.text(bk.pool.get(v)); l.put(&mut cells, 0x207) }
                    } else { match t { T_NUM => rec(&mut cells, 0x203, head(b()).f(v)), T_BOOL => rec(&mut cells, 0x205, head(b()).b(v as u8).b(0)), T_ERR => rec(&mut cells, 0x205, head(b()).b(error(v)).b(1)), T_STR => { uses += 1; let k = texts.len() as u32; let i = *texts.entry(v.to_bits()).or_insert_with(|| { list.text(&cut(bk.pool.get(v), 32767)); k }); rec(&mut cells, 0xFD, head(b()).d(i)) } _ => rec(&mut cells, 0x201, head(b())) } }
                }
                let (tall, hid) = (sh.heights.get(&r), sh.hidden_rows.contains(&r)); if a.is_none() && tall.is_none() && !hid { continue; } rec(&mut heads, 0x208, b().w(r).w(a.unwrap_or(0)).w(z).w((tall.copied().unwrap_or(20.0) * 15.0).round() as u32).d(0).d(0x100 | if hid { 0x20 } else { 0 } | if tall.is_some() { 0x40 } else { 0 } | 15 << 16));
            } o.extend(heads); o.extend(cells);
        }
        let mut v: Vec<_> = sh.notes.iter().filter(|n| n.0 .0 < 65536 && n.0 .1 < 256).collect(); v.sort(); v.truncate(1000); if !v.is_empty() { drawn.push(v.len() as u32 + 1); notes(&mut o, drawn.len() as u32, &v) }
        let (fr, fc) = sh.freeze; let ice = fr + fc > 0; rec(&mut o, 0x23E, b().w(0xB4 | if sh.gridlines_off { 0 } else { 2 } | if sh.rtl { 0x40 } else { 0 } | if ice { 0x108 } else { 0 } | if n == 0 { 0x600 } else { 0 }).w(0).w(0).d(64).w(0).w(0).d(0)); if ice { rec(&mut o, 0x41, b().w(fc).w(fr).w(fr).w(fc).w(match (fr > 0, fc > 0) { (true, true) => 0, (false, _) => 1, _ => 2 })) } rec(&mut o, 0x99, b().w(2340));
        for m in sh.merges.chunks(1000) { rec(&mut o, 0xE5, m.iter().fold(b().w(m.len()), |d, q| d.w(q.r0).w(q.r1).w(q.c0).w(q.c1))) }
        for r in &sh.rules { let kind = match r.kind.as_str() { "between" => 1, "eq" => 3, "gt" => 5, "lt" => 6, _ => continue }; let q = Rect { r1: r.area.r1.min(65535), c1: r.area.c1.min(255), ..r.area }; if q.r0 > q.r1 || q.c0 > q.c1 { continue; } let mut f = |t: &str| -> Option<Vec<u8>> { let e = bk.parse(t.trim_start_matches('='), q.r0, q.c0).ok()?; let mut far = false; e.walk(&mut |x| far |= matches!(x, Expr::Ref(r) if r.sheet.is_some())); if far { return None; } code.near = true; let v = code.whole(&e, (q.r0, q.c0), None, One, false); code.near = false; let v = v?; v.1.is_empty().then_some(v.0) }; let (Some(a), Some(z)) = (f(&r.a), if kind == 1 { f(&r.b) } else { Some(vec![]) }) else { if !lost.iter().any(|l| l == "some conditional formatting") { lost.push("some conditional formatting".into()) } continue };
            rec(&mut o, 0x1B0, b().w(1).w(0).w(q.r0).w(q.r1).w(q.c0).w(q.c1).w(1).w(q.r0).w(q.r1).w(q.c0).w(q.c1)); let mut d = b().b(1).b(kind).w(a.len()).w(z.len()).d(0x3FFFFF & !(if r.fill.is_some() { 0x70000 } else { 0 }) | if r.color.is_some() { 1 << 26 } else { 0 } | if r.fill.is_some() { 1 << 29 } else { 0 }).w(0x8002); if let Some(c) = r.color { d = d.v(&[0; 64]).d(u32::MAX).d(0).w(0).w(0).d(0).d(near(c) as u32).d(0).d(0x9A).d(1).d(1).d(1).v(&[0; 12]).w(1) } if let Some(c) = r.fill { d = d.w(1u16 << 10).w(65 | near(c) << 7) } rec(&mut o, 0x1B1, d.v(&a).v(&z)) }
        let mut links: Vec<_> = sh.links.iter().filter(|l| l.0 .0 < 65536 && l.0 .1 < 256).collect(); links.sort(); for ((r, c), u) in links { let t: Vec<u16> = u.encode_utf16().chain([0]).collect(); rec(&mut o, 0x1B8, t.iter().fold(b().w(*r).w(*r).w(*c).w(*c).v(&LINK).d(2).d(3).v(&URL).d(t.len() as u32 * 2), |d, x| d.w(*x))) } rec(&mut o, 0x0A, b()); pages.push(o);
    }
    if flat > 0 { lost.push(format!("{flat} formulas that old Excel has no way to write (their answers are kept)")) } if asked { lost.push("the instructions in { } cells (their answers are kept)".into()) }

    // ---- what the sheets share
    let mut o = vec![]; bof(&mut o, 5); rec(&mut o, 0x42, b().w(1200)); rec(&mut o, 0x3D, b().w(360).w(270).w(14940).w(9150).w(0x38).w(0).w(0).w(1).w(600)); rec(&mut o, 0x22, b().w(0));
    type Font = (String, u32, bool, bool, bool, bool, Option<u32>); let font = |s: &engine::book::Style| -> Font { (s.font.clone(), s.size, s.bold, s.italic, s.underline, s.strike, s.color) }; let mut fonts: Vec<Font> = vec![font(&bk.styles[0]); 4]; let mut find: HashMap<Font, usize> = HashMap::from([(font(&bk.styles[0]), 0)]); let mut fmts: Vec<String> = vec![]; let mut cells = vec![];
    for s in &bk.styles {
        let i = *find.entry(font(s)).or_insert_with(|| { fonts.push(font(s)); fonts.len() }); let k = BUILTIN.iter().find(|x| x.1 == s.fmt && x.0 != 14 && x.0 != 22).map_or_else(|| 164 + fmts.iter().position(|f| *f == s.fmt).unwrap_or_else(|| { fmts.push(s.fmt.clone()); fmts.len() - 1 }), |x| x.0 as usize); let line = |j: usize| [0u32, 1, 2, 5, 6, 3, 4][s.border[j].0.min(6) as usize]; let ink = |j: usize| if s.border[j].0 == 0 { 0 } else { near(s.border[j].1) as u32 };
        rec(&mut cells, 0xE0, b().w(i).w(k).w(1).b([0, 1, 2, 3][s.h.min(3) as usize] | (s.wrap as u8) << 3 | [2u8, 1, 0][s.v.min(2) as usize] << 4).b(s.turn).b(s.indent.min(15)).b(0xFC).d(line(0) | line(1) << 4 | line(2) << 8 | line(3) << 12 | ink(0) << 16 | ink(1) << 23).d(ink(2) | ink(3) << 7 | if s.fill.is_some() { 1 << 26 } else { 0 }).w(s.fill.map_or(64, near) | 65 << 7))
    }
    for f in &fonts { rec(&mut o, 0x31, b().w(f.1 * 2).w((f.3 as u16) << 1 | (f.5 as u16) << 3).w(f.6.map_or(0x7FFF, near)).w(if f.2 { 700 } else { 400 }).w(0).b(f.4 as u8).b(0).b(0).b(0).short(&f.0)) } for (i, f) in fmts.iter().enumerate() { rec(&mut o, 0x41E, b().w(164 + i).long(f)) }
    for i in 0..16 { rec(&mut o, 0xE0, b().w(0).w(0).w(if i < 15 { 0xFFF5 } else { 1 }).b(0x20).b(0).b(0).b(if i == 0 || i == 15 { 0 } else { 0xF4 }).d(0).d(0).w(0x20C0)) } o.extend(cells); rec(&mut o, 0x293, b().w(0x8000).b(0).b(0xFF)); rec(&mut o, 0x92, pal.iter().fold(b().w(56), |d, c| d.b((c >> 16) as u8).b((c >> 8) as u8).b(*c as u8).b(0)));
    let mut tail = vec![]; let n = order.len(); rec(&mut tail, 0x1AE, b().w(n).w(0x0401));
    let mut defs = vec![]; for (i, (name, key)) in code.names.clone().into_iter().enumerate() { let (v, x) = if i < own { match code.whole(&bk.st.names[&key].expr.clone(), (0, 0), Some(order[0]), Ref, true) { Some(k) => k, None => { lost.push(format!("the name {name}")); (vec![0x1C, 0x1D], vec![]) } } } else { (vec![0x1C, 0x1D], vec![]) }; let name = cut(&name, 255); rec(&mut defs, 0x18, b().w(if i < own { 0 } else { 3 }).b(0).b(name.encode_utf16().count() as u8).w(v.len()).w(0).w(0).d(0).t(&name).v(&v).v(&x)) }
    // Names and add-in functions met while writing the names themselves come last.
    for (name, _) in code.names.iter().skip(defs_len(&defs)) { rec(&mut defs, 0x18, b().w(3).b(0).b(name.len() as u8).w(2).w(0).w(0).d(0).t(name).v(&[0x1C, 0x1D])) }
    for (i, s) in order.iter().enumerate() { if let Some(q) = &bk.sheet(*s).unwrap().filter { let v = b().b(0x3B).w(i).w(q.r0).w(q.r1).w(q.c0).w(q.c1).0; rec(&mut defs, 0x18, b().w(0x21).b(0).b(1).w(v.len()).w(0).w(i + 1).d(0).b(0).b(0x0D).v(&v)) } }
    if !code.addins.is_empty() { rec(&mut tail, 0x1AE, b().w(1).w(0x3A01)); for a in &code.addins { rec(&mut tail, 0x23, b().w(0).d(0).short(a).w(2).v(&[0x1C, 0x17])) } } let mut ties = b().w(n + !code.addins.is_empty() as usize); for i in 0..n { ties = ties.w(0).w(i).w(i) } if !code.addins.is_empty() { ties = ties.w(1).w(0xFFFEu16).w(0xFFFEu16) } rec(&mut tail, 0x17, ties); tail.extend(defs);
    if !drawn.is_empty() { let most = drawn.len() as u32; let d = drawn.iter().enumerate().fold(b().d((most + 1) * 1024).d(most + 1).d(drawn.iter().sum()).d(most), |d, (i, k)| d.d(i as u32 + 1).d(*k)); let g = nest(15, 0xF000, &[nest(0, 0xF006, &d.0), nest(0x33, 0xF00B, &b().w(0xBF).d(0x80008).w(0x181).d(0x8000041).w(0x1C0).d(0x8000040).0), nest(0x40, 0xF11E, &b().d(0x800000D).d(0x800000C).d(0x8000017).d(0x100000F7).0)].concat()); rec(&mut tail, 0xEB, B(g)) }
    list.v[0][..4].copy_from_slice(&uses.to_le_bytes()); list.v[0][4..8].copy_from_slice(&(texts.len() as u32).to_le_bytes()); list.put(&mut tail, 0xFC); rec(&mut tail, 0x0A, b());
    let heads: Vec<B> = order.iter().map(|s| b().w(0).short(&bk.sheet(*s).unwrap().name)).collect(); let mut at = o.len() + heads.iter().map(|h| h.0.len() + 8).sum::<usize>() + tail.len(); for (h, p) in heads.into_iter().zip(&pages) { rec(&mut o, 0x85, b().d(at as u32).v(&h.0)); at += p.len() } o.extend(tail); for p in pages { o.extend(p) }
    let fail = |e: std::io::Error| e.to_string(); let mut f = cfb::CompoundFile::create_with_version(cfb::Version::V3, std::io::Cursor::new(vec![])).map_err(fail)?; f.create_stream("/Workbook").and_then(|mut s| s.write_all(&o)).map_err(fail)?; f.flush().map_err(fail)?; Ok((f.into_inner().into_inner(), lost))
}
fn defs_len(d: &[u8]) -> usize { let (mut i, mut n) = (0, 0); while i + 4 <= d.len() { if d[i] == 0x18 { n += 1 } i += 4 + u16::from_le_bytes([d[i + 2], d[i + 3]]) as usize } n }
