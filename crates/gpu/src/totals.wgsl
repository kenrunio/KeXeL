enable wgpu_f64;
struct Shape { rows: u32, conds: u32, first: u32, sums: u32 }
@group(0) @binding(0) var<uniform> p: Shape;
@group(0) @binding(1) var<storage, read> ranks: array<u32>;   // condition by condition
@group(0) @binding(2) var<storage, read> bounds: array<u32>;  // question by question, low then high
@group(0) @binding(3) var<storage, read> vals: array<f64>;
@group(0) @binding(4) var<storage, read_write> sums: array<f64>;
@group(0) @binding(5) var<storage, read_write> counts: array<u32>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = p.first + id.x;
    let at = q * p.conds * 2u;
    if (at >= arrayLength(&bounds)) { return; }
    var lo: array<u32, 5>;
    var width: array<u32, 5>;
    for (var c = 0u; c < p.conds; c++) {
        lo[c] = bounds[at + c * 2u];
        let hi = bounds[at + c * 2u + 1u];
        if (hi < lo[c]) { sums[q] = 0.0lf; counts[q] = 0u; return; }
        width[c] = hi - lo[c];
    }
    var t = 0.0lf;
    var n = 0u;
    for (var i = 0u; i < p.rows; i++) {
        // One subtraction tests both ends: anything below the low end wraps round to a huge number.
        var ok = ranks[i] - lo[0] <= width[0];
        for (var c = 1u; c < p.conds; c++) { ok = ok && (ranks[c * p.rows + i] - lo[c] <= width[c]); }
        if (ok) {
            n++;
            let v = vals[i];
            // 1 adds the values up; 2 and 3 keep the largest or the smallest.
            if (p.sums == 1u) { t += v; } else if (p.sums == 2u) { if (n == 1u || v > t) { t = v; } } else if (p.sums == 3u) { if (n == 1u || v < t) { t = v; } }
        }
    }
    sums[q] = t;
    counts[q] = n;
}
