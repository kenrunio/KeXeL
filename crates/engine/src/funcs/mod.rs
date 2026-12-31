//! Every worksheet function: its name, arguments, one-line help and code.
use crate::ast::Expr;
use crate::eval::{Env, Ev};
use crate::value::*;
use std::collections::HashMap;
use std::sync::OnceLock;

pub mod cond;
pub mod dist;
pub mod eng;
pub mod fin;
pub mod logic;
pub mod lookup;
pub mod math;
pub mod stat;
pub mod textfn;
pub mod query;

pub type FnId = u16;
pub type Eager = fn(&Ev, &[Val]) -> R;
pub type Lazy = fn(&Ev, &[Expr], &Env) -> R;
#[derive(Clone, Copy)]
pub enum Kind { Eager(Eager), Lazy(Lazy) }
pub struct Def {
    pub name: &'static str, pub sig: &'static str, pub min: usize, pub max: usize,
    /// Bit i is set when argument i expects a single value; a range there gives one answer per cell.
    pub lift: u32,
    pub kind: Kind, pub cat: &'static str, pub desc: &'static str,
    /// Newer than Excel 2007, so files need a prefix on the name.
    pub new: bool, pub volatile: bool,
    /// Reads cells that the formula's text does not name.
    pub dynamic: bool,
}
pub const ALL: u32 = u32::MAX;
const VOLATILE: &[&str] = &["NOW", "TODAY", "RAND", "RANDBETWEEN", "RANDARRAY", "OFFSET", "INDIRECT"];
const NEW: &[&str] = &[
    "ARRAYTOTEXT", "VALUETOTEXT", "PERCENTOF", "ISO.CEILING", "IMSEC", "IMCSC", "IMCOT", "IMSINH", "IMCOSH", "IMSECH", "IMCSCH",
    "IFNA", "IFS", "SWITCH", "XOR", "MAXIFS", "MINIFS", "CONCAT", "TEXTJOIN", "TEXTBEFORE", "TEXTAFTER", "TEXTSPLIT", "REGEXTEST", "STOCKHISTORY", "REGEXEXTRACT", "REGEXREPLACE", "XLOOKUP", "XMATCH", "UNIQUE", "SORT", "SORTBY", "FILTER",
    "SEQUENCE", "RANDARRAY", "TAKE", "DROP", "VSTACK", "HSTACK", "TOCOL", "TOROW", "CHOOSECOLS", "CHOOSEROWS", "EXPAND", "WRAPROWS", "WRAPCOLS", "LET", "LAMBDA", "MAP", "REDUCE", "SCAN", "BYROW", "BYCOL", "MAKEARRAY", "ISOMITTED",
    "CEILING.MATH", "FLOOR.MATH", "CEILING.PRECISE", "FLOOR.PRECISE", "COMBINA", "ARABIC", "BASE", "DECIMAL", "SEC", "CSC", "COT", "SECH", "CSCH", "COTH", "ACOT", "ACOTH", "MUNIT",
    "BITAND", "BITOR", "BITXOR", "BITLSHIFT", "BITRSHIFT", "UNICHAR", "UNICODE", "NUMBERVALUE", "ENCODEURL", "DAYS", "ISOWEEKNUM", "RRI", "PDURATION", "ISFORMULA", "FORMULATEXT", "SHEET", "SHEETS",
    "GAMMA", "GAUSS", "PHI", "SKEW.P", "PERMUTATIONA", "BINOM.DIST.RANGE", "FORECAST.LINEAR", "STDEV.S", "STDEV.P", "VAR.S", "VAR.P", "MODE.SNGL", "MODE.MULT", "PERCENTILE.INC", "PERCENTILE.EXC", "QUARTILE.INC", "QUARTILE.EXC",
    "PERCENTRANK.INC", "PERCENTRANK.EXC", "RANK.EQ", "RANK.AVG", "COVARIANCE.P", "COVARIANCE.S", "NORM.DIST", "NORM.INV", "NORM.S.DIST", "NORM.S.INV", "BETA.DIST", "BETA.INV", "GAMMA.DIST", "GAMMA.INV", "GAMMALN.PRECISE",
    "CHISQ.DIST", "CHISQ.DIST.RT", "CHISQ.INV", "CHISQ.INV.RT", "CHISQ.TEST", "T.DIST", "T.DIST.RT", "T.DIST.2T", "T.INV", "T.INV.2T", "T.TEST", "F.DIST", "F.DIST.RT", "F.INV", "F.INV.RT", "F.TEST", "Z.TEST",
    "BINOM.DIST", "BINOM.INV", "NEGBINOM.DIST", "HYPGEOM.DIST", "POISSON.DIST", "EXPON.DIST", "WEIBULL.DIST", "LOGNORM.DIST", "LOGNORM.INV", "CONFIDENCE.NORM", "CONFIDENCE.T", "AGGREGATE", "ERF.PRECISE", "ERFC.PRECISE",
];

