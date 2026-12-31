//! What to work out, in what order, and on how many cores.
//!
//! Cells in one column that hold the same formula form a block. Blocks, not cells, are the
//! points of the dependency graph, so a million filled-down rows cost one point.
use crate::ast::*;
use crate::book::Book;
use crate::chain::{Prog, Run};
use crate::eval::*;
use crate::store::*;
use crate::value::*;
use crate::vector;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug)]
pub struct Block { pub s: u32, pub c: u32, pub r0: u32, pub r1: u32, pub f: u32 }
impl Block { fn rect(&self) -> Rect { Rect { s: self.s, r0: self.r0, r1: self.r1, c0: self.c, c1: self.c } } }
#[derive(Default)]
pub struct Info { refs: Vec<RefE>, volatile: bool, dynamic: bool, cost: f64 }
pub struct Graph {
    pub blocks: Vec<Block>, info: HashMap<u32, Info>, dyns: HashMap<u32, Vec<Rect>>,
    succ_at: Vec<u32>, succ: Vec<u32>, comp: Vec<u32>, comps: Vec<Vec<u32>>, cyclic: Vec<bool>, level: Vec<u32>,
}
pub enum Out { Nums(Vec<f64>), Vals(Vec<Val>) }
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats { pub cells: u64, pub blocks: u32, pub ms: f64, pub gpu_cells: u64, pub circular: u32, pub stopped: bool }
/// Set by Esc while a calculation runs. Work already done is kept; the rest waits for F9.
pub static STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// How far a calculation has got, for "Calculating: 40% done". Cells worked out, and cells to work out.
static DONE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static TOTAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub fn progress() -> (u64, u64, bool) { (DONE.load(std::sync::atomic::Ordering::Relaxed), TOTAL.load(std::sync::atomic::Ordering::Relaxed), RUNNING.load(std::sync::atomic::Ordering::Relaxed)) }
static RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn stopping() -> bool { STOP.load(std::sync::atomic::Ordering::Relaxed) }

/// Rows of a block whose formula reads any of `d` through this reference.
fn reading(b: &Block, r: &RefE, d: &Rect) -> Option<(u32, u32)> {
    if r.sheet.unwrap_or(b.s) != d.s { return None; }
    let (c0, c1) = (r.c0.at(b.c), r.c1.at(b.c)); if c0.min(c1) > d.c1 as i64 || c0.max(c1) < (d.c0 as i64) { return None; }
    let (mut lo, mut hi) = (b.r0 as i64, b.r1 as i64);
    let (d0, d1) = (d.r0 as i64, d.r1 as i64);
    let ends = [r.r0, r.r1];
    let fixed_lo = ends.iter().any(|a| a.abs && a.v as i64 <= d1); let fixed_hi = ends.iter().any(|a| a.abs && a.v as i64 >= d0);
    if !fixed_lo { hi = hi.min(ends.iter().filter(|a| !a.abs).map(|a| d1 - a.v as i64).max()?) }
    if !fixed_hi { lo = lo.max(ends.iter().filter(|a| !a.abs).map(|a| d0 - a.v as i64).min()?) }
    (lo <= hi).then_some((lo as u32, hi as u32))
}
/// Everything a block's reference covers, over all its rows.
fn cover(b: &Block, r: &RefE) -> Option<Rect> {
    let v = [r.r0.at(b.r0), r.r0.at(b.r1), r.r1.at(b.r0), r.r1.at(b.r1)]; let c = [r.c0.at(b.c), r.c1.at(b.c)];
    let (lo, hi) = (*v.iter().min().unwrap(), *v.iter().max().unwrap()); let (c0, c1) = (c[0].min(c[1]), c[0].max(c[1]));
    if hi < 0 || lo >= MAX_ROW as i64 || c1 < 0 || c0 >= MAX_COL as i64 { return None; }
    Some(Rect { s: r.sheet.unwrap_or(b.s), r0: lo.max(0) as u32, r1: hi.min(MAX_ROW as i64 - 1) as u32, c0: c0.max(0) as u32, c1: c1.min(MAX_COL as i64 - 1) as u32 })
}
pub fn info(wb: &Book, e: &Expr) -> Info {
    let mut i = Info { cost: 1.0, ..Default::default() };
    fn go(wb: &Book, e: &Expr, i: &mut Info, depth: u32) {
        e.walk_read(&mut |x| match x {
            Expr::Ref(r) => { i.refs.push(*r); if r.area { let n = |a: Ax, b: Ax, m: u32| if a.abs == b.abs { (b.v - a.v).unsigned_abs() as f64 + 1.0 } else { m as f64 / 4.0 }; i.cost += (n(r.r0, r.r1, 40_000) * n(r.c0, r.c1, 4)).min(2e6) / 40.0 } }
            Expr::Name(n) => if depth < 20 { if let Some(d) = wb.name(n) { go(wb, d, i, depth + 1) } },
            Expr::Hash(_) | Expr::Range(..) => i.dynamic = true,
            Expr::Func(id, _) => { let f = crate::funcs::get(*id); i.volatile |= f.volatile; i.dynamic |= f.dynamic; i.cost += 2.0 }
            Expr::Bin(..) => i.cost += 0.2, _ => {}
        })
    }
    go(wb, e, &mut i, 0); i
}

