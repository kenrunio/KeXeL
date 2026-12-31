//! Filter rules other than ticked values: conditions, top 10, above or below average, and colour.
use engine::store::FilterRule;
use engine::{numfmt, Book, Val};
use serde_json::{json, Value as J};

const OPS: [&str; 6] = ["equal", "notEqual", "greaterThan", "greaterThanOrEqual", "lessThan", "lessThanOrEqual"];

pub fn to_json(k: &FilterRule) -> J {
    match k {
        FilterRule::Custom { and, a, b } => json!({ "kind": "custom", "and": and, "a": [a.0, a.1], "b": b.as_ref().map(|b| json!([b.0, b.1])) }),
        FilterRule::Top { top, percent, n } => json!({ "kind": "top", "top": top, "percent": percent, "n": n }),
        FilterRule::Average { above } => json!({ "kind": "average", "above": above }),
        FilterRule::Colour { font, color } => json!({ "kind": "colour", "font": font, "color": color }),
    }
}

pub fn from_json(v: &J) -> Result<FilterRule, String> {
    // A date typed as a date is kept as its serial number, which is how Excel keeps it.
    let pair = |x: &J| -> Result<(String, String), String> { let op = x[0].as_str().unwrap_or("equal"); if !OPS.contains(&op) { return Err(format!("{op} is not a filter Excel knows.")) } let t = x[1].as_str().unwrap_or("").trim().to_string(); let t = match numfmt::parse_number(&t) { Some((n, Some(f))) if numfmt::is_date(&f) => numfmt::general(n), _ => t }; Ok((op.into(), t)) };
    Ok(match v["kind"].as_str().unwrap_or("") {
        "custom" => FilterRule::Custom { and: v["and"].as_bool().unwrap_or(true), a: pair(&v["a"])?, b: if v["b"].is_array() { Some(pair(&v["b"])?) } else { None } },
        "top" => { let n = v["n"].as_f64().unwrap_or(10.0); let percent = v["percent"].as_bool().unwrap_or(false); if !(n >= 1.0 && n <= if percent { 100.0 } else { 500.0 }) { return Err(if percent { "Choose a percent from 1 to 100.".into() } else { "Choose a number from 1 to 500.".into() }) } FilterRule::Top { top: v["top"].as_bool().unwrap_or(true), percent, n } }
        "average" => FilterRule::Average { above: v["above"].as_bool().unwrap_or(true) },
        "colour" => FilterRule::Colour { font: v["font"].as_bool().unwrap_or(false), color: v["color"].as_u64().map(|x| x as u32) },
        k => return Err(format!("{k} is not a kind of filter.")),
    })
}

/// Whether a column holds mostly dates, numbers or text, for the filter menu's words.
pub fn kind(b: &Book, s: u32, c: u32, r0: u32, r1: u32) -> &'static str {
    let (mut d, mut n, mut t) = (0, 0, 0); for r in r0..=r1.min(r0 + 2000) { match b.get(s, r, c) { Val::Num(_) => if numfmt::is_date(&b.style_of(s, r, c).fmt) { d += 1 } else { n += 1 }, Val::Empty => {} _ => t += 1 } }
    if d > n && d >= t { "date" } else if n >= t && n > 0 { "number" } else { "text" }
}
/// The fill or text colours used in a column, the most used first; none means no colour of its own.
pub fn colours(b: &Book, s: u32, c: u32, r0: u32, r1: u32, font: bool) -> Vec<Option<u32>> {
    let mut m: std::collections::HashMap<Option<u32>, usize> = Default::default(); for r in r0..=r1.min(r0 + 20000) { let y = b.style_of(s, r, c); *m.entry(if font { y.color } else { y.fill }).or_default() += 1 }
    let mut v: Vec<_> = m.into_iter().collect(); v.sort_by(|a, b| b.1.cmp(&a.1)); if v.len() < 2 { return vec![] } v.into_iter().take(40).map(|x| x.0).collect()
}
fn num(b: &Book, s: u32, r: u32, c: u32) -> Option<f64> { match b.get(s, r, c) { Val::Num(x) => Some(x), _ => None } }

/// One condition: numbers (and dates typed as dates) compare as numbers, anything else as text, ignoring case;
/// equal and not equal take * and ? wildcards, as in Excel.
fn meets(b: &Book, s: u32, r: u32, c: u32, (op, want): &(String, String)) -> bool {
    let text = crate::shown(b, s, r, c).to_lowercase(); let w = want.trim().to_lowercase();
    let cmp = match (num(b, s, r, c), numfmt::parse_number(&w).map(|x| x.0)) { (Some(x), Some(y)) => Some(x.total_cmp(&y)), (None, Some(_)) if !matches!(op.as_str(), "equal" | "notEqual") => return op == "notEqual", _ => None };
    let eq = || match cmp { Some(o) => o.is_eq(), None => { let p: Vec<char> = w.chars().collect(); let t: Vec<char> = text.chars().collect(); engine::funcs::cond::wild(&p, &t) } };
    let o = cmp.unwrap_or_else(|| text.as_str().cmp(w.as_str()));
    match op.as_str() { "equal" => eq(), "notEqual" => !eq(), "greaterThan" => o.is_gt(), "greaterThanOrEqual" => o.is_ge(), "lessThan" => o.is_lt(), _ => o.is_le() }
}

/// What a rule keeps, row by row, for column `c` of rows `r0..=r1`.
pub fn test<'a>(b: &'a Book, s: u32, c: u32, r0: u32, r1: u32, k: &FilterRule) -> Box<dyn Fn(u32) -> bool + 'a> {
    let nums = || (r0..=r1).filter_map(|r| num(b, s, r, c)).collect::<Vec<f64>>();
    match k.clone() {
        FilterRule::Custom { and, a, b: two } => Box::new(move |r| { let x = meets(b, s, r, c, &a); match &two { None => x, Some(y) => if and { x && meets(b, s, r, c, y) } else { x || meets(b, s, r, c, y) } } }),
        FilterRule::Top { top, percent, n } => {
            let mut v = nums(); v.sort_by(|a, b| if top { b.total_cmp(a) } else { a.total_cmp(b) }); let keep = if percent { ((v.len() as f64 * n / 100.0).floor() as usize).max(1) } else { n as usize };
            let line = v.get(keep.min(v.len()).saturating_sub(1)).copied(); Box::new(move |r| match (num(b, s, r, c), line) { (Some(x), Some(l)) => if top { x >= l } else { x <= l }, _ => false })
        }
        FilterRule::Average { above } => { let v = nums(); let m = v.iter().sum::<f64>() / v.len().max(1) as f64; Box::new(move |r| num(b, s, r, c).map_or(false, |x| if above { x > m } else { x < m })) }
        FilterRule::Colour { font, color } => Box::new(move |r| { let y = b.style_of(s, r, c); (if font { y.color } else { y.fill }) == color }),
    }
}
