//! What a cell or an expression can hold.
use crate::ast::Expr;
use std::sync::Arc;

pub const MAX_ROW: u32 = 1_048_576;
pub const MAX_COL: u32 = 16_384;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u8)]
pub enum E { Null = 1, Div0, Value, Ref, Name, Num, NA, Spill, Calc, Circ }
pub const ERRS: [(E, &str); 10] = [
    (E::Null, "#NULL!"), (E::Div0, "#DIV/0!"), (E::Value, "#VALUE!"), (E::Ref, "#REF!"), (E::Name, "#NAME?"),
    (E::Num, "#NUM!"), (E::NA, "#N/A"), (E::Spill, "#SPILL!"), (E::Calc, "#CALC!"), (E::Circ, "#CIRC!"),
];
impl E {
    pub fn text(self) -> &'static str { ERRS[self as usize - 1].1 }
    pub fn from_code(c: u8) -> E { ERRS[(c as usize).clamp(1, 10) - 1].0 }
    pub fn parse(s: &str) -> Option<E> { ERRS.iter().find(|e| e.1.eq_ignore_ascii_case(s)).map(|e| e.0) }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Rect { pub s: u32, pub r0: u32, pub c0: u32, pub r1: u32, pub c1: u32 }
impl Rect {
    pub fn cell(s: u32, r: u32, c: u32) -> Rect { Rect { s, r0: r, c0: c, r1: r, c1: c } }
    pub fn new(s: u32, r0: u32, c0: u32, r1: u32, c1: u32) -> Rect { Rect { s, r0: r0.min(r1), c0: c0.min(c1), r1: r0.max(r1), c1: c0.max(c1) } }
    pub fn rows(&self) -> usize { (self.r1 - self.r0 + 1) as usize }
    pub fn cols(&self) -> usize { (self.c1 - self.c0 + 1) as usize }
    pub fn is_cell(&self) -> bool { self.r0 == self.r1 && self.c0 == self.c1 }
    pub fn has(&self, s: u32, r: u32, c: u32) -> bool { s == self.s && r >= self.r0 && r <= self.r1 && c >= self.c0 && c <= self.c1 }
    /// What is left of this area once `o` is taken out of it: up to four pieces.
    pub fn minus(&self, o: &Rect) -> Vec<Rect> {
        let Some(m) = self.meet(o) else { return vec![*self] }; let mut v = vec![];
        if m.r0 > self.r0 { v.push(Rect { r1: m.r0 - 1, ..*self }) } if m.r1 < self.r1 { v.push(Rect { r0: m.r1 + 1, ..*self }) }
        if m.c0 > self.c0 { v.push(Rect { r0: m.r0, r1: m.r1, c1: m.c0 - 1, ..*self }) } if m.c1 < self.c1 { v.push(Rect { r0: m.r0, r1: m.r1, c0: m.c1 + 1, ..*self }) } v
    }
    pub fn meet(&self, o: &Rect) -> Option<Rect> {
        if self.s != o.s { return None; }
        let (r0, c0, r1, c1) = (self.r0.max(o.r0), self.c0.max(o.c0), self.r1.min(o.r1), self.c1.min(o.c1));
        (r0 <= r1 && c0 <= c1).then_some(Rect { s: self.s, r0, c0, r1, c1 })
    }
    pub fn hull(&self, o: &Rect) -> Rect { Rect { s: self.s, r0: self.r0.min(o.r0), c0: self.c0.min(o.c0), r1: self.r1.max(o.r1), c1: self.c1.max(o.c1) } }
}

#[derive(Debug)]
pub struct Arr { pub rows: usize, pub cols: usize, pub v: Vec<Val> }
impl Arr {
    pub fn new(rows: usize, cols: usize, v: Vec<Val>) -> Val {
        debug_assert_eq!(rows * cols, v.len());
        if v.is_empty() { return Val::Err(E::Calc); }
        Val::Arr(Arc::new(Arr { rows, cols, v }))
    }
    pub fn at(&self, r: usize, c: usize) -> &Val { &self.v[r * self.cols + c] }
}
#[derive(Debug)]
pub struct Lambda { pub params: Vec<Arc<str>>, pub body: Expr, pub env: Vec<(Arc<str>, Val)> }

#[derive(Clone, Debug)]
pub enum Val { Empty, Num(f64), Bool(bool), Str(Arc<str>), Err(E), Arr(Arc<Arr>), Ref(Rect), Multi(Arc<Vec<Rect>>), Lambda(Arc<Lambda>) }
pub type R = Result<Val, E>;

impl Val {
    pub fn str(s: impl AsRef<str>) -> Val { Val::Str(Arc::from(s.as_ref())) }
    pub fn from_r(r: R) -> Val { match r { Ok(v) => v, Err(e) => Val::Err(e) } }
    pub fn is_err(&self) -> bool { matches!(self, Val::Err(_)) }
}
impl From<f64> for Val { fn from(x: f64) -> Val { if x.is_finite() { Val::Num(x) } else { Val::Err(E::Num) } } }
impl From<bool> for Val { fn from(x: bool) -> Val { Val::Bool(x) } }
impl From<String> for Val { fn from(x: String) -> Val { Val::Str(Arc::from(x)) } }
impl From<&str> for Val { fn from(x: &str) -> Val { Val::Str(Arc::from(x)) } }

pub fn col_name(mut c: u32) -> String {
    let mut s = Vec::new();
    loop { s.push(b'A' + (c % 26) as u8); if c < 26 { break; } c = c / 26 - 1; }
    s.reverse(); String::from_utf8(s).unwrap()
}
pub fn col_index(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 3 { return None; }
    let mut n = 0u32;
    for b in s.bytes() { if !b.is_ascii_alphabetic() { return None; } n = n * 26 + (b.to_ascii_uppercase() - b'A') as u32 + 1; }
    (n <= MAX_COL).then_some(n - 1)
}
/// "B7" to (row, column), both from zero.
pub fn parse_a1(s: &str) -> Option<(u32, u32)> {
    let s = s.trim();
    let i = s.find(|c: char| c.is_ascii_digit())?;
    let r: u32 = s[i..].parse().ok()?;
    (r >= 1 && r <= MAX_ROW).then_some((r - 1, col_index(&s[..i])?))
}
pub fn a1(r: u32, c: u32) -> String { format!("{}{}", col_name(c), r + 1) }