impl Graph {
    pub fn build(wb: &Book) -> Graph {
        let cols: Vec<(u32, u32, &Column)> = wb.order().iter().flat_map(|s| wb.sheet(*s).unwrap().cols.iter().enumerate().map(move |(c, k)| (*s, c as u32, &**k))).filter(|k| !k.2.forms.is_empty()).collect();
        let per: Vec<Vec<Block>> = cols.par_iter().map(|(s, c, col)| {
            let mut v: Vec<Block> = vec![];
            for (k, ch) in col.forms.iter().enumerate() {
                let Some(ch) = ch else { continue };
                for (i, f) in ch.iter().enumerate() {
                    if *f == 0 || wb.is_raw(*f) { continue; } let r = (k * N + i) as u32;
                    match v.last_mut() { Some(b) if b.f == *f && b.r1 + 1 == r => b.r1 = r, _ => v.push(Block { s: *s, c: *c, r0: r, r1: r, f: *f }) }
                }
            }
            v
        }).collect();
        let mut at: HashMap<(u32, u32), (u32, u32)> = HashMap::new(); let mut blocks = vec![];
        for v in per { if let Some(b) = v.first() { at.insert((b.s, b.c), (blocks.len() as u32, (blocks.len() + v.len()) as u32)); blocks.extend(v) } }
        let mut inf: HashMap<u32, Info> = HashMap::new(); for b in &blocks { inf.entry(b.f).or_insert_with(|| info(wb, wb.form(b.f))); }
        let mut dyns: HashMap<u32, Vec<Rect>> = HashMap::new();
        for ((s, r, c), v) in &wb.dyn_reads { if let Some((a, z)) = at.get(&(*s, *c)) { let k = blocks[*a as usize..*z as usize].partition_point(|b| b.r1 < *r) as u32 + a; if k < *z && blocks[k as usize].r0 <= *r { dyns.entry(k).or_default().extend(v) } } }
        // The blocks inside a range.
        let within = |q: &Rect, out: &mut Vec<u32>| {
            let w = wb.sheet(q.s).map_or(0, |s| s.cols.len() as u32);
            for c in q.c0..=q.c1.min(w.max(1) - 1) { if let Some((a, z)) = at.get(&(q.s, c)) { let v = &blocks[*a as usize..*z as usize]; let mut k = v.partition_point(|b| b.r1 < q.r0); while k < v.len() && v[k].r0 <= q.r1 { out.push(a + k as u32); k += 1 } } }
        };
        let preds: Vec<Vec<u32>> = blocks.par_iter().enumerate().map(|(i, b)| {
            let mut v = vec![]; for r in &inf[&b.f].refs { if let Some(q) = cover(b, r) { within(&q, &mut v) } }
            if let Some(d) = dyns.get(&(i as u32)) { for q in d { within(q, &mut v) } } v.sort_unstable(); v.dedup(); v
        }).collect();
        let n = blocks.len();
        let mut succ_at = vec![0u32; n + 1]; for p in &preds { for x in p { succ_at[*x as usize + 1] += 1 } } for i in 0..n { succ_at[i + 1] += succ_at[i] }
        let mut fill = succ_at.clone(); let mut succ = vec![0u32; succ_at[n] as usize]; for (i, p) in preds.iter().enumerate() { for x in p { succ[fill[*x as usize] as usize] = i as u32; fill[*x as usize] += 1 } }
        // Tarjan's algorithm over "reads from": groups come out with what they read first.
        let (mut ix, mut low, mut on, mut comp) = (vec![u32::MAX; n], vec![0u32; n], vec![false; n], vec![0u32; n]);
        let (mut comps, mut cyclic, mut level): (Vec<Vec<u32>>, Vec<bool>, Vec<u32>) = (vec![], vec![], vec![]);
        let (mut st, mut next, mut work) = (vec![], 0u32, Vec::<(u32, usize)>::new());
        for s in 0..n as u32 {
            if ix[s as usize] != u32::MAX { continue; }
            work.push((s, 0));
            while let Some((v, i)) = work.last().copied() {
                let u = v as usize;
                if i == 0 { ix[u] = next; low[u] = next; next += 1; st.push(v); on[u] = true }
                if i < preds[u].len() { let w = preds[u][i] as usize; work.last_mut().unwrap().1 += 1; if ix[w] == u32::MAX { work.push((w as u32, 0)) } else if on[w] { low[u] = low[u].min(ix[w]) } continue; }
                work.pop();
                if let Some((p, _)) = work.last() { low[*p as usize] = low[*p as usize].min(low[u]) }
                if low[u] == ix[u] {
                    let id = comps.len() as u32; let mut m = vec![];
                    loop { let w = st.pop().unwrap(); on[w as usize] = false; comp[w as usize] = id; m.push(w); if w == v { break; } }
                    let mut l = 0; for w in &m { for p in &preds[*w as usize] { if comp[*p as usize] != id { l = l.max(level[comp[*p as usize] as usize] + 1) } } }
                    cyclic.push(m.len() > 1 || preds[u].binary_search(&v).is_ok()); level.push(l); m.sort_unstable(); comps.push(m);
                }
            }
        }
        Graph { blocks, info: inf, dyns, succ_at, succ, comp, comps, cyclic, level }
    }
}

