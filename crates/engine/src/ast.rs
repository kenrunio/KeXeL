//! Formulas: the tree, the parser, and printing back to text.
//! References are held relative to the cell that owns the formula, so a formula
//! filled down a column is the same tree in every row.
use crate::funcs::{self, FnId};
use crate::value::*;
use std::fmt::Write;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Ax { pub abs: bool, pub v: i32 }
impl Ax {
    pub fn at(self, base: u32) -> i64 { if self.abs { self.v as i64 } else { base as i64 + self.v as i64 } }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct RefE { pub sheet: Option<u32>, pub r0: Ax, pub c0: Ax, pub r1: Ax, pub c1: Ax, pub area: bool }
impl RefE {
    pub fn full_rows(&self) -> bool { self.area && self.r0.abs && self.r1.abs && self.r0.v == 0 && self.r1.v == MAX_ROW as i32 - 1 }
    pub fn full_cols(&self) -> bool { self.area && self.c0.abs && self.c1.abs && self.c0.v == 0 && self.c1.v == MAX_COL as i32 - 1 }
    pub fn at(&self, s: u32, r: u32, c: u32) -> Option<Rect> {
        let (r0, r1, c0, c1) = (self.r0.at(r), self.r1.at(r), self.c0.at(c), self.c1.at(c));
        let ok = |v: i64, m: u32| v >= 0 && v < m as i64;
        (ok(r0, MAX_ROW) && ok(r1, MAX_ROW) && ok(c0, MAX_COL) && ok(c1, MAX_COL))
            .then(|| Rect::new(self.sheet.unwrap_or(s), r0 as u32, c0 as u32, r1 as u32, c1 as u32))
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op { Add, Sub, Mul, Div, Pow, Cat, Eq, Ne, Lt, Le, Gt, Ge }
impl Op {
    pub fn text(self) -> &'static str { use Op::*; match self { Add => "+", Sub => "-", Mul => "*", Div => "/", Pow => "^", Cat => "&", Eq => "=", Ne => "<>", Lt => "<", Le => "<=", Gt => ">", Ge => ">=" } }
    fn prec(self) -> u8 { use Op::*; match self { Eq | Ne | Lt | Le | Gt | Ge => 1, Cat => 2, Add | Sub => 3, Mul | Div => 4, Pow => 5 } }
}
#[derive(Clone, Debug)]
pub enum Expr {
    Lit(Val), Missing, Ref(RefE), RefErr, Name(Arc<str>),
    Bin(Op, Box<Expr>, Box<Expr>), Neg(Box<Expr>), Plus(Box<Expr>), Pct(Box<Expr>), At(Box<Expr>), Hash(Box<Expr>), Paren(Box<Expr>),
    Func(FnId, Vec<Expr>), Call(Box<Expr>, Vec<Expr>),
    Union(Vec<Expr>), Inter(Box<Expr>, Box<Expr>), Range(Box<Expr>, Box<Expr>),
    /// A formula from a file that this program cannot read. Its text and last value are kept.
    Raw(Arc<str>),
}
/// Functions that Excel gets from data suppliers' add-ins: FactSet, Bloomberg, Capital IQ and Refinitiv.
/// Excel writes `_xll.` in front of any function that came from an add-in file.
/// Nothing here can answer them, so a cell with one keeps the figure Excel left in it.
const SUPPLIED: &[&str] = &["FDS", "FDSB", "FDSC", "FDSLIVE", "FDSR", "FQL", "BDP", "BDH", "BDS", "BQL", "BQL.QUERY", "CIQ", "CIQRANGE", "CIQRANGEA", "CIQRANGEV", "TR", "RDP.DATA", "RHISTORY", "RTGET", "RDATA"];
impl Expr {
    pub fn supplied(&self) -> bool { let mut hit = false; self.walk(&mut |e| if let Expr::Call(n, _) = e { if let Expr::Name(n) = &**n { hit |= n.to_lowercase().starts_with("_xll.") || SUPPLIED.iter().any(|x| x.eq_ignore_ascii_case(n)) } }); hit }
    pub fn walk<'a>(&'a self, f: &mut dyn FnMut(&'a Expr)) {
        f(self);
        match self {
            Expr::Bin(_, a, b) | Expr::Inter(a, b) | Expr::Range(a, b) => { a.walk(f); b.walk(f) }
            Expr::Neg(a) | Expr::Plus(a) | Expr::Pct(a) | Expr::At(a) | Expr::Hash(a) | Expr::Paren(a) => a.walk(f),
            Expr::Func(_, v) | Expr::Union(v) => v.iter().for_each(|x| x.walk(f)),
            Expr::Call(a, v) => { a.walk(f); v.iter().for_each(|x| x.walk(f)) }
            _ => {}
        }
    }
    /// Like `walk`, but passes over references that a function uses only for their position.
    pub fn walk_read<'a>(&'a self, f: &mut dyn FnMut(&'a Expr)) {
        if let Expr::Func(id, v) = self {
            f(self);
            let skip = matches!(funcs::get(*id).name, "OFFSET" | "ROW" | "COLUMN" | "ROWS" | "COLUMNS");
            for (i, x) in v.iter().enumerate() { if !(skip && i == 0 && matches!(x, Expr::Ref(_))) { x.walk_read(f) } }
            return;
        }
        match self {
            Expr::Bin(_, a, b) | Expr::Inter(a, b) | Expr::Range(a, b) => { f(self); a.walk_read(f); b.walk_read(f) }
            Expr::Neg(a) | Expr::Plus(a) | Expr::Pct(a) | Expr::At(a) | Expr::Hash(a) | Expr::Paren(a) => { f(self); a.walk_read(f) }
            Expr::Union(v) => { f(self); v.iter().for_each(|x| x.walk_read(f)) }
            Expr::Call(a, v) => { f(self); a.walk_read(f); v.iter().for_each(|x| x.walk_read(f)) }
            _ => f(self),
        }
    }
    pub fn map_refs(&mut self, f: &mut dyn FnMut(&RefE) -> Option<RefE>) {
        if let Expr::Ref(r) = self { match f(r) { Some(n) => *r = n, None => *self = Expr::RefErr } return; }
        match self {
            Expr::Bin(_, a, b) | Expr::Inter(a, b) | Expr::Range(a, b) => { a.map_refs(f); b.map_refs(f) }
            Expr::Neg(a) | Expr::Plus(a) | Expr::Pct(a) | Expr::At(a) | Expr::Hash(a) | Expr::Paren(a) => a.map_refs(f),
            Expr::Func(_, v) | Expr::Union(v) => v.iter_mut().for_each(|x| x.map_refs(f)),
            Expr::Call(a, v) => { a.map_refs(f); v.iter_mut().for_each(|x| x.map_refs(f)) }
            _ => {}
        }
    }
    /// Puts something else in place of each name for which `f` gives it.
    pub fn map_names(&mut self, f: &mut dyn FnMut(&str) -> Option<Expr>) {
        if let Expr::Name(n) = self { if let Some(e) = f(n) { *self = e } return; }
        match self {
            Expr::Bin(_, a, b) | Expr::Inter(a, b) | Expr::Range(a, b) => { a.map_names(f); b.map_names(f) }
            Expr::Neg(a) | Expr::Plus(a) | Expr::Pct(a) | Expr::At(a) | Expr::Hash(a) | Expr::Paren(a) => a.map_names(f),
            Expr::Func(_, v) | Expr::Union(v) => v.iter_mut().for_each(|x| x.map_names(f)),
            Expr::Call(a, v) => { if !matches!(**a, Expr::Name(_)) { a.map_names(f) } v.iter_mut().for_each(|x| x.map_names(f)) }
            _ => {}
        }
    }
}
/// A table reference as Excel's files keep it: Sales[@Amount] is written Sales[[#This Row],[Amount]].
pub fn table_file_form(n: &str) -> String {
    let Some(i) = n.find("[@") else { return n.to_string() }; let (t, rest) = (&n[..i], &n[i + 2..n.len() - 1]);
    if rest.is_empty() { format!("{t}[#This Row]") } else if rest.starts_with('[') { format!("{t}[[#This Row],{rest}]") } else { format!("{t}[[#This Row],[{rest}]]") }
}

// ---------------------------------------------------------------- parsing
pub struct Parser<'a> { s: &'a [char], i: usize, row: u32, col: u32, sheets: &'a dyn Fn(&str) -> Option<u32>, depth: u32 }
type P<T> = Result<T, String>;

pub fn parse(text: &str, row: u32, col: u32, sheets: &dyn Fn(&str) -> Option<u32>) -> P<Expr> {
    let chars: Vec<char> = text.strip_prefix('=').unwrap_or(text).chars().collect();
    let mut p = Parser { s: &chars, i: 0, row, col, sheets, depth: 0 };
    let e = p.expr(0)?;
    p.ws();
    if p.i < p.s.len() { return Err(format!("There is something unexpected at \"{}\".", p.s[p.i..].iter().take(12).collect::<String>())); }
    Ok(e)
}
fn word(c: char) -> bool { c.is_alphanumeric() || c == '_' || c == '.' || c == '\\' || c == '?' }

impl<'a> Parser<'a> {
    fn peek(&self) -> char { *self.s.get(self.i).unwrap_or(&'\0') }
    fn at(&self, k: usize) -> char { *self.s.get(self.i + k).unwrap_or(&'\0') }
    fn ws(&mut self) { while matches!(self.peek(), ' ' | '\n' | '\r' | '\t' | '\u{a0}') { self.i += 1 } }
    fn eat(&mut self, c: char) -> bool { self.ws(); if self.peek() == c { self.i += 1; true } else { false } }
    fn binop(&mut self) -> Option<Op> {
        self.ws();
        let (o, n) = match (self.peek(), self.at(1)) {
            ('<', '=') => (Op::Le, 2), ('>', '=') => (Op::Ge, 2), ('<', '>') => (Op::Ne, 2), ('<', _) => (Op::Lt, 1), ('>', _) => (Op::Gt, 1), ('=', _) => (Op::Eq, 1),
            ('+', _) => (Op::Add, 1), ('-', _) => (Op::Sub, 1), ('*', _) => (Op::Mul, 1), ('/', _) => (Op::Div, 1), ('^', _) => (Op::Pow, 1), ('&', _) => (Op::Cat, 1), _ => return None };
        self.i += n; Some(o)
    }
    fn expr(&mut self, min: u8) -> P<Expr> {
        self.depth += 1;
        if self.depth > 200 { return Err("The formula is nested too deeply.".into()); }
        let mut l = self.unary()?;
        loop {
            let save = self.i;
            let Some(op) = self.binop() else { break };
            if op.prec() <= min { self.i = save; break; }
            let r = self.expr(op.prec())?;
            l = Expr::Bin(op, Box::new(l), Box::new(r));
        }
        self.depth -= 1;
        Ok(l)
    }
    fn unary(&mut self) -> P<Expr> {
        self.ws();
        match self.peek() {
            '-' => { self.i += 1; Ok(Expr::Neg(Box::new(self.unary()?))) }
            '+' => { self.i += 1; Ok(Expr::Plus(Box::new(self.unary()?))) }
            '@' => { self.i += 1; Ok(Expr::At(Box::new(self.unary()?))) }
            _ => {
                let mut e = self.inter()?;
                while self.eat('%') { e = Expr::Pct(Box::new(e)) }
                Ok(e)
            }
        }
    }
    fn inter(&mut self) -> P<Expr> {
        let mut l = self.range()?;
        loop {
            let save = self.i;
            if self.peek() != ' ' { break; }
            self.ws();
            let c = self.peek();
            if !(c.is_alphabetic() || c == '$' || c == '\'' || c == '_') || !matches!(l, Expr::Ref(_) | Expr::Name(_) | Expr::Func(..) | Expr::Inter(..) | Expr::Range(..) | Expr::Paren(_)) { self.i = save; break; }
            l = Expr::Inter(Box::new(l), Box::new(self.range()?));
        }
        Ok(l)
    }
    fn range(&mut self) -> P<Expr> {
        let mut l = self.primary()?;
        loop {
            if self.peek() == ':' { self.i += 1; let r = self.primary()?; l = Expr::Range(Box::new(l), Box::new(r)); }
            else if self.peek() == '#' && matches!(l, Expr::Ref(_)) { self.i += 1; l = Expr::Hash(Box::new(l)); }
            else if self.peek() == '(' { self.i += 1; let a = self.args()?; l = Expr::Call(Box::new(l), a); }
            else { return Ok(l); }
        }
    }
    fn args(&mut self) -> P<Vec<Expr>> {
        let mut v = Vec::new();
        if self.eat(')') { return Ok(v); }
        loop {
            self.ws();
            if matches!(self.peek(), ',' | ')') { v.push(Expr::Missing) } else { v.push(self.expr(0)?) }
            if self.eat(',') { continue; }
            if self.eat(')') { return Ok(v); }
            return Err("A closing bracket is missing.".into());
        }
    }
    fn primary(&mut self) -> P<Expr> {
        self.ws();
        let c = self.peek();
        match c {
            '\0' => Err("The formula ends too early.".into()),
            '(' => {
                self.i += 1;
                let mut v = vec![self.expr(0)?];
                while self.eat(',') { v.push(self.expr(0)?) }
                if !self.eat(')') { return Err("A closing bracket is missing.".into()); }
                Ok(if v.len() == 1 { Expr::Paren(Box::new(v.pop().unwrap())) } else { Expr::Union(v) })
            }
            '"' => { let s = self.quoted('"')?; Ok(Expr::Lit(Val::from(s))) }
            // A table's column named from inside the table, as in [@Amount].
            '[' => { let b = self.brackets()?; Ok(Expr::Name(Arc::from(b))) }
            '{' => self.array(),
            '#' => {
                for (e, t) in ERRS { let n = t.len(); if self.i + n <= self.s.len() && self.s[self.i..self.i + n].iter().collect::<String>().eq_ignore_ascii_case(t) { self.i += n; return Ok(if e == E::Ref { Expr::RefErr } else { Expr::Lit(Val::Err(e)) }); } }
                Err("There is something unexpected at \"#\".".into())
            }
            '\'' => {
                let n = self.quoted('\'')?;
                if self.peek() != '!' { return Err("A sheet name must be followed by \"!\".".into()); }
                self.i += 1; self.on_sheet(&n)
            }
            _ if c.is_ascii_digit() || c == '.' => {
                if let Some(e) = self.try_ref(None) { return Ok(e); }
                self.number().map(|x| Expr::Lit(Val::Num(x)))
            }
            _ if c.is_alphabetic() || matches!(c, '$' | '_' | '\\') => {
                if let Some(e) = self.try_ref(None) { return Ok(e); }
                let st = self.i;
                while word(self.peek()) { self.i += 1 }
                let w: String = self.s[st..self.i].iter().collect();
                if w.is_empty() { return Err(format!("There is something unexpected at \"{c}\".")); }
                // Part of a table, as in Sales[Amount].
                if self.peek() == '[' { let b = self.brackets()?; return Ok(Expr::Name(Arc::from(format!("{w}{b}")))); }
                if self.peek() == '!' { self.i += 1; return self.on_sheet(&w); }
                if self.peek() == '(' {
                    let up = w.to_uppercase();
                    let up = up.strip_prefix("_XLFN.").unwrap_or(&up); let up = up.strip_prefix("_XLWS.").unwrap_or(up);
                    if let Some(id) = funcs::find(up) { self.i += 1; let a = self.args()?; return check(id, a); }
                    self.i += 1; let a = self.args()?;
                    return Ok(Expr::Call(Box::new(Expr::Name(Arc::from(if up.starts_with("_XLPM.") { &w[6..] } else { &w[..] }))), a));
                }
                match w.to_uppercase().as_str() { "TRUE" => Ok(Expr::Lit(Val::Bool(true))), "FALSE" => Ok(Expr::Lit(Val::Bool(false))),
                    u => Ok(Expr::Name(Arc::from(if u.starts_with("_XLPM.") { &w[6..] } else { &w[..] }))) }
            }
            _ => Err(format!("There is something unexpected at \"{c}\".")),
        }
    }
    fn on_sheet(&mut self, n: &str) -> P<Expr> {
        let Some(id) = (self.sheets)(n) else { return Err(format!("There is no sheet called \"{n}\".")) };
        if self.peek() == '#' { return self.primary(); }
        self.try_ref(Some(id)).ok_or_else(|| "A cell reference must follow the sheet name.".into())
    }
    /// From a [ to the ] that closes it, with whatever is between. Inside, ' makes the next mark part of a name.
    fn brackets(&mut self) -> P<String> {
        let st = self.i; let mut deep = 0;
        loop { match self.peek() { '\0' => { return Err("A closing square bracket is missing.".into()) } '\'' => self.i += 1, '[' => deep += 1, ']' => { deep -= 1; if deep == 0 { self.i += 1; break; } } _ => {} } self.i += 1 }
        Ok(self.s[st..self.i].iter().collect())
    }
    fn quoted(&mut self, q: char) -> P<String> {
        self.i += 1;
        let mut s = String::new();
        loop {
            match self.peek() {
                '\0' if self.i >= self.s.len() => return Err("A closing quote is missing.".into()),
                c if c == q => { if self.at(1) == q { s.push(q); self.i += 2 } else { self.i += 1; return Ok(s); } }
                c => { s.push(c); self.i += 1 }
            }
        }
    }
    fn number(&mut self) -> P<f64> {
        let st = self.i;
        while self.peek().is_ascii_digit() { self.i += 1 }
        if self.peek() == '.' { self.i += 1; while self.peek().is_ascii_digit() { self.i += 1 } }
        if matches!(self.peek(), 'e' | 'E') && (self.at(1).is_ascii_digit() || (matches!(self.at(1), '+' | '-') && self.at(2).is_ascii_digit())) { self.i += 2; while self.peek().is_ascii_digit() { self.i += 1 } }
        let t: String = self.s[st..self.i].iter().collect();
        t.parse().map_err(|_| format!("\"{t}\" is not a number."))
    }
    fn array(&mut self) -> P<Expr> {
        self.i += 1;
        let (mut v, mut rows, mut cols, mut n) = (Vec::new(), 1, 0, 0);
        loop {
            self.ws();
            let neg = self.peek() == '-'; if neg || self.peek() == '+' { self.i += 1 }
            let x = match self.primary()? { Expr::Lit(Val::Num(x)) => Val::Num(if neg { -x } else { x }), Expr::Lit(x) if !neg => x, Expr::RefErr => Val::Err(E::Ref), _ => return Err("A list in { } can hold only plain values.".into()) };
            v.push(x); n += 1;
            if self.eat(',') { continue; }
            if cols == 0 { cols = n } else if cols != n { return Err("Every row in { } needs the same number of values.".into()); }
            n = 0;
            if self.eat(';') { rows += 1; continue; }
            if self.eat('}') { return Ok(Expr::Lit(Arr::new(rows, cols, v))); }
            return Err("A closing } is missing.".into());
        }
    }
    /// One corner: `$A$1`, `A`, or `1`.
    fn corner(&mut self) -> (Option<Ax>, Option<Ax>) {
        let st = self.i;
        let mut ab = self.peek() == '$'; if ab { self.i += 1 }
        let cs = self.i;
        while self.peek().is_ascii_alphabetic() { self.i += 1 }
        let mut col = None;
        if self.i > cs {
            match col_index(&self.s[cs..self.i].iter().collect::<String>()) {
                Some(c) => col = Some(if ab { Ax { abs: true, v: c as i32 } } else { Ax { abs: false, v: c as i32 - self.col as i32 } }),
                None => { self.i = st; return (None, None); }
            }
            ab = self.peek() == '$'; if ab { self.i += 1 }
        }
        let rs = self.i;
        while self.peek().is_ascii_digit() { self.i += 1 }
        let mut row = None;
        if self.i > rs {
            match self.s[rs..self.i].iter().collect::<String>().parse::<u32>() {
                Ok(r) if r >= 1 && r <= MAX_ROW => row = Some(if ab { Ax { abs: true, v: r as i32 - 1 } } else { Ax { abs: false, v: r as i32 - 1 - self.row as i32 } }),
                _ => { self.i = st; return (None, None); }
            }
        } else if ab && col.is_some() { self.i = st; return (None, None); }
        (row, col)
    }
    fn try_ref(&mut self, sheet: Option<u32>) -> Option<Expr> {
        let st = self.i;
        let (r, c) = self.corner();
        let done = |p: &Self| !(word(p.peek()) || p.peek() == '(' || p.peek() == '!' || p.peek() == '[');
        if r.is_none() && c.is_none() { self.i = st; return None; }
        let mid = self.i;
        if self.peek() == ':' {
            self.i += 1;
            let (r2, c2) = self.corner();
            if done(self) {
                let edge = |v: i32| Ax { abs: true, v };
                match (r, c, r2, c2) {
                    (Some(r0), Some(c0), Some(r1), Some(c1)) => return Some(Expr::Ref(self.order(RefE { sheet, r0, c0, r1, c1, area: true }))),
                    (None, Some(c0), None, Some(c1)) => return Some(Expr::Ref(self.order(RefE { sheet, r0: edge(0), c0, r1: edge(MAX_ROW as i32 - 1), c1, area: true }))),
                    (Some(r0), None, Some(r1), None) => return Some(Expr::Ref(self.order(RefE { sheet, r0, c0: edge(0), r1, c1: edge(MAX_COL as i32 - 1), area: true }))),
                    _ => {}
                }
            }
            self.i = mid;
        }
        if let (Some(r0), Some(c0)) = (r, c) { if done(self) { return Some(Expr::Ref(RefE { sheet, r0, c0, r1: r0, c1: c0, area: false })); } }
        self.i = st; None
    }
    fn order(&self, mut e: RefE) -> RefE {
        if e.r0.at(self.row) > e.r1.at(self.row) { std::mem::swap(&mut e.r0, &mut e.r1) }
        if e.c0.at(self.col) > e.c1.at(self.col) { std::mem::swap(&mut e.c0, &mut e.c1) }
        e
    }
}
fn check(id: FnId, a: Vec<Expr>) -> P<Expr> {
    let f = funcs::get(id);
    if a.len() < f.min { return Err(format!("{} needs more arguments: {}", f.name, f.sig)); }
    if a.len() > f.max { return Err(format!("{} has too many arguments: {}", f.name, f.sig)); }
    Ok(Expr::Func(id, a))
}

/// Old workbooks take one cell from a range where one value is expected. Marks those places with `@`.
pub fn implicit(e: Expr, array: bool) -> Expr {
    let one = |e: Expr| match e { Expr::Ref(r) if r.area && !array => Expr::At(Box::new(Expr::Ref(r))), e => implicit(e, array) };
    let bx = |e: Box<Expr>| Box::new(one(*e));
    match e {
        Expr::Bin(o, a, b) => Expr::Bin(o, bx(a), bx(b)),
        Expr::Neg(a) => Expr::Neg(bx(a)), Expr::Pct(a) => Expr::Pct(bx(a)), Expr::Plus(a) => Expr::Plus(bx(a)),
        Expr::Paren(a) => Expr::Paren(Box::new(implicit(*a, array))),
        Expr::Func(id, v) => {
            let f = funcs::get(id);
            let arr = array || matches!(f.name, "SUMPRODUCT" | "LOOKUP" | "MMULT" | "INDEX" | "AGGREGATE") || f.new;
            Expr::Func(id, v.into_iter().enumerate().map(|(i, x)| if arr || f.lift >> i.min(31) & 1 == 0 { implicit(x, arr) } else { match x { Expr::Ref(r) if r.area => Expr::At(Box::new(Expr::Ref(r))), x => implicit(x, false) } }).collect())
        }
        e => e,
    }
}

// ---------------------------------------------------------------- printing
#[derive(Clone, Copy, PartialEq)]
pub enum Style { Screen, File, Key }
pub struct Printer<'a> { pub row: u32, pub col: u32, pub names: &'a dyn Fn(u32) -> String, pub style: Style }
pub fn quote_sheet(n: &str) -> String {
    let plain = n.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.') && !n.starts_with(|c: char| c.is_ascii_digit()) && parse_a1(n).is_none() && !n.eq_ignore_ascii_case("r") && !n.eq_ignore_ascii_case("c");
    if plain { n.to_string() } else { format!("'{}'", n.replace('\'', "''")) }
}
/// Excel's files mark the names that LET and LAMBDA introduce with `_xlpm.`.
fn mark_locals(e: &mut Expr, on: &mut Vec<String>) {
    let deep = on.len();
    match e {
        Expr::Name(n) => if on.iter().any(|x| x.eq_ignore_ascii_case(n)) { *n = Arc::from(format!("_xlpm.{n}")) },
        Expr::Func(id, v) => {
            let k = funcs::get(*id).name; let last = v.len().saturating_sub(1);
            for (i, x) in v.iter_mut().enumerate() {
                let new = i < last && (k == "LAMBDA" || k == "LET" && i % 2 == 0);
                if let (true, Expr::Name(n)) = (new, &mut *x) { on.push(n.to_string()); *n = Arc::from(format!("_xlpm.{n}")) } else { mark_locals(x, on) }
            }
        }
        Expr::Bin(_, a, b) | Expr::Inter(a, b) | Expr::Range(a, b) => { mark_locals(a, on); mark_locals(b, on) }
        Expr::Neg(a) | Expr::Plus(a) | Expr::Pct(a) | Expr::At(a) | Expr::Hash(a) | Expr::Paren(a) => mark_locals(a, on),
        Expr::Union(v) => v.iter_mut().for_each(|x| mark_locals(x, on)),
        Expr::Call(a, v) => { mark_locals(a, on); v.iter_mut().for_each(|x| mark_locals(x, on)) }
        _ => {}
    }
    on.truncate(deep)
}
impl<'a> Printer<'a> {
    pub fn print(&self, e: &Expr) -> String {
        let mut s = String::new();
        if self.style == Style::File { let mut e = e.clone(); mark_locals(&mut e, &mut vec![]); self.go(&e, &mut s) } else { self.go(e, &mut s) }
        s
    }
    fn list(&self, v: &[Expr], o: &mut String) { for (i, x) in v.iter().enumerate() { if i > 0 { o.push(',') } self.go(x, o) } }
    fn ax(&self, a: Ax, col: bool, o: &mut String) {
        if self.style == Style::Key { let _ = write!(o, "{}{}{}", if col { 'C' } else { 'R' }, if a.abs { '$' } else { '~' }, a.v); return; }
        if a.abs { o.push('$') }
        let v = a.at(if col { self.col } else { self.row }).rem_euclid(if col { MAX_COL } else { MAX_ROW } as i64) as u32;
        if col { o.push_str(&col_name(v)) } else { let _ = write!(o, "{}", v + 1); }
    }
    fn go(&self, e: &Expr, o: &mut String) {
        match e {
            Expr::Lit(v) => self.lit(v, o),
            Expr::Missing => {}
            Expr::RefErr => o.push_str("#REF!"),
            Expr::Ref(r) => {
                if let Some(s) = r.sheet { if self.style == Style::Key { let _ = write!(o, "{s}!"); } else { o.push_str(&quote_sheet(&(self.names)(s))); o.push('!') } }
                let key = self.style == Style::Key;
                if r.full_rows() && !key { self.ax(r.c0, true, o); o.push(':'); self.ax(r.c1, true, o) }
                else if r.full_cols() && !key { self.ax(r.r0, false, o); o.push(':'); self.ax(r.r1, false, o) }
                else { self.ax(r.c0, true, o); self.ax(r.r0, false, o); if r.area { o.push(':'); self.ax(r.c1, true, o); self.ax(r.r1, false, o) } }
            }
            Expr::Name(n) => if self.style == Style::File && n.contains("[@") { o.push_str(&table_file_form(n)) } else { o.push_str(n) },
            Expr::Bin(op, a, b) => { self.go(a, o); o.push_str(op.text()); self.go(b, o) }
            Expr::Neg(a) => { o.push('-'); self.go(a, o) }
            Expr::Plus(a) => { o.push('+'); self.go(a, o) }
            Expr::Pct(a) => { self.go(a, o); o.push('%') }
            Expr::At(a) => { if self.style != Style::File { o.push('@') } self.go(a, o) }
            Expr::Hash(a) => if self.style == Style::File { o.push_str("_xlfn.ANCHORARRAY("); self.go(a, o); o.push(')') } else { self.go(a, o); o.push('#') },
            Expr::Paren(a) => { o.push('('); self.go(a, o); o.push(')') }
            Expr::Func(id, v) => {
                let f = funcs::get(*id);
                if self.style == Style::File && f.new { o.push_str("_xlfn."); if matches!(f.name, "FILTER" | "SORT") { o.push_str("_xlws.") } }
                o.push_str(f.name); o.push('('); self.list(v, o); o.push(')')
            }
            Expr::Call(f, v) => { self.go(f, o); o.push('('); self.list(v, o); o.push(')') }
            Expr::Union(v) => { o.push('('); self.list(v, o); o.push(')') }
            Expr::Inter(a, b) => { self.go(a, o); o.push(' '); self.go(b, o) }
            Expr::Range(a, b) => { self.go(a, o); o.push(':'); self.go(b, o) }
            Expr::Raw(t) => o.push_str(t),
        }
    }
    fn lit(&self, v: &Val, o: &mut String) {
        match v {
            Val::Num(x) => { if self.style == Style::Screen { o.push_str(&crate::numfmt::general(*x)) } else if self.style == Style::File && x.fract() == 0.0 && x.abs() < 1e15 { let _ = write!(o, "{x}"); } else { let _ = write!(o, "{x:?}"); } }
            Val::Str(s) => { let _ = write!(o, "\"{}\"", s.replace('"', "\"\"")); }
            Val::Bool(b) => o.push_str(if *b { "TRUE" } else { "FALSE" }),
            Val::Err(e) => o.push_str(e.text()),
            Val::Arr(a) => { o.push('{'); for r in 0..a.rows { if r > 0 { o.push(';') } for c in 0..a.cols { if c > 0 { o.push(',') } self.lit(a.at(r, c), o) } } o.push('}') }
            _ => {}
        }
    }
}
