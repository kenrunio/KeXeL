use crate::{charts, BUILTIN, LINES};
use engine::ast::{self, Expr};
use engine::book::{CondRule, NameDef, Style};
use engine::*;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::HashMap;
use std::io::Read;
use std::sync::Arc;

pub struct Opened { pub book: Book, /** What is in the file that this program cannot keep, in plain words. */ pub lost: Vec<String>, /** Formulas shown at their last value only. */ pub frozen: usize }
type Res<T> = Result<T, String>;
type Zip<'a> = zip::ZipArchive<std::io::Cursor<&'a [u8]>>;

fn part(z: &mut Zip, n: &str) -> Option<String> { let mut f = z.by_name(n.trim_start_matches('/')).ok()?; let mut v = Vec::new(); f.by_ref().take(4 << 30).read_to_end(&mut v).ok()?; let s = String::from_utf8(v).ok()?; Some(s.strip_prefix('\u{feff}').map(|x| x.to_string()).unwrap_or(s)) }
pub(crate) fn at(e: &BytesStart, k: &str) -> Option<String> { e.attributes().flatten().find(|a| a.key.as_ref() == k.as_bytes() || a.key.local_name().as_ref() == k.as_bytes() && k == "id" ).and_then(|a| a.unescape_value().ok().map(|v| v.into_owned())) }
pub(crate) fn num<T: std::str::FromStr>(e: &BytesStart, k: &str) -> Option<T> { at(e, k)?.parse().ok() }
fn on(e: &BytesStart, k: &str) -> bool { matches!(at(e, k).as_deref(), Some("1" | "true")) }
/// Walk a document: `f(name, element, text)`, once on each start and once on each end (with the text inside).
pub(crate) fn walk(x: &str, f: &mut dyn FnMut(&str, Option<&BytesStart>, &str)) {
    let mut r = Reader::from_str(x); let mut t = String::new();
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => { t.clear(); let n = e.local_name(); f(std::str::from_utf8(n.as_ref()).unwrap_or(""), Some(&e), "") }
            Ok(Event::Empty(e)) => { t.clear(); let n = e.local_name(); let n = std::str::from_utf8(n.as_ref()).unwrap_or(""); f(n, Some(&e), ""); f(n, None, "") }
            Ok(Event::Text(e)) => t.push_str(&e.decode().unwrap_or_default()),
            Ok(Event::CData(e)) => t.push_str(&String::from_utf8_lossy(&e)),
            Ok(Event::GeneralRef(e)) => { let n = String::from_utf8_lossy(&e).to_string(); match n.as_str() { "amp" => t.push('&'), "lt" => t.push('<'), "gt" => t.push('>'), "quot" => t.push('"'), "apos" => t.push('\''), k => if let Some(c) = k.strip_prefix("#x").and_then(|h| u32::from_str_radix(h, 16).ok()).or_else(|| k.strip_prefix('#').and_then(|d| d.parse().ok())).and_then(char::from_u32) { t.push(c) } } }
            Ok(Event::End(e)) => { let n = e.local_name(); f(std::str::from_utf8(n.as_ref()).unwrap_or(""), None, &t); t.clear() }
            Ok(Event::Eof) | Err(_) => return, _ => {}
        }
    }
}
/// Excel writes control characters as _x000D_.
fn plain_text(s: &str) -> String { if !s.contains("_x") { return s.into(); } let mut o = String::new(); let mut r = s; while let Some(i) = r.find("_x") { o.push_str(&r[..i]); let k = &r[i..]; if k.len() >= 7 && k.is_char_boundary(7) && k.as_bytes()[6] == b'_' { if let Some(c) = u32::from_str_radix(&k[2..6], 16).ok().and_then(char::from_u32) { if c != '\r' { o.push(c) } r = &k[7..]; continue; } } o.push_str("_x"); r = &k[2..] } o + r }