struct Dirty { rows: Vec<Option<(u32, u32)>>, todo: BTreeMap<u32, Vec<u32>>, queued: Vec<bool> }
impl Dirty {
    fn mark(&mut self, g: &Graph, b: u32, q: (u32, u32)) {
        let c = g.comp[b as usize]; let r = &mut self.rows[b as usize]; *r = Some(r.map_or(q, |o| (o.0.min(q.0), o.1.max(q.1))));
        if !self.queued[c as usize] { self.queued[c as usize] = true; self.todo.entry(g.level[c as usize]).or_default().push(c) }
    }
}

impl Book {
    /// Work out everything that depends on these cells. `None` means everything.
    pub fn recalc(&mut self, changed: Option<Vec<Rect>>) -> Stats {
        let t0 = std::time::Instant::now(); let mut st = Stats::default(); let all = changed.is_none(); RUNNING.store(true, std::sync::atomic::Ordering::Relaxed);
        self.refresh_extent(); self.caches.trim();
        let mut g = self.graph.take().unwrap_or_else(|| Graph::build(self));
        // A whole calculation knows its size at the start; a partial one learns it as each batch is found.
        DONE.store(0, std::sync::atomic::Ordering::Relaxed); TOTAL.store(if all { g.blocks.iter().map(|b| (b.r1 - b.r0 + 1) as u64).sum() } else { 0 }, std::sync::atomic::Ordering::Relaxed);
        let mut again: Vec<Rect> = vec![]; let mut whole = changed.is_none(); let mut seed = changed.unwrap_or_default();
        for pass in 0..12 {
            let n = g.blocks.len();
            let mut d = Dirty { rows: vec![None; n], todo: BTreeMap::new(), queued: vec![false; g.comps.len()] };
            for (i, b) in g.blocks.iter().enumerate() {
                let inf = &g.info[&b.f];
                if whole || (pass == 0 && inf.volatile) { d.mark(&g, i as u32, (b.r0, b.r1)); continue; }
                for q in &seed {
                    if let Some(k) = b.rect().meet(q) { d.mark(&g, i as u32, (k.r0, k.r1)) }
                    for r in &inf.refs { if let Some(k) = reading(b, r, q) { d.mark(&g, i as u32, k) } }
                }
                if let Some(v) = g.dyns.get(&(i as u32)) { if v.iter().any(|v| seed.iter().any(|q| v.meet(q).is_some())) { d.mark(&g, i as u32, (b.r0, b.r1)) } }
            }
            let mut stale = false;
            while let Some((_, comps)) = d.todo.pop_first() {
                let mut flat: Vec<(u32, u32, u32)> = vec![]; let mut done: Vec<(u32, u32, u32)> = vec![];
                for c in &comps {
                    if g.cyclic[*c as usize] {
                        if !(all && pass == 0) { TOTAL.fetch_add(g.comps[*c as usize].iter().filter_map(|b| d.rows[*b as usize]).map(|(a, z)| (z - a + 1) as u64).sum(), std::sync::atomic::Ordering::Relaxed); }
                        // Stopped part way, a group keeps the answers it had: nothing half done is written.
                        let Some((cells, reads)) = self.knot(&g, *c, &d) else { st.stopped = true; break };
                        for (k, v) in reads { if self.dyn_reads.get(&k) != Some(&v) { again.push(Rect::cell(k.0, k.1, k.2)); self.dyn_reads.insert(k, v); stale = true } }
                        for (b, r0, v) in cells { let k = g.blocks[b as usize]; for (i, x) in v.iter().enumerate() { let at = (k.s, r0 + i as u32, k.c); if matches!(x, Val::Err(E::Circ)) { self.circles.insert(at); } else if !self.circles.is_empty() { self.circles.remove(&at); } } st.cells += v.len() as u64; let k = g.blocks[b as usize]; done.push((b, r0, r0 + v.len() as u32 - 1)); let all = v.iter().all(|x| matches!(x, Val::Num(_))); self.commit(&k, r0, if all { Out::Nums(v.iter().map(|x| if let Val::Num(x) = x { *x } else { 0.0 }).collect()) } else { Out::Vals(v) }, &mut again); }
                    } else { let b = g.comps[*c as usize][0]; let (a, z) = d.rows[b as usize].unwrap(); flat.push((b, a, z)) }
                }
                if !(all && pass == 0) { TOTAL.fetch_add(flat.iter().map(|f| (f.2 - f.1 + 1) as u64).sum(), std::sync::atomic::Ordering::Relaxed); }
                for (b, r0, out, reads) in self.run(&g, &flat, &mut st) {
                    let k = g.blocks[b as usize]; self.commit(&k, r0, out, &mut again);
                    for (r, v) in reads { if self.dyn_reads.get(&(k.s, r, k.c)) != Some(&v) { self.dyn_reads.insert((k.s, r, k.c), v); again.push(Rect::cell(k.s, r, k.c)); stale = true } }
                }
                for (_, a, z) in &flat { st.cells += (z - a + 1) as u64; st.blocks += 1 }
                if st.stopped { break; }
                done.extend(flat);
                for (b, a, z) in done {
                    let q = Rect { r0: a, r1: z, ..g.blocks[b as usize].rect() }; let own = g.comp[b as usize];
                    for k in g.succ_at[b as usize]..g.succ_at[b as usize + 1] {
                        let t = g.succ[k as usize]; if g.comp[t as usize] == own { continue; } let tb = &g.blocks[t as usize];
                        for r in &g.info[&tb.f].refs { if let Some(k) = reading(tb, r, &q) { d.mark(&g, t, k) } }
                        if let Some(v) = g.dyns.get(&t) { if v.iter().any(|v| v.meet(&q).is_some()) { d.mark(&g, t, (tb.r0, tb.r1)) } }
                    }
                }
            }
            if again.is_empty() || st.stopped { break; }
            if stale || self.graph_stale { g = Graph::build(self); self.graph_stale = false }
            self.refresh_extent(); whole = false; seed = std::mem::take(&mut again);
        }
        let gone: Vec<_> = self.circles.iter().filter(|k| self.sheet(k.0).map_or(true, |s| s.form(k.1, k.2) == 0) || !matches!(self.get(k.0, k.1, k.2), Val::Err(E::Circ))).copied().collect();
        for k in gone { self.circles.remove(&k); }
        st.circular = self.circles.len() as u32;
        // Cells left unworked by a stop are right again only after a whole calculation.
        if st.stopped { self.st.unfinished = true } else if all { self.st.unfinished = false }
        self.graph = if st.stopped { None } else { Some(g) }; RUNNING.store(false, std::sync::atomic::Ordering::Relaxed); st.ms = t0.elapsed().as_secs_f64() * 1e3; self.last = st; st
    }

