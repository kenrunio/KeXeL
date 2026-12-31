//! Spelling, checked with the dictionaries Windows already has, so the program carries none of its own.
use crate::{rects, t, Res};
use engine::value::Val;
use engine::Book;
use serde_json::{json, Value as J};

#[cfg(windows)]
mod win {
    use windows::core::{Interface, HSTRING, PWSTR};
    use windows::Win32::Globalization::*;
    use windows::Win32::System::Com::*;
    pub struct Checker { latin: Option<ISpellChecker>, hebrew: Option<ISpellChecker>, pub lang: String }
    unsafe fn take(p: PWSTR) -> String { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s }
    unsafe fn each(e: &IEnumString, most: usize) -> Vec<String> { let mut o = vec![]; while o.len() < most { let mut one = [PWSTR::null()]; if e.Next(&mut one, None).0 != 0 || one[0].is_null() { break; } o.push(take(one[0])) } o }
    impl Checker {
        pub fn new() -> Result<Checker, String> { unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let f: ISpellCheckerFactory = CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER).map_err(|e| format!("Windows' spelling checker could not be started: {}", e.message()))?;
            let mut name = [0u16; 85]; let n = GetUserDefaultLocaleName(&mut name); let own = String::from_utf16_lossy(&name[..(n.max(1) - 1) as usize]);
            let make = |l: &str| { let h = HSTRING::from(l); f.IsSupported(&h).ok().filter(|b| b.as_bool()).and_then(|_| f.CreateSpellChecker(&h).ok()) };
            let mut lang = String::new(); let mut latin = None; for l in [own.as_str(), "en-GB", "en-US"] { if l.starts_with("he") { continue; } if let Some(c) = make(l) { lang = l.to_string(); latin = Some(c); break; } }
            let hebrew = make("he-IL").or_else(|| make("he")); if latin.is_none() && hebrew.is_none() { return Err("Windows has no spelling dictionary installed. Add one in Windows Settings, under Time and language, Language and region.".into()); }
            Ok(Checker { latin, hebrew, lang })
        } }
        fn of(&self, word: &str) -> Option<&ISpellChecker> { if word.chars().any(|c| ('\u{590}'..='\u{5ff}').contains(&c)) { self.hebrew.as_ref() } else { self.latin.as_ref() } }
        /// The misspelt words of a text: where each starts and how long it is, counted as Windows and the window both count, in 16-bit units.
        pub fn wrong(&self, text: &str) -> Vec<(usize, usize, String)> { unsafe {
            let w: Vec<u16> = text.encode_utf16().collect(); let mut o = vec![]; let h = HSTRING::from(text);
            for c in [&self.latin, &self.hebrew].into_iter().flatten() { let Ok(e) = c.Check(&h) else { continue };
                loop { let mut one: Option<ISpellingError> = None; if e.Next(&mut one).0 != 0 { break; } let Some(x) = one else { break }; let (Ok(a), Ok(n)) = (x.StartIndex(), x.Length()) else { continue }; let (a, n) = (a as usize, n as usize); if a + n > w.len() || n == 0 { continue; }
                    let word = String::from_utf16_lossy(&w[a..a + n]); if self.of(&word).map_or(true, |k| k.as_raw() != c.as_raw()) { continue; } o.push((a, n, word)) } }
            o.sort(); o.dedup(); o
        } }
        pub fn suggest(&self, word: &str) -> Vec<String> { unsafe { self.of(word).and_then(|c| c.Suggest(&HSTRING::from(word)).ok()).map_or(vec![], |e| each(&e, 8)) } }
        pub fn add(&self, word: &str) -> Result<(), String> { unsafe { self.of(word).ok_or("There is no dictionary for that word.")?.Add(&HSTRING::from(word)).map_err(|e| e.message()) } }
    }
}
#[cfg(not(windows))]
mod win { pub struct Checker { pub lang: String } impl Checker { pub fn new() -> Result<Checker, String> { Err("Spelling is checked with Windows' dictionaries, which are not here.".into()) } pub fn wrong(&self, _: &str) -> Vec<(usize, usize, String)> { vec![] } pub fn suggest(&self, _: &str) -> Vec<String> { vec![] } pub fn add(&self, _: &str) -> Result<(), String> { Ok(()) } } }

/// Words Excel passes over too: ones in capitals, and ones with a digit in them.
fn passed(w: &str) -> bool { w.chars().any(|c| c.is_ascii_digit()) || (w.chars().any(char::is_alphabetic) && !w.chars().any(char::is_lowercase) && w.chars().any(char::is_uppercase)) }
pub fn handle(b: &Book, cmd: &str, a: &J, s: u32) -> Option<Res<J>> {
    match cmd {
        // The first misspelt words of the sheet, or of the areas given, reading across each row.
        "spell" => Some((|| {
            let k = win::Checker::new()?; let all = if a["areas"].is_array() { rects(s, &a["areas"])? } else { vec![engine::value::Rect::new(s, 0, 0, engine::value::MAX_ROW - 1, engine::value::MAX_COL - 1)] };
            let skip: Vec<String> = a["ignore"].as_array().map_or(vec![], |v| v.iter().filter_map(|x| x.as_str().map(str::to_lowercase)).collect()); let sh = b.sheet(s).ok_or("That sheet is gone.")?; let mut out = vec![]; let mut cells = 0u32;
            'all: for q in all { let Some(q) = b.within(q) else { continue }; for r in q.r0..=q.r1 { for c in q.c0..=q.c1 { if sh.form(r, c) != 0 { continue; } let Val::Str(x) = b.get(s, r, c) else { continue }; cells += 1;
                for (at, n, w) in k.wrong(&x) { if passed(&w) || skip.contains(&w.to_lowercase()) { continue; } out.push(json!({ "r": r, "c": c, "at": at, "n": n, "word": w, "text": &*x, "try": k.suggest(&w) })); if out.len() >= 50 { break 'all; } } } } }
            Ok(json!({ "wrong": out, "cells": cells, "lang": k.lang }))
        })()),
        "spell_add" => Some((|| { win::Checker::new()?.add(t(a, "word").trim())?; Ok(json!({})) })()),
        _ => None,
    }
}
/// A cell's text with one stretch of it replaced, ready to be entered: the stretch is counted in 16-bit units.
pub fn fixed(b: &Book, s: u32, r: u32, c: u32, at: usize, n: usize, with: &str) -> Res<String> {
    let Val::Str(x) = b.get(s, r, c) else { return Err("That cell no longer holds text.".into()) }; let w: Vec<u16> = x.encode_utf16().collect(); if at + n > w.len() { return Err("That cell has changed since it was checked.".into()); }
    let y = format!("{}{with}{}", String::from_utf16_lossy(&w[..at]), String::from_utf16_lossy(&w[at + n..])); Ok(if y.starts_with(['=', '\'', '{']) || engine::numfmt::parse_number(&y).is_some() { format!("'{y}") } else { y })
}
