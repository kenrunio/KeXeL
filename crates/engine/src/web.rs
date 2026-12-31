//! Data from the web: IMPORTDATA, IMPORTHTML and IMPORTXML as in Google Sheets, and share prices with
//! GOOGLEFINANCE and Excel's STOCKHISTORY, taken from Yahoo Finance.
//!
//! Calculating never waits for the network. A function asks for its address and shows what the cell
//! showed before (or "Loading…"). The program fetches the address in the background, puts the page in
//! [`Web::got`], and recalculates the cells that use these functions.
use crate::ast::Expr;
use crate::book::Book;
use crate::eval::{num, text, Ev};
use crate::funcs::{self, Reg};
use crate::value::*;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

/// Pages fetched, and addresses asked for that have not been fetched yet.
#[derive(Default)]
pub struct Web { pub got: HashMap<String, Got>, pub want: Mutex<BTreeSet<String>> }
#[derive(Clone, Debug)]
pub struct Got { /** The page, or why it could not be had. */ pub body: Result<Arc<str>, String>, /** Seconds since 1970. */ pub at: u64 }
impl Clone for Web { fn clone(&self) -> Self { Web { got: self.got.clone(), want: Mutex::new(self.want.lock().unwrap().clone()) } } }

pub const NAMES: &[&str] = &["IMPORTDATA", "IMPORTHTML", "IMPORTXML", "GOOGLEFINANCE", "STOCKHISTORY"];
/// The most cells one of these functions returns.
const MOST: usize = 200_000;

pub(crate) fn register(r: &mut Reg) {
    r.e("IMPORTDATA(url)", 0, |ev, a| page(ev, &address(&a[0])?, |b| Ok(table(&csv(b)))), "A CSV or tab-separated file on the web, as cells (as in Google Sheets).");
    r.e("IMPORTHTML(url,query,[index])", 0, |ev, a| {
        let (u, q) = (address(&a[0])?, text(&a[1])?.to_lowercase()); let i = match a.get(2) { Some(v) => num(v)?.trunc() as usize, None => 1 }; if i < 1 || !matches!(q.as_str(), "table" | "list") { return Err(E::Value); }
        page(ev, &u, |b| { let d = Dom::parse(b); let rows = if q == "table" { d.table(i) } else { d.list(i) }; rows.map(|r| table(&r)).ok_or(E::NA) })
    }, "A table or list on a web page, by its number on the page (as in Google Sheets).");
    r.e("IMPORTXML(url,xpath_query)", 0, |ev, a| { let (u, x) = (address(&a[0])?, text(&a[1])?.to_string()); page(ev, &u, |b| { let v = Dom::parse(b).xpath(&x)?; if v.is_empty() { return Err(E::NA); } Ok(table(&v.into_iter().map(|t| vec![t]).collect::<Vec<_>>())) }) }, "What an XPath picks out of a web page, such as //h1 or //a/@href (as in Google Sheets).");
    r.e("GOOGLEFINANCE(ticker,[attribute],[start_date],[end_date|num_days],[interval])", 0, |ev, a| {
        let t = ticker(&text(&a[0])?)?; let at = match a.get(1) { Some(Val::Empty) | None => "price".to_string(), Some(v) => text(v)?.to_lowercase() };
        if let Some(s) = a.get(2).filter(|v| !matches!(v, Val::Empty)) {
            let start = num(s)?.floor(); let end = match a.get(3) { Some(Val::Empty) | None => start + 1.0, Some(v) => { let n = num(v)?; if n < 30000.0 { start + n } else { n.floor() + 1.0 } } };
            let step = match a.get(4) { Some(Val::Num(n)) if *n == 7.0 => "1wk", Some(Val::Str(s)) if s.eq_ignore_ascii_case("weekly") => "1wk", _ => "1d" };
            let what = match at.as_str() { "price" | "close" => 1, "open" | "priceopen" => 2, "high" => 3, "low" => 4, "volume" => 5, "all" => 9, _ => return Err(E::NA) };
            return page(ev, &history_url(&t, start, end, step), |b| { let h = history(b)?; let cols: Vec<usize> = if what == 9 { vec![0, 2, 3, 4, 1, 5] } else { vec![0, what] }; let names = ["Date", "Close", "Open", "High", "Low", "Volume"];
                let mut o: Vec<Vec<Val>> = vec![cols.iter().map(|c| Val::str(names[*c])).collect()]; for r in &h { o.push(cols.iter().map(|c| r[*c].clone()).collect()) } Ok(table(&o)) });
        }
        page(ev, &quote_url(&t), |b| quote(b, &at))
    }, "A share's price now or on past days, from Yahoo Finance. Attributes: price, priceopen, high, low, volume, closeyest, change, changepct, high52, low52, currency, name, exchange.");
    r.e("STOCKHISTORY(stock,start_date,[end_date],[interval],[headers],[property0],...)", 0, |ev, a| {
        let t = ticker(&text(&a[0])?)?; let start = num(&a[1])?.floor(); let end = match a.get(2) { Some(Val::Empty) | None => start, Some(v) => num(v)?.floor() } + 1.0;
        let step = match a.get(3) { Some(Val::Empty) | None => 0, Some(v) => num(v)? as i64 }; let step = match step { 0 => "1d", 1 => "1wk", 2 => "1mo", _ => return Err(E::Value) };
        let head = match a.get(4) { Some(Val::Empty) | None => 1, Some(v) => num(v)? as i64 }; let mut props: Vec<usize> = vec![]; for v in a.iter().skip(5) { let p = num(v)? as i64; if !(0..=5).contains(&p) { return Err(E::Value); } props.push(p as usize) } if props.is_empty() { props = vec![0, 1] }
        page(ev, &history_url(&t, start, end, step), |b| { let h = history(b)?; let names = ["Date", "Close", "Open", "High", "Low", "Volume"]; let mut o: Vec<Vec<Val>> = vec![];
            if head == 2 { o.push((0..props.len()).map(|i| if i == 0 { Val::str(&t) } else { Val::str("") }).collect()) } if head >= 1 { o.push(props.iter().map(|p| Val::str(names[*p])).collect()) }
            for r in &h { o.push(props.iter().map(|p| r[*p].clone()).collect()) } if h.is_empty() { return Err(E::Calc); } Ok(table(&o)) })
    }, "A share's prices over time: date, close, open, high, low and volume, from Yahoo Finance.");
}