    fn run(&mut self, g: &Graph, flat: &[(u32, u32, u32)], st: &mut Stats) -> Vec<(u32, u32, Out, Vec<(u32, Vec<Rect>)>)> {
        let wb = &*self;
        let mut pre: HashMap<u32, (u32, Vec<(usize, Vec<Val>)>)> = HashMap::new();
        if wb.accel.is_some() { for (b, a, z) in flat { if stopping() { break; } let v = crate::accel::prepare(wb, &g.blocks[*b as usize], *a, *z, &mut st.gpu_cells); if !v.is_empty() { pre.insert(*b, (*a, v)); } } }
        let mut tasks = vec![]; let mut cost = 0.0;
        for (b, a, z) in flat {
            let i = &g.info[&g.blocks[*b as usize].f]; let step = ((20_000.0 / i.cost) as u32).clamp(1, N as u32);
            cost += i.cost * (z - a + 1) as f64; let mut r = *a;
            // Steps end on storage boundaries, so whole blocks of results can be stored without copying around them.
            while r <= *z { let e = (((r / N as u32) + 1) * N as u32 - 1).min(r + step - 1).min(*z); tasks.push((*b, r, e)); r = e + 1 }
        }
        let work = |t: &(u32, u32, u32)| -> Option<_> {
            if stopping() { return None; }
            let k = g.blocks[t.0 as usize]; let e = wb.form(k.f); let mut ev = Ev::new(wb, &wb.caches, k.s); ev.col = k.c; ev.row = t.1; let n = (t.2 - t.1 + 1) as usize;
            if let Some((a, v)) = pre.get(&t.0) { ev.pre = v.iter().map(|(at, v)| Pre { at: *at, row0: *a, v }).collect() }
            let dynamic = g.info[&k.f].dynamic;
            if n >= 8 && !dynamic && !matches!(e, Expr::Ref(_)) { if let Some(v) = vector::finish(&ev, e, t.1, n) { return Some((t.0, t.1, Out::Nums(v), vec![])); } }
            let mut v = Vec::with_capacity(n); let mut reads = vec![];
            for r in t.1..=t.2 { ev.row = r; v.push(ev.finish(e)); if dynamic { reads.push((r, std::mem::take(&mut *ev.reads.borrow_mut()))) } }
            Some((t.0, t.1, Out::Vals(v), reads))
        };
        let one = |t: &(u32, u32, u32)| { let r = work(t); if r.is_some() { DONE.fetch_add((t.2 - t.1 + 1) as u64, std::sync::atomic::Ordering::Relaxed); } r };
        let got: Vec<_> = if cost < 3000.0 || tasks.len() < 2 { tasks.iter().map(one).collect() } else { tasks.par_iter().map(one).collect() };
        if got.iter().any(|x| x.is_none()) { st.stopped = true }
        got.into_iter().flatten().collect()
    }