pub(crate) const INDEXED: [u32; 64] = [0, 0xFFFFFF, 0xFF0000, 0xFF00, 0xFF, 0xFFFF00, 0xFF00FF, 0xFFFF, 0, 0xFFFFFF, 0xFF0000, 0xFF00, 0xFF, 0xFFFF00, 0xFF00FF, 0xFFFF, 0x800000, 0x8000, 0x80, 0x808000, 0x800080, 0x8080, 0xC0C0C0, 0x808080, 0x9999FF, 0x993366, 0xFFFFCC, 0xCCFFFF, 0x660066, 0xFF8080, 0x66CC, 0xCCCCFF, 0x80, 0xFF00FF, 0xFFFF00, 0xFFFF, 0x800080, 0x800000, 0x8080, 0xFF, 0xCCFF, 0xCCFFFF, 0xCCFFCC, 0xFFFF99, 0x99CCFF, 0xFF99CC, 0xCC99FF, 0xFFCC99, 0x3366FF, 0x33CCCC, 0x99CC00, 0xFFCC00, 0xFF9900, 0xFF6600, 0x666699, 0x969696, 0x3366, 0x339966, 0x3300, 0x333300, 0x993300, 0x993366, 0x333399, 0x333333];
pub(crate) fn tinted(c: u32, t: f64) -> u32 { let f = |x: u32| { let x = x as f64; (if t < 0.0 { x * (1.0 + t) } else { x + (255.0 - x) * t }).round().clamp(0.0, 255.0) as u32 }; f(c >> 16 & 255) << 16 | f(c >> 8 & 255) << 8 | f(c & 255) }
fn color(e: &BytesStart, theme: &[u32]) -> Option<u32> {
    let c = if let Some(r) = at(e, "rgb") { u32::from_str_radix(r.get(r.len().saturating_sub(6)..)?, 16).ok()? } else if let Some(t) = num::<usize>(e, "theme") { *theme.get(match t { 0 => 1, 1 => 0, 2 => 3, 3 => 2, t => t })? } else { *INDEXED.get(num::<usize>(e, "indexed")?)? };
    Some(tinted(c, num(e, "tint").unwrap_or(0.0)))
}
struct Looks { cells: Vec<Style>, diffs: Vec<(Option<u32>, Option<u32>)> }
fn looks(x: &str, theme: &[u32]) -> Looks {
    let mut fmts: HashMap<u32, String> = BUILTIN.iter().map(|(k, v)| (*k, v.to_string())).collect();
    if !engine::numfmt::locale().day_first { fmts.insert(14, "m/d/yyyy".into()); fmts.insert(22, "m/d/yyyy h:mm".into()); }
    let (mut fonts, mut fills, mut borders, mut cells, mut diffs): (Vec<Style>, Vec<Option<u32>>, Vec<[(u8, u32); 4]>, Vec<Style>, Vec<(Option<u32>, Option<u32>)>) = (vec![], vec![], vec![], vec![], vec![]);
    let mut path: Vec<String> = vec![]; let mut solid = false;
    walk(x, &mut |n, e, _| {
        let Some(e) = e else { path.pop(); return }; path.push(n.into()); let up = |k: usize| path.len().checked_sub(k + 1).map_or("", |i| path[i].as_str());
        let dx = path.iter().any(|p| p == "dxf");
        match n {
            "numFmt" if !dx => if let (Some(i), Some(c)) = (num(e, "numFmtId"), at(e, "formatCode")) { fmts.insert(i, c); },
            "font" if up(1) == "fonts" => fonts.push(Style::default()), "fill" if up(1) == "fills" => fills.push(None), "border" if up(1) == "borders" => borders.push([(0, 0); 4]), "dxf" => diffs.push((None, None)),
            "patternFill" => solid = dx || !matches!(at(e, "patternType").as_deref(), Some("none") | None),
            "fgColor" if solid && !dx => if let Some(f) = fills.last_mut() { *f = color(e, theme) },
            "bgColor" if dx => if let Some(d) = diffs.last_mut() { d.0 = color(e, theme) }, "fgColor" if dx => if let Some(d) = diffs.last_mut() { d.0 = d.0.or(color(e, theme)) },
            "color" if dx && up(1) == "font" => if let Some(d) = diffs.last_mut() { d.1 = color(e, theme) },
            _ if dx => {}
            _ if up(1) == "font" => if let Some(f) = fonts.last_mut() { let yes = !matches!(at(e, "val").as_deref(), Some("0" | "false" | "none")); match n { "b" => f.bold = yes, "i" => f.italic = yes, "u" => f.underline = yes, "strike" => f.strike = yes, "sz" => f.size = (num::<f64>(e, "val").unwrap_or(11.0) * 10.0) as u32, "name" => f.font = at(e, "val").unwrap_or_default(), "color" => f.color = color(e, theme), _ => {} } },
            "left" | "right" | "top" | "bottom" if up(1) == "border" => if let Some(b) = borders.last_mut() { let k = ["left", "right", "top", "bottom"].iter().position(|x| *x == n).unwrap(); let s = at(e, "style").unwrap_or_default(); b[k].0 = match s.as_str() { "" | "none" => 0, "hair" => 6, s if s.contains("ash") => 5, s => LINES.iter().position(|l| *l == s).unwrap_or(1) as u8 } },
            "color" if up(2) == "border" => if let Some(b) = borders.last_mut() { if let Some(k) = ["left", "right", "top", "bottom"].iter().position(|x| *x == up(1)) { b[k].1 = color(e, theme).unwrap_or(0) } },
            "xf" if up(1) == "cellXfs" => { let mut s = fonts.get(num(e, "fontId").unwrap_or(0)).cloned().unwrap_or_default(); s.fill = fills.get(num(e, "fillId").unwrap_or(0)).copied().flatten(); s.border = borders.get(num(e, "borderId").unwrap_or(0)).copied().unwrap_or([(0, 0); 4]); s.fmt = fmts.get(&num(e, "numFmtId").unwrap_or(0)).cloned().unwrap_or("General".into()); cells.push(s) }
            "alignment" if path.iter().any(|p| p == "cellXfs") => if let Some(s) = cells.last_mut() { s.h = match at(e, "horizontal").as_deref() { Some("left") => 1, Some("center" | "centerContinuous") => 2, Some("right") => 3, _ => 0 }; s.v = match at(e, "vertical").as_deref() { Some("center") => 1, Some("top") => 2, _ => 0 }; s.wrap = on(e, "wrapText"); s.indent = num(e, "indent").unwrap_or(0); s.turn = num(e, "textRotation").unwrap_or(0) },
            _ => {}
        }
    });
    Looks { cells, diffs }
}
fn range(s: u32, t: &str) -> Option<Rect> { let t = t.replace('$', ""); let (a, b) = t.split_once(':').unwrap_or((&t, &t)); if let (Some(p), Some(q)) = (parse_a1(a), parse_a1(b)) { return Some(Rect::new(s, p.0, p.1, q.0, q.1)); } if let (Some(p), Some(q)) = (col_index(a), col_index(b)) { return Some(Rect::new(s, 0, p, MAX_ROW - 1, q)); } let (p, q) = (a.parse::<u32>().ok()?, b.parse::<u32>().ok()?); (p > 0 && q > 0).then(|| Rect::new(s, p - 1, 0, q - 1, MAX_COL - 1)) }
fn rels(z: &mut Zip, p: &str) -> HashMap<String, (String, String)> { let mut m = HashMap::new(); if let Some(x) = part(z, p) { walk(&x, &mut |n, e, _| if let (Some(e), "Relationship") = (e, n) { if let (Some(i), Some(t)) = (at(e, "Id"), at(e, "Target")) { m.insert(i, (t, at(e, "Type").unwrap_or_default())); } }) } m }
fn join(base: &str, t: &str) -> String { if let Some(t) = t.strip_prefix('/') { return t.into(); } let mut v: Vec<&str> = base.split('/').collect(); v.pop(); for p in t.split('/') { if p == ".." { v.pop(); } else { v.push(p) } } v.join("/") }

