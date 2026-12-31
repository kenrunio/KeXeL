//! Dates, number formats, and reading what somebody typed.
use crate::value::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{OnceLock, RwLock};

#[derive(Clone, Debug)]
pub struct Locale { pub day_first: bool, pub currency: String, pub am: String, pub pm: String }
static LOC: OnceLock<RwLock<Locale>> = OnceLock::new();
fn loc() -> &'static RwLock<Locale> { LOC.get_or_init(|| RwLock::new(Locale { day_first: true, currency: "₪".into(), am: "am".into(), pm: "pm".into() })) }
pub fn locale() -> Locale { loc().read().unwrap().clone() }
pub fn set_locale(l: Locale) { *loc().write().unwrap() = l }

// ------------------------------------------------------------------ dates
/// Day number to (year, month, day), with Excel's 29 February 1900.
pub fn ymd(serial: f64) -> (i32, u32, u32) {
    // Past 31 December 9999 there are no dates; staying in range keeps the sums below from overflowing.
    let s = if serial.is_finite() { serial.floor().clamp(-1.0, 2_958_465.0) as i64 } else { 0 };
    if s == 60 { return (1900, 2, 29); }
    if s == 0 { return (1900, 1, 0); }
    let z = if s < 60 { s + 1 } else { s } - 25569 + 719468;
    let era = z.div_euclid(146097); let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    ((yoe + era * 400 + (m <= 2) as i64) as i32, m as u32, d as u32)
}
/// Months and days may run over: month 14 is February of the next year.
pub fn serial(y: i32, m: i32, d: i32) -> f64 {
    let t = y as i64 * 12 + m as i64 - 1;
    let (y, m) = (t.div_euclid(12), t.rem_euclid(12) + 1);
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400); let yoe = y2.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5;
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468 + 25569;
    let first = if days < 61 { days - 1 } else { days };
    let s = first + d as i64 - 1;
    // Counting on from a day before March 1900 passes the day that never was.
    (if first < 60 && s >= 60 && days < 61 && !(m == 2 && d == 29) { s + 1 } else { s }) as f64
}
pub fn leap(y: i32) -> bool { y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) }
pub fn month_days(y: i32, m: u32) -> u32 { match m { 2 => 28 + leap(y) as u32, 4 | 6 | 9 | 11 => 30, _ => 31 } }
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

