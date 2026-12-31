//! Lookup tables built once and shared by every row that searches the same range.
use crate::eval::Ev;
use crate::store::*;
use crate::value::*;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Column content (by version) and the rows covered. Several columns make a combined key.
pub type Key = Vec<(u64, u32, u32)>;
#[derive(Default)]
pub struct Quick(u64);
impl Hasher for Quick {
    fn finish(&self) -> u64 { self.0 ^ (self.0 >> 32) }
    fn write(&mut self, b: &[u8]) { for x in b { self.write_u64(*x as u64) } }
    fn write_u64(&mut self, x: u64) { self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15) }
    fn write_usize(&mut self, x: usize) { self.write_u64(x as u64) }
}
type Map<K, V> = HashMap<K, V, BuildHasherDefault<Quick>>;

#[derive(Default)]
pub struct Entry { uses: AtomicU32, idx: OnceLock<Groups> }
/// Rows that share a key, in order, and totals of other columns for each group.
pub struct Groups { map: Map<u64, u32>, start: Vec<u32>, rows: Vec<u32>, sums: Mutex<HashMap<u64, Arc<Vec<crate::eval::Agg>>>> }
#[derive(Default)]
pub struct Caches { map: Mutex<HashMap<Key, Arc<Entry>>> }

const TEXT: u64 = 0xFFF8_0001_0000_0000;
const BOOL: u64 = 0xFFF8_0002_0000_0000;
const NONE: u64 = 0xFFF8_0003_0000_0000;
/// A number that is equal for equal cells, ignoring capitals.
pub fn cell_key(p: &Pool, t: u8, v: f64) -> u64 {
    match t { T_NUM => (v + 0.0).to_bits(), T_STR => TEXT | p.fold(v) as u64, T_BOOL => BOOL | v as u64, T_ERR => NONE | (1 + v as u64), _ => NONE }
}
/// `None` when no cell could match.
pub fn val_key(p: &Pool, v: &Val) -> Option<u64> {
    match v { Val::Num(x) => Some((x + 0.0).to_bits()), Val::Str(s) => p.fold_of(s).map(|f| TEXT | f as u64), Val::Bool(b) => Some(BOOL | *b as u64), Val::Empty => Some(NONE), _ => None }
}
fn mix(h: u64, k: u64) -> u64 { (h.rotate_left(23) ^ k).wrapping_mul(0xD6E8_FEB8_6659_FD93) }
pub fn join_keys(k: &[u64]) -> u64 { if k.len() == 1 { k[0] } else { k.iter().fold(17, |h, x| mix(h, *x)) } }

impl Groups {
    fn build(ev: &Ev, qs: &[Rect]) -> Groups {
        let n = qs[0].rows();
        let cols: Vec<Option<&Column>> = qs.iter().map(|q| ev.sheet(q.s).and_then(|s| s.col(q.c0))).collect();
        let mut map: Map<u64, u32> = Map::default();
        let (mut gid, mut count) = (Vec::with_capacity(n), Vec::<u32>::new());
        let mut k = vec![0u64; qs.len()];
        for i in 0..n {
            for (j, c) in cols.iter().enumerate() { let (t, v) = c.map_or((0, 0.0), |c| c.raw(qs[j].r0 + i as u32)); k[j] = cell_key(&ev.wb.pool, t, v) }
            let g = *map.entry(join_keys(&k)).or_insert_with(|| { count.push(0); count.len() as u32 - 1 });
            count[g as usize] += 1; gid.push(g);
        }
        let mut start = Vec::with_capacity(count.len() + 1); let mut a = 0;
        for c in &count { start.push(a); a += c }
        start.push(a);
        let mut at = start.clone(); let mut rows = vec![0; n];
        for (i, g) in gid.iter().enumerate() { rows[at[*g as usize] as usize] = i as u32; at[*g as usize] += 1 }
        Groups { map, start, rows, sums: Default::default() }
    }
    pub fn group(&self, key: u64) -> Option<usize> { self.map.get(&key).map(|g| *g as usize) }
    /// Offsets from the top of the range, first to last.
    pub fn rows(&self, g: usize) -> &[u32] { &self.rows[self.start[g] as usize..self.start[g + 1] as usize] }
    /// Total of another column for one group; worked out for every group the first time.
    pub fn total(&self, ev: &Ev, g: usize, q: &Rect) -> Result<crate::eval::Agg, E> {
        let Some(col) = ev.sheet(q.s).and_then(|s| s.col(q.c0)) else { return Ok(crate::eval::Agg::ZERO) };
        let id = join_keys(&[col.ver, q.r0 as u64]);
        let have = self.sums.lock().unwrap().get(&id).cloned();
        let t = match have { Some(t) => t, None => {
            let t: Arc<Vec<_>> = Arc::new((0..self.start.len() - 1).map(|g| {
                let mut a = crate::eval::Agg::ZERO;
                for r in self.rows(g) { let (t, v) = col.raw(q.r0 + r); if t == T_NUM { a.add(v) } else if t == T_ERR { a.sum = f64::NAN; } }
                a
            }).collect());
            self.sums.lock().unwrap().insert(id, t.clone()); t
        } };
        if t[g].sum.is_nan() { for r in self.rows(g) { let (t, v) = col.raw(q.r0 + r); if t == T_ERR { return Err(E::from_code(v as u8)); } } }
        Ok(t[g])
    }
}
/// The shared table for these columns, or `None` while a plain scan is still cheaper.
pub fn groups<'e>(ev: &'e Ev, qs: &[Rect]) -> Option<Arc<Entry>> {
    if qs[0].rows() < 24 || qs.iter().any(|q| ev.overlaid(q)) { return None; }
    let key: Key = qs.iter().map(|q| (ev.sheet(q.s).and_then(|s| s.col(q.c0)).map_or(0, |c| c.ver), q.r0, q.r1)).collect();
    let mut near = ev.near.borrow_mut();
    let e = match near.iter().find(|x| x.0 == key) { Some(x) => x.1.clone(), None => {
        let e = ev.caches.map.lock().unwrap().entry(key.clone()).or_default().clone();
        if near.len() > 8 { near.remove(0); }
        near.push((key, e.clone())); e
    } };
    drop(near);
    if e.idx.get().is_none() {
        if e.uses.fetch_add(1, Ordering::Relaxed) < 6 { return None; }
        e.idx.get_or_init(|| Groups::build(ev, qs));
    }
    Some(e)
}
impl Entry { pub fn get(&self) -> &Groups { self.idx.get().unwrap() } }
impl Caches { pub fn trim(&self) { let mut m = self.map.lock().unwrap(); if m.len() > 24 { m.clear() } } }