    /// Cells that depend on one another: a running balance, or a real circle.
    /// `None` when Esc stopped it.
    fn knot(&self, g: &Graph, c: u32, d: &Dirty) -> Option<(Vec<(u32, u32, Vec<Val>)>, HashMap<(u32, u32, u32), Vec<Rect>>)> {
        let m = &g.comps[c as usize]; let inside = |b: u32| g.comp[b as usize] == c;
        // Can it be done row by row, downwards or upwards?
        let (mut down, mut up) = (true, true); let mut same: HashMap<u32, Vec<u32>> = HashMap::new();
        for b in m {
            let k = &g.blocks[*b as usize]; if g.dyns.contains_key(b) { down = false; up = false }
            for r in &g.info[&k.f].refs {
                let Some(q) = cover(k, r) else { continue };
                for o in m {
                    let t = &g.blocks[*o as usize]; if t.rect().meet(&q).is_none() { continue; }
                    let last = if r.r1.abs { if (r.r1.v as i64) < k.r0 as i64 && !(r.r0.abs && !r.r1.abs) { -1 } else { 1 } } else { r.r1.v as i64 };
                    let first = if r.r0.abs { if r.r0.v as i64 > k.r1 as i64 { 1 } else { -1 } } else { r.r0.v as i64 };
                    let (hi, lo) = (last.max(if r.r0.abs { i64::MIN } else { r.r0.v as i64 }), first.min(if r.r1.abs { i64::MAX } else { r.r1.v as i64 }));
                    if hi > 0 { down = false } if lo < 0 { up = false }
                    if hi == 0 || lo == 0 { same.entry(*b).or_default().push(*o) }
                }
            }
        }
        // Within one row, what reads what.
        let mut order = vec![]; let mut state: HashMap<u32, u8> = HashMap::new(); let mut loops = false;
        fn visit(b: u32, same: &HashMap<u32, Vec<u32>>, state: &mut HashMap<u32, u8>, order: &mut Vec<u32>, loops: &mut bool) {
            match state.get(&b) { Some(2) => return, Some(1) => { *loops = true; return; } _ => {} } state.insert(b, 1);
            if let Some(v) = same.get(&b) { for x in v { visit(*x, same, state, order, loops) } } state.insert(b, 2); order.push(b)
        }
        if (down || up) && m.len() < 2000 { for b in m { visit(*b, &same, &mut state, &mut order, &mut loops) } } else { loops = true }
        let sweep = (down || up) && !loops && inside(m[0]);
        let mut ov = Overlay { demand: !sweep, ..Default::default() };
        let lo = m.iter().filter_map(|b| d.rows[*b as usize]).map(|r| r.0).min().unwrap(); let hi = m.iter().filter_map(|b| d.rows[*b as usize]).map(|r| r.1).max().unwrap();
        let mut spans = vec![];
        for b in m {
            let k = &g.blocks[*b as usize]; let (a, z) = if !sweep { (k.r0, k.r1) } else if down { (k.r0.max(lo), k.r1) } else { (k.r0, k.r1.min(hi)) };
            if a > z { continue; } spans.push((*b, a, z));
        }
        if sweep {
            let at: HashMap<u32, (u32, u32)> = spans.iter().map(|s| (s.0, (s.1, s.2))).collect();
            let act: Vec<(u32, Block, u32, u32)> = order.iter().filter_map(|b| at.get(b).map(|s| (*b, g.blocks[*b as usize], s.0, s.1))).collect();
            return self.sweep(&act, down, &mut ov).map(|v| (v, HashMap::new()));
        }
        for (b, a, z) in &spans { let k = &g.blocks[*b as usize]; ov.cols.entry((k.s, k.c)).or_default().push(OvCol { r0: *a, v: vec![None; (z - a + 1) as usize] }) }
        let put = |ov: &mut Overlay, k: &Block, r: u32, v: Val| { let o = ov.cols.get_mut(&(k.s, k.c)).unwrap().iter_mut().find(|o| r >= o.r0 && r < o.r0 + o.v.len() as u32).unwrap(); let i = (r - o.r0) as usize; o.v[i] = Some(v) };
        let mut reads: HashMap<(u32, u32, u32), Vec<Rect>> = HashMap::new();
        let mut calc = |ov: &Overlay, k: &Block, r: u32| -> Result<Val, (u32, u32, u32)> {
            let mut ev = Ev::new(self, &self.caches, k.s); ev.ov = Some(ov); ev.col = k.c; ev.row = r; let v = ev.finish(self.form(k.f));
            match ev.missing.get() { Some(x) => Err(x), None => { if g.info[&k.f].dynamic { reads.insert((k.s, r, k.c), ev.reads.take()); } Ok(match v { Val::Arr(a) => a.v[0].clone(), v => v }) } }
        };
        {
            let find = |s: u32, r: u32, c: u32| m.iter().map(|b| g.blocks[*b as usize]).find(|k| k.rect().has(s, r, c)).unwrap();
            let mut on: std::collections::HashSet<(u32, u32, u32)> = Default::default();
            for (b, a, z) in &spans { let k = g.blocks[*b as usize]; for r in *a..=*z {
                DONE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let mut stack = vec![(k, r)]; on.insert((k.s, r, k.c));
                while let Some((k, r)) = stack.last().copied() {
                    if stopping() { return None; }
                    let me = (k.s, r, k.c);
                    let known = ov.cols[&(k.s, k.c)].iter().any(|o| r >= o.r0 && r < o.r0 + o.v.len() as u32 && o.v[(r - o.r0) as usize].is_some());
                    if !known { match calc(&ov, &k, r) {
                        Ok(v) => put(&mut ov, &k, r, v),
                        Err(x) => {
                            if on.contains(&x) { // A true circle: every cell from there round to here.
                                while let Some((k, r)) = stack.pop() { on.remove(&(k.s, r, k.c)); put(&mut ov, &k, r, Val::Err(E::Circ)); if (k.s, r, k.c) == x { break; } }
                            } else { on.insert(x); stack.push((find(x.0, x.1, x.2), x.1)) }
                            continue;
                        }
                    } }
                    stack.pop(); on.remove(&me);
                }
            } }
        }
        let out = spans.iter().map(|(b, a, _)| { let k = g.blocks[*b as usize]; let o = ov.cols.get_mut(&(k.s, k.c)).unwrap().iter_mut().find(|o| o.r0 == *a).unwrap(); (*b, *a, std::mem::take(&mut o.v).into_iter().map(|v| v.unwrap_or(Val::Err(E::Circ))).collect()) }).collect();
        Some((out, reads))
    }

