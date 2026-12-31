//! Times the kinds of sheet that make Excel slow. Prints "name<TAB>milliseconds<TAB>check value".
use engine::*;
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect(); let only = args.iter().find(|a| *a != "--cpu").cloned();
    let card = if args.iter().any(|a| a == "--cpu") { None } else { match gpu::Card::find() { Ok(c) => Some(std::sync::Arc::new(c) as std::sync::Arc<dyn engine::accel::Accel>), Err(e) => { eprintln!("{e}"); None } } };
    let go = |name: &str, build: &dyn Fn(&mut Book, u32) -> (u32, u32)| {
        if only.as_ref().map_or(false, |o| !name.contains(o.as_str())) { return; }
        let mut b = Book::empty(); b.accel = card.clone(); let s = b.new_sheet("S"); let (r, c) = build(&mut b, s); b.calc_now();
        // The middle of five runs, as after pressing Ctrl+Alt+F9.
        let mut t: Vec<f64> = (0..5).map(|_| { b.caches = Default::default(); b.calc_now().ms }).collect(); t.sort_by(f64::total_cmp);
        println!("{name}\t{:.1}\t{:?}\t{}", t[2], b.get(s, r, c), b.last.gpu_cells);
    };
    let num = |b: &mut Book, s, r, c, v: f64| b.put(s, r, c, &Val::Num(v));
    let form = |b: &mut Book, s, c: u32, r0: u32, r1: u32, t: &str| { let e = b.parse(t, r0, c).unwrap(); let id = b.intern(e); let col = b.sheet_mut(s).col_mut(c); for r in r0..=r1 { col.set_form(r, id) } };
    let mix = |i: u32, m: u32| (i.wrapping_mul(2654435761) >> 7) % m;
    go("arith", &|b, s| { let n = 1_000_000; for r in 0..n { num(b, s, r, 0, r as f64 * 0.5); num(b, s, r, 1, mix(r, 1000) as f64 + 1.0) } form(b, s, 2, 0, n - 1, "=A1*B1+A1/B1-3"); form(b, s, 3, 0, n - 1, "=IF(C1>1000,C1*0.9,C1+1)"); form(b, s, 4, 0, n - 1, "=ROUND(D1/7,2)"); (n - 1, 4) });
    go("balance", &|b, s| { let n = 1_000_000; for r in 0..n { num(b, s, r, 0, mix(r, 100) as f64) } form(b, s, 1, 0, 0, "=A1"); form(b, s, 1, 1, n - 1, "=B1+A2"); (n - 1, 1) });
    go("vlookup", &|b, s| { let n = 100_000; for r in 0..n { num(b, s, r, 0, mix(r, 1 << 25) as f64); num(b, s, r, 1, r as f64); num(b, s, r, 3, mix((r * 7) % n, 1 << 25) as f64) } form(b, s, 4, 0, n - 1, "=VLOOKUP(D1,$A$1:$B$100000,2,FALSE)"); (n - 1, 4) });
    go("sumifs_eq", &|b, s| { let n = 100_000; for r in 0..n { num(b, s, r, 0, mix(r, 5000) as f64); num(b, s, r, 1, mix(r + 9, 50) as f64); num(b, s, r, 2, r as f64) } form(b, s, 4, 0, 19_999, "=SUMIFS($C$1:$C$100000,$A$1:$A$100000,A1,$B$1:$B$100000,B1)"); (19_999, 4) });
    // Year to date by store: 200,000 sales, 500 stores down, 12 months across.
    go("sumifs_ytd", &|b, s| { let n = 200_000; for r in 1..=n { num(b, s, r, 0, ((r - 1) % 500 + 1) as f64); num(b, s, r, 1, ((r - 1) / 500 % 12 + 1) as f64); num(b, s, r, 2, (r * 104729 % 997 + 1) as f64) } for r in 1..=500 { num(b, s, r, 4, r as f64) } for m in 1..=12u32 { num(b, s, 0, 4 + m, m as f64); let c = 4 + m; let l = engine::value::col_name(c); form(b, s, c, 1, 500, &format!("=SUMIFS($C$2:$C$200001,$A$2:$A$200001,$E2,$B$2:$B$200001,\"<=\"&{l}$1)")) } (1, 16) });
    // Rolling 30 days: 200,000 orders over five years; for each day, how many orders in the 30 days to it were at least each size.
    go("countifs_rolling", &|b, s| { let n = 200_000u32; let d0 = 44927u32; for r in 1..=n { num(b, s, r, 0, (d0 + mix(r, 1826)) as f64); num(b, s, r, 1, (mix(r + 3, 5000) + 1) as f64) } for r in 1..=1826 { num(b, s, r, 4, (d0 + r - 1) as f64) } for (i, x) in [100, 250, 500, 1000, 2000, 4000].iter().enumerate() { let c = 5 + i as u32; num(b, s, 0, c, *x as f64); let l = engine::value::col_name(c); form(b, s, c, 1, 1826, &format!("=COUNTIFS($A$2:$A$200001,\">\"&($E2-30),$A$2:$A$200001,\"<=\"&$E2,$B$2:$B$200001,\">=\"&{l}$1)")) } (1826, 5) });
    // A price and quantity grid: for each lowest price down and lowest quantity across, the sales of orders at or above both.
    go("sumifs_grid", &|b, s| { let n = 200_000u32; for r in 1..=n { num(b, s, r, 0, (mix(r, 1000) + 1) as f64); num(b, s, r, 1, (mix(r + 7, 100) + 1) as f64); num(b, s, r, 2, (mix(r + 11, 5000) + 1) as f64) } for r in 1..=1000 { num(b, s, r, 4, r as f64) } for i in 0..12u32 { let c = 5 + i; num(b, s, 0, c, (1 + i * 8) as f64); let l = engine::value::col_name(c); form(b, s, c, 1, 1000, &format!("=SUMIFS($C$2:$C$200001,$A$2:$A$200001,\">=\"&$E2,$B$2:$B$200001,\">=\"&{l}$1)")) } (1, 5) });
    // For each of 100,000 deals, how many earlier deals were bigger: one long column, two open-ended conditions.
    go("countifs_bigger", &|b, s| { let n = 100_000u32; for r in 1..=n { num(b, s, r, 0, (44927 + mix(r, 1826)) as f64); num(b, s, r, 1, (mix(r + 5, 1_000_000) + 1) as f64) } form(b, s, 2, 1, n, "=COUNTIFS($A$2:$A$100001,\"<\"&A2,$B$2:$B$100001,\">\"&B2)"); (1, 2) });
    // The biggest earlier deal that was smaller than this one, and the same counted with SUMPRODUCT.
    go("maxifs_earlier", &|b, s| { let n = 100_000u32; for r in 1..=n { num(b, s, r, 0, (44197 + mix(r, 1826)) as f64); num(b, s, r, 1, (mix(r + 5, 1_000_000) + 1) as f64) } form(b, s, 2, 1, n, "=MAXIFS($B$2:$B$100001,$A$2:$A$100001,\"<\"&A2,$B$2:$B$100001,\"<\"&B2)"); (1, 2) });
    go("minifs_later", &|b, s| { let n = 100_000u32; for r in 1..=n { num(b, s, r, 0, (44197 + mix(r, 1826)) as f64); num(b, s, r, 1, (mix(r + 5, 1_000_000) + 1) as f64) } form(b, s, 2, 1, n, "=MINIFS($B$2:$B$100001,$A$2:$A$100001,\">\"&A2,$B$2:$B$100001,\">\"&B2)"); (1, 2) });
    go("sumproduct_bigger", &|b, s| { let n = 100_000u32; for r in 1..=n { num(b, s, r, 0, (44197 + mix(r, 1826)) as f64); num(b, s, r, 1, (mix(r + 5, 1_000_000) + 1) as f64) } form(b, s, 2, 1, n, "=SUMPRODUCT(($A$2:$A$100001<A2)*($B$2:$B$100001>B2))"); (1, 2) });
    go("sumifs_range", &|b, s| { let n = 100_000; for r in 0..n { num(b, s, r, 0, mix(r, 100_000) as f64); num(b, s, r, 1, mix(r + 9, 5000) as f64); num(b, s, r, 2, (r % 97) as f64) } form(b, s, 4, 0, 19_999, "=SUMIFS($C$1:$C$100000,$A$1:$A$100000,\">=\"&A1,$B$1:$B$100000,\"<\"&B1)"); (19_999, 4) });
    go("growing_sum", &|b, s| { let n = 100_000; for r in 0..n { num(b, s, r, 0, mix(r, 100) as f64) } form(b, s, 1, 0, n - 1, "=SUM(A$1:A1)"); (n - 1, 1) });
}