/// `sig` reads like "ROUND(number,digits)"; square brackets mark what may be left out, "..." what may repeat.
fn def(cat: &'static str, sig: &'static str, lift: u32, kind: Kind, desc: &'static str) -> Def {
    let (name, rest) = sig.split_once('(').unwrap();
    let inner = rest.trim_end_matches(')');
    let parts: Vec<&str> = if inner.is_empty() { vec![] } else { inner.split(',').collect() };
    let many = inner.ends_with("...");
    let min = parts.iter().filter(|p| !p.starts_with('[') && **p != "...").count();
    Def { name, sig, min, max: if many { 255 } else { parts.len() }, lift, kind, cat, desc, new: NEW.contains(&name), volatile: VOLATILE.contains(&name), dynamic: matches!(name, "OFFSET" | "INDIRECT") }
}
pub(crate) struct Reg { pub cat: &'static str, pub v: Vec<Def> }
impl Reg {
    pub fn e(&mut self, sig: &'static str, lift: u32, f: Eager, desc: &'static str) { self.v.push(def(self.cat, sig, lift, Kind::Eager(f), desc)) }
    pub fn z(&mut self, sig: &'static str, f: Lazy, desc: &'static str) { self.v.push(def(self.cat, sig, 0, Kind::Lazy(f), desc)) }
}
fn table() -> &'static (Vec<Def>, HashMap<&'static str, FnId>) {
    static T: OnceLock<(Vec<Def>, HashMap<&'static str, FnId>)> = OnceLock::new();
    T.get_or_init(|| {
        let mut r = Reg { cat: "", v: vec![] };
        for (cat, add) in [("Math", math::add as fn(&mut Reg)), ("Math", cond::add), ("Statistical", stat::add), ("Statistical", dist::add), ("Financial", fin::add), ("Logical", logic::add), ("Information", logic::info),
            ("Lookup and reference", lookup::add), ("Text", textfn::add), ("Date and time", textfn::dates), ("Database", cond::database), ("Engineering", eng::add), ("Web", crate::web::register), ("", crate::ai::register)] { r.cat = cat; add(&mut r) }
        // Excel's byte-counting text functions are the same as the plain ones outside the far-eastern languages.
        for (sig, of) in [("LENB(text)", "LEN"), ("LEFTB(text,[num_bytes])", "LEFT"), ("RIGHTB(text,[num_bytes])", "RIGHT"), ("MIDB(text,start_num,num_bytes)", "MID"), ("FINDB(find_text,within_text,[start_num])", "FIND"), ("SEARCHB(find_text,within_text,[start_num])", "SEARCH"), ("REPLACEB(old_text,start_num,num_bytes,new_text)", "REPLACE"), ("ISO.CEILING(number,[significance])", "CEILING.PRECISE")] {
            if let Some((cat, lift, kind, desc)) = r.v.iter().find(|d| d.name == of).map(|d| (d.cat, d.lift, d.kind, d.desc)) { r.v.push(def(cat, sig, lift, kind, desc)) } }
        let m = r.v.iter().enumerate().map(|(i, d)| (d.name, i as FnId)).collect();
        (r.v, m)
    })
}
pub fn find(name: &str) -> Option<FnId> { table().1.get(name).copied() }
pub fn get(id: FnId) -> &'static Def { &table().0[id as usize] }
pub fn list() -> &'static [Def] { &table().0 }