    /// Works a self-reading group out row by row: compiled where the formulas allow, one cell at a time where not.
    fn sweep(&self, act: &[(u32, Block, u32, u32)], down: bool, ov: &mut Overlay) -> Option<Vec<(u32, u32, Vec<Val>)>> {
        let mut runs: Vec<Run> = act.iter().map(|(_, k, p, q)| Run { s: k.s, c: k.c, r0: *p, v: vec![None; (q - p + 1) as usize] }).collect();
        let progs: Vec<Option<Prog>> = act.iter().map(|(_, k, p, _)| crate::chain::compile(self, self.form(k.f), k.s, *p, k.c, &runs)).collect();
        // The general evaluator sees results through the overlay, which is brought up to date only when it is needed.
        let (a, z) = (act.iter().map(|x| x.2).min().unwrap(), act.iter().map(|x| x.3).max().unwrap()); let mut seen: Vec<u32> = vec![0; act.len()]; let mut place: Vec<usize> = vec![];
        let mut fresh = 0u64;
        for i in 0..=(z - a) {
            let r = if down { a + i } else { z - i };
            if i % 1024 == 0 { if stopping() { return None; } DONE.fetch_add(std::mem::take(&mut fresh), std::sync::atomic::Ordering::Relaxed); }
            for j in 0..act.len() {
                let (_, k, p, q) = act[j]; if r < p || r > q { continue; }
                let v = match progs[j].as_ref().and_then(|x| x.at(r, &runs)) { Some(x) => Val::Num(x), None => {
                    if place.is_empty() { for x in &runs { let o = ov.cols.entry((x.s, x.c)).or_default(); place.push(o.len()); o.push(OvCol { r0: x.r0, v: vec![None; x.v.len()] }) } }
                    for (x, (n, at)) in runs.iter().zip(seen.iter_mut().zip(&place)) { let o = &mut ov.cols.get_mut(&(x.s, x.c)).unwrap()[*at].v; let len = x.v.len(); while (*n as usize) < len { let m = if down { *n as usize } else { len - 1 - *n as usize }; let Some(v) = &x.v[m] else { break }; o[m] = Some(v.clone()); *n += 1 } }
                    let mut ev = Ev::new(self, &self.caches, k.s); ev.ov = Some(&*ov); ev.col = k.c; ev.row = r; let v = ev.finish(self.form(k.f));
                    if ev.missing.get().is_some() { Val::Err(E::Circ) } else { match v { Val::Arr(a) => a.v[0].clone(), v => v } }
                } };
                runs[j].v[(r - p) as usize] = Some(v); fresh += 1;
            }
        }
        DONE.fetch_add(fresh, std::sync::atomic::Ordering::Relaxed);
        Some(act.iter().zip(runs).map(|((b, _, p, _), x)| (*b, *p, x.v.into_iter().map(|v| v.unwrap_or(Val::Err(E::Circ))).collect())).collect())
    }