pub fn open_xlsx(data: &[u8]) -> Res<Opened> {
    if data.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) { return crate::xls::open_xls(data); }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(|_| "This is not an Excel workbook, or it is damaged.")?;
    let files: Vec<String> = z.file_names().map(|s| s.to_string()).collect(); let has = |p: &str| files.iter().any(|f| f.starts_with(p));
    let mut lost: Vec<String> = [("xl/pivotTables/", "pivot tables"), ("xl/vbaProject.bin", "macros"), ("xl/chartsheets/", "chart sheets"), ("xl/externalLinks/", "links to other workbooks"), ("xl/slicers/", "slicers")].iter().filter(|x| has(x.0)).map(|x| x.1.to_string()).collect();
    let root = rels(&mut z, "_rels/.rels").into_values().find(|r| r.1.ends_with("/officeDocument")).map_or("xl/workbook.xml".into(), |r| r.0.trim_start_matches('/').to_string());
    let wb = part(&mut z, &root).ok_or("This is not an Excel workbook, or it is damaged.")?;
    let rel = rels(&mut z, &join(&root, &format!("_rels/{}.rels", root.rsplit('/').next().unwrap())));
    let find = |k: &str| rel.values().find(|r| r.1.ends_with(k)).map(|r| join(&root, &r.0));
    let mut theme = vec![0, 0xFFFFFF, 0x1F497D, 0xEEECE1, 0x4F81BD, 0xC0504D, 0x9BBB59, 0x8064A2, 0x4BACC6, 0xF79646, 0x0000FF, 0x800080];
    if let Some(x) = find("/theme").and_then(|p| part(&mut z, &p)) { let mut inside = false; let mut got = vec![]; walk(&x, &mut |n, e, _| match (n, e) { ("clrScheme", Some(_)) => inside = true, ("clrScheme", None) => inside = false, ("srgbClr", Some(e)) if inside => got.push(at(e, "val")), ("sysClr", Some(e)) if inside => got.push(at(e, "lastClr")), _ => {} }); if got.len() == 12 { for (i, c) in got.iter().enumerate() { if let Some(c) = c.as_ref().and_then(|c| u32::from_str_radix(c, 16).ok()) { theme[i] = c } } } }
    let look = find("/styles").and_then(|p| part(&mut z, &p)).map_or(Looks { cells: vec![], diffs: vec![] }, |x| looks(&x, &theme));
    let mut people: HashMap<String, String> = HashMap::new(); if let Some(x) = find("/person").and_then(|p| part(&mut z, &p)) { walk(&x, &mut |n, e, _| if let ("person", Some(e)) = (n, e) { if let (Some(i), Some(d)) = (at(e, "id"), at(e, "displayName")) { people.insert(i, d); } }) }
    let mut shared: Vec<String> = vec![];
    if let Some(x) = find("/sharedStrings").and_then(|p| part(&mut z, &p)) { let mut cur = String::new(); let mut ph = false; walk(&x, &mut |n, e, t| match (n, e) { ("si", Some(_)) => cur.clear(), ("rPh", e) => ph = e.is_some(), ("t", None) if !ph => cur.push_str(t), ("si", None) => shared.push(plain_text(&cur)), _ => {} }) }

    let mut settled = vec![]; let mut b = Book::empty(); b.accel = crate::card(); let mut frozen = 0; let mut sheets = vec![]; let mut names = vec![]; let mut tied: HashMap<String, String> = HashMap::new(); let mut old_dates = false; let mut nm: (String, bool) = Default::default(); let mut manual = false; let mut nloc: Option<usize> = None; let mut prints: Vec<(String, usize, String)> = vec![];
    walk(&wb, &mut |n, e, t| match (n, e) { ("sheet", Some(e)) => sheets.push((at(e, "name").unwrap_or_default(), at(e, "id").unwrap_or_default(), at(e, "state"))), ("workbookPr", Some(e)) => old_dates = on(e, "date1904"), ("calcPr", Some(e)) => manual = at(e, "calcMode").as_deref() == Some("manual"), ("definedName", Some(e)) => { nm = (at(e, "name").unwrap_or_default(), at(e, "localSheetId").is_some()); nloc = num(e, "localSheetId") } ("definedName", None) => if matches!(nm.0.as_str(), "_xlnm.Print_Area" | "_xlnm.Print_Titles") { if let Some(i) = nloc { prints.push((nm.0.clone(), i, t.to_string())) } } else if nm.0.starts_with("_ks_chart") || nm.0.starts_with("_xlchart") { tied.insert(nm.0.clone(), t.to_string()); } else if !nm.0.starts_with("_xl") { names.push((nm.0.clone(), t.to_string(), nm.1)) }, _ => {} });
    let first_names: Vec<String> = sheets.iter().map(|s| s.0.clone()).collect();
    sheets.retain(|s| rel.get(&s.1).map_or(false, |r| r.1.ends_with("/worksheet"))); if sheets.is_empty() { return Err("There are no worksheets in this file.".into()); }
    let ids: Vec<u32> = sheets.iter().map(|s| b.new_sheet(&s.0)).collect(); if let Some(x) = look.cells.first() { b.normal(&x.font, x.size) } let styles: Vec<u32> = look.cells.iter().map(|s| b.style_id(s)).collect();
    for (i, sh) in sheets.iter().enumerate() { if matches!(sh.2.as_deref(), Some("hidden" | "veryHidden")) && sheets.iter().enumerate().any(|(k, x)| k != i && x.2.as_deref().map_or(true, |t| t == "visible")) { b.sheet_mut(ids[i]).hidden = true } }
    names.sort_by_key(|n| n.2); for (n, t, _) in names { if b.st.names.contains_key(&n.to_lowercase()) { continue; } match b.parse(&t, 0, 0) { Ok(e) => { let text = format!("={}", b.print(&e, 0, 0, ast::Style::Screen)); b.st.names.insert(n.to_lowercase(), NameDef { name: n, expr: Arc::new(e), text }); } Err(_) => lost.push(format!("the name {n}")) } }
    for (k, i, t) in &prints { if let Some(p) = first_names.get(*i).and_then(|n| sheets.iter().position(|s| &s.0 == n)) { let s = ids[p]; crate::page::read_name(b.sheet_mut(s), s, k, t) } }
    let mut drawn: Vec<(u32, Vec<charts::Item>, HashMap<String, (String, String)>, String)> = vec![];
    for (i, sh) in sheets.iter().enumerate() {
        let path = join(&root, &rel[&sh.1].0); let Some(mut x) = part(&mut z, &path) else { continue };
        let links = rels(&mut z, &join(&path, &format!("_rels/{}.rels", path.rsplit('/').next().unwrap()))); let s = ids[i];
        // Tables, each in a file of its own. A table's filter is read as the sheet's, where the sheet has none.
        { let mut ps: Vec<&(String, String)> = links.values().filter(|r| r.1.ends_with("/table")).collect(); ps.sort();
            for p in ps { let Some(tx) = part(&mut z, &join(&path, &p.0)) else { continue }; let mut t: Option<engine::store::Table> = None;
                walk(&tx, &mut |n, e, _| match (n, e) {
                    ("table", Some(e)) => if let Some(q) = at(e, "ref").and_then(|r| range(s, &r)) { t = Some(engine::store::Table { name: at(e, "displayName").or_else(|| at(e, "name")).unwrap_or_default(), area: q, head: num::<u32>(e, "headerRowCount") != Some(0), totals: num::<u32>(e, "totalsRowCount").unwrap_or(0) > 0, style: String::new(), stripes: false, cols: vec![] }) },
                    ("tableColumn", Some(e)) => if let Some(t) = &mut t { t.cols.push(at(e, "name").unwrap_or_default().replace("_x000a_", "\n")) },
                    ("tableStyleInfo", Some(e)) => if let Some(t) = &mut t { t.style = at(e, "name").unwrap_or_default(); t.stripes = on(e, "showRowStripes") },
                    _ => {} });
                let Some(t) = t.filter(|t| !t.name.is_empty() && b.table(&t.name).is_none()) else { continue };
                if !x.contains("<autoFilter") { if let (Some(a), Some(z)) = (tx.find("<autoFilter"), tx.find("</autoFilter>")) { if a < z { if let Some(end) = x.rfind("</worksheet>") { x.insert_str(end, &tx[a..z + 13]) } } } else if let Some(a) = tx.find("<autoFilter") { if let (Some(z), Some(end)) = (tx[a..].find("/>"), x.rfind("</worksheet>")) { x.insert_str(end, &tx[a..a + z + 2]) } } }
                b.sheet_mut(s).tables.push(t) } } let shift = if old_dates { 1462.0 } else { 0.0 };
        if let Some(p) = links.values().find(|r| r.1.ends_with("/drawing")).map(|r| join(&path, &r.0)) { if let Some(x) = part(&mut z, &p) { let r = rels(&mut z, &join(&p, &format!("_rels/{}.rels", p.rsplit('/').next().unwrap()))); drawn.push((s, charts::drawing(&x), r, p)) } }
        // Comments with replies, then notes (a thread's cell also has a note, for older Excel; the thread wins).
        if let Some(p) = links.values().find(|r| r.1.ends_with("/threadedComment")).map(|r| join(&path, &r.0)) { if let Some(x) = part(&mut z, &p) { let t = crate::threads::read(&x, &people, |r| parse_a1(r)); b.sheet_mut(s).threads = t } }
        // Notes live in their own file.
        if let Some(p) = links.values().find(|r| r.1.ends_with("/comments")).map(|r| join(&path, &r.0)) { if let Some(x) = part(&mut z, &p) { let mut cell = None; let mut txt = String::new(); walk(&x, &mut |n, e, t| match (n, e) { ("comment", Some(e)) => { cell = at(e, "ref").and_then(|r| parse_a1(&r)); txt.clear() } ("t", None) => txt.push_str(t), ("comment", None) => if let Some(c) = cell { if !b.sheet(s).unwrap().threads.contains_key(&c) { b.sheet_mut(s).notes.insert(c, txt.clone()); } }, _ => {} }) } }
        let mut row = 0u32; let mut nextc = 0u32; let mut cell = (0u32, 0u32); let mut kind = String::new(); let mut val: Option<String> = None; let mut inline = String::new();
        let mut fa: Option<(Option<String>, Option<u32>, Option<String>)> = None; let mut ftext: Option<String> = None; let mut sharedf: HashMap<u32, u32> = HashMap::new(); let mut rule: Option<(String, Option<usize>, Option<String>, Option<String>)> = None; let mut area = String::new(); let mut parts: Vec<String> = vec![]; let mut colors: Vec<u32> = vec![]; let mut odd = false; let mut pick: Option<u32> = None; let mut brk_rows = true; let mut spark: Option<(String, u32, Option<Rect>)> = None; let mut dv: Option<(String, String, bool)> = None; let mut dv_more: (String, (String, String), (String, String)) = Default::default(); let mut f2 = String::new(); let mut f1 = String::new();
        walk(&x, &mut |n, e, t| match (n, e) {
            ("row", Some(e)) => { row = num::<u32>(e, "r").map_or(row + 1, |r| r); nextc = 0; if let Some(h) = num::<f32>(e, "ht") { if on(e, "customHeight") { b.sheet_mut(s).heights.insert(row - 1, h * 4.0 / 3.0); } } if on(e, "hidden") { Arc::make_mut(&mut b.sheet_mut(s).hidden_rows).insert(row - 1); } if let Some(l) = num::<u8>(e, "outlineLevel").filter(|l| *l > 0) { Arc::make_mut(&mut b.sheet_mut(s).levels_rows).insert(row - 1, l.min(7)); } if on(e, "collapsed") { Arc::make_mut(&mut b.sheet_mut(s).shut_rows).insert(row - 1); } }
            ("c", Some(e)) => { cell = at(e, "r").and_then(|r| parse_a1(&r)).unwrap_or((row.max(1) - 1, nextc)); nextc = cell.1 + 1; kind = at(e, "t").unwrap_or_default(); val = None; inline.clear(); fa = None; ftext = None; if let Some(k) = num::<usize>(e, "s") { if let Some(id) = styles.get(k) { if *id != 0 { b.sheet_mut(s).col_mut(cell.1).set_style(cell.0, *id) } } } }
            ("sparklineGroup", Some(e)) => spark = Some((match at(e, "type").as_deref() { Some("column") => "col", Some("stacked") => "win", _ => "line" }.into(), 0x0067a2, None)), ("sparklineGroup", None) => spark = None,
            ("colorSeries", Some(e)) => if let (Some(k), Some(c)) = (&mut spark, color(e, &theme)) { k.1 = c }, ("f", None) if spark.is_some() => spark.as_mut().unwrap().2 = charts::cells_of(&b, t).ok().flatten(),
            ("sqref", None) if spark.is_some() => { let k = spark.as_ref().unwrap(); if let (Some(q), Some(c)) = (k.2, parse_a1(t)) { b.sheet_mut(s).sparks.insert(c, engine::chart::Spark { kind: k.0.clone(), data: q, color: k.1 }); } }
            ("f", Some(e)) if rule.is_none() => fa = Some((at(e, "t"), num(e, "si"), at(e, "ref"))), ("f", None) if rule.is_none() => ftext = Some(t.to_string()), ("v", None) => val = Some(t.to_string()), ("t", None) => inline.push_str(t),
            ("c", None) => {
                let v = match (kind.as_str(), &val) { ("s", Some(v)) => shared.get(v.parse::<usize>().unwrap_or(usize::MAX)).map_or(Val::Empty, |x| Val::str(x)), ("inlineStr", _) => Val::str(plain_text(&inline)), ("str", Some(v)) => Val::str(plain_text(v)), ("b", Some(v)) => Val::Bool(v == "1"), ("e", Some(v)) => Val::Err(E::parse(v).unwrap_or(E::Value)), ("d", Some(v)) => engine::numfmt::parse_number(&v.replace('T', " ")).map_or(Val::str(v), |x| Val::Num(x.0)), (_, Some(v)) => v.trim().parse::<f64>().map_or(Val::Empty, |x| if shift != 0.0 && styles_date(&b, s, cell) { Val::Num(x + shift) } else { Val::Num(x) }), _ => Val::Empty };
                if let Some((t, si, r)) = &fa {
                    let text = ftext.clone().unwrap_or_default(); let mut id = None;
                    if t.as_deref() == Some("shared") && text.is_empty() { id = si.and_then(|k| sharedf.get(&k).copied()) }
                    if id.is_none() && !text.is_empty() {
                        let arr = t.as_deref() == Some("array"); let text = text.replace("_xlfn.ANCHORARRAY", "ANCHORARRAY");
                        let e = match b.parse(&text, cell.0, cell.1) { Ok(e) if t.as_deref() != Some("dataTable") => { if e.supplied() { frozen += 1 } ast::implicit(anchor(e), arr) } _ => { frozen += 1; Expr::Raw(Arc::from(text)) } };
                        let k = b.intern(e); if let (Some("shared"), Some(si)) = (t.as_deref(), si) { sharedf.insert(*si, k); } id = Some(k);
                        if arr { if let Some(q) = r.as_ref().and_then(|r| range(s, r)) { if !q.is_cell() { b.sheet_mut(s).spills.push(q) } } }
                    }
                    if let Some(k) = id { b.sheet_mut(s).col_mut(cell.1).set_form(cell.0, k) }
                }
                if !matches!(v, Val::Empty) { b.put(s, cell.0, cell.1, &v) }
            }
            ("col", Some(e)) => { let (a, z) = (num::<u32>(e, "min").unwrap_or(1).max(1), num::<u32>(e, "max").unwrap_or(1).min(MAX_COL)); let w = num::<f32>(e, "width"); for c in a..=z.min(a + 2000) { if let Some(w) = w { if on(e, "customWidth") || w != 9.140625 { b.sheet_mut(s).widths.insert(c - 1, (w * 7.0 + 0.5).floor()); } } if on(e, "hidden") { Arc::make_mut(&mut b.sheet_mut(s).hidden_cols).insert(c - 1); } if let Some(l) = num::<u8>(e, "outlineLevel").filter(|l| *l > 0) { Arc::make_mut(&mut b.sheet_mut(s).levels_cols).insert(c - 1, l.min(7)); } if on(e, "collapsed") { Arc::make_mut(&mut b.sheet_mut(s).shut_cols).insert(c - 1); } } }
            ("sheetView", Some(e)) => { if matches!(at(e, "showGridLines").as_deref(), Some("0" | "false")) { b.sheet_mut(s).gridlines_off = true } if on(e, "rightToLeft") { b.sheet_mut(s).rtl = true } },
            ("pane", Some(e)) => if at(e, "state").map_or(false, |k| k.starts_with("frozen")) { b.sheet_mut(s).freeze = (num::<f64>(e, "ySplit").unwrap_or(0.0) as u32, num::<f64>(e, "xSplit").unwrap_or(0.0) as u32) },
            ("protectedRange", Some(e)) => { let n = at(e, "name").unwrap_or_default(); let note = if n.strip_prefix("Protected").map_or(false, |d| d.chars().all(|c| c.is_ascii_digit())) { String::new() } else { n }; for q in at(e, "sqref").unwrap_or_default().split(' ').filter_map(|r| range(s, r)) { b.sheet_mut(s).locks.push(engine::store::Lock { area: q, note: note.clone() }) } }
            ("mergeCell", Some(e)) => if let Some(q) = at(e, "ref").and_then(|r| range(s, &r)) { b.sheet_mut(s).merges.push(q) }, ("autoFilter", Some(e)) => b.sheet_mut(s).filter = at(e, "ref").and_then(|r| range(s, &r)),
            ("filterColumn", Some(e)) => pick = num(e, "colId"),
            ("customFilters", Some(e)) => if let Some(c) = pick { b.sheet_mut(s).conds.push((c, engine::store::FilterRule::Custom { and: on(e, "and"), a: (String::new(), String::new()), b: None })) },
            ("customFilter", Some(e)) => if let Some((_, engine::store::FilterRule::Custom { a, b: two, .. })) = b.sheet_mut(s).conds.last_mut() { let p = (at(e, "operator").unwrap_or_else(|| "equal".into()), at(e, "val").unwrap_or_default()); if a.0.is_empty() { *a = p } else { *two = Some(p) } },
            ("top10", Some(e)) => if let Some(c) = pick { b.sheet_mut(s).conds.push((c, engine::store::FilterRule::Top { top: !matches!(at(e, "top").as_deref(), Some("0" | "false")), percent: on(e, "percent"), n: num(e, "val").unwrap_or(10.0) })) },
            ("dynamicFilter", Some(e)) => if let (Some(c), Some(t)) = (pick, at(e, "type")) { if t.ends_with("Average") { b.sheet_mut(s).conds.push((c, engine::store::FilterRule::Average { above: t == "aboveAverage" })) } },
            ("colorFilter", Some(e)) => if let Some(c) = pick { let font = matches!(at(e, "cellColor").as_deref(), Some("0" | "false")); let d = num::<usize>(e, "dxfId").and_then(|d| look.diffs.get(d).copied()).unwrap_or((None, None)); b.sheet_mut(s).conds.push((c, engine::store::FilterRule::Colour { font, color: if font { d.1 } else { d.0 } })) }, ("filters", Some(e)) => if let Some(c) = pick { b.sheet_mut(s).picks.push((c, if on(e, "blank") { vec![String::new()] } else { vec![] })) }, ("filter", Some(e)) => if let (Some(l), Some(v)) = (b.sheet_mut(s).picks.last_mut(), at(e, "val")) { l.1.push(v) },
            ("hyperlink", Some(e)) => if let (Some(c), Some(u)) = (at(e, "ref").and_then(|r| range(s, &r)), at(e, "id").and_then(|i| links.get(&i)).map(|l| l.0.clone())) { b.sheet_mut(s).links.insert((c.r0, c.c0), u); },
            ("conditionalFormatting", Some(e)) => area = at(e, "sqref").unwrap_or_default(), ("cfRule", Some(e)) => { rule = Some((at(e, "type").unwrap_or_default(), num(e, "dxfId"), at(e, "operator"), at(e, "text").or(at(e, "rank")))); parts.clear(); colors.clear() } ("formula", None) => parts.push(t.to_string()), ("color", Some(e)) if rule.is_some() => colors.extend(color(e, &theme)),
            ("cfRule", None) => if let Some((k, d, op, txt)) = rule.take() {
                let (fill, col) = d.and_then(|d| look.diffs.get(d).copied()).unwrap_or((None, None)); let p = |i: usize| parts.get(i).cloned().unwrap_or_default();
                let made = match (k.as_str(), op.as_deref()) { ("cellIs", Some("greaterThan")) => Some(("gt", p(0), String::new())), ("cellIs", Some("lessThan")) => Some(("lt", p(0), String::new())), ("cellIs", Some("equal")) => Some(("eq", p(0), String::new())), ("cellIs", Some("between")) => Some(("between", p(0), p(1))), ("containsText", _) => Some(("text", txt.unwrap_or_default(), String::new())), ("duplicateValues", _) => Some(("dup", String::new(), String::new())), ("top10", _) => Some(("top", txt.unwrap_or("10".into()), String::new())), ("colorScale", _) => Some(("scale", String::new(), String::new())), ("dataBar", _) => Some(("bar", String::new(), String::new())), ("expression", _) if band(&p(0), 0).is_some() => Some(("band", p(0), String::new())), _ => None };
                match made { Some((k, a, z)) => for q in area.split(' ').filter_map(|r| range(s, r)) { let (a, z) = if k == "band" { match band(&a, q.r0) { Some(x) => x, None => { odd = true; continue } } } else { (a.clone(), z.clone()) }; b.sheet_mut(s).rules.push(CondRule { area: q, kind: k.into(), a, b: z, fill: fill.or(colors.first().copied()), color: col }) }, None => odd = true }
            },
            ("outlinePr", Some(e)) => { let sh = b.sheet_mut(s); sh.sum_above = matches!(at(e, "summaryBelow").as_deref(), Some("0" | "false")); sh.sum_left = matches!(at(e, "summaryRight").as_deref(), Some("0" | "false")) }
            ("tabColor", Some(e)) => if let Some(x) = at(e, "rgb").filter(|x| x.len() >= 6 && x.is_ascii()) { b.sheet_mut(s).tab = Some(x[x.len() - 6..].to_uppercase()) },
            ("pageSetUpPr", Some(e)) => if on(e, "fitToPage") { b.sheet_mut(s).page.fit = Some((1, 1)) },
            ("printOptions", Some(e)) => { let p = &mut b.sheet_mut(s).page; p.centre_h = on(e, "horizontalCentered"); p.centre_v = on(e, "verticalCentered"); p.heads = on(e, "headings"); p.grid = on(e, "gridLines") }
            ("pageMargins", Some(e)) => { let p = &mut b.sheet_mut(s).page; for (i, k) in ["left", "right", "top", "bottom", "header", "footer"].iter().enumerate() { if let Some(v) = num::<f64>(e, k) { p.margins[i] = v } } }
            ("pageSetup", Some(e)) => { let p = &mut b.sheet_mut(s).page; p.paper = num(e, "paperSize").unwrap_or(0); p.scale = num::<u16>(e, "scale").unwrap_or(100).clamp(10, 400); p.wide = at(e, "orientation").as_deref() == Some("landscape"); p.across_first = at(e, "pageOrder").as_deref() == Some("overThenDown"); if on(e, "useFirstPageNumber") { p.first = num(e, "firstPageNumber") } if p.fit.is_some() { p.fit = Some((num(e, "fitToWidth").unwrap_or(1), num(e, "fitToHeight").unwrap_or(1))) } }
            ("oddHeader", None) => b.sheet_mut(s).page.header = t.to_string(), ("oddFooter", None) => b.sheet_mut(s).page.footer = t.to_string(),
            ("rowBreaks", Some(_)) => brk_rows = true, ("colBreaks", Some(_)) => brk_rows = false,
            ("brk", Some(e)) => if let Some(i) = num::<u32>(e, "id").filter(|i| *i > 0) { let p = &mut b.sheet_mut(s).page; let v = if brk_rows { &mut p.breaks_rows } else { &mut p.breaks_cols }; if !v.contains(&i) { v.push(i); v.sort_unstable() } },
            ("dataValidation", Some(e)) => { let g = |k: &str| at(e, k).unwrap_or_default(); dv = Some((g("type"), g("sqref"), on(e, "showErrorMessage") && matches!(at(e, "errorStyle").as_deref(), None | Some("stop")))); dv_more = (g("operator"), if on(e, "showInputMessage") { (g("promptTitle"), g("prompt")) } else { Default::default() }, if on(e, "showErrorMessage") { (g("errorTitle"), g("error")) } else { Default::default() }); f1.clear(); f2.clear() }
            ("formula1", None) => f1 = t.to_string(), ("formula2", None) => f2 = t.to_string(),
            ("dataValidation", None) => if let Some((k, sq, strict)) = dv.take() {
                let (op, prompt, alert) = std::mem::take(&mut dv_more);
                if matches!(k.as_str(), "whole" | "decimal" | "date" | "time" | "textLength" | "custom") && !f1.is_empty() { let rule = Some(engine::store::Rule { kind: k.clone(), op: if op.is_empty() { "between".into() } else { op }, a: f1.clone(), b: f2.clone() });
                    for q in sq.split(' ').filter_map(|r| range(s, r)) { b.sheet_mut(s).choices.push(engine::store::Choice { area: q, list: vec![], from: None, tick: false, strict, rule: rule.clone(), prompt: prompt.clone(), alert: alert.clone() }) } }
                else if k != "list" || f1.is_empty() {}
                else { let (list, from) = match f1.strip_prefix('"').and_then(|x| x.strip_suffix('"')) { Some(x) => (x.split(',').map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).collect::<Vec<_>>(), None), None => (vec![], Some(format!("={f1}"))) };
                    let tick = from.is_none() && list.len() == 2 && list.iter().all(|v| v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("false")) && !list[0].eq_ignore_ascii_case(&list[1]);
                    for q in sq.split(' ').filter_map(|r| range(s, r)) { b.sheet_mut(s).choices.push(engine::store::Choice { area: q, list: if tick { vec![] } else { list.clone() }, from: from.clone(), tick, strict, rule: None, prompt: prompt.clone(), alert: alert.clone() }) } }
            },
            _ => {}
        });
        if odd && !lost.iter().any(|l| l == "some conditional formatting") { lost.push("some conditional formatting".into()) }
    }
    // Instructions written in { }, unless someone has since changed the cell in Excel.
    for p in files.iter().filter(|f| f.starts_with("customXml/item") && !f.contains("Props")) {
        let Some(x) = part(&mut z, p) else { continue }; if !x.contains("urn:kenny-sheets:instructions") { continue; } let mut cur = None; let mut found = vec![];
        walk(&x, &mut |n, e, t| match (n, e) { ("cell", Some(e)) => cur = Some((at(e, "sheet").unwrap_or_default(), at(e, "at").unwrap_or_default(), on(e, "done"), at(e, "value").unwrap_or_default())), ("cell", None) => if let Some(c) = cur.take() { found.push((c, t.to_string())) }, _ => {} });
        for ((sh, a, done, v), t) in found {
            let (Some(s), Some((r, c))) = (b.sheet_id(&sh), parse_a1(&a)) else { continue }; let old = b.get(s, r, c); if engine::eval::text(&old).map_or(true, |k| *k != *v) || t.len() < 3 || !t.starts_with('{') { continue; }
            let e = engine::ai::parse(&b, &t[1..t.len() - 1], s, r, c); let id = b.intern(e); b.sheet_mut(s).col_mut(c).set_form(r, id); if done { settled.push((s, r, c, old)) }
        }
    }
    b.sync_tables(); b.manual = manual; b.graph = None; b.refresh_extent(); if !manual { b.calc_now(); }
    for (s, r, c, v) in settled { if let Some((q, _)) = engine::ai::question(&b, s, r, c) { b.answers.insert(q, v); } }
    // Charts: our own copy where there is one, unless the chart has been changed in Excel since.
    let mut ours: HashMap<String, engine::chart::Chart> = HashMap::new();
    for p in files.iter().filter(|f| f.starts_with("customXml/item") && !f.contains("Props")) {
        let Some(x) = part(&mut z, p) else { continue }; if !x.contains("urn:kenny-sheets:charts") { continue; } let mut cur = None;
        walk(&x, &mut |n, e, t| match (n, e) { ("chart", Some(e)) => cur = Some((at(e, "n").unwrap_or_default(), at(e, "kind").unwrap_or_default(), num::<usize>(e, "refs").unwrap_or(0).min(2000))), ("chart", None) => if let Some((n, kind, k)) = cur.take() { let refs = (0..k).map(|j| tied.get(&format!("_ks_chart{n}_{j}")).and_then(|t| charts::cells_of(&b, t).ok().flatten())).collect(); ours.insert(format!("{}{n}", charts::TAG), engine::chart::Chart { id: 0, kind, opts: t.into(), refs, x: 0.0, y: 0.0, w: 0.0, h: 0.0 }); }, _ => {} });
    }
    let (mut next, mut odd, mut pics, mut shapes, mut own) = (0, false, false, false, false);
    for (s, items, links, path) in drawn { for it in items {
        // Workbooks saved under the program's earlier names call their charts "Kenny Sheets chart N" or "Kexcel chart N".
        let mine = ours.get(&it.name).or_else(|| ["Kenny Sheets chart ", "Kexcel chart "].iter().find_map(|p| it.name.strip_prefix(p)).and_then(|n| ours.get(&format!("{}{n}", charts::TAG)))); own |= mine.is_some(); if it.what == "pic" && mine.is_none() { pics = true; continue; } if !matches!(it.what.as_str(), "chart" | "pic") { shapes |= !it.what.is_empty(); continue; }
        let theirs = links.get(&it.rid).and_then(|r| part(&mut z, &join(&path, &r.0))).and_then(|mut x| { if x.contains(">_xlchart") { for (n, t) in tied.iter().filter(|t| t.0.starts_with("_xlchart")) { x = x.replace(&format!(">{n}<"), &format!(">{}<", crate::write::esc(t))) } } charts::parse(&x, &theme) }); let Some((kind, o, refs)) = charts::settle(&b, mine, theirs.as_ref(), &theme) else { odd = true; continue }; next += 1; let [x, y, w, h] = it.bounds(b.sheet(s).unwrap()); b.sheet_mut(s).charts.push(engine::chart::Chart { id: next, kind, opts: o.to_string(), refs, x, y, w, h });
    } }
    if odd { lost.push("charts of a kind it does not know".into()) } if pics || has("xl/media/") && !own { lost.push("pictures".into()) } if shapes { lost.push("drawn shapes".into()) }
    Ok(Opened { book: b, lost, frozen })
}
fn styles_date(b: &Book, s: u32, c: (u32, u32)) -> bool { engine::numfmt::is_date(&b.style_of(s, c.0, c.1).fmt) }
/// ANCHORARRAY(A1) in a file is A1# on screen.
pub(crate) fn anchor(e: Expr) -> Expr { match e { Expr::Call(f, mut a) if matches!(&*f, Expr::Name(n) if &**n == "ANCHORARRAY") && a.len() == 1 => Expr::Hash(Box::new(a.remove(0))), Expr::Func(id, v) => Expr::Func(id, v.into_iter().map(anchor).collect()), Expr::Bin(o, a, b) => Expr::Bin(o, Box::new(anchor(*a)), Box::new(anchor(*b))), Expr::Paren(a) => Expr::Paren(Box::new(anchor(*a))), e => e } }