/// Whether a formula uses any of these functions.
pub fn uses(e: &Expr) -> bool { let mut y = false; e.walk(&mut |x| if let Expr::Func(id, _) = x { y |= NAMES.contains(&funcs::get(*id).name) }); y }
/// Every cell of the workbook whose formula uses the web.
pub fn cells(wb: &Book) -> Vec<Rect> {
    let mut o = vec![]; for s in wb.order().to_vec() { let Some(sh) = wb.sheet(s) else { continue }; let (h, w) = sh.used(); for r in 0..h { for c in 0..w { let f = sh.form(r, c); if f != 0 && uses(wb.form(f)) { o.push(Rect::cell(s, r, c)) } } } } o
}

fn address(v: &Val) -> Result<String, E> { let u = text(v)?.trim().to_string(); let l = u.to_lowercase(); if l.starts_with("https://") || l.starts_with("http://") { Ok(u) } else if !u.is_empty() && !u.contains(char::is_whitespace) && !l.contains("://") { Ok(format!("https://{u}")) } else { Err(E::Value) } }
/// The page at `url` worked into a value, or what the cell showed before while it is fetched.
fn page(ev: &Ev, url: &str, f: impl FnOnce(&str) -> R) -> R {
    match ev.wb.web.got.get(url) {
        Some(Got { body: Ok(b), .. }) => f(b),
        Some(Got { body: Err(_), .. }) => Err(E::NA),
        None => { let mut w = ev.wb.web.want.lock().unwrap(); if w.len() < 500 { w.insert(url.to_string()); } drop(w); Ok(match ev.wb.get(ev.s, ev.row, ev.col) { Val::Empty => Val::str("Loading…"), v => v }) }
    }
}
fn cell(t: &str) -> Val { let t = t.trim(); if t.is_empty() { return Val::Empty; } match crate::numfmt::parse_number(t) { Some((n, _)) if !(t.len() > 1 && t.starts_with('0') && !t.starts_with("0.")) => Val::Num(n), _ => match t.to_uppercase().as_str() { "TRUE" => Val::Bool(true), "FALSE" => Val::Bool(false), _ => Val::str(t) } } }
fn table<T: Clone + Into<Val>>(rows: &[Vec<T>]) -> Val {
    let w = rows.iter().map(|r| r.len()).max().unwrap_or(0).max(1); let h = rows.len().min(MOST / w).max(1); let mut v = Vec::with_capacity(h * w);
    for i in 0..h { for j in 0..w { v.push(rows.get(i).and_then(|r| r.get(j)).cloned().map_or(Val::Empty, Into::into)) } } Arr::new(h, w, v)
}
struct Txt(String);
impl From<Txt> for Val { fn from(t: Txt) -> Val { cell(&t.0) } }
impl Clone for Txt { fn clone(&self) -> Self { Txt(self.0.clone()) } }

