//! Comments with replies (Review tab). A cell has a comment thread or a note, never both, as in Excel.
use crate::Res;
use engine::store::{Post, Thread};
use engine::Book;
use serde_json::{json, Value as J};

pub fn change(b: &mut Book, cmd: &str, a: &J, s: u32) -> Option<Res<bool>> {
    if !matches!(cmd, "comment" | "comment_edit" | "comment_delete" | "comment_resolve" | "notes_to_comments") { return None }
    Some(act(b, cmd, a, s).map(|_| false))
}
fn at(a: &J) -> Res<(u32, u32)> { Ok((a["r"].as_u64().ok_or("row")? as u32, a["c"].as_u64().ok_or("column")? as u32)) }
fn who(a: &J) -> String { a["who"].as_str().map(str::trim).filter(|x| !x.is_empty()).map(String::from).unwrap_or_else(crate::prefs::author) }
fn when(a: &J) -> String { a["when"].as_str().unwrap_or("").to_string() }
fn act(b: &mut Book, cmd: &str, a: &J, s: u32) -> Res<()> {
    match cmd {
        // A new comment, or a reply when the cell has one.
        "comment" => { let k = at(a)?; let text = a["text"].as_str().unwrap_or("").trim().to_string(); if text.is_empty() { return Err("Type a comment first.".into()) } if text.chars().count() > 32767 { return Err("A comment can hold at most 32,767 characters.".into()) }
            if b.sheet(s).unwrap().notes.contains_key(&k) { return Err("This cell has a note. Review, Convert to comments turns it into a comment.".into()) }
            let reply = b.sheet(s).unwrap().threads.contains_key(&k); b.checkpoint(if reply { "Reply" } else { "New comment" }); let p = Post { who: who(a), when: when(a), text, id: String::new() };
            let t = b.sheet_mut(s).threads.entry(k).or_insert_with(|| Thread { posts: vec![], done: false }); t.posts.push(p); t.done = false }
        "comment_edit" => { let k = at(a)?; let i = a["i"].as_u64().ok_or("which comment")? as usize; let text = a["text"].as_str().unwrap_or("").trim().to_string(); if text.is_empty() { return Err("A comment cannot be empty. Delete it instead.".into()) }
            if b.sheet(s).unwrap().threads.get(&k).map_or(true, |t| i >= t.posts.len()) { return Err("That comment is no longer there.".into()) } b.checkpoint("Edit comment"); b.sheet_mut(s).threads.get_mut(&k).unwrap().posts[i].text = text }
        // Without i, or with the first post, the whole thread goes.
        "comment_delete" => { let ks: Vec<(u32, u32)> = match a["cells"].as_array() { Some(v) => v.iter().filter_map(|x| Some((x[0].as_u64()? as u32, x[1].as_u64()? as u32))).collect(), None => vec![at(a)?] }; let i = a["i"].as_u64().map(|x| x as usize).filter(|i| *i > 0);
            let sh = b.sheet(s).unwrap(); if !ks.iter().any(|k| sh.threads.contains_key(k)) { return Err("There is no comment here.".into()) } b.checkpoint(if i.is_some() { "Delete reply" } else { "Delete comment" }); let sh = b.sheet_mut(s);
            for k in ks { match i { Some(i) => if let Some(t) = sh.threads.get_mut(&k) { if i < t.posts.len() { t.posts.remove(i); } }, None => { sh.threads.remove(&k); } } } }
        "comment_resolve" => { let k = at(a)?; if !b.sheet(s).unwrap().threads.contains_key(&k) { return Err("There is no comment here.".into()) } let done = a["done"].as_bool().unwrap_or(true); b.checkpoint(if done { "Resolve comment" } else { "Reopen comment" }); b.sheet_mut(s).threads.get_mut(&k).unwrap().done = done }
        // Review, Notes, Convert to comments: every note on the sheet becomes the first comment of a thread.
        "notes_to_comments" => { if b.sheet(s).unwrap().notes.is_empty() { return Err("There are no notes on this sheet.".into()) } b.checkpoint("Convert notes"); let (w, t) = (who(a), when(a)); let sh = b.sheet_mut(s); for (k, x) in std::mem::take(&mut sh.notes) { sh.threads.insert(k, Thread { posts: vec![Post { who: w.clone(), when: t.clone(), text: x, id: String::new() }], done: false }); } }
        _ => unreachable!(),
    }
    Ok(())
}
/// Where the sheet's comments are, for the cell markers and Previous and Next: [row, column, resolved, posts].
pub fn spots(b: &Book, s: u32) -> J { let sh = b.sheet(s).unwrap(); let mut v: Vec<_> = sh.threads.iter().map(|(k, t)| (*k, t.done, t.posts.len())).collect(); v.sort(); json!(v.iter().map(|((r, c), d, n)| json!([r, c, d, n])).collect::<Vec<_>>()) }
/// Every thread on a sheet, for the comments pane.
pub fn all(b: &Book, s: u32) -> J { let sh = b.sheet(s).unwrap(); let mut v: Vec<_> = sh.threads.iter().collect(); v.sort_by_key(|t| *t.0);
    json!(v.iter().map(|((r, c), t)| json!({ "r": r, "c": c, "done": t.done, "posts": t.posts.iter().map(|p| json!({ "who": p.who, "when": p.when, "text": p.text })).collect::<Vec<_>>() })).collect::<Vec<_>>()) }
