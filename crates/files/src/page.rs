//! Page setup and grouping in an xlsx sheet: the parts of a worksheet that say how it goes on paper and how its rows are grouped.
use crate::write::esc;
use engine::store::*;
use engine::*;
use std::fmt::Write as _;

/// The sheet's `<sheetPr>`, which comes first in a worksheet.
pub fn sheet_pr(sh: &Sheet) -> String {
    let p = &sh.page; let mut o = String::new();
    if let Some(c) = &sh.tab { let _ = write!(o, "<tabColor rgb=\"FF{c}\"/>"); }
    if sh.sum_above || sh.sum_left { let _ = write!(o, "<outlinePr summaryBelow=\"{}\" summaryRight=\"{}\"/>", !sh.sum_above as u8, !sh.sum_left as u8); }
    if p.fit.is_some() { o.push_str("<pageSetUpPr fitToPage=\"1\"/>"); }
    if o.is_empty() { o } else { format!("<sheetPr>{o}</sheetPr>") }
}
/// The deepest group, for `<sheetFormatPr>`.
pub fn depth(sh: &Sheet) -> String {
    let (r, c) = (sh.levels_rows.values().max().copied().unwrap_or(0), sh.levels_cols.values().max().copied().unwrap_or(0)); let mut o = String::new();
    if r > 0 { let _ = write!(o, " outlineLevelRow=\"{r}\""); } if c > 0 { let _ = write!(o, " outlineLevelCol=\"{c}\""); } o
}
/// Everything after the cells and links: print options, margins, paper, header and footer, page breaks.
pub fn tail(sh: &Sheet) -> String {
    let p = &sh.page; let d = Page::default(); let mut o = String::new();
    if p.grid || p.heads || p.centre_h || p.centre_v { o.push_str("<printOptions"); for (on, k) in [(p.centre_h, "horizontalCentered"), (p.centre_v, "verticalCentered"), (p.heads, "headings"), (p.grid, "gridLines")] { if on { let _ = write!(o, " {k}=\"1\""); } } o.push_str("/>"); }
    let m = p.margins; let _ = write!(o, "<pageMargins left=\"{}\" right=\"{}\" top=\"{}\" bottom=\"{}\" header=\"{}\" footer=\"{}\"/>", m[0], m[1], m[2], m[3], m[4], m[5]);
    if p.paper != d.paper || p.scale != d.scale || p.first.is_some() || p.fit.is_some() || p.across_first || p.wide {
        o.push_str("<pageSetup"); if p.paper != 0 { let _ = write!(o, " paperSize=\"{}\"", p.paper); } if p.scale != 100 { let _ = write!(o, " scale=\"{}\"", p.scale); }
        if let Some(n) = p.first { let _ = write!(o, " firstPageNumber=\"{n}\" useFirstPageNumber=\"1\""); } if let Some((w, h)) = p.fit { let _ = write!(o, " fitToWidth=\"{w}\" fitToHeight=\"{h}\""); }
        if p.across_first { o.push_str(" pageOrder=\"overThenDown\""); } let _ = write!(o, " orientation=\"{}\"/>", if p.wide { "landscape" } else { "portrait" });
    }
    if !p.header.is_empty() || !p.footer.is_empty() { o.push_str("<headerFooter>"); if !p.header.is_empty() { let _ = write!(o, "<oddHeader>{}</oddHeader>", esc(&p.header)); } if !p.footer.is_empty() { let _ = write!(o, "<oddFooter>{}</oddFooter>", esc(&p.footer)); } o.push_str("</headerFooter>"); }
    for (v, k, end) in [(&p.breaks_rows, "rowBreaks", MAX_COL - 1), (&p.breaks_cols, "colBreaks", MAX_ROW - 1)] { if !v.is_empty() { let _ = write!(o, "<{k} count=\"{0}\" manualBreakCount=\"{0}\">", v.len()); for b in v { let _ = write!(o, "<brk id=\"{b}\" max=\"{end}\" man=\"1\"/>"); } let _ = write!(o, "</{k}>"); } }
    o
}
fn quoted(n: &str) -> String { if n.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.') && !n.chars().next().map_or(true, |c| c.is_ascii_digit()) && parse_a1(n).is_none() { n.to_string() } else { format!("'{}'", n.replace('\'', "''")) } }
/// The print area and the rows and columns that repeat, as Excel's own names local to the sheet.
pub fn names(sh: &Sheet, index: usize) -> String {
    let p = &sh.page; let n = quoted(&sh.name); let mut o = String::new();
    if let Some(q) = p.area { let _ = write!(o, "<definedName name=\"_xlnm.Print_Area\" localSheetId=\"{index}\">{}</definedName>", esc(&format!("{n}!${}${}:${}${}", col_name(q.c0), q.r0 + 1, col_name(q.c1), q.r1 + 1))); }
    let mut t = vec![]; if let Some((a, z)) = p.title_cols { t.push(format!("{n}!${}:${}", col_name(a), col_name(z))) } if let Some((a, z)) = p.title_rows { t.push(format!("{n}!${}:${}", a + 1, z + 1)) }
    if !t.is_empty() { let _ = write!(o, "<definedName name=\"_xlnm.Print_Titles\" localSheetId=\"{index}\">{}</definedName>", esc(&t.join(","))); } o
}
/// Reads Excel's print names back: `Sheet1!$A$1:$D$9`, or `'My sheet'!$A:$B,'My sheet'!$1:$2`.
pub fn read_name(sh: &mut Sheet, s: u32, kind: &str, text: &str) {
    let mut parts = vec![]; let (mut cur, mut q) = (String::new(), false); for ch in text.chars() { match ch { '\'' => { q = !q; cur.push(ch) } ',' if !q => parts.push(std::mem::take(&mut cur)), _ => cur.push(ch) } } parts.push(cur);
    for part in parts { let r = part.rsplit_once('!').map_or(part.as_str(), |x| x.1).replace('$', ""); let (a, z) = r.split_once(':').unwrap_or((&r, &r));
        if kind == "_xlnm.Print_Area" { if let (Some(p), Some(e)) = (parse_a1(a), parse_a1(z)) { sh.page.area = Some(Rect::new(s, p.0, p.1, e.0, e.1)); } return }
        if let (Ok(x), Ok(y)) = (a.parse::<u32>(), z.parse::<u32>()) { if x > 0 && y >= x { sh.page.title_rows = Some((x - 1, y - 1)) } } else if let (Some(x), Some(y)) = (col_index(a), col_index(z)) { if y >= x { sh.page.title_cols = Some((x, y)) } }
    }
}