/// Comma- or tab-separated text, quotes understood.
fn csv(b: &str) -> Vec<Vec<Txt>> {
    let tab = b.lines().next().map_or(false, |l| l.matches('\t').count() > l.matches(',').count()); let d = if tab { '\t' } else { ',' };
    let mut rows = vec![]; let mut row = vec![]; let mut f = String::new(); let mut q = false; let mut it = b.chars().peekable();
    while let Some(c) = it.next() {
        if q { if c == '"' { if it.peek() == Some(&'"') { f.push('"'); it.next(); } else { q = false } } else { f.push(c) } }
        else if c == '"' && f.is_empty() { q = true } else if c == d { row.push(Txt(std::mem::take(&mut f))) } else if c == '\n' { row.push(Txt(std::mem::take(&mut f))); rows.push(std::mem::take(&mut row)); if rows.len() >= MOST { break } } else if c != '\r' { f.push(c) }
    }
    if !f.is_empty() || !row.is_empty() { row.push(Txt(f)); rows.push(row) } rows
}

// ---- Pages ----------------------------------------------------------------------------------------

struct Node { name: String, attrs: Vec<(String, String)>, kids: Vec<usize>, text: String }
/// A forgiving reading of HTML or XML: enough to find tables, lists and what an XPath names.
struct Dom { n: Vec<Node> }
const VOID: &[&str] = &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];
fn entities(s: &str) -> String {
    if !s.contains('&') { return s.to_string(); } let mut o = String::new(); let mut rest = s;
    while let Some(i) = rest.find('&') { o.push_str(&rest[..i]); rest = &rest[i..]; let Some(j) = rest[..rest.len().min(12)].find(';') else { o.push('&'); rest = &rest[1..]; continue };
        let e = &rest[1..j]; let c = match e { "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'), "quot" => Some('"'), "apos" | "#39" => Some('\''), "nbsp" => Some(' '), "ndash" => Some('–'), "mdash" => Some('—'), "euro" => Some('€'), "pound" => Some('£'), "copy" => Some('©'),
            _ => e.strip_prefix("#x").or(e.strip_prefix("#X")).and_then(|h| u32::from_str_radix(h, 16).ok()).or_else(|| e.strip_prefix('#').and_then(|d| d.parse().ok())).and_then(char::from_u32) };
        match c { Some(c) => { o.push(c); rest = &rest[j + 1..] } None => { o.push('&'); rest = &rest[1..] } } }
    o.push_str(rest); o
}
impl Dom {
    fn parse(b: &str) -> Dom {
        let mut n = vec![Node { name: "#root".into(), attrs: vec![], kids: vec![], text: String::new() }]; let mut st = vec![0usize]; let mut i = 0; let by = b.as_bytes();
        let add = |n: &mut Vec<Node>, st: &[usize], x: Node| { let k = n.len(); n.push(x); let p = *st.last().unwrap(); n[p].kids.push(k); k };
        while i < b.len() {
            if by[i] != b'<' { let j = b[i..].find('<').map_or(b.len(), |k| i + k); let t = entities(&b[i..j]); if !t.trim().is_empty() { add(&mut n, &st, Node { name: "#text".into(), attrs: vec![], kids: vec![], text: t }); } i = j; continue; }
            if b[i..].starts_with("<!--") { i = b[i..].find("-->").map_or(b.len(), |k| i + k + 3); continue; }
            if b[i..].starts_with("<![CDATA[") { let j = b[i..].find("]]>").map_or(b.len(), |k| i + k); add(&mut n, &st, Node { name: "#text".into(), attrs: vec![], kids: vec![], text: b[(i + 9).min(j)..j].to_string() }); i = (j + 3).min(b.len()); continue; }
            if b[i..].starts_with("<!") || b[i..].starts_with("<?") { i = b[i..].find('>').map_or(b.len(), |k| i + k + 1); continue; }
            // A tag. Quotes may hold a '>'.
            let mut j = i + 1; let mut q = 0u8; while j < by.len() { let c = by[j]; if q != 0 { if c == q { q = 0 } } else if c == b'"' || c == b'\'' { q = c } else if c == b'>' { break } j += 1 }
            let inner = &b[i + 1..j.min(b.len())]; i = (j + 1).min(b.len());
            if let Some(close) = inner.strip_prefix('/') { let name = close.trim().to_lowercase(); if let Some(k) = st.iter().rposition(|x| n[*x].name == name) { if k > 0 { st.truncate(k) } } continue; }
            let selfc = inner.ends_with('/'); let inner = inner.trim_end_matches('/'); let name_end = inner.find(|c: char| c.is_whitespace()).unwrap_or(inner.len()); let name = inner[..name_end].to_lowercase(); if name.is_empty() { continue; }
            let mut attrs = vec![]; let a = &inner[name_end..]; let ab = a.as_bytes(); let mut k = 0;
            while k < ab.len() { while k < ab.len() && ab[k].is_ascii_whitespace() { k += 1 } let s = k; while k < ab.len() && !ab[k].is_ascii_whitespace() && ab[k] != b'=' { k += 1 } let key = a[s..k].to_lowercase(); if key.is_empty() { k += 1; continue; }
                while k < ab.len() && ab[k].is_ascii_whitespace() { k += 1 } let mut val = String::new();
                if k < ab.len() && ab[k] == b'=' { k += 1; while k < ab.len() && ab[k].is_ascii_whitespace() { k += 1 } if k < ab.len() && (ab[k] == b'"' || ab[k] == b'\'') { let qc = ab[k]; let s = k + 1; k = s; while k < ab.len() && ab[k] != qc { k += 1 } val = entities(&a[s..k.min(a.len())]); k += 1 } else { let s = k; while k < ab.len() && !ab[k].is_ascii_whitespace() { k += 1 } val = entities(&a[s..k]) } }
                attrs.push((key, val)) }
            // Tags HTML closes by themselves when the next one starts.
            if matches!(name.as_str(), "tr" | "td" | "th" | "li" | "p" | "option") { let stop: &[&str] = match name.as_str() { "tr" => &["table", "tbody", "thead", "tfoot"], "li" => &["ul", "ol"], _ => &["tr", "table", "ul", "ol", "body"] };
                let same: &[&str] = match name.as_str() { "td" | "th" => &["td", "th"], x => if x == "tr" { &["tr", "td", "th"] } else { &[] } };
                if let Some(k) = st.iter().rposition(|x| { let m = &n[*x].name; *m == name || same.contains(&m.as_str()) || stop.contains(&m.as_str()) }) { let m = n[st[k]].name.clone(); if (m == name || same.contains(&m.as_str())) && k > 0 { st.truncate(k) } } }
            let k = add(&mut n, &st, Node { name: name.clone(), attrs, kids: vec![], text: String::new() });
            if matches!(name.as_str(), "script" | "style") { let end = format!("</{name}"); let j = b[i..].to_lowercase().find(&end).map_or(b.len(), |x| i + x); n[k].text = b[i..j].to_string(); i = b[j..].find('>').map_or(b.len(), |x| j + x + 1); continue; }
            if !selfc && !VOID.contains(&name.as_str()) { st.push(k) }
        }
        Dom { n }
    }
    fn all(&self, from: usize, out: &mut Vec<usize>) { for k in &self.n[from].kids { out.push(*k); self.all(*k, out) } }
    fn named(&self, name: &str) -> Vec<usize> { let mut v = vec![]; self.all(0, &mut v); v.into_iter().filter(|k| self.n[*k].name == name).collect() }
    fn text(&self, k: usize) -> String { let x = &self.n[k]; if x.name == "#text" { return x.text.clone(); } if matches!(x.name.as_str(), "script" | "style") { return String::new(); } let mut o = String::new(); for c in &x.kids { let t = self.text(*c); if !o.is_empty() && !o.ends_with(char::is_whitespace) && matches!(self.n[*c].name.as_str(), "br" | "p" | "div" | "li") { o.push(' ') } o.push_str(&t) } o }
    fn clean(&self, k: usize) -> Txt { Txt(self.text(k).split_whitespace().collect::<Vec<_>>().join(" ")) }
    /// The rows of the i-th table, counting from 1. A cell spanning columns is repeated across them.
    fn table(&self, i: usize) -> Option<Vec<Vec<Txt>>> {
        let t = *self.named("table").get(i - 1)?; let mut rows = vec![];
        fn rows_of(d: &Dom, k: usize, out: &mut Vec<usize>) { for c in &d.n[k].kids { match d.n[*c].name.as_str() { "tr" => out.push(*c), "table" => {} _ => rows_of(d, *c, out) } } }
        let mut tr = vec![]; rows_of(self, t, &mut tr);
        for r in tr { let mut row = vec![]; for c in &self.n[r].kids { let x = &self.n[*c]; if x.name == "td" || x.name == "th" { let span = x.attrs.iter().find(|a| a.0 == "colspan").and_then(|a| a.1.trim().parse::<usize>().ok()).unwrap_or(1).clamp(1, 50); let v = self.clean(*c); for _ in 0..span { row.push(v.clone()) } } } if !row.is_empty() { rows.push(row) } }
        Some(rows)
    }
    fn list(&self, i: usize) -> Option<Vec<Vec<Txt>>> { let mut v = vec![]; self.all(0, &mut v); let l = *v.into_iter().filter(|k| matches!(self.n[*k].name.as_str(), "ul" | "ol")).collect::<Vec<_>>().get(i - 1)?; Some(self.n[l].kids.iter().filter(|c| self.n[**c].name == "li").map(|c| vec![self.clean(*c)]).collect()) }
    /// A useful part of XPath 1.0: steps by / and //, names or *, [n], [last()], [@a], [@a='v'], [contains(@a,'v')],
    /// [text()='v'], and ending in /@a or /text(). | joins two paths.
    fn xpath(&self, x: &str) -> Result<Vec<Txt>, E> {
        if x.contains('|') { let mut o = vec![]; for p in x.split('|') { o.extend(self.xpath(p.trim())?) } return Ok(o); }
        let mut set = vec![0usize]; let mut rest = x.trim(); if !rest.starts_with('/') { rest = rest.strip_prefix("./").unwrap_or(rest); return self.xpath(&format!("//{rest}")); }
        while !rest.is_empty() {
            let deep = rest.starts_with("//"); rest = &rest[if deep { 2 } else { 1 }..];
            // One step, up to the next / outside brackets and quotes.
            let mut d = 0; let mut q = None; let mut end = rest.len(); for (i, c) in rest.char_indices() { match q { Some(qc) => if c == qc { q = None }, None => match c { '\'' | '"' => q = Some(c), '[' => d += 1, ']' => d -= 1, '/' if d == 0 => { end = i; break } _ => {} } } }
            let step = &rest[..end]; rest = &rest[end..];
            if let Some(a) = step.strip_prefix('@') { let a = a.to_lowercase(); let mut o = vec![]; for k in &set { let mut ks = vec![*k]; if deep { self.all(*k, &mut ks) } for k in ks { if let Some(v) = self.n[k].attrs.iter().find(|x| a == "*" || x.0 == a) { o.push(Txt(v.1.clone())) } } } return Ok(o); }
            if step == "text()" { let mut o = vec![]; for k in &set { let mut ks = vec![*k]; if deep { self.all(*k, &mut ks) } for k in ks { for c in &self.n[k].kids { if self.n[*c].name == "#text" { let t = self.n[*c].text.trim(); if !t.is_empty() { o.push(Txt(t.to_string())) } } } } } return Ok(o); }
            let (name, preds) = match step.find('[') { Some(i) => (&step[..i], &step[i..]), None => (step, "") }; let name = name.trim().to_lowercase(); if name.is_empty() { return Err(E::Value); }
            let mut next = vec![]; let mut seen = std::collections::HashSet::new();
            for k in &set {
                let mut pool = vec![]; if deep { self.all(*k, &mut pool) } else { pool = self.n[*k].kids.clone() }
                // Predicates count among the children of one parent, as XPath does.
                let mut by_parent: Vec<Vec<usize>> = vec![]; if deep { let mut parents: HashMap<usize, usize> = HashMap::new(); for p in std::iter::once(*k).chain(pool.iter().copied()) { for c in &self.n[p].kids { parents.insert(*c, p); } } let mut groups: Vec<(usize, Vec<usize>)> = vec![]; for c in pool.iter().filter(|c| name == "*" && self.n[**c].name != "#text" || self.n[**c].name == name) { let p = parents[c]; match groups.iter_mut().find(|g| g.0 == p) { Some(g) => g.1.push(*c), None => groups.push((p, vec![*c])) } } by_parent = groups.into_iter().map(|g| g.1).collect() } else { by_parent.push(pool.into_iter().filter(|c| name == "*" && self.n[*c].name != "#text" || self.n[*c].name == name).collect()) }
                for g in by_parent { for c in self.filter(g, preds)? { if seen.insert(c) { next.push(c) } } }
            }
            set = next; if set.is_empty() { return Ok(vec![]); }
        }
        Ok(set.into_iter().map(|k| self.clean(k)).collect())
    }
    fn filter(&self, mut g: Vec<usize>, mut preds: &str) -> Result<Vec<usize>, E> {
        while let Some(p) = preds.strip_prefix('[') { let mut q = None; let mut end = None; for (i, c) in p.char_indices() { match q { Some(qc) => if c == qc { q = None }, None => match c { '\'' | '"' => q = Some(c), ']' => { end = Some(i); break } _ => {} } } } let end = end.ok_or(E::Value)?; let e = p[..end].trim(); preds = &p[end + 1..];
            let unq = |s: &str| -> Option<String> { let s = s.trim(); (s.len() >= 2 && (s.starts_with('\'') && s.ends_with('\'') || s.starts_with('"') && s.ends_with('"'))).then(|| s[1..s.len() - 1].to_string()) };
            let attr = |k: usize, a: &str| self.n[k].attrs.iter().find(|x| x.0 == a.to_lowercase()).map(|x| x.1.clone());
            if let Ok(n) = e.parse::<usize>() { g = g.get(n.wrapping_sub(1)).map(|x| vec![*x]).unwrap_or_default(); continue; }
            if e == "last()" { g = g.last().map(|x| vec![*x]).unwrap_or_default(); continue; }
            if let Some(inner) = e.strip_prefix("contains(").and_then(|x| x.strip_suffix(')')) { let (l, r) = inner.split_once(',').ok_or(E::Value)?; let want = unq(r).ok_or(E::Value)?; let l = l.trim(); g.retain(|k| match l.strip_prefix('@') { Some(a) => attr(*k, a).map_or(false, |v| v.contains(&want)), None => self.text(*k).contains(&want) }); continue; }
            if let Some((l, r)) = e.split_once('=') { let want = unq(r).ok_or(E::Value)?; let l = l.trim(); g.retain(|k| match l.strip_prefix('@') { Some(a) => attr(*k, a).as_deref() == Some(want.as_str()), None if l == "text()" || l == "." => self.text(*k).trim() == want, None => false }); continue; }
            if let Some(a) = e.strip_prefix('@') { g.retain(|k| attr(*k, a).is_some()); continue; }
            return Err(E::Value);
        }
        Ok(g)
    }
}