// ---------------------------------------------------------------- general
fn sig(x: f64, digits: usize) -> (String, i32) {
    let s = format!("{:.*e}", digits - 1, x.abs());
    let (m, e) = s.split_once('e').unwrap();
    (m.replace('.', "").trim_end_matches('0').to_string(), e.parse().unwrap())
}
fn plain(neg: bool, d: &str, e: i32) -> String {
    let mut s = String::new(); if neg { s.push('-') }
    if e < 0 { s.push_str("0."); for _ in 0..-e - 1 { s.push('0') } s.push_str(d) }
    else { let k = e as usize + 1; if d.len() <= k { s.push_str(d); for _ in d.len()..k { s.push('0') } } else { s.push_str(&d[..k]); s.push('.'); s.push_str(&d[k..]) } }
    s
}
fn sci(neg: bool, d: &str, e: i32) -> String {
    format!("{}{}{}E{}{:02}", if neg { "-" } else { "" }, &d[..1], if d.len() > 1 { format!(".{}", &d[1..]) } else { String::new() }, if e < 0 { '-' } else { '+' }, e.abs())
}
/// A number as text, to 15 digits.
pub fn general(x: f64) -> String {
    if x == 0.0 || !x.is_finite() { return "0".into(); }
    if x.fract() == 0.0 && x.abs() < 1e15 { return format!("{}", x as i64); }
    let (d, e) = sig(x, 15);
    if e >= 20 || (e < 0 && d.len() as i32 - e > 20) { sci(x < 0.0, &d, e) } else { plain(x < 0.0, &d, e) }
}
/// A number as an ordinary cell shows it: at most 11 characters.
pub fn general_cell(x: f64) -> String {
    if x == 0.0 || !x.is_finite() { return "0".into(); }
    let a = x.abs();
    if a < 1e11 && x.fract() == 0.0 { return format!("{}", x as i64); }
    if a >= 1e11 || a < 1e-9 || (a < 1e-4 && sig(x, 6).0.len() as i32 - sig(x, 6).1 > 10) { let (d, e) = sig(x, 6); return sci(x < 0.0, &d, e); }
    let whole = if a < 1.0 { 1 } else { a.log10().floor() as usize + 1 };
    let s = format!("{:.*}", 10usize.saturating_sub(whole), x);
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

// ----------------------------------------------------------------- reading
/// Read a typed number, percentage, amount, date or time, with the format it suggests.
pub fn parse_number(s: &str) -> Option<(f64, Option<String>)> {
    let t = s.trim();
    if t.is_empty() || !t.contains(|c: char| c.is_ascii_digit()) { return None; }
    let b = t.as_bytes();
    if b.iter().all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'-' | b'+' | b'e' | b'E')) && !t.ends_with(['e', 'E']) { if let Ok(x) = t.parse::<f64>() { if x.is_finite() { return Some((x, (t.contains(['e', 'E'])).then(|| "0.00E+00".into()))); } } }
    money(t).or_else(|| date_time(t))
}
fn money(t: &str) -> Option<(f64, Option<String>)> {
    let l = loc().read().unwrap();
    let (mut t, mut neg) = (t, false);
    if let Some(x) = t.strip_prefix('(').and_then(|x| x.strip_suffix(')')) { t = x.trim(); neg = true }
    let (mut pct, mut cur) = (false, false);
    loop {
        if let Some(x) = t.strip_prefix('-') { if neg { return None; } neg = true; t = x.trim_start() }
        else if let Some(x) = t.strip_prefix('+') { t = x.trim_start() }
        else if let Some(x) = t.strip_prefix(l.currency.as_str()) { if cur { return None; } cur = true; t = x.trim_start() }
        else if let Some(x) = t.strip_suffix('%') { if pct { return None; } pct = true; t = x.trim_end() }
        else if let Some(x) = t.strip_suffix(l.currency.as_str()) { if cur { return None; } cur = true; t = x.trim_end() }
        else { break }
    }
    let comma = t.contains(',');
    let whole = t.split(['.', 'e', 'E']).next()?;
    if comma { let mut g = whole.split(','); let a = g.next()?; if a.is_empty() || a.len() > 3 || !g.all(|x| x.len() == 3) || t[whole.len()..].contains(',') { return None; } }
    let c: String = t.chars().filter(|c| *c != ',').collect();
    if c.is_empty() || !c.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-')) { return None; }
    let mut x: f64 = c.parse().ok()?;
    if pct { x /= 100.0 } if neg { x = -x }
    let dec = c.contains('.');
    let f = if pct { Some(if dec { "0.00%" } else { "0%" }.to_string()) }
        else if cur { Some(format!("\"{}\"#,##0{}", l.currency, if dec { ".00" } else { "" })) }
        else if comma { Some(if dec { "#,##0.00" } else { "#,##0" }.into()) } else { None };
    Some((x, f))
}
fn month_of(s: &str) -> Option<i32> { if s.len() < 3 { return None; } let l = s.to_lowercase(); MONTHS.iter().position(|m| { let m = m.to_lowercase(); m == l || m[..3] == l || (l == "sept" && m == "september") }).map(|i| i as i32 + 1) }
fn date_time(t: &str) -> Option<(f64, Option<String>)> {
    let low = t.to_lowercase();
    if let Some(i) = low.find(':') {
        let st = low[..i].rfind(' ').map_or(0, |k| k + 1);
        let time = clock(low[st..].trim())?;
        if st == 0 { return Some((time, Some(if low.matches(':').count() > 1 { "hh:mm:ss" } else { "hh:mm" }.into()))); }
        let d = date(low[..st].trim())?;
        return Some((d.0 + time, Some(format!("{} hh:mm", d.1))));
    }
    date(&low).map(|d| (d.0, Some(d.1)))
}
fn clock(t: &str) -> Option<f64> {
    let (t, pm) = if let Some(x) = t.strip_suffix("pm") { (x.trim(), Some(true)) } else if let Some(x) = t.strip_suffix("am") { (x.trim(), Some(false)) } else { (t, None) };
    let p: Vec<&str> = t.split(':').collect();
    if p.len() > 3 { return None; }
    let mut h: f64 = p[0].parse::<u32>().ok()? as f64;
    let m: f64 = p.get(1).map_or(Some(0), |x| x.parse::<u32>().ok())? as f64;
    let s: f64 = p.get(2).map_or(Some(0.0), |x| x.parse::<f64>().ok())?;
    if m > 59.0 || s >= 60.0 { return None; }
    if let Some(pm) = pm { if h > 12.0 || h < 1.0 { return None; } h = h % 12.0 + if pm { 12.0 } else { 0.0 } }
    Some((h * 3600.0 + m * 60.0 + s) / 86400.0)
}
fn date(t: &str) -> Option<(f64, String)> {
    let p: Vec<&str> = t.split(|c: char| matches!(c, '/' | '-' | ' ' | ',' | '.')).filter(|x| !x.is_empty()).collect();
    if p.len() < 2 || p.len() > 3 || (t.contains('.') && p.len() < 3) { return None; }
    let day_first = loc().read().unwrap().day_first;
    let n = |s: &str| if s.len() <= 4 && s.bytes().all(|b| b.is_ascii_digit()) { s.parse::<i32>().ok() } else { None };
    let year = |s: &str| n(s).and_then(|y| if s.len() == 4 { Some(y) } else if s.len() <= 2 { Some(if y < 30 { 2000 + y } else { 1900 + y }) } else { None });
    let short = if day_first { "dd/mm/yyyy" } else { "m/d/yyyy" };
    let this_year = || ymd(now()).0;
    let (y, m, d, f) = if let Some(m) = month_of(p[0]) {
        if p.len() == 3 { (year(p[2])?, m, n(p[1])?, "dd-mmm-yy") } else if n(p[1])? > 31 { (year(p[1])?, m, 1, "mmm-yy") } else { (this_year(), m, n(p[1])?, "dd-mmm") }
    } else if let Some(m) = month_of(p[1]) {
        if p.len() == 3 { (year(p[2])?, m, n(p[0])?, "dd-mmm-yy") } else { (this_year(), m, n(p[0])?, "dd-mmm") }
    } else if p.len() == 3 && p[0].len() == 4 { (n(p[0])?, n(p[1])?, n(p[2])?, if t.contains('-') { "yyyy-mm-dd" } else { short }) }
    else {
        if t.contains(' ') { return None; }
        let (a, b) = (n(p[0])?, n(p[1])?);
        if p.len() == 2 { if t.contains('-') && b > 31 { return None; } if p[1].len() == 4 { (b, a, 1, "mmm-yy") } else { let (d, m) = if day_first { (a, b) } else { (b, a) }; (this_year(), m, d, "dd-mmm") } }
        else { let (d, m) = if day_first { (a, b) } else { (b, a) }; (year(p[2])?, m, d, short) }
    };
    if !(1..=12).contains(&m) || d < 1 || d > month_days(y, m as u32) as i32 || !(1900..=9999).contains(&y) { return None; }
    Some((serial(y, m, d), f.into()))
}
/// The clock, in local time, as a day number.
pub fn now() -> f64 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    (t + offset_seconds()) / 86400.0 + 25569.0
}
static OFFSET: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
pub fn set_utc_offset(sec: i64) { OFFSET.store(sec, std::sync::atomic::Ordering::Relaxed) }
fn offset_seconds() -> f64 { OFFSET.load(std::sync::atomic::Ordering::Relaxed) as f64 }

