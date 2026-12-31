//! Text, and dates and times.
use super::math::{ok, opt, round_half};
use super::*;
use crate::eval::{num, text, truth};
use crate::numfmt::{self, leap, month_days, serial, ymd};

fn chars(v: &Val) -> Result<Vec<char>, E> { Ok(text(v)?.chars().collect()) }
fn st(c: &[char]) -> R { Ok(c.iter().collect::<String>().into()) }
fn count(a: &[Val], i: usize) -> Result<usize, E> { let n = opt(a, i, if a.len() > i { 0.0 } else { 1.0 })?.trunc(); if n < 0.0 { Err(E::Value) } else { Ok(n.min(40000.0) as usize) } }
fn grouped(x: f64, d: i32, commas: bool) -> String { let f = format!("{}{}", if commas { "#,##0" } else { "0" }, if d > 0 { format!(".{}", "0".repeat(d as usize)) } else { String::new() }); numfmt::format(&f, &Val::Num(round_half(x, d)), false).0.unwrap() }
fn split(a: &[Val], after: bool) -> R {
    let (t, d) = (text(&a[0])?, text(&a[1])?); let n = opt(a, 2, 1.0)?.trunc(); if n == 0.0 { return Err(E::Value); }
    let ci = opt(a, 3, 0.0)? != 0.0; let (h, k) = if ci { (t.to_lowercase(), d.to_lowercase()) } else { (t.to_string(), d.to_string()) };
    let at: Vec<usize> = if k.is_empty() { vec![0] } else { h.match_indices(&k).map(|x| x.0).collect() };
    let i = if n > 0.0 { at.get(n as usize - 1) } else { at.len().checked_sub(-n as usize).and_then(|i| at.get(i)) };
    match i { Some(i) => Ok(if after { &t[i + d.len()..] } else { &t[..*i] }.into()), None => a.get(5).cloned().ok_or(E::NA) }
}
/// The pattern in argument `p`, ignoring case when argument `case` is 1. Kept once made, as a formula filled
/// down a column asks for the same one again and again.
fn pattern(a: &[Val], p: usize, case: usize) -> Result<regex::Regex, E> {
    thread_local! { static MADE: std::cell::RefCell<Vec<(String, bool, regex::Regex)>> = Default::default(); }
    let src = text(&a[p])?; let fold = match a.get(case) { Some(v) => num(v)? == 1.0, None => false };
    MADE.with(|m| { let mut m = m.borrow_mut(); if let Some(x) = m.iter().find(|x| *x.0 == *src && x.1 == fold) { return Ok(x.2.clone()); }
        let r = regex::RegexBuilder::new(&src).case_insensitive(fold).size_limit(1 << 22).build().map_err(|_| E::Value)?; if m.len() > 64 { m.remove(0); } m.push((src.to_string(), fold, r.clone())); Ok(r) })
}
fn day(v: &Val) -> Result<f64, E> { let d = num(v)?.floor(); if !(0.0..2958466.0).contains(&d) { Err(E::Num) } else { Ok(d) } }
fn wday(d: f64) -> i64 { (d as i64 - 1).rem_euclid(7) } // Sunday is 0
fn weekend(v: Option<&Val>) -> Result<[bool; 7], E> { // from Sunday
    let mut w = [false; 7];
    match v { None | Some(Val::Empty) => { w[0] = true; w[6] = true }
        Some(Val::Str(s)) => { if s.len() != 7 || s.contains(|c| c != '0' && c != '1') || &**s == "1111111" { return Err(E::Value); } for (i, c) in s.chars().enumerate() { w[(i + 1) % 7] = c == '1' } }
        Some(v) => { let n = num(v)? as usize; match n { 1..=7 => { w[(n + 5) % 7] = true; w[(n + 6) % 7] = true } 11..=17 => w[n - 11] = true, _ => return Err(E::Num) } } }
    Ok(w)
}
fn holidays(ev: &Ev, v: Option<&Val>) -> Result<std::collections::HashSet<i64>, E> { match v { None => Ok(Default::default()), Some(v) => Ok(ev.nums(std::slice::from_ref(v))?.iter().map(|x| *x as i64).collect()) } }
fn network(a: f64, b: f64, w: [bool; 7], h: std::collections::HashSet<i64>) -> R { let (lo, hi, g) = if a <= b { (a, b, 1.0) } else { (b, a, -1.0) }; let mut n = 0.0; let mut d = lo; while d <= hi { if !w[wday(d) as usize] && !h.contains(&(d as i64)) { n += 1.0 } d += 1.0 } ok(g * n) }
fn workday(mut d: f64, n: f64, w: [bool; 7], h: std::collections::HashSet<i64>) -> R { let s = n.signum(); let mut k = n.abs().trunc(); while k > 0.0 { d += s; if !(0.0..2958466.0).contains(&d) { return Err(E::Num); } if !w[wday(d) as usize] && !h.contains(&(d as i64)) { k -= 1.0 } } ok(d) }
pub fn add_months(d: f64, n: i32) -> f64 { let (y, m, dd) = ymd(d); let t = y * 12 + m as i32 - 1 + n; let (y, m) = (t.div_euclid(12), t.rem_euclid(12) + 1); serial(y, m, dd.min(month_days(y, m as u32)) as i32) }
pub fn days360(a: f64, b: f64, eu: bool) -> f64 {
    let ((y1, m1, mut d1), (y2, m2, mut d2)) = (ymd(a), ymd(b));
    if eu { d1 = d1.min(30); d2 = d2.min(30) } else { if d1 == month_days(y1, m1) && (d1 == 31 || m1 == 2) { d1 = 30 } if d2 == 31 && d1 >= 30 { d2 = 30 } }
    ((y2 - y1) * 360 + (m2 as i32 - m1 as i32) * 30 + d2 as i32 - d1 as i32) as f64
}
/// A value as ARRAYTOTEXT and VALUETOTEXT write it: strict puts text in quotes, as a formula would need.
fn as_text(v: &Val, strict: bool) -> Result<String, E> { Ok(match v { Val::Str(s) if strict => format!("\"{}\"", s.replace('"', "\"\"")), Val::Err(e) => e.text().to_string(), v => text(v)?.to_string() }) }
pub fn yearfrac(a: f64, b: f64, basis: i32) -> Result<f64, E> {
    let (a, b) = if a > b { (b, a) } else { (a, b) };
    Ok(match basis {
        0 => { let ((y1, m1, mut d1), (y2, m2, mut d2)) = (ymd(a), ymd(b)); let last = |y, m, d| m == 2 && d == month_days(y, 2); if last(y1, m1, d1) && last(y2, m2, d2) { d2 = 30 } if last(y1, m1, d1) { d1 = 30 } if d2 == 31 && d1 >= 30 { d2 = 30 } if d1 == 31 { d1 = 30 } ((y2 - y1) * 360 + (m2 as i32 - m1 as i32) * 30 + d2 as i32 - d1 as i32) as f64 / 360.0 }
        1 => { let ((y1, m1, d1), (y2, m2, d2)) = (ymd(a), ymd(b));
            let len = if y1 == y2 { 365.0 + leap(y1) as u8 as f64 } else if y2 == y1 + 1 && (m2, d2) <= (m1, d1) { 365.0 + ((leap(y1) && (m1, d1) <= (2, 29)) || (leap(y2) && (m2, d2) >= (2, 29))) as u8 as f64 } else { (serial(y2 + 1, 1, 1) - serial(y1, 1, 1)) / (y2 - y1 + 1) as f64 };
            (b - a) / len }
        2 => (b - a) / 360.0, 3 => (b - a) / 365.0, 4 => days360(a, b, true) / 360.0, _ => return Err(E::Num) })
}
fn iso_week(d: f64) -> f64 { let th = d - ((wday(d) + 6) % 7) as f64 + 3.0; let (y, _, _) = ymd(th); ((th - serial(y, 1, 1)) / 7.0).floor() + 1.0 }