// ---- Prices ---------------------------------------------------------------------------------------

/// "NASDAQ:GOOG" as Google writes it becomes "GOOG"; a few exchanges get Yahoo's ending, so "TLV:TEVA" is "TEVA.TA".
fn ticker(t: &str) -> Result<String, E> {
    let t = t.trim().to_uppercase(); if t.is_empty() || t.len() > 30 || !t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-' | '^' | '=')) { return Err(E::Value); }
    Ok(match t.split_once(':') { Some((x, s)) => { let end = match x { "TLV" | "TASE" => ".TA", "LON" | "LSE" => ".L", "FRA" => ".F", "ETR" | "XETRA" => ".DE", "EPA" => ".PA", "AMS" => ".AS", "TYO" => ".T", "HKG" => ".HK", "TSE" | "TOR" => ".TO", "ASX" => ".AX", "SWX" => ".SW", "BIT" => ".MI", "BME" => ".MC", "STO" => ".ST", "CPH" => ".CO", "HEL" => ".HE", "OSL" => ".OL", "NSE" => ".NS", "BOM" => ".BO", "KRX" => ".KS", "SHA" => ".SS", "SHE" => ".SZ", "CURRENCY" => "=X", _ => "" }; format!("{s}{end}") } None => t })
}
fn quote_url(t: &str) -> String { format!("https://query1.finance.yahoo.com/v8/finance/chart/{t}?range=5d&interval=1d") }
fn unix(serial: f64) -> i64 { ((serial - 25569.0) * 86400.0) as i64 }
fn history_url(t: &str, start: f64, end: f64, step: &str) -> String { format!("https://query1.finance.yahoo.com/v8/finance/chart/{t}?period1={}&period2={}&interval={step}&events=history", unix(start), unix(end)) }
/// A number from the page's JSON, found by key.
fn field(b: &str, k: &str) -> Option<String> {
    let i = b.find(&format!("\"{k}\":"))? + k.len() + 3; let r = b[i..].trim_start();
    if let Some(s) = r.strip_prefix('"') { return Some(s[..s.find('"')?].to_string()); } let e = r.find([',', '}', ']']).unwrap_or(r.len()); Some(r[..e].trim().to_string())
}
fn quote(b: &str, at: &str) -> R {
    if b.contains("\"error\":{") && !b.contains("\"meta\"") { return Err(E::NA); }
    let n = |k: &str| field(b, k).and_then(|v| v.parse::<f64>().ok()).map(Val::Num).ok_or(E::NA);
    let price = n("regularMarketPrice"); let prev = n("chartPreviousClose").or_else(|_| n("previousClose"));
    // The last two closes in the five days, for yesterday's close when the meta has none.
    Ok(match at {
        "price" | "" => price?, "priceopen" | "open" => { let h = history(b)?; h.last().map(|r| r[2].clone()).ok_or(E::NA)? } "high" => n("regularMarketDayHigh")?, "low" => n("regularMarketDayLow")?, "volume" => n("regularMarketVolume")?,
        "closeyest" => { let h = history(b)?; if h.len() >= 2 { h[h.len() - 2][1].clone() } else { prev? } }
        "change" | "changepct" => { let (Val::Num(p), y) = (price?, { let h = history(b)?; if h.len() >= 2 { h[h.len() - 2][1].clone() } else { prev? } }) else { return Err(E::NA) }; let Val::Num(y) = y else { return Err(E::NA) }; Val::Num(if at == "change" { p - y } else { (p / y - 1.0) * 100.0 }) }
        "high52" => n("fiftyTwoWeekHigh")?, "low52" => n("fiftyTwoWeekLow")?, "currency" => Val::str(field(b, "currency").ok_or(E::NA)?), "name" => Val::str(field(b, "longName").or_else(|| field(b, "shortName")).ok_or(E::NA)?), "exchange" => Val::str(field(b, "fullExchangeName").or_else(|| field(b, "exchangeName")).ok_or(E::NA)?),
        _ => return Err(E::NA),
    })
}
/// Rows of date, close, open, high, low, volume.
fn history(b: &str) -> Result<Vec<[Val; 6]>, E> {
    let list = |k: &str| -> Vec<Option<f64>> { let Some(i) = b.find(&format!("\"{k}\":[")) else { return vec![] }; let r = &b[i + k.len() + 4..]; let e = r.find(']').unwrap_or(0); r[..e].split(',').map(|x| x.trim().parse::<f64>().ok()).collect() };
    let ts = list("timestamp"); if ts.is_empty() { return if b.contains("\"timestamp\"") || b.contains("\"meta\"") { Ok(vec![]) } else { Err(E::NA) }; }
    let off = field(b, "gmtoffset").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0); let (c, o, h, l, v) = (list("close"), list("open"), list("high"), list("low"), list("volume"));
    // Yahoo sends prices as single-precision numbers (475.4599915); four decimals is what they were.
    let g = |x: &Vec<Option<f64>>, i: usize| x.get(i).copied().flatten().map_or(Val::Empty, |n| Val::Num((n * 1e4).round() / 1e4));
    Ok(ts.iter().enumerate().filter_map(|(i, t)| t.map(|t| (i, t))).filter(|(i, _)| c.get(*i).copied().flatten().is_some()).map(|(i, t)| [Val::Num(((t + off) / 86400.0 + 25569.0).floor()), g(&c, i), g(&o, i), g(&h, i), g(&l, i), g(&v, i)]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(v: Vec<Txt>) -> Vec<String> { v.into_iter().map(|t| t.0).collect() }
    const PAGE: &str = r#"<!DOCTYPE html><html><head><title>Prices &amp; more</title><script>var x = "<table>";</script></head><body>
        <h1 class="top">Fruit</h1><ul id="nav"><li><a href="/a">A</a><li><a href="/b">B</a></ul>
        <table><tr><th>Name<th colspan=2>Price</tr><tr><td>Apple<td>1.5<td>USD</tr><tr><td>Pear</td><td>2</td><td>ILS</td></tr></table>
        <table class="x"><tr><td>second</td></tr></table><p>One<br>two</p><img src="p.png"></body></html>"#;
    #[test] fn reads_pages() {
        let d = Dom::parse(PAGE); let t = d.table(1).unwrap(); assert_eq!(t.iter().map(|r| r.iter().map(|x| x.0.clone()).collect::<Vec<_>>()).collect::<Vec<_>>(), [["Name", "Price", "Price"], ["Apple", "1.5", "USD"], ["Pear", "2", "ILS"]]);
        assert_eq!(d.table(2).unwrap()[0][0].0, "second"); assert!(d.table(3).is_none()); assert_eq!(d.list(1).unwrap().len(), 2);
        assert_eq!(s(d.xpath("//title").unwrap()), ["Prices & more"]); assert_eq!(s(d.xpath("//li/a/@href").unwrap()), ["/a", "/b"]); assert_eq!(s(d.xpath("//h1[@class='top']").unwrap()), ["Fruit"]);
        assert_eq!(s(d.xpath("//tr[2]/td[1]").unwrap()), ["Apple"]); assert_eq!(s(d.xpath("//table[contains(@class,'x')]//td").unwrap()), ["second"]); assert_eq!(s(d.xpath("//li[last()]").unwrap()), ["B"]); assert_eq!(s(d.xpath("//img/@src | //h1").unwrap()), ["p.png", "Fruit"]);
        assert_eq!(s(d.xpath("//p").unwrap()), ["One two"]); assert!(d.xpath("//td[").is_err());
    }
    #[test] fn reads_csv_and_prices() {
        let c = csv("a,b\n\"x, y\",2\n\"say \"\"hi\"\"\",3\r\n"); assert_eq!(c.iter().map(|r| r.iter().map(|x| x.0.clone()).collect::<Vec<_>>()).collect::<Vec<_>>(), [vec!["a", "b"], vec!["x, y", "2"], vec!["say \"hi\"", "3"]]);
        assert_eq!(csv("a\tb\n1\t2").len(), 2); assert_eq!(csv("a\tb\n1\t2")[1][1].0, "2");
        assert_eq!(ticker("tlv:teva").unwrap(), "TEVA.TA"); assert_eq!(ticker("NASDAQ:GOOG").unwrap(), "GOOG"); assert!(ticker("a b").is_err());
        let b = r#"{"chart":{"result":[{"meta":{"currency":"USD","symbol":"AAPL","regularMarketPrice":201.5,"fiftyTwoWeekHigh":260.1,"longName":"Apple Inc.","chartPreviousClose":198.0,"gmtoffset":-18000},"timestamp":[1767018600,1767105000],"indicators":{"quote":[{"open":[199.0,200.0],"close":[200.0,201.5],"high":[202.0,203.0],"low":[197.0,199.5],"volume":[100,200]}]}}],"error":null}}"#;
        assert!(matches!(quote(b, "price"), Ok(Val::Num(x)) if x == 201.5)); assert!(matches!(quote(b, "closeyest"), Ok(Val::Num(x)) if x == 200.0)); assert!(matches!(quote(b, "changepct"), Ok(Val::Num(x)) if (x - 0.75).abs() < 1e-9));
        assert!(matches!(quote(b, "name"), Ok(Val::Str(s)) if &*s == "Apple Inc.")); assert!(matches!(quote(b, "pe"), Err(E::NA)));
        let h = history(b).unwrap(); assert_eq!(h.len(), 2); assert!(matches!(h[0][0], Val::Num(d) if d == crate::numfmt::serial(2025, 12, 29)));
    }
}
