//! QUERY, as Google Sheets has it: a table, and a sentence in its query language saying which columns to
//! show, which rows to keep, how to group and total them, and in what order.
//!
//! ```text
//! =QUERY(A1:D100, "select B, sum(D) where C > 100 and A contains 'North' group by B order by sum(D) desc limit 5", 1)
//! ```
//!
//! Columns are named by their letters on the sheet (B, D), or Col1, Col2 when the table is not a range.
//! Understood: select (columns, sum avg count max min, arithmetic, upper lower year month day), where (= != <> < <= > >=,
//! contains, starts with, ends with, matches, like, is null, is not null, and, or, not), group by, order by (asc, desc),
//! limit, offset and label. Pivot and format are not yet.
use super::*;
use crate::eval::{num, text};

#[derive(Clone, Debug, PartialEq)]
enum T { Word(String), Num(f64), Str(String), Op(&'static str) }
#[derive(Clone, Debug)]
enum Q { Col(usize), Lit(Val), Agg(&'static str, Box<Q>), Call(&'static str, Box<Q>), Bin(&'static str, Box<Q>, Box<Q>), Not(Box<Q>), Null(Box<Q>, bool), All }

fn lex(s: &str) -> Result<Vec<T>, E> {
    let c: Vec<char> = s.chars().collect(); let mut i = 0; let mut o = vec![];
    while i < c.len() {
        let x = c[i];
        if x.is_whitespace() { i += 1 } else if x == '\'' || x == '"' || x == '`' { let mut j = i + 1; while j < c.len() && c[j] != x { j += 1 } if j >= c.len() { return Err(E::Value); } let t: String = c[i + 1..j].iter().collect(); o.push(if x == '`' { T::Word(t) } else { T::Str(t) }); i = j + 1 }
        else if x.is_ascii_digit() || (x == '.' && c.get(i + 1).map_or(false, |d| d.is_ascii_digit())) { let mut j = i; while j < c.len() && (c[j].is_ascii_digit() || c[j] == '.') { j += 1 } o.push(T::Num(c[i..j].iter().collect::<String>().parse().map_err(|_| E::Value)?)); i = j }
        else if x.is_alphanumeric() || x == '_' { let mut j = i; while j < c.len() && (c[j].is_alphanumeric() || c[j] == '_') { j += 1 } o.push(T::Word(c[i..j].iter().collect())); i = j }
        else { let two: String = c[i..(i + 2).min(c.len())].iter().collect(); let op = ["<=", ">=", "!=", "<>"].into_iter().find(|p| *p == two); if let Some(p) = op { o.push(T::Op(p)); i += 2 } else { o.push(T::Op(match x { '=' => "=", '<' => "<", '>' => ">", '+' => "+", '-' => "-", '*' => "*", '/' => "/", '(' => "(", ')' => ")", ',' => ",", _ => return Err(E::Value) })); i += 1 } }
    } Ok(o)
}
const CLAUSES: &[&str] = &["select", "where", "group", "pivot", "order", "limit", "offset", "label", "format", "options"];
struct P<'a> { t: &'a [T], i: usize, cols: &'a dyn Fn(&str) -> Option<usize> }
impl P<'_> {
    fn peek(&self) -> Option<&T> { self.t.get(self.i) }
    fn word(&self, w: &str) -> bool { matches!(self.peek(), Some(T::Word(x)) if x.eq_ignore_ascii_case(w)) }
    fn take(&mut self, w: &str) -> bool { if self.word(w) { self.i += 1; true } else { false } }
    fn op(&mut self, o: &str) -> bool { if self.peek() == Some(&T::Op(match o { "(" => "(", ")" => ")", "," => ",", _ => return false })) { self.i += 1; true } else { false } }
    fn clause_ahead(&self) -> bool { CLAUSES.iter().any(|w| self.word(w)) }
    fn or(&mut self) -> Result<Q, E> { let mut a = self.and()?; while self.take("or") { a = Q::Bin("or", Box::new(a), Box::new(self.and()?)) } Ok(a) }
    fn and(&mut self) -> Result<Q, E> { let mut a = self.not()?; while self.take("and") { a = Q::Bin("and", Box::new(a), Box::new(self.not()?)) } Ok(a) }
    fn not(&mut self) -> Result<Q, E> { if self.take("not") { return Ok(Q::Not(Box::new(self.not()?))); } self.cmp() }
    fn cmp(&mut self) -> Result<Q, E> {
        let a = self.sum()?;
        if self.take("is") { let neg = self.take("not"); if !self.take("null") { return Err(E::Value); } return Ok(Q::Null(Box::new(a), !neg)); }
        let op: Option<&'static str> = match self.peek() { Some(T::Op(o)) if matches!(*o, "=" | "!=" | "<>" | "<" | "<=" | ">" | ">=") => { let o = *o; self.i += 1; Some(if o == "<>" { "!=" } else { o }) } _ => None };
        let op = op.or_else(|| if self.take("contains") { Some("contains") } else if self.take("matches") { Some("matches") } else if self.take("like") { Some("like") } else if self.word("starts") { self.i += 1; self.take("with"); Some("starts") } else if self.word("ends") { self.i += 1; self.take("with"); Some("ends") } else { None });
        match op { Some(o) => Ok(Q::Bin(o, Box::new(a), Box::new(self.sum()?))), None => Ok(a) }
    }
    fn sum(&mut self) -> Result<Q, E> { let mut a = self.prod()?; loop { let o = match self.peek() { Some(T::Op("+")) => "+", Some(T::Op("-")) => "-", _ => return Ok(a) }; self.i += 1; a = Q::Bin(o, Box::new(a), Box::new(self.prod()?)) } }
    fn prod(&mut self) -> Result<Q, E> { let mut a = self.unit()?; loop { let o = match self.peek() { Some(T::Op("*")) => "*", Some(T::Op("/")) => "/", _ => return Ok(a) }; self.i += 1; a = Q::Bin(o, Box::new(a), Box::new(self.unit()?)) } }
    fn unit(&mut self) -> Result<Q, E> {
        let t = self.peek().cloned().ok_or(E::Value)?; self.i += 1;
        match t {
            T::Num(n) => Ok(Q::Lit(Val::Num(n))), T::Str(s) => Ok(Q::Lit(Val::str(s))),
            T::Op("-") => Ok(Q::Bin("-", Box::new(Q::Lit(Val::Num(0.0))), Box::new(self.unit()?))),
            T::Op("(") => { let e = self.or()?; if !self.op(")") { return Err(E::Value); } Ok(e) }
            T::Op("*") => Ok(Q::All),
            T::Word(w) => {
                let l = w.to_lowercase();
                match l.as_str() { "true" => return Ok(Q::Lit(Val::Bool(true))), "false" => return Ok(Q::Lit(Val::Bool(false))), "null" => return Ok(Q::Lit(Val::Empty)), _ => {} }
                if l == "date" { if let Some(T::Str(s)) = self.peek().cloned() { self.i += 1; let p: Vec<i32> = s.split('-').filter_map(|x| x.trim().parse().ok()).collect(); if p.len() != 3 { return Err(E::Value); } return Ok(Q::Lit(Val::Num(crate::numfmt::serial(p[0], p[1], p[2])))); } }
                let f: Option<&'static str> = ["sum", "avg", "count", "max", "min"].into_iter().find(|x| *x == l); let g: Option<&'static str> = ["upper", "lower", "year", "month", "day", "abs", "round"].into_iter().find(|x| *x == l);
                if (f.is_some() || g.is_some()) && self.op("(") { let e = self.or()?; if !self.op(")") { return Err(E::Value); } return Ok(match f { Some(f) => Q::Agg(f, Box::new(e)), None => Q::Call(g.unwrap(), Box::new(e)) }); }
                (self.cols)(&w).map(Q::Col).ok_or(E::Value)
            }
            _ => Err(E::Value),
        }
    }
}
fn letters(w: &str) -> Option<usize> { if w.is_empty() || w.len() > 3 || !w.chars().all(|c| c.is_ascii_alphabetic()) { return None; } Some(w.to_ascii_uppercase().bytes().fold(0usize, |a, b| a * 26 + (b - b'A' + 1) as usize) - 1) }
fn has_agg(q: &Q) -> bool { match q { Q::Agg(..) => true, Q::Call(_, a) | Q::Not(a) | Q::Null(a, _) => has_agg(a), Q::Bin(_, a, b) => has_agg(a) || has_agg(b), _ => false } }

fn is_text(v: &Val) -> bool { matches!(v, Val::Str(_)) }
fn order(a: &Val, b: &Val) -> std::cmp::Ordering {
    use std::cmp::Ordering::*; let k = |v: &Val| match v { Val::Empty => 0, Val::Num(_) => 1, Val::Bool(_) => 2, Val::Str(_) => 3, _ => 4 };
    match (a, b) { (Val::Num(x), Val::Num(y)) => x.partial_cmp(y).unwrap_or(Equal), (Val::Str(x), Val::Str(y)) => x.cmp(y), (Val::Bool(x), Val::Bool(y)) => x.cmp(y), _ => k(a).cmp(&k(b)) }
}
fn like(t: &str, p: &str) -> bool { let mut r = String::from("^"); for c in p.chars() { match c { '%' => r.push_str(".*"), '_' => r.push('.'), c => r.push_str(&regex::escape(&c.to_string())) } } r.push('$'); regex::Regex::new(&r).map_or(false, |x| x.is_match(t)) }
fn tr(v: &Val) -> bool { match v { Val::Bool(b) => *b, Val::Num(n) => *n != 0.0, _ => false } }

/// One row, or a group of rows when totalling.
fn eval(q: &Q, rows: &[&Vec<Val>]) -> Result<Val, E> {
    Ok(match q {
        Q::Col(i) => rows.first().and_then(|r| r.get(*i)).cloned().unwrap_or(Val::Empty), Q::Lit(v) => v.clone(), Q::All => Val::Empty,
        Q::Agg(f, e) => {
            let v: Vec<Val> = rows.iter().map(|r| eval(e, &[r])).collect::<Result<_, _>>()?; let ns: Vec<f64> = v.iter().filter_map(|x| if let Val::Num(n) = x { Some(*n) } else { None }).collect();
            match *f { "count" => Val::Num(v.iter().filter(|x| !matches!(x, Val::Empty)).count() as f64), "sum" => Val::Num(ns.iter().sum()), "avg" => if ns.is_empty() { Val::Empty } else { Val::Num(ns.iter().sum::<f64>() / ns.len() as f64) },
                _ => { let mut it = v.into_iter().filter(|x| !matches!(x, Val::Empty)); let first = it.next(); first.map_or(Val::Empty, |a| it.fold(a, |m, x| { let c = order(&x, &m); if (*f == "max") == (c == std::cmp::Ordering::Greater) && c != std::cmp::Ordering::Equal { x } else { m } })) } }
        }
        Q::Call(f, e) => { let v = eval(e, rows)?; if matches!(v, Val::Empty) { return Ok(Val::Empty); } match *f { "upper" => Val::str(text(&v)?.to_uppercase()), "lower" => Val::str(text(&v)?.to_lowercase()), "abs" => Val::Num(num(&v)?.abs()), "round" => Val::Num(num(&v)?.round()),
            _ => { let (y, m, d) = crate::numfmt::ymd(num(&v)?.floor()); Val::Num(match *f { "year" => y as f64, "month" => m as f64, _ => d as f64 }) } } }
        Q::Not(e) => Val::Bool(!tr(&eval(e, rows)?)), Q::Null(e, is) => Val::Bool(matches!(eval(e, rows)?, Val::Empty) == *is),
        Q::Bin(o, a, b) => {
            if *o == "and" { return Ok(Val::Bool(tr(&eval(a, rows)?) && tr(&eval(b, rows)?))); } if *o == "or" { return Ok(Val::Bool(tr(&eval(a, rows)?) || tr(&eval(b, rows)?))); }
            let (x, y) = (eval(a, rows)?, eval(b, rows)?);
            match *o {
                "+" | "-" | "*" | "/" => { if matches!(x, Val::Empty) || matches!(y, Val::Empty) { return Ok(Val::Empty); } let (p, q) = (num(&x)?, num(&y)?); Val::Num(match *o { "+" => p + q, "-" => p - q, "*" => p * q, _ => { if q == 0.0 { return Ok(Val::Empty); } p / q } }) }
                "contains" | "starts" | "ends" | "matches" | "like" => { if !is_text(&x) { return Ok(Val::Bool(false)); } let (t, p) = (text(&x)?, text(&y)?); Val::Bool(match *o { "contains" => t.contains(&*p), "starts" => t.starts_with(&*p), "ends" => t.ends_with(&*p), "like" => like(&t, &p), _ => regex::Regex::new(&format!("^(?:{p})$")).map_err(|_| E::Value)?.is_match(&t) }) }
                _ => { if matches!(x, Val::Empty) || matches!(y, Val::Empty) { return Ok(Val::Bool(*o == "!=" && !(matches!(x, Val::Empty) && matches!(y, Val::Empty)))); } let c = order(&x, &y); let same_kind = std::mem::discriminant(&x) == std::mem::discriminant(&y);
                    Val::Bool(match *o { "=" => same_kind && c.is_eq(), "!=" => !(same_kind && c.is_eq()), "<" => same_kind && c.is_lt(), "<=" => same_kind && c.is_le(), ">" => same_kind && c.is_gt(), _ => same_kind && c.is_ge() }) }
            }
        }
    })
}

/// The answer to `QUERY(data, query, headers)`. `first` is the sheet column the table starts in, if it is a range.
pub fn query(data: &Arr, sentence: &str, headers: Option<usize>, first: Option<u32>) -> R {
    let w = data.cols; let all: Vec<Vec<Val>> = (0..data.rows).map(|r| (0..w).map(|c| match data.at(r, c) { Val::Ref(_) | Val::Multi(_) | Val::Arr(_) | Val::Lambda(_) => Val::Empty, v => v.clone() }).collect()).collect();
    let h = headers.unwrap_or_else(|| { if all.len() < 2 { return 0; } let top = all[0].iter().all(|v| is_text(v) || matches!(v, Val::Empty)) && all[0].iter().any(is_text); let below = (0..w).any(|c| !is_text(&all[1][c]) && !matches!(all[1][c], Val::Empty)); (top && below) as usize }).min(all.len());
    let names: Vec<String> = (0..w).map(|c| all[..h].iter().filter_map(|r| text(&r[c]).ok().map(|t| t.trim().to_string())).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")).collect();
    let cols = |s: &str| -> Option<usize> { let i = match s.to_lowercase().strip_prefix("col").and_then(|n| n.parse::<usize>().ok()) { Some(n) if n >= 1 => n - 1, _ => letters(s)?.checked_sub(first? as usize)? }; (i < w).then_some(i) };
    let toks = lex(sentence)?; let mut p = P { t: &toks, i: 0, cols: &cols };
    let mut sel: Vec<Q> = vec![Q::All]; let mut cond = None; let mut group: Vec<Q> = vec![]; let mut by: Vec<(Q, bool)> = vec![]; let (mut limit, mut skip) = (None, 0usize); let mut labels: Vec<(usize, String)> = vec![];
    let list = |p: &mut P| -> Result<Vec<Q>, E> { let mut v = vec![p.or()?]; while p.op(",") { v.push(p.or()?) } Ok(v) };
    while p.peek().is_some() {
        if p.take("select") { sel = list(&mut p)? } else if p.take("where") { cond = Some(p.or()?) } else if p.take("group") { if !p.take("by") { return Err(E::Value); } group = list(&mut p)? }
        else if p.take("order") { if !p.take("by") { return Err(E::Value); } loop { let e = p.or()?; let desc = p.take("desc"); if !desc { p.take("asc"); } by.push((e, desc)); if !p.op(",") { break } } }
        else if p.take("limit") { limit = match p.peek() { Some(T::Num(n)) => Some(*n as usize), _ => return Err(E::Value) }; p.i += 1 } else if p.take("offset") { skip = match p.peek() { Some(T::Num(n)) => *n as usize, _ => return Err(E::Value) }; p.i += 1 }
        else if p.take("label") { loop { let e = p.or()?; let Some(T::Str(s)) = p.peek().cloned() else { return Err(E::Value) }; p.i += 1; labels.push((sel.iter().position(|x| format!("{x:?}") == format!("{e:?}")).ok_or(E::Value)?, s)); if !p.op(",") { break } } }
        else if p.take("format") || p.take("options") { while p.peek().is_some() && !p.clause_ahead() { p.i += 1 } } else if p.word("pivot") { return Err(E::NA) } else { return Err(E::Value) }
    }
    if matches!(sel.as_slice(), [Q::All]) { sel = (0..w).map(Q::Col).collect() }
    let kept: Vec<&Vec<Val>> = all[h..].iter().filter(|r| r.iter().any(|v| !matches!(v, Val::Empty))).map(|r| Ok::<_, E>((cond.as_ref().map_or(Ok(Val::Bool(true)), |c| eval(c, &[r]))?, r))).collect::<Result<Vec<_>, _>>()?.into_iter().filter(|(t, _)| tr(t)).map(|x| x.1).collect();
    let total = !group.is_empty() || sel.iter().any(has_agg);
    // Each output row with what it is worked out from: one row, or the rows of a group.
    let mut sets: Vec<Vec<&Vec<Val>>> = if total {
        let mut g: Vec<(Vec<Val>, Vec<&Vec<Val>>)> = vec![]; for r in &kept { let k: Vec<Val> = group.iter().map(|e| eval(e, &[r])).collect::<Result<_, _>>()?; match g.iter_mut().find(|x| x.0.len() == k.len() && x.0.iter().zip(&k).all(|(a, b)| order(a, b).is_eq() && std::mem::discriminant(a) == std::mem::discriminant(b))) { Some(x) => x.1.push(r), None => g.push((k, vec![r])) } }
        if group.is_empty() && g.is_empty() { g.push((vec![], vec![])) } g.sort_by(|a, b| a.0.iter().zip(&b.0).map(|(x, y)| order(x, y)).find(|o| !o.is_eq()).unwrap_or(std::cmp::Ordering::Equal)); g.into_iter().map(|x| x.1).collect()
    } else { kept.iter().map(|r| vec![*r]).collect() };
    if !by.is_empty() { let keys: Vec<Vec<Val>> = sets.iter().map(|s| by.iter().map(|(e, _)| eval(e, s)).collect()).collect::<Result<_, _>>()?; let mut ix: Vec<usize> = (0..sets.len()).collect(); ix.sort_by(|a, b| by.iter().enumerate().map(|(k, (_, d))| { let o = order(&keys[*a][k], &keys[*b][k]); if *d { o.reverse() } else { o } }).find(|o| !o.is_eq()).unwrap_or(std::cmp::Ordering::Equal)); let mut old: Vec<Option<Vec<&Vec<Val>>>> = sets.into_iter().map(Some).collect(); sets = ix.into_iter().map(|i| old[i].take().unwrap()).collect() }
    let sets: Vec<_> = sets.into_iter().skip(skip).take(limit.unwrap_or(usize::MAX)).collect();
    let name = |q: &Q| -> String { fn n(q: &Q, names: &[String]) -> String { match q { Q::Col(i) => names[*i].clone(), Q::Agg(f, e) => format!("{f} {}", n(e, names)), Q::Call(f, e) => format!("{f}({})", n(e, names)), Q::Bin(o, a, b) => format!("{}{o}{}", n(a, names), n(b, names)), Q::Lit(v) => text(v).map(|t| t.to_string()).unwrap_or_default(), _ => String::new() } } n(q, &names) };
    let head = h > 0 || !labels.is_empty() || sel.iter().any(has_agg);
    let mut out: Vec<Val> = vec![]; if head { for (i, q) in sel.iter().enumerate() { out.push(Val::str(labels.iter().find(|x| x.0 == i).map_or_else(|| name(q), |x| x.1.clone()))) } }
    for s in &sets { for q in &sel { out.push(eval(q, s)?) } }
    let rows = out.len() / sel.len().max(1); if rows == 0 { return Err(E::NA); } Ok(Arr::new(rows, sel.len(), out))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(rows: &[&[&str]]) -> Arr { let w = rows[0].len(); Arr { rows: rows.len(), cols: w, v: rows.iter().flat_map(|r| r.iter().map(|x| if x.is_empty() { Val::Empty } else { x.parse::<f64>().map(Val::Num).unwrap_or_else(|_| Val::str(*x)) })).collect() } }
    fn show(v: R) -> Vec<Vec<String>> { match v { Ok(Val::Arr(a)) => (0..a.rows).map(|r| (0..a.cols).map(|c| match a.at(r, c) { Val::Empty => String::new(), v => text(v).unwrap().to_string() }).collect()).collect(), Ok(v) => vec![vec![text(&v).unwrap().to_string()]], Err(e) => vec![vec![e.text().into()]] } }
    fn rows(v: &[&[&str]]) -> Vec<Vec<String>> { v.iter().map(|r| r.iter().map(|x| x.to_string()).collect()).collect() }
    fn d() -> Arr { t(&[&["Region", "Rep", "Sales"], &["North", "Ann", "100"], &["South", "Bo", "250"], &["North", "Cy", "50"], &["West", "Di", "300"], &["South", "Ed", "20"]]) }
    #[test] fn picks_and_orders_rows() {
        assert_eq!(show(query(&d(), "select B, C where C > 60 order by C desc", None, Some(0))), rows(&[&["Rep", "Sales"], &["Di", "300"], &["Bo", "250"], &["Ann", "100"]]));
        assert_eq!(show(query(&d(), "select * where A = 'North' and not B starts with 'C'", Some(1), Some(0))), rows(&[&["Region", "Rep", "Sales"], &["North", "Ann", "100"]]));
        assert_eq!(show(query(&d(), "select Col2 where Col1 contains 'th' order by Col3 limit 2 offset 1", Some(1), None)), rows(&[&["Rep"], &["Cy"], &["Ann"]]));
        // A table that does not start in column A is named by its own letters.
        assert_eq!(show(query(&d(), "select D where C like 'D%'", Some(1), Some(1))), rows(&[&["Sales"], &["300"]]));
    }
    #[test] fn groups_and_totals() {
        assert_eq!(show(query(&d(), "select A, sum(C), count(B) group by A order by sum(C) desc label sum(C) 'Total'", Some(1), Some(0))), rows(&[&["Region", "Total", "count Rep"], &["West", "300", "1"], &["South", "270", "2"], &["North", "150", "2"]]));
        assert_eq!(show(query(&d(), "select A, avg(C) group by A", Some(1), Some(0)))[1], ["North", "75"]);
        assert_eq!(show(query(&d(), "select max(C), min(B), sum(C) * 2", Some(1), Some(0))), rows(&[&["max Sales", "min Rep", "sum Sales*2"], &["300", "Ann", "1440"]]));
        assert_eq!(show(query(&d(), "select A where C > 1000", Some(1), Some(0))), rows(&[&["Region"]]));
        assert_eq!(show(query(&d(), "select Z", Some(1), Some(0))), rows(&[&["#VALUE!"]]));
    }
}