    fn commit(&mut self, k: &Block, r0: u32, out: Out, again: &mut Vec<Rect>) {
        match out {
            Out::Nums(v) => { self.drop_spills(k.s, r0, r0 + v.len() as u32 - 1, k.c, again); self.sheet_mut(k.s).col_mut(k.c).set_nums(r0, &v) }
            Out::Vals(v) => {
                self.drop_spills(k.s, r0, r0 + v.len() as u32 - 1, k.c, again);
                for (i, v) in v.into_iter().enumerate() {
                    let r = r0 + i as u32;
                    if let Val::Arr(a) = &v { let x = self.spill(k.s, r, k.c, a, again); self.put(k.s, r, k.c, &x) } else { self.put(k.s, r, k.c, &v) }
                }
            }
        }
    }
    fn drop_spills(&mut self, s: u32, r0: u32, r1: u32, c: u32, again: &mut Vec<Rect>) {
        if self.sheet(s).map_or(true, |x| x.spills.is_empty()) { return; }
        let old: Vec<Rect> = self.sheet(s).unwrap().spills.iter().filter(|q| q.c0 == c && q.r0 >= r0 && q.r0 <= r1).copied().collect();
        for q in old { self.clear_spill(q); if q.c1 > q.c0 { again.push(Rect { c0: q.c0 + 1, ..q }) } if q.r1 > q.r0 { again.push(Rect { r0: q.r0 + 1, c1: q.c0, ..q }) } }
    }
    pub(crate) fn clear_spill(&mut self, q: Rect) {
        self.sheet_mut(q.s).spills.retain(|x| *x != q);
        for r in q.r0..=q.r1 { for c in q.c0..=q.c1 { if (r, c) != (q.r0, q.c0) { self.put(q.s, r, c, &Val::Empty) } } }
    }
    /// Lay an array out from its cell. Returns what the cell itself shows.
    fn spill(&mut self, s: u32, r: u32, c: u32, a: &Arr, again: &mut Vec<Rect>) -> Val {
        let (h, w) = (a.rows as u32, a.cols as u32);
        if r + h > MAX_ROW || c + w > MAX_COL { return Val::Err(E::Spill); }
        let q = Rect { s, r0: r, c0: c, r1: r + h - 1, c1: c + w - 1 };
        let sh = self.sheet(s).unwrap();
        let blocked = (r..=q.r1).any(|i| (c..=q.c1).any(|j| (i, j) != (r, c) && (sh.raw(i, j).0 != 0 || sh.form(i, j) != 0))) || sh.merges.iter().any(|m| m.meet(&q).is_some());
        if blocked { self.blocked.insert((s, r, c), q); return Val::Err(E::Spill); }
        self.blocked.remove(&(s, r, c));
        for i in 0..h { for j in 0..w { if (i, j) != (0, 0) { let v = a.at(i as usize, j as usize); self.put(s, r + i, c + j, if let Val::Empty = v { &Val::Num(0.0) } else { v }) } } }
        self.sheet_mut(s).spills.push(q);
        // The cell itself is already in the right order; only the rest is news to its readers.
        if w > 1 { again.push(Rect { c0: c + 1, ..q }) } if h > 1 { again.push(Rect { r0: r + 1, c1: c, ..q }) }
        if let Val::Empty = a.v[0] { Val::Num(0.0) } else { a.v[0].clone() }
    }
}
