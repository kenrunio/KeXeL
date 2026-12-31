'use strict'
// Cell names in the R1C1 style. The engine only knows A1, so names are turned into R1C1 when they are
// shown and back into A1 when they are typed. A relative name such as R[-1]C depends on the cell it is in.
const RC = (() => {
  const R = 1048576, C = 16384, letters = c => { let s = ''; for (c++; c > 0; c = (c - 1) / 26 | 0) s = String.fromCharCode(65 + (c - 1) % 26) + s; return s }, number = s => [...s.toUpperCase()].reduce((n, x) => n * 26 + x.charCodeAt(0) - 64, 0) - 1
  const skip = `"(?:[^"]|"")*"|'(?:[^']|'')*'`, before = '(?<![\\p{L}\\p{N}_.$\\\\\\]])', after = '(?![\\p{L}\\p{N}_.(!\\[])', B = '(\\[-?\\d+\\]|\\d+)?'
  const A = new RegExp(`${skip}|${before}(?:(\\$?)([A-Za-z]{1,3})(\\$?)(\\d{1,7})|(\\$?)([A-Za-z]{1,3}):(\\$?)([A-Za-z]{1,3})|(\\$?)(\\d{1,7}):(\\$?)(\\d{1,7}))${after}`, 'gu')
  const Z = new RegExp(`${skip}|${before}(?:R${B}C${B}|R${B}(?::R${B})?|C${B}(?::C${B})?)${after}`, 'giu')
  const one = (k, abs, v, at) => abs ? k + (v + 1) : v === at ? k : `${k}[${v - at}]`
  /** Where one part points: a plain number is fixed, one in brackets counts from the cell. Past an edge it comes round the other side, as in Excel. */
  const part = (t, at, n) => { if (!t) return [false, at]; if (t[0] !== '[') { const v = t - 1; return v >= 0 && v < n ? [true, v] : null } const v = at + +t.slice(1, -1); return Math.abs(v - at) < n ? [false, (v + n) % n] : null }
  const lone = m => /^["']/.test(m), $ = p => p[0] ? '$' : ''
  /** A1 names in a formula or a range, as R1C1. */
  const to = (t, r, c) => t.replace(A, (m, a, l, b, n, a1, l1, a2, l2, b1, n1, b2, n2) => {
    if (lone(m)) return m
    if (l) { const x = number(l), y = n - 1; return x < C && y >= 0 && y < R ? one('R', b, y, r) + one('C', a, x, c) : m }
    const p = l1 ? 'C' : 'R', [u, v] = l1 ? [number(l1), number(l2)] : [n1 - 1, n2 - 1], lim = l1 ? C : R, at = l1 ? c : r; if (u < 0 || v < 0 || u >= lim || v >= lim) return m
    const x = one(p, l1 ? a1 : b1, u, at), y = one(p, l1 ? a2 : b2, v, at); return x === y ? x : x + ':' + y
  })
  const back = (m, g, r, c) => {
    const [y, x, r0, r1, c0, c1] = g; if (/^R(\[-?\d+\]|\d+)?C/i.test(m)) { const p = part(y, r, R), q = part(x, c, C); return p && q ? $(q) + letters(q[1]) + $(p) + (p[1] + 1) : null }
    const row = /^R/i.test(m), two = m.includes(':'), a = part(row ? r0 : c0, row ? r : c, row ? R : C), b = two ? part(row ? r1 : c1, row ? r : c, row ? R : C) : a; if (!a || !b) return null; const w = p => $(p) + (row ? p[1] + 1 : letters(p[1])); return w(a) + ':' + w(b)
  }
  /** R1C1 names in what someone typed, as A1. A1 names pass through, so either can be typed. */
  const from = (t, r, c) => t.replace(Z, (m, ...g) => lone(m) ? m : back(m, g, r, c) ?? m)
  /** Every R1C1 name in a formula: where it is in the text, and the same name as A1. */
  const all = (t, r, c) => { const o = []; for (const m of t.matchAll(Z)) { if (lone(m[0])) continue; const a = back(m[0], m.slice(1), r, c); if (a) o.push({ at: m.index, n: m[0].length, a1: a }) } return o }
  return { to, from, all }
})()
if (typeof module !== 'undefined') module.exports = RC