// -------------------------------------------------------------- formatting
#[derive(Clone, Debug, PartialEq)]
enum T { Lit(String), Dig(char), Point, Comma, Pct, Exp(bool), Slash, At, General, Fill(char), Y(usize), M(usize), D(usize), H(usize), Min(usize), S(usize), Frac(usize), Ampm(bool), El(char, usize) }
#[derive(Clone, Debug)]
struct Sec { t: Vec<T>, color: Option<String>, cond: Option<(String, f64)>, date: bool }

fn lex(code: &str) -> Vec<Sec> {
    let c: Vec<char> = code.chars().collect();
    let mut secs = Vec::new();
    let new = || Sec { t: vec![], color: None, cond: None, date: false };
    let mut s = new(); let mut i = 0;
    let lit = |s: &mut Sec, x: &str| if let Some(T::Lit(l)) = s.t.last_mut() { l.push_str(x) } else { s.t.push(T::Lit(x.into())) };
    while i < c.len() {
        let ch = c[i];
        let at = i; let run = |k: char| c[at.min(c.len())..].iter().take_while(|x| x.eq_ignore_ascii_case(&k)).count();
        match ch {
            ';' => { secs.push(std::mem::replace(&mut s, new())); i += 1 }
            '"' => { let mut j = i + 1; let mut x = String::new(); while j < c.len() && c[j] != '"' { x.push(c[j]); j += 1 } lit(&mut s, &x); i = j + 1 }
            '\\' => { if i + 1 < c.len() { lit(&mut s, &c[i + 1].to_string()) } i += 2 }
            '_' => { lit(&mut s, " "); i += 2 }
            '*' => { if i + 1 < c.len() { s.t.push(T::Fill(c[i + 1])) } i += 2 }
            '[' => {
                let j = (i..c.len()).find(|k| c[*k] == ']').unwrap_or(c.len() - 1);
                let x: String = c[i + 1..j].iter().collect(); i = j + 1;
                let l = x.to_lowercase();
                if !l.is_empty() && l.chars().all(|k| k == 'h' || k == 'm' || k == 's') { s.t.push(T::El(l.chars().next().unwrap(), l.len())); s.date = true }
                else if let Some(r) = x.strip_prefix('$') { lit(&mut s, r.split('-').next().unwrap_or("")) }
                else if l.starts_with(['<', '>', '=']) { let k = l.find(|k: char| !"<>=".contains(k)).unwrap_or(l.len()); s.cond = l[k..].parse().ok().map(|n| (l[..k].to_string(), n)) }
                else { s.color = Some(l) }
            }
            '0' | '#' | '?' => { s.t.push(T::Dig(ch)); i += 1 }
            '.' => { if s.date && matches!(s.t.last(), Some(T::S(_) | T::El('s', _))) { i += 1; let n = c[i..].iter().take_while(|x| **x == '0').count(); s.t.push(T::Frac(n)); i += n } else { s.t.push(T::Point); i += 1 } }
            ',' => { if s.t.iter().any(|t| matches!(t, T::Dig(_))) { s.t.push(T::Comma) } else { lit(&mut s, ",") } i += 1 }
            '%' => { s.t.push(T::Pct); i += 1 }
            '@' => { s.t.push(T::At); i += 1 }
            '/' if !s.date => { s.t.push(T::Slash); i += 1 }
            'E' | 'e' if i + 1 < c.len() && matches!(c[i + 1], '+' | '-') => { s.t.push(T::Exp(c[i + 1] == '+')); i += 2 }
            'G' | 'g' if c[i..].iter().take(7).collect::<String>().eq_ignore_ascii_case("general") => { s.t.push(T::General); i += 7 }
            'A' | 'a' if c[i..].iter().take(5).collect::<String>().eq_ignore_ascii_case("am/pm") => { s.t.push(T::Ampm(true)); s.date = true; i += 5 }
            'A' | 'a' if c[i..].iter().take(3).collect::<String>().eq_ignore_ascii_case("a/p") => { s.t.push(T::Ampm(false)); s.date = true; i += 3 }
            'y' | 'Y' => { let n = run('y'); s.t.push(T::Y(n)); s.date = true; i += n }
            'd' | 'D' => { let n = run('d'); s.t.push(T::D(n)); s.date = true; i += n }
            'h' | 'H' => { let n = run('h'); s.t.push(T::H(n)); s.date = true; i += n }
            's' | 'S' => {
                let n = run('s'); s.date = true; i += n;
                if let Some(T::M(k)) = s.t.iter().rev().find(|t| !matches!(t, T::Lit(_))).cloned() { if k <= 2 { let p = s.t.iter().rposition(|t| matches!(t, T::M(_))).unwrap(); s.t[p] = T::Min(k) } }
                s.t.push(T::S(n))
            }
            'm' | 'M' => { let n = run('m'); let after_h = matches!(s.t.iter().rev().find(|t| !matches!(t, T::Lit(_))), Some(T::H(_) | T::El('h', _))); s.t.push(if after_h && n <= 2 { T::Min(n) } else { T::M(n) }); s.date = true; i += n }
            _ => { lit(&mut s, &ch.to_string()); i += 1 }
        }
    }
    secs.push(s); secs
}
thread_local!(static CODES: RefCell<HashMap<String, Rc<Vec<Sec>>>> = Default::default());
fn sections(code: &str) -> Rc<Vec<Sec>> {
    CODES.with(|c| { let mut c = c.borrow_mut(); if let Some(x) = c.get(code) { return x.clone(); } let x = Rc::new(lex(code)); c.insert(code.into(), x.clone()); x })
}
pub fn is_date(code: &str) -> bool { sections(code)[0].date }

