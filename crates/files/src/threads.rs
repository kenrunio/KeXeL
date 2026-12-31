//! Comments with replies, as Excel 365 keeps them: threadedComments parts, one persons part for the
//! whole workbook, and an old-style comment in each thread's cell so older Excel shows the first text.
use engine::store::{Post, Sheet, Thread};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

pub const NS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments";
pub const REL_THREAD: &str = "http://schemas.microsoft.com/office/2017/10/relationships/threadedComment";
pub const REL_PERSON: &str = "http://schemas.microsoft.com/office/2017/10/relationships/person";

/// A GUID made from the text, so the same comment gets the same id each time it is saved.
pub fn guid(seed: &str) -> String {
    let h = |k: u64| { let mut s = std::collections::hash_map::DefaultHasher::new(); k.hash(&mut s); seed.hash(&mut s); s.finish() }; let (a, b) = (h(1), h(2));
    format!("{{{:08X}-{:04X}-{:04X}-{:04X}-{:012X}}}", a >> 32, (a >> 16) & 0xFFFF, (a & 0x0FFF) | 0x4000, ((b >> 48) & 0x3FFF) | 0x8000, b & 0xFFFF_FFFF_FFFF)
}
pub fn person_id(who: &str) -> String { guid(&format!("person:{who}")) }
fn post_id(p: &Post, r: u32, c: u32, i: usize) -> String { if p.id.is_empty() { guid(&format!("{r}:{c}:{i}:{}:{}", p.when, p.text)) } else { p.id.clone() } }
/// Excel writes times as 2026-12-29T10:15:00.00, without a zone.
fn stamp(t: &str) -> String { let t = t.trim_end_matches('Z'); let t = t.split('+').next().unwrap_or(t); if t.len() >= 19 { format!("{}.00", &t[..19]) } else { t.to_string() } }

/// The threads of one sheet, sorted by cell, with their old-style placeholders' text.
pub fn sheet_part(sh: &Sheet, esc: impl Fn(&str) -> String, a1: impl Fn(u32, u32) -> String) -> String {
    let mut x = format!("<ThreadedComments xmlns=\"{NS}\" xmlns:x=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">");
    let mut ts: Vec<_> = sh.threads.iter().collect(); ts.sort_by_key(|t| *t.0);
    for ((r, c), t) in ts { let mut top = String::new(); for (i, p) in t.posts.iter().enumerate() { let id = post_id(p, *r, *c, i); if i == 0 { top = id.clone() }
        x.push_str(&format!("<threadedComment ref=\"{}\" dT=\"{}\" personId=\"{}\" id=\"{id}\"{}><text>{}</text></threadedComment>", a1(*r, *c), stamp(&p.when), person_id(&p.who), if i == 0 { if t.done { " done=\"1\"".to_string() } else { String::new() } } else { format!(" parentId=\"{top}\"") }, esc(&p.text))) } }
    x + "</ThreadedComments>"
}
/// What older Excel shows in the cell's note: the thread, written out.
pub fn placeholder(t: &Thread) -> String {
    let mut s = String::from("[Threaded comment]\n\nYour version of Excel allows you to read this threaded comment; however, any edits to it will get removed if the file is opened in a newer version of Excel. Learn more: https://go.microsoft.com/fwlink/?linkid=870924\n\nComment:\n    ");
    for (i, p) in t.posts.iter().enumerate() { if i > 0 { s.push_str(&format!("\nReply:\n    ")); } s.push_str(&p.text) } s
}
pub fn top_id(t: &Thread, r: u32, c: u32) -> String { t.posts.first().map(|p| post_id(p, r, c, 0)).unwrap_or_default() }
pub fn persons(who: &[String], esc: impl Fn(&str) -> String) -> String {
    let mut x = format!("<personList xmlns=\"{NS}\" xmlns:x=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">");
    for w in who { x.push_str(&format!("<person displayName=\"{}\" id=\"{}\" userId=\"{}\" providerId=\"None\"/>", esc(w), person_id(w), esc(w))) } x + "</personList>"
}

/// Reads one sheet's threads, given the workbook's people by id.
pub fn read(x: &str, people: &HashMap<String, String>, cell: impl Fn(&str) -> Option<(u32, u32)>) -> HashMap<(u32, u32), Thread> {
    use crate::read::{at, walk};
    let mut out: HashMap<(u32, u32), Thread> = HashMap::new(); let mut cur: Option<((u32, u32), Post, bool, bool)> = None; let mut txt = String::new();
    walk(x, &mut |n, e, t| match (n, e) {
        ("threadedComment", Some(e)) => { cur = at(e, "ref").and_then(|r| cell(&r)).map(|c| (c, Post { who: at(e, "personId").and_then(|p| people.get(&p).cloned()).unwrap_or_else(|| "Unknown".into()), when: at(e, "dT").unwrap_or_default(), text: String::new(), id: at(e, "id").unwrap_or_default() }, at(e, "parentId").is_some(), matches!(at(e, "done").as_deref(), Some("1" | "true")))); txt.clear() }
        ("text", None) => txt.push_str(t),
        ("threadedComment", None) => if let Some((c, mut p, reply, done)) = cur.take() { p.text = txt.clone(); let th = out.entry(c).or_insert_with(|| Thread { posts: vec![], done: false }); if !reply { th.done = done; th.posts.insert(0, p) } else { th.posts.push(p) } },
        _ => {}
    }); out
}