pub fn open_csv(data: &[u8], name: &str) -> Res<Opened> {
    let t: String = if data.starts_with(&[0xFF, 0xFE]) { String::from_utf16_lossy(&data[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()) } else { match std::str::from_utf8(data) { Ok(s) => s.trim_start_matches('\u{feff}').into(), Err(_) => data.iter().map(|b| *b as char).collect() } };
    let first = t.lines().next().unwrap_or(""); let sep = [',', '\t', ';'].into_iter().max_by_key(|c| (first.matches(*c).count(), *c == ',')).unwrap();
    let mut b = Book::empty(); let s = b.new_sheet(&name.chars().filter(|c| !"\\/?*[]:".contains(*c)).take(31).collect::<String>());
    let (mut r, mut c, mut f, mut q, mut any) = (0u32, 0u32, String::new(), false, false); let mut it = t.chars().peekable(); let mut over = false;
    // A file's text is data: nothing in it is run as a formula.
    let mut put = |b: &mut Book, r: u32, c: u32, f: &mut String, quoted: bool| { if r >= MAX_ROW || c >= MAX_COL { over = true } else if !f.is_empty() { if (f.starts_with('=') || quoted && !f.contains(|c: char| c.is_ascii_digit())) && f.len() > 0 { b.put(s, r, c, &Val::str(&*f)) } else { let _ = b.set_text(s, r, c, f); } } f.clear() };
    while let Some(ch) = it.next() { if q { if ch == '"' { if it.peek() == Some(&'"') { it.next(); f.push('"') } else { q = false } } else { f.push(ch) } continue; } match ch { '"' if f.is_empty() => { q = true; any = true } '\r' => {} '\n' => { put(&mut b, r, c, &mut f, any); r += 1; c = 0; any = false } k if k == sep => { put(&mut b, r, c, &mut f, any); c += 1; any = false } k => f.push(k) } }
    put(&mut b, r, c, &mut f, any); b.refresh_extent();
    Ok(Opened { book: b, lost: if over { vec!["rows or columns past the edge of the sheet".into()] } else { vec![] }, frozen: 0 })
}

/// Alternating colours as this program writes them: ROW()=n for the header row, MOD(ROW()-n,2)=k for the bands.
/// Gives the rule's (which, rows skipped) for an area starting at row `r0`.
fn band(f: &str, r0: u32) -> Option<(String, String)> {
    let f: String = f.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
    if let Some(n) = f.strip_prefix("ROW()=").and_then(|n| n.parse::<u32>().ok()) { return (r0 == 0 || n == r0 + 1).then(|| ("head".into(), "1".into())); }
    let rest = f.strip_prefix("MOD(ROW()-")?; let (n, k) = rest.split_once(",2)=")?; let (n, k) = (n.parse::<u32>().ok()?, k.parse::<u32>().ok()?); if k > 1 { return None; }
    let skip = n.checked_sub(r0 + 1).unwrap_or(0); (skip <= 1 || r0 == 0).then(|| (k.to_string(), skip.min(1).to_string()))
}