/// Text to show, and a colour if the format names one. `None` when it cannot be shown (a negative date, or one past the year 9999).
pub fn format(code: &str, v: &Val, in_cell: bool) -> (Option<String>, Option<String>) {
    let x = match v {
        Val::Num(x) if !x.is_finite() => return (Some("#NUM!".into()), None),
        Val::Num(x) => *x,
        Val::Empty => return (Some(String::new()), None),
        Val::Bool(b) => return (Some(if *b { "TRUE" } else { "FALSE" }.into()), None),
        Val::Err(e) => return (Some(e.text().into()), None),
        Val::Str(s) => {
            let secs = sections(code);
            let sec = if secs.len() >= 4 { &secs[3] } else if secs.len() == 1 && secs[0].t.contains(&T::At) { &secs[0] } else { return (Some(s.to_string()), None) };
            return (Some(sec.t.iter().map(|t| match t { T::At => s.to_string(), T::Lit(l) => l.clone(), _ => String::new() }).collect()), sec.color.clone());
        }
        _ => return (Some(String::new()), None),
    };
    if code.eq_ignore_ascii_case("general") || code.is_empty() { return (Some(if in_cell { general_cell(x) } else { general(x) }), None); }
    let secs = sections(code);
    let conds = secs.iter().any(|s| s.cond.is_some());
    let mut neg = x < 0.0;
    let sec = if conds {
        let ok = |s: &Sec| s.cond.as_ref().map_or(true, |(o, n)| match o.as_str() { "<" => x < *n, "<=" => x <= *n, ">" => x > *n, ">=" => x >= *n, "=" => x == *n, _ => x != *n });
        match secs.iter().find(|s| ok(s)) { Some(s) => s, None => return (Some("#".repeat(8)), None) }
    } else {
        let k = secs.len();
        if k >= 2 && neg { neg = false; &secs[1] } else if k >= 3 && x == 0.0 { &secs[2] } else { &secs[0] }
    };
    let s = if sec.date { if x < 0.0 || x >= 2_958_466.0 { None } else { Some(date_text(sec, x)) } } else { Some(number_text(sec, x.abs(), neg, in_cell)) };
    (s, sec.color.clone())
}
fn date_text(sec: &Sec, x: f64) -> String {
    let frac = sec.t.iter().find_map(|t| if let T::Frac(n) = t { Some(*n) } else { None }).unwrap_or(0);
    let unit = 10f64.powi(frac as i32);
    // Round to the smallest unit shown, so 59.9995 seconds carries over.
    let ticks = (x * 86400.0 * unit).round();
    let secs = (ticks / unit).floor(); let sub = ticks - secs * unit;
    let day = (secs / 86400.0).floor(); let t = (secs - day * 86400.0) as i64;
    let (y, m, d) = ymd(day); let (h, mi, s) = (t / 3600, t / 60 % 60, t % 60);
    let ap = sec.t.iter().any(|t| matches!(t, T::Ampm(_)));
    let l = loc().read().unwrap();
    let mut o = String::new();
    let two = |v: i64, n: usize| if n >= 2 { format!("{v:02}") } else { v.to_string() };
    for t in &sec.t {
        match t {
            T::Lit(x) => o.push_str(x),
            T::Y(n) => o.push_str(&if *n <= 2 { format!("{:02}", y % 100) } else { y.to_string() }),
            T::M(n) => match n { 1 | 2 => o.push_str(&two(m as i64, *n)), 3 => o.push_str(&MONTHS[m as usize - 1][..3]), 5 => o.push_str(&MONTHS[m as usize - 1][..1]), _ => o.push_str(MONTHS[m as usize - 1]) },
            T::D(n) => match n { 1 | 2 => o.push_str(&two(d as i64, *n)), _ => { let w = DAYS[(day as i64 - 1).rem_euclid(7) as usize]; o.push_str(if *n == 3 { &w[..3] } else { w }) } },
            T::H(n) => o.push_str(&two(if ap { (h + 11) % 12 + 1 } else { h }, *n)),
            T::Min(n) => o.push_str(&two(mi, *n)), T::S(n) => o.push_str(&two(s, *n)),
            T::Frac(n) => if *n > 0 { o.push_str(&format!(".{:0w$}", sub as i64, w = n)) },
            T::Ampm(long) => { let w = if h < 12 { &l.am } else { &l.pm }; if *long { o.push_str(w) } else { o.extend(w.chars().next()) } }
            T::El(k, n) => { let v = match k { 'h' => (secs / 3600.0).floor(), 'm' => (secs / 60.0).floor(), _ => secs } as i64; o.push_str(&format!("{:0w$}", v, w = n)) }
            T::Slash => o.push('/'), T::Point => o.push('.'), T::Comma => o.push(','), T::Dig(c) => o.push(*c), _ => {}
        }
    }
    o
}
fn number_text(sec: &Sec, mut x: f64, neg: bool, in_cell: bool) -> String {
    let t = &sec.t;
    let sign = if neg { "-" } else { "" };
    if t.contains(&T::General) { return sign.to_string() + &t.iter().map(|k| match k { T::General => if in_cell { general_cell(x) } else { general(x) }, T::Lit(l) => l.clone(), _ => String::new() }).collect::<String>(); }
    for k in t { if *k == T::Pct { x *= 100.0 } }
    if t.contains(&T::Slash) && t.iter().any(|k| matches!(k, T::Dig(_))) { return sign.to_string() + &fraction(t, x); }
    let last = t.iter().rposition(|k| matches!(k, T::Dig(_)));
    let Some(last) = last else { return if t.is_empty() { sign.to_string() } else { sign.to_string() + &t.iter().map(|k| match k { T::Lit(l) => l.clone(), T::Pct => "%".into(), T::At => general(x), T::Point => ".".into(), T::Fill(_) => " ".into(), _ => String::new() }).collect::<String>() } };
    let exp = t.iter().position(|k| matches!(k, T::Exp(_)));
    let point = t.iter().position(|k| *k == T::Point);
    // Commas after the last digit divide by a thousand; a comma between digits groups.
    let end = exp.unwrap_or(t.len());
    let lastm = t[..end].iter().rposition(|k| matches!(k, T::Dig(_))).unwrap_or(last);
    let group = t[..point.unwrap_or(lastm).min(lastm)].contains(&T::Comma);
    let after = |i: usize| t[i + 1..].iter().take_while(|k| **k == T::Comma).count();
    let intlast = t[..point.unwrap_or(end)].iter().rposition(|k| matches!(k, T::Dig(_)));
    let scale = after(lastm) + if lastm != intlast.unwrap_or(lastm) { intlast.map_or(0, after) } else { 0 };
    x /= 1000f64.powi(scale as i32);
    let decs = point.map_or(0, |p| t[p..end].iter().filter(|k| matches!(k, T::Dig(_))).count());
    let ints: Vec<usize> = (0..point.unwrap_or(end)).filter(|i| matches!(t[*i], T::Dig(_))).collect();
    let mut e10 = 0i32;
    if exp.is_some() && x != 0.0 {
        let w = ints.len().max(1) as i32;
        e10 = x.log10().floor() as i32; e10 = e10.div_euclid(w) * w;
        x /= 10f64.powi(e10);
        if round_dec(x, decs) >= 10f64.powi(w) { x /= 10f64.powi(w); e10 += w }
    }
    let s = format!("{:.*}", decs, round_dec(x, decs));
    let (ip, fp) = s.split_once('.').unwrap_or((&s, ""));
    let ip = if ip == "0" { "" } else { ip };
    let zero = ip.is_empty() && fp.bytes().all(|b| b == b'0') && e10 == 0;
    let mut o = String::new();
    // Digits are placed from the right, so the first placeholder takes whatever is left over.
    let digs: Vec<char> = ip.chars().collect();
    let place = |k: usize, c: char| -> String { // k: position counted from the right
        let mut r = String::new();
        let mut put = |pos: usize, ch: char| { r.push(ch); if group && pos % 3 == 0 && pos > 0 { r.push(',') } };
        if k + 1 == ints.len() { for p in (k + 1..digs.len()).rev() { put(p, digs[digs.len() - 1 - p]) } }
        if k < digs.len() { put(k, digs[digs.len() - 1 - k]) } else if c == '0' { put(k, '0') } else if c == '?' { r.push(' ') }
        r
    };
    if ints.is_empty() && !ip.is_empty() { o.push_str(ip) }
    let (mut ni, mut nf) = (0, 0);
    let fd: Vec<char> = fp.chars().collect();
    let shown = fd.iter().rposition(|c| *c != '0').map_or(0, |p| p + 1);
    let mut i = 0;
    while i < t.len() {
        match &t[i] {
            T::Dig(c) if i < end => {
                if point.map_or(true, |p| i < p) { o.push_str(&place(ints.len() - 1 - ni, *c)); ni += 1 }
                else { if nf < fd.len() && (nf < shown || *c == '0') { o.push(fd[nf]) } else if *c == '?' { o.push(' ') } nf += 1 }
            }
            T::Dig(_) => {}
            T::Point => o.push('.'), T::Pct => o.push('%'),
            T::Lit(l) => o.push_str(l), T::Fill(c) => if in_cell { o.push('\u{1}'); o.push(*c) },
            T::Exp(plus) => {
                let w = t[i..].iter().filter(|k| matches!(k, T::Dig(_))).count();
                o.push('E'); if e10 < 0 { o.push('-') } else if *plus { o.push('+') }
                o.push_str(&format!("{:0w$}", e10.abs(), w = w));
            }
            _ => {}
        }
        i += 1;
    }
    if neg && !zero { format!("-{o}") } else { o }
}
/// Round halves away from zero, allowing for numbers like 1.005 that are stored a hair low.
/// Numbers this big have no decimals to round, and rounding them could overflow to infinity.
pub fn round_dec(x: f64, d: usize) -> f64 { if !x.is_finite() || x.abs() >= 1e15 { return x; } crate::funcs::math::round_half(x, d as i32) }
fn fraction(t: &[T], x: f64) -> String {
    let sl = t.iter().position(|k| *k == T::Slash).unwrap();
    // The numerator is the run of digits just before the slash; anything earlier is the whole part.
    let mut a = sl; while a > 0 && matches!(t[a - 1], T::Dig(_)) { a -= 1 }
    let mut b = sl + 1; while b < t.len() && matches!(t[b], T::Dig(_)) { b += 1 }
    let whole = t[..a].iter().any(|k| matches!(k, T::Dig(_)));
    let fixed: Option<i64> = if b == sl + 1 { if let Some(T::Lit(l)) = t.get(b) { l.trim().parse().ok() } else { None } } else { None };
    let (ip, f) = if whole { (x.floor(), x.fract()) } else { (0.0, x) };
    let (mut n, mut d) = (0i64, 1i64);
    if let Some(k) = fixed { d = k; n = (f * k as f64).round() as i64 }
    else { // Continued fractions, as Excel does: the simplest close fraction, not the closest of all.
        let max = 10i64.pow((b - sl - 1).min(9) as u32); let (mut h0, mut k0, mut h1, mut k1, mut r) = (0i64, 1i64, 1i64, 0i64, f);
        loop { let a = (r + 1e-9).floor(); let (h, k) = (a as i64 * h1 + h0, a as i64 * k1 + k0); if k >= max { break; } h0 = h1; k0 = k1; h1 = h; k1 = k; n = h; d = k; let fr = r - a; if fr.abs() < 1e-9 || (f - h as f64 / k as f64).abs() < 1e-10 { break; } r = 1.0 / fr }
        if n == 0 && f * max as f64 > 0.5 * max as f64 / (max - 1) as f64 { d = (max - 1).min((1.0 / f).round() as i64); n = 1 } }
    let mut ip = ip; if whole && n == d { ip += 1.0; n = 0 }
    let mut o = String::new(); let mut done = false;
    for k in &t[..a] { match k { T::Dig(c) => if !done { done = true; if ip != 0.0 || n == 0 || *c == '0' { o.push_str(&general(ip)) } else if *c == '?' { o.push(' ') } }, T::Lit(l) => o.push_str(l), _ => {} } }
    let (wn, wd) = (sl - a, b - sl - 1);
    let q = t[a..sl].contains(&T::Dig('?'));
    if n == 0 && whole { o.push_str(&" ".repeat(wn + 1 + wd)) }
    else { let ns = n.to_string(); if q { o.push_str(&" ".repeat(wn.saturating_sub(ns.len()))) } o.push_str(&ns); o.push('/'); let ds = d.to_string(); o.push_str(&ds); if q && fixed.is_none() { o.push_str(&" ".repeat(wd.saturating_sub(ds.len()))) } }
    for k in &t[if fixed.is_some() { b + 1 } else { b }..] { if let T::Lit(l) = k { o.push_str(l) } }
    o
}