pub(crate) fn add(r: &mut Reg) {
    r.e("LEFT(text,[num_chars])", ALL, |_, a| { let c = chars(&a[0])?; st(&c[..count(a, 1)?.min(c.len())]) }, "Characters from the start.");
    r.e("RIGHT(text,[num_chars])", ALL, |_, a| { let c = chars(&a[0])?; st(&c[c.len() - count(a, 1)?.min(c.len())..]) }, "Characters from the end.");
    r.e("MID(text,start_num,num_chars)", ALL, |_, a| { let c = chars(&a[0])?; let (s, n) = (num(&a[1])?.trunc(), num(&a[2])?.trunc()); if s < 1.0 || n < 0.0 { return Err(E::Value); } let s = (s as usize - 1).min(c.len()); st(&c[s..(s + n.min(40000.0) as usize).min(c.len())]) }, "Characters from the middle.");
    r.e("LEN(text)", ALL, |_, a| ok(text(&a[0])?.encode_utf16().count() as f64), "How many characters.");
    r.e("UPPER(text)", ALL, |_, a| Ok(text(&a[0])?.to_uppercase().into()), "Capital letters.");
    r.e("LOWER(text)", ALL, |_, a| Ok(text(&a[0])?.to_lowercase().into()), "Small letters.");
    r.e("PROPER(text)", ALL, |_, a| { let mut o = String::new(); let mut p = false; for c in text(&a[0])?.chars() { if p { o.extend(c.to_lowercase()) } else { o.extend(c.to_uppercase()) } p = c.is_alphabetic() } Ok(o.into()) }, "A capital at the start of each word.");
    r.e("TRIM(text)", ALL, |_, a| Ok(text(&a[0])?.split(' ').filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ").into()), "Removes extra spaces.");
    r.e("CLEAN(text)", ALL, |_, a| Ok(text(&a[0])?.chars().filter(|c| *c as u32 >= 32).collect::<String>().into()), "Removes characters that do not print.");
    fn seek(a: &[Val], fold: bool) -> R {
        let (mut f, mut t) = (chars(&a[0])?, chars(&a[1])?); let s = opt(a, 2, 1.0)?.trunc(); if s < 1.0 || s as usize > t.len() + 1 { return Err(E::Value); }
        if fold { f = f.iter().flat_map(|c| c.to_lowercase()).collect(); t = t.iter().map(|c| c.to_lowercase().next().unwrap()).collect() }
        let wild = fold && f.iter().any(|c| matches!(c, '*' | '?' | '~')); if wild { f.push('*') }
        for i in s as usize - 1..=t.len() { if if wild { cond::wild(&f, &t[i..]) } else { t[i..].starts_with(&f) } { return ok(i as f64 + 1.0); } }
        Err(E::Value)
    }
    r.e("FIND(find_text,within_text,[start_num])", ALL, |_, a| seek(a, false), "Position of one text in another, capitals mattering.");
    r.e("SEARCH(find_text,within_text,[start_num])", ALL, |_, a| seek(a, true), "Position of one text in another.");
    r.e("SUBSTITUTE(text,old_text,new_text,[instance_num])", ALL, |_, a| { let (t, o, n) = (text(&a[0])?, text(&a[1])?, text(&a[2])?); if o.is_empty() { return Ok(t.to_string().into()); } match a.get(3) { None => Ok(t.replace(&*o, &n).into()), Some(k) => { let k = num(k)?; if k < 1.0 { return Err(E::Value); } Ok(match t.match_indices(&*o).nth(k as usize - 1) { Some((i, _)) => format!("{}{}{}", &t[..i], n, &t[i + o.len()..]), None => t.to_string() }.into()) } } }, "Swaps one text for another.");
    r.e("REPLACE(old_text,start_num,num_chars,new_text)", ALL, |_, a| { let c = chars(&a[0])?; let (s, n) = (num(&a[1])?, num(&a[2])?); if s < 1.0 || n < 0.0 { return Err(E::Value); } let s = (s as usize - 1).min(c.len()); let e = (s + n as usize).min(c.len()); Ok(format!("{}{}{}", c[..s].iter().collect::<String>(), text(&a[3])?, c[e..].iter().collect::<String>()).into()) }, "Swaps characters by position.");
    r.e("REPT(text,number_times)", ALL, |_, a| { let t = text(&a[0])?; let n = num(&a[1])?.trunc(); if n < 0.0 || n * t.len() as f64 > 32767.0 { Err(E::Value) } else { Ok(t.repeat(n as usize).into()) } }, "Repeats text.");
    r.e("CONCATENATE(text1,[text2],...)", ALL, |_, a| { let mut o = String::new(); for x in a { o.push_str(&text(x)?) } Ok(o.into()) }, "Joins texts.");
    r.e("ARRAYTOTEXT(array,[format])", 0, |ev, a| { let strict = a.get(1).map_or(Ok(0.0), num)? != 0.0; let cols = match &a[0] { Val::Arr(x) => x.cols, Val::Ref(q) => q.cols() as usize, _ => 1 }.max(1); let mut o: Vec<String> = vec![]; ev.each(&a[0], &mut |v, _| { o.push(as_text(v, strict)?); Ok(()) })?;
        let s = if strict { format!("{{{}}}", o.chunks(cols).map(|r| r.join(",")).collect::<Vec<_>>().join(";")) } else { o.join(", ") }; if s.len() > 32767 { return Err(E::Value); } Ok(s.into()) }, "The values of a range as one text.");
    r.e("VALUETOTEXT(value,[format])", ALL, |_, a| Ok(as_text(&a[0], a.get(1).map_or(Ok(0.0), num)? != 0.0)?.into()), "A value as text.");
    r.e("CONCAT(text1,[text2],...)", 0, |ev, a| { let mut o = String::new(); for x in a { ev.each(x, &mut |v, _| { o.push_str(&text(v)?); Ok(()) })? } if o.len() > 32767 { return Err(E::Value); } Ok(o.into()) }, "Joins texts and ranges.");
    r.e("TEXTJOIN(delimiter,ignore_empty,text1,...)", 3, |ev, a| { let (d, ig) = (text(&a[0])?, truth(&a[1])?); let mut o: Vec<String> = vec![]; for x in &a[2..] { ev.each(x, &mut |v, _| { let t = text(v)?; if !ig || !t.is_empty() { o.push(t.to_string()) } Ok(()) })? } let s = o.join(&d); if s.len() > 32767 { return Err(E::Value); } Ok(s.into()) }, "Joins texts with something between them.");
    r.e("TEXTBEFORE(text,delimiter,[instance_num],[match_mode],[match_end],[if_not_found])", ALL, |_, a| split(a, false), "Text before a marker.");
    r.e("TEXTAFTER(text,delimiter,[instance_num],[match_mode],[match_end],[if_not_found])", ALL, |_, a| split(a, true), "Text after a marker.");
    r.e("TEXTSPLIT(text,col_delimiter,[row_delimiter],[ignore_empty],[match_mode],[pad_with])", 0b111011, |_, a| {
        let t = text(&a[0])?; let ig = match a.get(3) { Some(v) => truth(v)?, None => false };
        let cut = |t: &str, d: Option<&Val>| -> Result<Vec<String>, E> { match d { None | Some(Val::Empty) => Ok(vec![t.into()]), Some(d) => { let d = text(d)?; if d.is_empty() { return Err(E::Value); } Ok(t.split(&*d).filter(|x| !ig || !x.is_empty()).map(|x| x.into()).collect()) } } };
        let rows = cut(&t, a.get(2))?.iter().map(|x| cut(x, a.get(1))).collect::<Result<Vec<_>, _>>()?; let w = rows.iter().map(|x| x.len()).max().unwrap_or(0); let pad = a.get(5).cloned().unwrap_or(Val::Err(E::NA));
        Ok(Arr::new(rows.len(), w, rows.iter().flat_map(|x| (0..w).map(|i| x.get(i).map_or(pad.clone(), |s| s.as_str().into())).collect::<Vec<_>>()).collect()))
    }, "Splits text into cells.");
    // Regular expressions: Excel's three, and Google Sheets' REGEXMATCH. Case matters unless the last argument is 1.
    r.e("REGEXTEST(text,pattern,[case_sensitivity])", ALL, |_, a| Ok(pattern(a, 1, 2)?.is_match(&text(&a[0])?).into()), "Does the text match the pattern?");
    r.e("REGEXMATCH(text,pattern)", ALL, |_, a| Ok(pattern(a, 1, 9)?.is_match(&text(&a[0])?).into()), "Does the text match the pattern? (as in Google Sheets)");
    r.e("REGEXEXTRACT(text,pattern,[return_mode],[case_sensitivity])", 0b1011, |_, a| {
        let (t, p) = (text(&a[0])?, pattern(a, 1, 3)?); let mode = opt(a, 2, 0.0)?.trunc();
        match mode as i64 {
            0 => p.find(&t).map(|m| Val::str(m.as_str())).ok_or(E::NA),
            1 => { let v: Vec<Val> = p.find_iter(&t).map(|m| Val::str(m.as_str())).collect(); if v.is_empty() { Err(E::NA) } else { Ok(Arr::new(v.len(), 1, v)) } }
            2 => { let c = p.captures(&t).ok_or(E::NA)?; let v: Vec<Val> = (1..c.len()).map(|i| Val::str(c.get(i).map_or("", |m| m.as_str()))).collect(); if v.is_empty() { Ok(Val::str(c.get(0).unwrap().as_str())) } else { Ok(Arr::new(1, v.len(), v)) } }
            _ => Err(E::Value),
        }
    }, "The part of the text that matches the pattern: the first match, every match, or the first match's groups.");
    r.e("REGEXREPLACE(text,pattern,replacement,[occurrence],[case_sensitivity])", 0b10111, |_, a| {
        let (t, p, w) = (text(&a[0])?, pattern(a, 1, 4)?, text(&a[2])?); let n = opt(a, 3, 0.0)?.trunc() as i64;
        if n == 0 { return Ok(p.replace_all(&t, &*w).into_owned().into()); }
        let all: Vec<_> = p.find_iter(&t).collect(); let i = if n > 0 { n as usize - 1 } else { match all.len().checked_sub((-n) as usize) { Some(i) => i, None => return Ok(Val::Str(t)) } };
        let Some(m) = all.get(i) else { return Ok(Val::Str(t)) }; let mut o = String::new(); o.push_str(&t[..m.start()]); if let Some(c) = p.captures_at(&t, m.start()) { c.expand(&w, &mut o) } o.push_str(&t[m.end()..]); Ok(o.into())
    }, "The text with what matches the pattern replaced; $1 puts back a group.");
    // Google Sheets' SPLIT and JOIN. Excel has TEXTSPLIT and TEXTJOIN instead.
    r.e("SPLIT(text,delimiter,[split_by_each],[remove_empty_text])", 0, |_, a| {
        let (t, d) = (text(&a[0])?, text(&a[1])?); if d.is_empty() { return Err(E::Value); } let each = match a.get(2) { Some(v) => truth(v)?, None => true }; let drop = match a.get(3) { Some(v) => truth(v)?, None => true };
        let parts: Vec<&str> = if each { t.split(|c: char| d.contains(c)).collect() } else { t.split(&*d).collect() }; let v: Vec<Val> = parts.into_iter().filter(|x| !drop || !x.is_empty()).map(|x| match x.trim().parse::<f64>() { Ok(n) if !x.trim().is_empty() => Val::Num(n), _ => Val::str(x) }).collect();
        if v.is_empty() { Err(E::Value) } else { Ok(Arr::new(1, v.len(), v)) }
    }, "Splits text into cells across: by each character given, or by the whole delimiter.");
    r.e("JOIN(delimiter,value_or_array1,...)", 1, |ev, a| { let d = text(&a[0])?; let mut o: Vec<String> = vec![]; for x in &a[1..] { ev.each(x, &mut |v, _| { o.push(text(v)?.to_string()); Ok(()) })? } Ok(o.join(&d).into()) }, "Joins values with a delimiter between (as in Google Sheets).");
    r.e("EXACT(text1,text2)", ALL, |_, a| Ok((text(&a[0])? == text(&a[1])?).into()), "Are two texts the same, capitals included?");
    const CP: [u32; 32] = [0x20AC, 0x81, 0x201A, 0x192, 0x201E, 0x2026, 0x2020, 0x2021, 0x2C6, 0x2030, 0x160, 0x2039, 0x152, 0x8D, 0x17D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x2DC, 0x2122, 0x161, 0x203A, 0x153, 0x9D, 0x17E, 0x178];
    r.e("CHAR(number)", ALL, |_, a| { let n = num(&a[0])?.trunc(); if !(1.0..256.0).contains(&n) { return Err(E::Value); } let n = n as u32; Ok(char::from_u32(if (128..160).contains(&n) { CP[n as usize - 128] } else { n }).unwrap().to_string().into()) }, "The character with a code.");
    r.e("CODE(text)", ALL, |_, a| { let c = text(&a[0])?.chars().next().ok_or(E::Value)? as u32; ok(if c < 256 { c } else { CP.iter().position(|x| *x == c).map_or(63, |i| i as u32 + 128) } as f64) }, "The code of the first character.");
    r.e("UNICHAR(number)", ALL, |_, a| char::from_u32(num(&a[0])? as u32).filter(|c| *c != '\0').map(|c| c.to_string().into()).ok_or(E::Value), "The Unicode character with a number.");
    r.e("UNICODE(text)", ALL, |_, a| ok(text(&a[0])?.chars().next().ok_or(E::Value)? as u32 as f64), "Unicode number of the first character.");
    r.e("VALUE(text)", ALL, |_, a| ok(match &a[0] { Val::Bool(_) => return Err(E::Value), v => num(v)? }), "Turns text into a number.");
    r.e("NUMBERVALUE(text,[decimal_separator],[group_separator])", ALL, |_, a| { let d = a.get(1).map_or(Ok(".".into()), text)?; let g = a.get(2).map_or(Ok(",".into()), text)?; let mut t = text(&a[0])?.replace(' ', "").replace(&*g, "").replace(&*d, "."); let mut p = 1.0; while t.ends_with('%') { t.pop(); p /= 100.0 } if t.is_empty() { return ok(0.0); } ok(t.parse::<f64>().map_err(|_| E::Value)? * p) }, "Reads a number written with other separators.");
    r.e("T(value)", ALL, |_, a| match &a[0] { Val::Str(_) => Ok(a[0].clone()), Val::Err(e) => Err(*e), _ => Ok("".into()) }, "The value if it is text.");
    r.e("DOLLAR(number,[decimals])", ALL, |_, a| { let (x, d) = (num(&a[0])?, opt(a, 1, 2.0)? as i32); Ok(format!("{}{}{}", if round_half(x, d) < 0.0 { "-" } else { "" }, numfmt::locale().currency, grouped(x.abs(), d, true)).into()) }, "A number as money text.");
    r.e("FIXED(number,[decimals],[no_commas])", ALL, |_, a| Ok(grouped(num(&a[0])?, opt(a, 1, 2.0)? as i32, !(a.len() > 2 && truth(&a[2])?)).into()), "A number as text with set decimals.");
    r.e("TEXT(value,format_text)", ALL, |_, a| { let v = match &a[0] { Val::Err(e) => return Err(*e), Val::Empty => Val::Num(0.0), Val::Str(s) => numfmt::parse_number(s).map_or(a[0].clone(), |x| Val::Num(x.0)), v => v.clone() }; let f = text(&a[1])?; if f.is_empty() { return Ok("".into()); } numfmt::format(&f, &v, false).0.map(Val::from).ok_or(E::Value) }, "A number written in a format.");
    r.e("ENCODEURL(text)", ALL, |_, a| Ok(text(&a[0])?.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>().into()), "Text made safe for a web address.");
}
pub(crate) fn dates(r: &mut Reg) {
    r.e("DATE(year,month,day)", ALL, |_, a| { let (y, m, d) = (num(&a[0])?.trunc(), num(&a[1])?.trunc(), num(&a[2])?.trunc()); if !(0.0..10000.0).contains(&y) || m.abs() > 1e5 || d.abs() > 1e7 { return Err(E::Num); } let s = serial(if y < 1900.0 { y as i32 + 1900 } else { y as i32 }, m as i32, d as i32); if !(0.0..2958466.0).contains(&s) { Err(E::Num) } else { ok(s) } }, "A date from its parts.");
    r.e("YEAR(serial_number)", ALL, |_, a| ok(ymd(day(&a[0])?).0 as f64), "Year of a date.");
    r.e("MONTH(serial_number)", ALL, |_, a| ok(ymd(day(&a[0])?).1 as f64), "Month of a date.");
    r.e("DAY(serial_number)", ALL, |_, a| ok(ymd(day(&a[0])?).2 as f64), "Day of a date.");
    fn secs(v: &Val) -> Result<i64, E> { let x = num(v)?; if x < 0.0 { return Err(E::Num); } Ok(((x - x.floor()) * 86400.0 + 1e-6).round() as i64 % 86400) }
    r.e("HOUR(serial_number)", ALL, |_, a| ok((secs(&a[0])? / 3600) as f64), "Hour of a time.");
    r.e("MINUTE(serial_number)", ALL, |_, a| ok((secs(&a[0])? / 60 % 60) as f64), "Minute of a time.");
    r.e("SECOND(serial_number)", ALL, |_, a| ok((secs(&a[0])? % 60) as f64), "Second of a time.");
    r.e("TIME(hour,minute,second)", ALL, |_, a| { let t = num(&a[0])?.trunc() * 3600.0 + num(&a[1])?.trunc() * 60.0 + num(&a[2])?.trunc(); if t < 0.0 { Err(E::Num) } else { ok((t % 86400.0) / 86400.0) } }, "A time from its parts.");
    r.e("NOW()", 0, |_, _| ok(numfmt::now()), "The date and time now.");
    r.e("TODAY()", 0, |_, _| ok(numfmt::now().floor()), "Today's date.");
    r.e("WEEKDAY(serial_number,[return_type])", ALL, |_, a| { let w = wday(day(&a[0])?); ok(match opt(a, 1, 1.0)? as i32 { 1 => w + 1, 2 => (w + 6) % 7 + 1, 3 => (w + 6) % 7, k @ 11..=17 => (w - (k as i64 - 10) + 7) % 7 + 1, _ => return Err(E::Num) } as f64) }, "Day of the week, as a number.");
    r.e("WEEKNUM(serial_number,[return_type])", ALL, |_, a| { let d = day(&a[0])?; let s = match opt(a, 1, 1.0)? as i32 { 1 | 17 => 0, 2 | 11 => 1, k @ 12..=16 => k as i64 - 10, 21 => return ok(iso_week(d)), _ => return Err(E::Num) }; let j = serial(ymd(d).0, 1, 1); ok(((d - j + ((wday(j) - s + 7) % 7) as f64) / 7.0).floor() + 1.0) }, "Week of the year.");
    r.e("ISOWEEKNUM(date)", ALL, |_, a| ok(iso_week(day(&a[0])?)), "ISO week of the year.");
    r.e("EDATE(start_date,months)", ALL, |_, a| ok(add_months(day(&a[0])?, num(&a[1])? as i32)), "The same day some months away.");
    r.e("EOMONTH(start_date,months)", ALL, |_, a| { let (y, m, _) = ymd(day(&a[0])?); ok(serial(y, m as i32 + num(&a[1])? as i32 + 1, 1) - 1.0) }, "Last day of a month some months away.");
    r.e("DATEDIF(start_date,end_date,unit)", ALL, |_, a| {
        let (s, e) = (day(&a[0])?, day(&a[1])?); if s > e { return Err(E::Num); } let ((y1, m1, d1), (y2, m2, d2)) = (ymd(s), ymd(e)); let mo = (y2 - y1) * 12 + m2 as i32 - m1 as i32 - (d2 < d1) as i32;
        ok(match text(&a[2])?.to_uppercase().as_str() { "Y" => (mo / 12) as f64, "M" => mo as f64, "D" => e - s, "YM" => (mo % 12) as f64, "MD" => if d2 >= d1 { (d2 - d1) as f64 } else { e - serial(y2, m2 as i32 - 1, d1 as i32) }, "YD" => { let k = serial(y2, m1 as i32, d1 as i32); if k <= e { e - k } else { e - serial(y2 - 1, m1 as i32, d1 as i32) } } _ => return Err(E::Num) })
    }, "Time between dates in years, months or days.");
    r.e("DAYS(end_date,start_date)", ALL, |_, a| ok(day(&a[0])? - day(&a[1])?), "Days between two dates.");
    r.e("DAYS360(start_date,end_date,[method])", ALL, |_, a| ok(days360(day(&a[0])?, day(&a[1])?, a.len() > 2 && truth(&a[2])?)), "Days between dates in a 360-day year.");
    r.e("YEARFRAC(start_date,end_date,[basis])", ALL, |_, a| ok(yearfrac(day(&a[0])?, day(&a[1])?, opt(a, 2, 0.0)? as i32)?), "Years between two dates, with fractions.");
    r.e("NETWORKDAYS(start_date,end_date,[holidays])", 3, |ev, a| network(day(&a[0])?, day(&a[1])?, weekend(None)?, holidays(ev, a.get(2))?), "Working days between two dates.");
    r.e("NETWORKDAYS.INTL(start_date,end_date,[weekend],[holidays])", 7, |ev, a| network(day(&a[0])?, day(&a[1])?, weekend(a.get(2))?, holidays(ev, a.get(3))?), "Working days, with your own weekend.");
    r.e("WORKDAY(start_date,days,[holidays])", 3, |ev, a| workday(day(&a[0])?, num(&a[1])?, weekend(None)?, holidays(ev, a.get(2))?), "The date some working days away.");
    r.e("WORKDAY.INTL(start_date,days,[weekend],[holidays])", 7, |ev, a| workday(day(&a[0])?, num(&a[1])?, weekend(a.get(2))?, holidays(ev, a.get(3))?), "The date some working days away, with your own weekend.");
    r.e("DATEVALUE(date_text)", ALL, |_, a| { let t = text(&a[0])?; match numfmt::parse_number(&t) { Some((x, Some(f))) if numfmt::is_date(&f) => ok(x.floor()), _ => Err(E::Value) } }, "Turns text into a date.");
    r.e("TIMEVALUE(time_text)", ALL, |_, a| { let t = text(&a[0])?; match numfmt::parse_number(&t) { Some((x, Some(f))) if numfmt::is_date(&f) => ok(x.fract()), _ => Err(E::Value) } }, "Turns text into a time.");
}
