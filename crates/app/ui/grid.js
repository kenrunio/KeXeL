'use strict'
// The sheet: where everything is, drawing it, the mouse, and typing into cells.
const $ = q => document.querySelector(q), MAXR = 1048576, MAXC = 16384
const colName = c => { let s = ''; for (c++; c > 0; c = (c - 1) / 26 | 0) s = String.fromCharCode(65 + (c - 1) % 26) + s; return s }
const a1 = (r, c) => colName(c) + (r + 1)
const colNum = s => [...s.toUpperCase()].reduce((n, x) => n * 26 + x.charCodeAt(0) - 64, 0) - 1
const area = q => q[0] === 0 && q[2] === MAXR - 1 ? colName(q[1]) + ':' + colName(q[3]) : q[1] === 0 && q[3] === MAXC - 1 ? (q[0] + 1) + ':' + (q[2] + 1) : q[0] === q[2] && q[1] === q[3] ? a1(q[0], q[1]) : a1(q[0], q[1]) + ':' + a1(q[2], q[3])
// Cell names as the person has chosen to see them. The engine is always asked in A1.
let Prefs = {}
const fixed = q => area(q).replace(/[A-Z]+|\d+/g, '$$$&'), nm = q => Prefs.rc ? RC.to(fixed(q), 0, 0) : area(q), colHead = c => Prefs.rc ? c + 1 : colName(c)
/** A formula from the engine, as it is shown in the cell at r, c. */
const see = (t, r, c) => Prefs.rc && t && t[0] === '=' ? RC.to(t, r, c) : t
/** What was typed in the cell at r, c, for the engine. An instruction in { } is words, so there only a name with a number in it counts. */
const engineText = (t, r, c) => !Prefs.rc ? t : /^[=+]/.test(t) ? RC.from(t, r, c) : t[0] === '{' ? t.replace(/(?<![\p{L}\p{N}_$])R(\[-?\d+\]|\d+)?C(\[-?\d+\]|\d+)?(?![\p{L}\p{N}_(])/gu, m => /\d/.test(m) ? RC.from(m, r, c) : m) : t
const typedArea = t => parseArea(Prefs.rc ? RC.from(t, ...G.a) : t)
const norm = (a, b, c, d) => [Math.min(a, c), Math.min(b, d), Math.max(a, c), Math.max(b, d)]
const has = (q, r, c) => r >= q[0] && r <= q[2] && c >= q[1] && c <= q[3]
const meets = (p, q) => p[0] <= q[2] && q[0] <= p[2] && p[1] <= q[3] && q[1] <= p[3]
function parseArea(t) {
  t = t.trim().replace(/\$/g, ''); let m = /^([A-Za-z]{1,3})(\d+)(?::([A-Za-z]{1,3})(\d+))?$/.exec(t)
  if (m) { const q = norm(m[2] - 1, colNum(m[1]), (m[4] || m[2]) - 1, colNum(m[3] || m[1])); return q[0] >= 0 && q[2] < MAXR && q[3] < MAXC ? q : null }
  if (m = /^([A-Za-z]{1,3}):([A-Za-z]{1,3})$/.exec(t)) { const q = norm(0, colNum(m[1]), MAXR - 1, colNum(m[2])); return q[3] < MAXC ? q : null }
  if (m = /^(\d+):(\d+)$/.exec(t)) { const q = norm(m[1] - 1, 0, m[2] - 1, MAXC - 1); return q[0] >= 0 && q[2] < MAXR ? q : null } return null
}
/** Positions along one direction, with only the unusual sizes stored. */
class Axis {
  constructor(d, max, sizes = [], hidden = []) {
    this.d = d; this.max = max; const seg = hidden.map(([s, n]) => [s, n, 0]); const inside = i => hidden.some(([s, n]) => i >= s && i < s + n)
    for (const [i, h] of sizes) if (!inside(i)) seg.push([i, 1, h]); seg.sort((a, b) => a[0] - b[0]); let off = 0; this.seg = seg; this.off = seg.map(([, n, h]) => { const o = off; off += n * (h - d); return o }); this.all = off
  }
  find(i) { let a = 0, b = this.seg.length; while (a < b) { const m = a + b >> 1; if (this.seg[m][0] <= i) a = m + 1; else b = m } return a - 1 }
  size(i) { const k = this.find(i), s = this.seg[k]; return s && i < s[0] + s[1] ? s[2] : this.d }
  pos(i) { const k = this.find(i - 1); if (k < 0) return i * this.d; const s = this.seg[k]; return i * this.d + this.off[k] + Math.min(i - s[0], s[1]) * (s[2] - this.d) }
  at(p) { let a = 0, b = this.max - 1; while (a < b) { const m = a + b + 1 >> 1; if (this.pos(m) <= p) a = m; else b = m - 1 } return a }
  step(i, d) { do i += d; while (i >= 0 && i < this.max && this.size(i) === 0); return i < 0 || i >= this.max ? null : i }
}
const G = { sel: [[0, 0, 0, 0]], a: [0, 0], from: [0, 0], tr: 0, tc: 0, z: 1, data: new Map(), styles: {}, got: null, gotRev: -1, ants: null, edit: null, marks: [], fillTo: null, headings: true, formulas: false, places: {} }
const cv = $('#cv'), cx0 = cv.getContext('2d');
/** What the painter draws on: the screen, or a page's pen while printing. */
let cx = cx0
/** A right-to-left sheet is drawn mirrored, column A on the right; only its text is turned back to read normally. */
const RTL = () => !!S?.sheet?.rtl, flat = CanvasRenderingContext2D.prototype.fillText
cx0.fillText = function (t, x, y) { if (!this.flip) return flat.call(this, t, x, y); const w = this.measureText(t).width, a = this.textAlign, l = a === 'center' ? x - w / 2 : a === 'right' || a === 'end' ? x - w : x; this.save(); this.scale(-1, 1); this.textAlign = 'left'; flat.call(this, t, -(l + w), y); this.restore() }
/** Where a box drawn at x, w on the sheet sits among the page's own boxes, which are never mirrored. */
const sx = (x, w = 0) => RTL() ? cv.offsetLeft + cv.clientWidth - x - w : cv.offsetLeft + x
/** Grouping: the deepest group of rows and of columns, and the room beside the headings for their buttons. */
const deep = L => L?.length ? Math.max(...L.map(x => x[2])) : 0, OW = () => { const n = deep(S?.sheet?.lr); return n ? 16 * (n + 1) + 2 : 0 }, OH = () => { const n = deep(S?.sheet?.lc); return n ? 16 * (n + 1) + 2 : 0 }
const ed = $('#ed'), bar = $('#bar'), HH = () => OH() + (G.headings ? Math.round(20 * G.z) : OW() ? 18 : 0)
const HW = () => OW() + (G.headings ? Math.round(Math.max(30, String((G.rowsV?.at(-1)?.i ?? 99) + 1).length * 8 + 12) * Math.max(1, G.z)) : OH() ? 18 : 0)
const key = (r, c) => r * MAXC + c, cellAt = (r, c) => G.data.get(key(r, c)), sheet = () => S.sheet

function setSheet(s) { G.rows = new Axis(20, MAXR, s.heights, s.hr); G.cols = new Axis(64, MAXC, s.widths, s.hc); G.fr = s.freeze[0]; G.fc = s.freeze[1]; G.f0r = G.f0c = 0
  // A split is this window's own: rows f0r up to fr stay in the top part, columns f0c up to fc in the left part.
  if (G.split && G.split.id === s.id && !G.fr && !G.fc) Object.assign(G, G.split.at); else G.split = null
  G.tr = Math.max(G.tr, G.fr); G.tc = Math.max(G.tc, G.fc) }
function visible() {
  const w = cv.clientWidth, h = cv.clientHeight, go = (ax, fr, from, start, end, f0) => { const v = []; let p = start; for (let i = f0; i < fr && p < end; i++) { const n = Math.round(ax.size(i) * G.z); if (n) { v.push({ i, p, n }); p += n } } const cut = p; for (let i = from; i < ax.max && p < end;) { const k = ax.find(i), s = ax.seg[k]; if (s && s[2] === 0 && i < s[0] + s[1]) { i = s[0] + s[1]; continue } const n = Math.round(ax.size(i) * G.z); v.push({ i, p, n }); p += n; i++ } return [v, cut] }
  const y0 = HH(); [G.rowsV, G.cutY] = go(G.rows, G.fr, G.tr, y0, h, G.f0r || 0);[G.colsV, G.cutX] = go(G.cols, G.fc, G.tc, HW(), w, G.f0c || 0)
}
const xOf = c => c < G.fc ? HW() + Math.round((G.cols.pos(c) - G.cols.pos(G.f0c || 0)) * G.z) : G.cutX + Math.round((G.cols.pos(c) - G.cols.pos(G.tc)) * G.z)
const yOf = r => r < G.fr ? HH() + Math.round((G.rows.pos(r) - G.rows.pos(G.f0r || 0)) * G.z) : G.cutY + Math.round((G.rows.pos(r) - G.rows.pos(G.tr)) * G.z)
const box = q => { const x = xOf(q[1]), y = yOf(q[0]); return [x, y, (q[3] >= MAXC - 1 ? cv.clientWidth + 9 : xOf(q[3] + 1)) - x, (q[2] >= MAXR - 1 ? cv.clientHeight + 9 : yOf(q[2] + 1)) - y] }
const merged = (r, c) => S.sheet.merges.find(m => has(m, r, c))

let asking = false, again = false
async function fetchView() {
  if (asking) { again = true; return } visible(); const R = G.rowsV, C = G.colsV; if (!R.length || !C.length) return
  const tr = G.tr, tc = G.tc, r1 = R.at(-1).i, c1 = C.at(-1).i, need = [tr, tc, r1, c1], g = G.got
  if (g && G.gotRev === S.rev && G.gotSheet === S.sheet.id && G.gotAs === !!G.formulas + ' ' + !!Prefs.rc && g[0] <= need[0] && g[1] <= need[1] && g[2] >= need[2] && g[3] >= need[3]) return
  const main = [Math.max(0, tr - 30), Math.max(0, tc - 12), Math.min(MAXR - 1, r1 + 30), Math.min(MAXC - 1, c1 + 6)], areas = []
  // Long hidden stretches are skipped rather than fetched.
  let a = main[0]; for (const [s, n] of S.sheet.hr) { if (s + n <= a || s > main[2]) continue; if (n > 50) { if (s > a) areas.push([a, main[1], s - 1, main[3]]); a = s + n } } if (a <= main[2]) areas.push([a, main[1], main[2], main[3]])
  if (G.fr) areas.push([G.f0r || 0, main[1], G.fr - 1, main[3]]); if (G.fc) areas.push([main[0], G.f0c || 0, main[2], G.fc - 1]); if (G.fr && G.fc) areas.push([G.f0r || 0, G.f0c || 0, G.fr - 1, G.fc - 1]); for (const m of S.sheet.merges) if (meets(m, main) && !has(main, m[0], m[1])) areas.push([m[0], m[1], m[0], m[1]])
  asking = true; const id = S.sheet.id, rev = S.rev, as = !!G.formulas + ' ' + !!Prefs.rc
  try { const v = await api('view', { s: id, areas, formulas: G.formulas }); if (id === S.sheet.id) { G.data = new Map(v.cells.map(c => [key(c[0], c[1]), c])); if (G.formulas && Prefs.rc) for (const c of v.cells) if (c[2]) c[2] = see(c[2], c[0], c[1]); G.styles = v.styles; G.sparks = new Map(v.sparks.map(k => [key(k[0], k[1]), k])); G.got = main; G.gotRev = rev === v.rev ? rev : v.rev; G.gotSheet = id; G.gotAs = as; if (v.rev !== S.rev) await sync(); draw() } } catch (e) { say(e) } finally { asking = false; if (again) { again = false; fetchView() } }
}
const refresh = () => { G.gotRev = -1; draw(); return fetchView() }
let due = 0; const draw = () => { if (!due) due = requestAnimationFrame(() => { due = 0; paint() }) }

const fontOf = s => `${s.i ? 'italic ' : ''}${s.b ? 'bold ' : ''}${s.size * 4 / 3 * G.z}px "${s.font}", Calibri, sans-serif`
const PLAIN = { font: 'Calibri', size: 11, h: 0, v: 0, border: [[0], [0], [0], [0]] }
const widths = new Map(); const wide = (t, f) => { const k = f + '|' + t; let w = widths.get(k); if (w === undefined) { if (widths.size > 20000) widths.clear(); cx.font = f; w = cx.measureText(t).width; widths.set(k, w) } return w }
function fit(t, f, w) { if (wide(t, f) <= w) return t; if (/E/.test(t)) return null; const n = Number(t); const dot = t.indexOf('.'); if (dot < 0) { const e = n.toExponential(2).replace(/e([+-])(\d)$/, 'E$10$2').replace('e', 'E'); return wide(e, f) <= w ? e : null } for (let d = t.length - dot - 2; d >= 0; d--) { const x = n.toFixed(d); if (wide(x, f) <= w) return d ? x.replace(/\.?0+$/, '') : x } return null }
function lines(t, f, w) { const o = []; for (const p of t.split('\n')) { let l = ''; for (const k of p.split(/(?<= )/)) { if (l && wide((l + k).trimEnd(), f) > w) { o.push(l.trimEnd()); l = k } else l += k; while (wide(l, f) > w && l.length > 1) { let n = l.length - 1; while (n > 1 && wide(l.slice(0, n), f) > w) n--; o.push(l.slice(0, n)); l = l.slice(n) } } o.push(l) } return o }

function paint() {
  const w = cv.parentElement.clientWidth - 17, h = cv.parentElement.clientHeight - 17, dpr = devicePixelRatio || 1; if (w < 20 || h < 20 || !G.rows) return
  if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(h * dpr)) { cv.width = Math.round(w * dpr); cv.height = Math.round(h * dpr); cv.style.width = w + 'px'; cv.style.height = h + 'px' }
  visible(); document.body.classList.toggle('rtl', RTL()); ed.dir = RTL() ? 'rtl' : 'auto'; cx.flip = RTL(); cx.setTransform(RTL() ? -dpr : dpr, 0, 0, dpr, RTL() ? w * dpr : 0, 0); cx.fillStyle = '#fff'; cx.fillRect(0, 0, w, h); cx.textBaseline = 'alphabetic'
  const FR = G.rowsV.filter(r => r.i < G.fr), SR = G.rowsV.filter(r => r.i >= G.fr), FC = G.colsV.filter(c => c.i < G.fc), SC = G.colsV.filter(c => c.i >= G.fc)
  for (const [R, C, x, y, X, Y] of [[SR, SC, G.cutX, G.cutY, w, h], [FR, SC, G.cutX, HH(), w, G.cutY], [SR, FC, HW(), G.cutY, G.cutX, h], [FR, FC, HW(), HH(), G.cutX, G.cutY]]) if (R.length && C.length) { cx.save(); cx.beginPath(); cx.rect(x, y, X - x, Y - y); cx.clip(); pane(R, C, x, y, X, Y); over(); cx.restore() }
  if (G.fr) { cx.fillStyle = G.split ? '#9aa7b8' : '#000'; cx.fillRect(HW(), G.cutY - (G.split ? 2 : 1), w, G.split ? 3 : 1) } if (G.fc) { cx.fillStyle = G.split ? '#9aa7b8' : '#000'; cx.fillRect(G.cutX - (G.split ? 2 : 1), HH(), G.split ? 3 : 1, h) }
  // Page breaks put in by hand show as dashed lines, as in Excel.
  { const p = S.sheet.page; if (p && (p.brows.length || p.bcols.length)) { cx.save(); cx.strokeStyle = '#1f3c6e'; cx.lineWidth = 1; cx.setLineDash([6, 3]); cx.beginPath(); for (const r of p.brows) if (G.rowsV.some(k => k.i === r)) { const y = yOf(r) - .5; cx.moveTo(HW(), y); cx.lineTo(w, y) } for (const c of p.bcols) if (G.colsV.some(k => k.i === c)) { const x = xOf(c) - .5; cx.moveTo(x, HH()); cx.lineTo(x, h) } cx.stroke(); cx.restore() } }
  if (G.headings) heads(w, h); outline(w, h); bars(); place(); chartPlace()
}
function pane(R, C, x0, y0, X, Y) {
  const right = Math.min(X, C.at(-1).p + C.at(-1).n), low = Math.min(Y, R.at(-1).p + R.at(-1).n), q = [R[0].i, C[0].i, R.at(-1).i, C.at(-1).i], ms = S.sheet.merges.filter(m => meets(m, q)); const inM = ms.length ? (r, c) => ms.find(m => has(m, r, c)) : () => null
  if (S.sheet.grid) { cx.fillStyle = '#d0d7e5'; for (const r of R) cx.fillRect(x0, r.p + r.n - 1, right - x0, 1); for (const c of C) cx.fillRect(c.p + c.n - 1, y0, 1, low - y0) }
  const fills = [], texts = []
  for (const r of R) {
    let from = C[0].i; const cells = []; for (let c = Math.max(0, C[0].i - 12); c < from; c++) { const k = cellAt(r.i, c); if (k && k[2] && !inM(r.i, c)) cells.push([k, xOf(c), Math.round(G.cols.size(c) * G.z)]) } for (const c of C) { const k = cellAt(r.i, c.i); if (k) cells.push([k, c.p, c.n]) }
    for (const [k, x, n] of cells) { const m = inM(r.i, k[1]); if (m) continue; texts.push([k, x, r.p, n, r.n]); const st = G.styles[k[3]], f = k[7]?.fill || st?.fill; if (f && n) fills.push([f, x, r.p, n, r.n]) }
  }
  for (const [f, x, y, n, h] of fills) { cx.fillStyle = f; cx.fillRect(x - 1, y - 1, n + 1, h + 1) }
  for (const m of ms) { const [x, y, n, h] = box(m), k = cellAt(m[0], m[1]); cx.fillStyle = k && (k[7]?.fill || G.styles[k[3]]?.fill) || '#fff'; cx.fillRect(x, y, n - 1, h - 1); if (S.sheet.grid) { cx.fillStyle = '#d0d7e5'; cx.fillRect(x, y + h - 1, n, 1); cx.fillRect(x + n - 1, y, 1, h) } if (k) texts.push([k, x, y, n, h, m]) }
  for (const t of texts) text(...t, inM); if (G.sparks?.size) for (const r of R) for (const c of C) { const k = G.sparks.get(key(r.i, c.i)); if (k) sparkDraw(cx, c.p, r.p, c.n, r.n, k) } for (const [k, x, y, n, h, m] of texts) edges(k, x, y, n, h, m)
}
function edges(k, x, y, w, h) {
  const b = G.styles[k[3]]?.border; if (!b || !w) return; const L = [[x - 1, y - 1, x - 1, y + h - 1], [x + w - 1, y - 1, x + w - 1, y + h - 1], [x - 1, y - 1, x + w - 1, y - 1], [x - 1, y + h - 1, x + w - 1, y + h - 1]]
  b.forEach(([t, c], i) => { if (!t) return; const [a, p, z, q] = L[i], up = i < 2; cx.strokeStyle = c; cx.setLineDash(t === 5 ? [3, 1] : t === 6 ? [1, 1] : []); cx.lineWidth = t === 2 ? 2 : t === 3 ? 3 : 1; const o = t === 2 ? 0 : .5; const go = d => { cx.beginPath(); up ? (cx.moveTo(a + o + d, p), cx.lineTo(z + o + d, q + 1)) : (cx.moveTo(a, p + o + d), cx.lineTo(z + 1, q + o + d)); cx.stroke() }; if (t === 4) { go(-1); go(1) } else go(0) }); cx.setLineDash([])
}
function text(k, x, y, w, h, m, inM) {
  const [r, c, t, st, kind, fl] = k, s0 = G.styles[st] || PLAIN, s = k[7]?.b && !s0.b ? { ...s0, b: true } : s0; if (!w && !m) return
  if (k[7]?.bar && w > 4) { const [p, col] = k[7].bar, n = (w - 5) * p, g = cx.createLinearGradient(x + 2, 0, x + 2 + n, 0); g.addColorStop(0, col); g.addColorStop(1, '#ffffff'); cx.fillStyle = g; cx.fillRect(x + 2, y + 2, n, h - 5) }
  if (fl & 60) { const col = fl & 32 ? '#b3261e' : fl & 16 ? '#0067a2' : fl & 8 ? '#b26b00' : '#7a5ea8'; cx.fillStyle = col; cx.beginPath(); cx.moveTo(x, y); cx.lineTo(x + 6 * G.z, y); cx.lineTo(x, y + 6 * G.z); cx.fill() }
  // A comment: Excel's purple corner, grey once resolved.
  if (fl & 128) { cx.fillStyle = talkAt(r, c)?.[2] ? '#8a8a8a' : '#7030a0'; cx.beginPath(); cx.moveTo(x + w - 1, y); cx.lineTo(x + w - 1 - 7 * G.z, y); cx.lineTo(x + w - 1, y + 7 * G.z); cx.fill() }
  if (fl & 1) { cx.fillStyle = '#d00'; cx.beginPath(); cx.moveTo(x + w - 1, y); cx.lineTo(x + w - 1 - 6 * G.z, y); cx.lineTo(x + w - 1, y + 6 * G.z); cx.fill() }
  if (fl & 1536 && drawChoice(k, x, y, w, h, fontOf(s))) return
  // An entry that breaks its validation rule, let in because the rule only warns.
  if ((fl & 768) === 256 && w > 6) { cx.strokeStyle = '#c42b1c'; cx.lineWidth = 1; cx.setLineDash([3, 2]); cx.strokeRect(x + 1.5, y + 1.5, w - 5, h - 5); cx.setLineDash([]) }
  let v = t === null ? '' : t, filler; if (fl & 16 && !v) v = 'Asking…'; if (t !== null && !v) return
  const f = fontOf(s), pad = 2 * G.z, size = s.size * 4 / 3 * G.z, ind = (s.indent || 0) * 9 * G.z, room = w - 2 * pad - 1, al = s.h || (kind === 1 ? 3 : kind === 2 ? 2 : 1), i = v.indexOf('\u0001'); if (i >= 0) { filler = [v.slice(0, i), v[i + 1] || ' ', v.slice(i + 2)]; v = filler[0] + filler[2] }
  if (kind === 1 && !G.formulas && !s.rot) { const fits = t !== null && (fl & 64 ? fit(v, f, room + 2) : wide(v, f) <= room + 2 ? v : null); if (fits === null || t === null) v = '#'.repeat(Math.max(1, room / wide('#', f) | 0)); else if (fits) v = fits }
  cx.font = f; cx.fillStyle = k[7]?.color || k[6] || (fl & 16 && !t ? '#0067a2' : null) || s.color || '#000'
  if (s.rot && !G.formulas) return turned(v.replace(/\n/g, ' '), s, f, size, x, y, w, h, pad)
  const many = s.wrap && kind !== 1 || v.includes('\n') && s.wrap ? lines(v, f, room - ind) : [v.replace(/\n/g, '')], lh = Math.round(size * 1.25), tall = many.length * lh; let ty = s.v === 2 ? y + size * 1.02 : s.v === 1 ? y + (h - tall) / 2 + size * .98 : y + h - 1 - tall + size * .96; if (many.length > 1 && tall > h && s.v !== 2) ty = y + size * 1.02
  let cl = x, cr = x + w - 1; if (kind === 0 && !s.wrap && !m) { const full = wide(v, f) + ind; const free = j => { const o = cellAt(r, j); return j >= 0 && !(o && o[2]) && !inM(r, j) }; let over = full - room; if (over > 0 && al !== 3) { let j = c + 1, p = al === 2 ? over / 2 : over; while (p > 0 && free(j) && j < MAXC) { const n = G.cols.size(j) * G.z; cr += n; p -= n; j++ } } if (over > 0 && al !== 1) { let j = c - 1, p = al === 2 ? over / 2 : over; while (p > 0 && free(j)) { const n = G.cols.size(j) * G.z; cl -= n; p -= n; j-- } } }
  cx.save(); cx.beginPath(); cx.rect(cl, y, cr - cl, h - 1); cx.clip()
  if (filler && t !== null) { const a = wide(filler[0], f), z = wide(filler[2], f); cx.fillText(filler[0], x + pad, ty); cx.fillText(filler[2], x + w - 1 - pad - z, ty); if (filler[1] !== ' ') cx.fillText(filler[1].repeat(Math.max(0, (room - a - z) / wide(filler[1], f) | 0)), x + pad + a, ty) }
  else for (const l of many) { const n = wide(l, f), px = al === 3 ? x + w - 1 - pad - ind - n : al === 2 ? x + (w - n) / 2 : x + pad + ind; cx.fillText(l, px, ty); if (s.u) cx.fillRect(px, Math.round(ty + size * .12), n, Math.max(1, size / 15)); if (s.k) cx.fillRect(px, Math.round(ty - size * .28), n, Math.max(1, size / 15)); ty += lh }
  cx.restore()
}
// Turned text: s.rot is Excel's count, 1 to 90 degrees upwards, 91 to 180 for downwards, 255 for stacked letters.
const turnedSize = (v, s, f, size) => { if (s.rot === 255) return [size, [...v].length * size * 1.15]; const a = (s.rot <= 90 ? s.rot : s.rot - 90) * Math.PI / 180, n = wide(v, f); return [n * Math.cos(a) + size * Math.sin(a), n * Math.sin(a) + size * Math.cos(a)] }
function turned(v, s, f, size, x, y, w, h, pad) {
  const [bw, bh] = turnedSize(v, s, f, size), al = s.h || (s.rot === 255 || s.rot === 90 || s.rot === 180 ? 2 : s.rot < 90 ? 1 : 3), mx = al === 3 ? x + w - 1 - pad - bw / 2 : al === 2 ? x + w / 2 : x + pad + bw / 2, my = s.v === 2 ? y + pad + bh / 2 : s.v === 1 ? y + h / 2 : y + h - 1 - pad - bh / 2
  cx.save(); cx.beginPath(); cx.rect(x - 3000, y, 6000 + w, h - 1); cx.clip(); cx.textAlign = 'center'; cx.textBaseline = 'middle'
  if (s.rot === 255) { const lh = size * 1.15; [...v].forEach((ch, i) => cx.fillText(ch, mx, my - bh / 2 + lh * (i + .5))) } else { cx.translate(mx, my); cx.rotate((s.rot <= 90 ? -s.rot : s.rot - 90) * Math.PI / 180); cx.fillText(v, 0, 0) }
  cx.restore()
}
const REFC = ['#0000ff', '#008000', '#9900cc', '#800000', '#00a03e', '#ff6600', '#cc0099']
function over() {
  if (G.edit) { G.marks.forEach((m, i) => { if (m.s !== S.sheet.id) return; const [x, y, w, h] = box(m.q); cx.strokeStyle = REFC[i % REFC.length]; cx.lineWidth = 2; cx.strokeRect(x, y, w - 2, h - 2); cx.fillStyle = REFC[i % REFC.length] + '14'; cx.fillRect(x, y, w - 1, h - 1) }) }
  const pointing = G.edit?.point && G.edit.point.s === S.sheet.id && G.edit.point.q; const active = merged(...G.a) || [...G.a, ...G.a]
  if (!G.edit || G.edit.s === S.sheet.id) for (const q of G.sel) { const [x, y, w, h] = box(q), [ax, ay, aw, ah] = box(active), many = q[0] !== active[0] || q[1] !== active[1] || q[2] !== active[2] || q[3] !== active[3]
    if (many || G.sel.length > 1) { cx.save(); cx.beginPath(); cx.rect(x, y, w - 1, h - 1); if (!G.edit) cx.rect(ax, ay, aw - 1, ah - 1); cx.clip('evenodd'); cx.fillStyle = 'rgba(62,103,158,.24)'; cx.fillRect(x, y, w - 1, h - 1); cx.restore() }
    if (G.sel.length === 1 && !G.edit) { cx.strokeStyle = '#000'; cx.lineWidth = 2; cx.setLineDash([]); const L = q[1] === 0 || q[1] === G.tc ? 2 : 0, U = q[0] === 0 || q[0] === G.tr ? 2 : 0; cx.strokeRect(x - 1 + L, y - 1 + U, w - L, h - U); const hx = x + w - 1, hy = y + h - 1; cx.fillStyle = '#fff'; cx.fillRect(hx - 4, hy - 4, 7, 7); cx.fillStyle = '#000'; cx.fillRect(hx - 3, hy - 3, 6, 6) } else if (!G.edit) { cx.strokeStyle = '#555'; cx.lineWidth = 1; cx.strokeRect(ax - .5, ay - .5, aw, ah) } }
  if (CH.sel) chart(CH.sel)?.refs.forEach((q, i) => { if (!q || q[0] !== S.sheet.id) return; const [x, y, w, h] = box(q.slice(1)); cx.strokeStyle = Charts.PAL[i % 7]; cx.lineWidth = 2; cx.strokeRect(x, y, w - 2, h - 2); cx.fillStyle = Charts.PAL[i % 7] + '12'; cx.fillRect(x, y, w - 1, h - 1) })
  if (G.fillTo) { const [x, y, w, h] = box(G.fillTo); cx.strokeStyle = '#555'; cx.lineWidth = 1; cx.setLineDash([2, 2]); cx.strokeRect(x - .5, y - .5, w, h); cx.setLineDash([]) }
  for (const q of [G.ants?.s === S.sheet.id && G.ants.q, pointing]) if (q) { const [x, y, w, h] = box(q); cx.lineWidth = 2; cx.strokeStyle = '#fff'; cx.setLineDash([]); cx.strokeRect(x, y, w - 2, h - 2); cx.strokeStyle = '#1c3b63'; cx.setLineDash([4, 3]); cx.lineDashOffset = -(performance.now() / 60 % 7); cx.strokeRect(x, y, w - 2, h - 2); cx.setLineDash([]) }
  const f = S.sheet.filter; if (f) for (const c of G.colsV) if (c.i >= f[1] && c.i <= f[3]) { const r = G.rowsV.find(r => r.i === f[0]); if (!r) break; const n = 15, x = c.p + c.n - n - 2, y = r.p + r.n - n - 2, on = S.sheet.picked.includes(c.i - f[1]); cx.fillStyle = on ? '#ffd58d' : '#eef3fa'; cx.fillRect(x, y, n, n); cx.strokeStyle = '#8ba0bc'; cx.lineWidth = 1; cx.strokeRect(x + .5, y + .5, n - 1, n - 1); cx.fillStyle = '#333'; cx.beginPath(); cx.moveTo(x + 4, y + 6); cx.lineTo(x + 11, y + 6); cx.lineTo(x + 7.5, y + 10); cx.fill() }
  if (typeof hintDraw === 'function') hintDraw()
}
function heads(w, h) {
  const hh = HH(), hw = HW(), ow = OW(), oh = OH(), g = (x, y, X, Y, a, b) => { const k = cx.createLinearGradient(x, y, X, Y); k.addColorStop(0, a); k.addColorStop(1, b); return k }; const norm = g(0, 0, 0, hh, '#f9fcfd', '#d3dbe9'), hot = g(0, 0, 0, hh, '#f9d99f', '#f1c15f'), whole = g(0, 0, 0, hh, '#8c9cb4', '#6f8099')
  cx.font = `${Math.round(12 * Math.max(.75, G.z))}px "Segoe UI", sans-serif`; cx.textAlign = 'center'; cx.textBaseline = 'middle'
  for (const c of G.colsV) { const on = G.sel.some(q => c.i >= q[1] && c.i <= q[3]), all = G.sel.some(q => q[0] === 0 && q[2] === MAXR - 1 && c.i >= q[1] && c.i <= q[3]); cx.fillStyle = all ? whole : on ? hot : norm; cx.fillRect(c.p, oh, c.n, hh - oh); cx.fillStyle = '#9eb6ce'; cx.fillRect(c.p + c.n - 1, oh, 1, hh - oh); cx.fillRect(c.p, hh - 1, c.n, 1); if (c.n > 8) { cx.save(); cx.beginPath(); cx.rect(c.p, oh, c.n, hh - oh); cx.clip(); cx.fillStyle = all ? '#fff' : '#1f2f47'; cx.fillText(colHead(c.i), c.p + c.n / 2, (oh + hh) / 2); cx.restore() } }
  for (const r of G.rowsV) { const on = G.sel.some(q => r.i >= q[0] && r.i <= q[2]), all = G.sel.some(q => q[1] === 0 && q[3] === MAXC - 1 && r.i >= q[0] && r.i <= q[2]); cx.fillStyle = all ? '#7c8da6' : on ? '#ffd58d' : '#e4ecf7'; cx.fillRect(ow, r.p, hw - ow, r.n); cx.fillStyle = '#9eb6ce'; cx.fillRect(ow, r.p + r.n - 1, hw - ow, 1); cx.fillRect(hw - 1, r.p, 1, r.n); if (r.n > 8) { cx.fillStyle = all ? '#fff' : S.sheet.filter && S.sheet.hr.length && r.i > S.sheet.filter[0] && r.i <= S.sheet.filter[2] ? '#0000c8' : '#1f2f47'; cx.fillText(r.i + 1, (ow + hw) / 2, r.p + r.n / 2) } }
  cx.fillStyle = '#a9c4e9'; cx.fillRect(ow, oh, hw - ow, hh - oh); cx.fillStyle = '#9eb6ce'; cx.fillRect(hw - 1, oh, 1, hh - oh); cx.fillRect(ow, hh - 1, hw - ow, 1); cx.fillStyle = '#e4ecf7'; cx.beginPath(); cx.moveTo(hw - 4, hh - 4); cx.lineTo(hw - 4, oh + 5); cx.lineTo(Math.max(ow + 4, hw - (hh - oh) + 5), hh - 4); cx.fill(); cx.textAlign = 'left'; cx.textBaseline = 'alphabetic'
}
/** The group bars beside the headings, with a button to open or close each group and one for each level. */
function outline(w, h) {
  G.obtn = []; const ow = OW(), oh = OH(), hw = HW(), hh = HH(); if (!ow && !oh) return; cx.save(); cx.fillStyle = '#fff'; if (ow) cx.fillRect(0, 0, ow, h); if (oh) cx.fillRect(0, 0, w, oh); cx.fillStyle = '#d6dfee'; if (ow) cx.fillRect(ow - 1, 0, 1, h); if (oh) cx.fillRect(0, oh - 1, w, 1)
  cx.font = '11px "Segoe UI", sans-serif'; cx.textAlign = 'center'; cx.textBaseline = 'middle'
  const button = (x, y, t, f) => { const s = 13; cx.fillStyle = '#fff'; cx.fillRect(x - s / 2, y - s / 2, s, s); cx.strokeStyle = '#6d84a6'; cx.lineWidth = 1; cx.strokeRect(x - s / 2 + .5, y - s / 2 + .5, s - 1, s - 1); cx.fillStyle = '#1f2f47'; if (t === '+' || t === '−') { cx.fillRect(x - 3, y - .5, 6, 1); if (t === '+') cx.fillRect(x - .5, y - 3, 1, 6) } else cx.fillText(t, x, y + .5); G.obtn.push({ x: x - s / 2 - 2, y: y - s / 2 - 2, w: s + 4, h: s + 4, f }) }
  for (const rows of [true, false]) {
    const L = rows ? S.sheet.lr : S.sheet.lc, n = deep(L); if (!n) continue; const V = rows ? G.rowsV : G.colsV, before = rows ? S.sheet.above : S.sheet.left, shut = new Set(rows ? S.sheet.shut_r : S.sheet.shut_c), at = rows ? (i => V.find(k => k.i === i)) : (i => V.find(k => k.i === i)), slot = k => 9 + k * 16
    for (let k = 0; k <= n; k++) rows ? button(slot(k), (oh + hh) / 2 || 9, String(k + 1), () => act('outline_level', { rows, level: k + 1 })) : button((ow + hw) / 2 || 9, slot(k), String(k + 1), () => act('outline_level', { rows, level: k + 1 }))
    if (!V.length) continue; const lo = V[0].i, hi = V.at(-1).i, end = rows ? h : w
    for (let lv = 1; lv <= n; lv++) {
      const runs = []; for (const [a, b, l] of L) if (l >= lv) { const r = runs.at(-1); if (r && r[1] + 1 === a) r[1] = b; else runs.push([a, b]) }
      for (const [a, b] of runs) { const t = before ? a - 1 : b + 1; if (b < lo - 1 && t < lo || a > hi + 1 && t > hi) continue; const k = at(t), mid = k ? k.p + k.n / 2 : null, s = slot(lv - 1)
        if (shut.has(t)) { if (k) rows ? button(s, mid, '+', () => act('fold', { rows, at: t, open: true })) : button(mid, s, '+', () => act('fold', { rows, at: t, open: true })); continue }
        const seen = V.filter(v => v.i >= a && v.i <= b); if (!seen.length) continue; const p0 = seen[0].p, p1 = seen.at(-1).p + seen.at(-1).n - 1; cx.fillStyle = '#6d84a6'
        if (rows) { const y0 = before ? (k ? mid + 7 : p0) : p0 + 2, y1 = before ? p1 - 2 : (k ? mid - 7 : Math.min(end, p1)); cx.fillRect(s - .5, y0, 1, Math.max(0, y1 - y0)); cx.fillRect(s - .5, before ? p1 - 2 : p0 + 2, 5, 1) } else { const x0 = before ? (k ? mid + 7 : p0) : p0 + 2, x1 = before ? p1 - 2 : (k ? mid - 7 : Math.min(end, p1)); cx.fillRect(x0, s - .5, Math.max(0, x1 - x0), 1); cx.fillRect(before ? p1 - 2 : p0 + 2, s - .5, 1, 5) }
        if (k) rows ? button(s, mid, '−', () => act('fold', { rows, at: t, open: false })) : button(mid, s, '−', () => act('fold', { rows, at: t, open: false })) }
    }
  }
  cx.restore(); cx.textAlign = 'left'; cx.textBaseline = 'alphabetic'
}
setInterval(() => { if ((G.ants?.s === S?.sheet?.id && G.ants) || G.edit?.point) draw() }, 120)

// ---------------------------------------------------------------- scrolling
const reach = () => { const u = S.sheet.used; return [Math.min(MAXR, Math.max(u[0] + 20, G.tr + G.rowsV.length + 5, 60)), Math.min(MAXC, Math.max(u[1] + 5, G.tc + G.colsV.length + 2, 27))] }
function bars() { const [R, C] = reach(); for (const [b, f, at, seen, all, y] of [[$('#vs'), G.fr, G.tr, G.rowsV.length, R, 1], [$('#hs'), G.fc, G.tc, G.colsV.length, C, 0]]) { const n = y ? b.clientHeight : b.clientWidth, t = Math.max(24, n * Math.min(1, seen / all)), p = (n - t) * Math.min(1, (at - f) / Math.max(1, all - f - seen + 1)), k = b.firstElementChild.style; if (y) { k.height = t + 'px'; k.top = p + 'px' } else { k.width = t + 'px'; k.left = p + 'px' } } }
// View, Split: the rows above the cell and the columns left of it stay where they are while the rest scrolls. The wheel
// over the top or left part scrolls that part. Unlike freezing, it starts wherever the window is, and is not kept in the file.
function splitMove(dr, dc) {
  const k = G.split.at, nr = k.fr - k.f0r, nc = k.fc - k.f0c
  if (dr && nr) { k.f0r = Math.max(0, Math.min(MAXR - nr - 1, k.f0r + dr)); k.fr = k.f0r + nr } if (dc && nc) { k.f0c = Math.max(0, Math.min(MAXC - nc - 1, k.f0c + dc)); k.fc = k.f0c + nc }
  Object.assign(G, k); G.tr = Math.max(G.tr, G.fr); G.tc = Math.max(G.tc, G.fc); G.gotRev = -1; draw(); fetchView()
}
function splitWheel(e) { const b = cv.getBoundingClientRect(), x = RTL() ? b.right - e.clientX : e.clientX - b.left, y = e.clientY - b.top, top = G.fr > G.f0r && y < G.cutY, left = G.fc > G.f0c && x < G.cutX; if (!top && !left) return false; const d = Math.sign(e.deltaY) * Math.max(1, Math.round(Math.abs(e.deltaY) / 33)); if (top && !e.shiftKey) splitMove(d, 0); else if (left) splitMove(0, Math.sign(d)); else return false; return true }
// A cell above or left of what the split shows is brought into the top or left part.
function splitShow(r, c) { if (r < G.f0r && G.fr > G.f0r) splitMove(r - G.f0r, 0); if (c < G.f0c && G.fc > G.f0c) splitMove(0, c - G.f0c) }
function splitPanes() {
  if (G.split) { G.split = null; G.f0r = G.f0c = 0; G.fr = S.sheet.freeze[0]; G.fc = S.sheet.freeze[1]; G.gotRev = -1; draw(); fetchView(); return ribbonState() }
  if (G.fr || G.fc) return say('Not while panes are frozen: unfreeze them first (View, Freeze panes).', true)
  visible(); const R = G.rowsV, C = G.colsV; let [r, c] = G.a; const seen = (V, i) => V.length > 2 && i > V[0].i && i <= V.at(-1).i
  // From a cell at the top or left edge, or out of view, the window splits across its middle, as Excel's does.
  if (!seen(R, r) && !seen(C, c)) { r = R[R.length >> 1].i; c = C[0].i } const rows = seen(R, r), cols = seen(C, c)
  G.split = { id: S.sheet.id, at: { f0r: rows ? R[0].i : 0, fr: rows ? r : 0, f0c: cols ? C[0].i : 0, fc: cols ? c : 0 } }; Object.assign(G, G.split.at); G.tr = Math.max(G.tr, G.fr); G.tc = Math.max(G.tc, G.fc); G.gotRev = -1; draw(); fetchView(); ribbonState()
}
function scrollTo(r, c) { G.tr = Math.max(G.fr, Math.min(MAXR - 1, r)); G.tc = Math.max(G.fc, Math.min(MAXC - 1, c)); draw(); fetchView() }
for (const [id, y] of [['#vs', 1], ['#hs', 0]]) $(id).addEventListener('pointerdown', e => { const b = $(id), t = b.firstElementChild, bb = b.getBoundingClientRect(), flip = !y && RTL(), X = v => flip ? bb.left + bb.right - v : v, r0 = t.getBoundingClientRect(), k = flip ? { left: X(r0.right), right: X(r0.left), width: r0.width } : r0, at = y ? e.clientY : X(e.clientX), lo = y ? k.top : k.left, hi = y ? k.bottom : k.right; if (at < lo || at > hi) { const d = at < lo ? -1 : 1; return y ? scrollTo(G.tr + d * G.rowsV.length, G.tc) : scrollTo(G.tr, G.tc + d * G.colsV.length) } const [R, C] = reach(), all = y ? R - G.fr - G.rowsV.length + 1 : C - G.fc - G.colsV.length + 1, len = (y ? b.clientHeight - k.height : b.clientWidth - k.width), s0 = y ? G.tr - G.fr : G.tc - G.fc; b.setPointerCapture(e.pointerId); b.onpointermove = m => { const v = Math.round(s0 + ((y ? m.clientY : X(m.clientX)) - at) / Math.max(1, len) * all); y ? scrollTo(G.fr + Math.max(0, v), G.tc) : scrollTo(G.tr, G.fc + Math.max(0, v)) }; b.onpointerup = () => b.onpointermove = null })
$('#sheet').addEventListener('wheel', e => { if (e.target.closest('#ac')) return; e.preventDefault(); if (e.ctrlKey) return zoom(G.z * 100 + (e.deltaY < 0 ? 10 : -10)); if (G.split && splitWheel(e)) return; const n = Math.sign(e.deltaY) * Math.max(1, Math.round(Math.abs(e.deltaY) / 33)), m = Math.sign(e.deltaX) * Math.max(1, Math.round(Math.abs(e.deltaX) / 60)); let r = G.tr; for (let i = Math.abs(n); i && n; i--) r = G.rows.step(r, Math.sign(n)) ?? r; if (e.shiftKey && n) scrollTo(G.tr, G.tc + Math.sign(n) * 2); else scrollTo(r, G.tc + (m || 0)) }, { passive: false })
function show(r, c) { if (G.split) splitShow(r, c); visible(); if (r >= G.fr) { if (r < G.tr) G.tr = r; else { const h = cv.clientHeight - G.cutY; while (G.tr < r && (G.rows.pos(r + 1) - G.rows.pos(G.tr)) * G.z > h) { const over = (G.rows.pos(r + 1) - G.rows.pos(G.tr)) * G.z - h; G.tr = over > 4000 ? Math.max(G.tr + 1, G.rows.at(G.rows.pos(r + 1) - h / G.z)) : G.tr + 1 } } } if (c >= G.fc) { if (c < G.tc) G.tc = c; else { const w = cv.clientWidth - G.cutX; while (G.tc < c && (G.cols.pos(c + 1) - G.cols.pos(G.tc)) * G.z > w) G.tc++ } } fetchView() }
function zoom(p) { p = Math.max(25, Math.min(300, Math.round(p))); G.z = p / 100; $('#zr').value = p; $('#zp').textContent = p + '%'; draw(); fetchView() }

// ---------------------------------------------------------------- selecting
function pick(q, a, keep) { G.sel = keep ? [...G.sel, q] : [q]; G.a = a || [q[0], q[1]]; G.from = G.a.slice(); chosen() }
const grow = q => { let on = true; while (on) { on = false; for (const m of S.sheet.merges) if (meets(m, q)) { const n = [Math.min(m[0], q[0]), Math.min(m[1], q[1]), Math.max(m[2], q[2]), Math.max(m[3], q[3])]; if (n.some((v, i) => v !== q[i])) { q = n; on = true } } } return q }
function go(r, c, stretch) { r = Math.max(0, Math.min(MAXR - 1, r)); c = Math.max(0, Math.min(MAXC - 1, c)); if (stretch) { G.from = [r, c]; G.sel = [...G.sel.slice(0, -1), grow(norm(G.a[0], G.a[1], r, c))]; chosen() } else { const m = merged(r, c); pick(m || [r, c, r, c], m ? [m[0], m[1]] : [r, c]) } show(r, c); draw() }
const last = () => G.sel.at(-1)
const hit = (x, y) => { const cc = x < HW() ? null : G.colsV.find(k => x >= k.p && x < k.p + k.n), rr = y < HH() ? null : G.rowsV.find(k => y >= k.p && y < k.p + k.n); return { r: rr ? rr.i : y < HH() ? -1 : G.rowsV.at(-1).i, c: cc ? cc.i : x < HW() ? -1 : G.colsV.at(-1).i } }
function edgeAt(x, y) { if (!G.headings || x < OW() || y < OH()) return null; if (y < HH() && x > HW()) { for (const c of G.colsV) if (Math.abs(x - c.p - c.n) < 5) return { col: c.i, p: c.p } } if (x < HW() && y > HH()) { for (const r of G.rowsV) if (Math.abs(y - r.p - r.n) < 4) return { row: r.i, p: r.p } } return null }
const onHandle = (x, y) => { if (G.sel.length !== 1 || G.edit) return false; const b = box(last()); return Math.abs(x - b[0] - b[2] + 1) < 6 && Math.abs(y - b[1] - b[3] + 1) < 6 }
const spot = e => { const b = cv.getBoundingClientRect(), x = e.clientX - b.left; return [RTL() ? b.width - x : x, e.clientY - b.top] }
cv.addEventListener('pointerdown', e => {
  const [x, y] = spot(e); { const o = (G.obtn || []).find(b => x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h); if (o && !e.button) { e.preventDefault(); if (G.edit) commit(); o.f(); return } if (x < OW() || y < OH()) return } const h = hit(x, y); if (e.button === 2) { if (!G.sel.some(q => has(q, Math.max(0, h.r), Math.max(0, h.c)))) select(h, e); return } if (e.button) return; e.preventDefault(); closeMenus()
  const f = S.sheet.filter; if (f && !G.edit && h.r === f[0] && h.c >= f[1] && h.c <= f[3]) { const c = G.colsV.find(k => k.i === h.c), r = G.rowsV.find(k => k.i === h.r); if (x > c.p + c.n - 18 && y > r.p + r.n - 18) return filterMenu(h.c - f[1], e.clientX, e.clientY) }
  if (pressChoice(h, x, e)) return
  if (G.edit && canPoint()) { drag(e, (r, c, first) => { if (first) G.edit.start = [r, c]; pointTo(norm(...G.edit.start, r, c)) }, h); return } if (G.edit) commit(); ed.focus()
  const g = edgeAt(x, y); if (g) { cv.setPointerCapture(e.pointerId); let px; cv.onpointermove = m => { const [a, b] = spot(m); px = Math.max(0, Math.round((g.col !== undefined ? a - g.p : b - g.p) / G.z)); const s = S.sheet, L = g.col !== undefined ? s.widths : s.heights, i = g.col ?? g.row; const o = L.find(k => k[0] === i); if (o) o[1] = px; else L.push([i, px]); setSheet(s); draw() }; cv.onpointerup = () => { cv.onpointermove = cv.onpointerup = null; if (px !== undefined) { const i = g.col ?? g.row, runs = G.sel.map(q => g.col !== undefined ? [q[1], q[3], q[0] === 0 && q[2] === MAXR - 1] : [q[0], q[2], q[1] === 0 && q[3] === MAXC - 1]).filter(q => q[2] && i >= q[0] && i <= q[1]); if (px < 2) act('hide', { rows: g.row !== undefined, on: true, from: i, to: i }); else act('size', { rows: g.row !== undefined, px, runs: runs.length ? runs.map(r => [r[0], r[1]]) : [[i, i]] }) } }; return }
  if (onHandle(x, y)) { const q = last(); cv.setPointerCapture(e.pointerId); let ctrl, at = null; const to = () => { const [a, b] = at, t = hit(Math.min(a, cv.clientWidth - 2), Math.min(b, cv.clientHeight - 2)), r = Math.max(0, t.r), c = Math.max(0, t.c), dr = r > q[2] ? r - q[2] : r < q[0] ? q[0] - r : 0, dc = c > q[3] ? c - q[3] : c < q[1] ? q[1] - c : 0; G.fillTo = !dr && !dc ? null : dr >= dc ? [Math.min(q[0], r), q[1], Math.max(q[2], r), q[3]] : [q[0], Math.min(q[1], c), q[2], Math.max(q[3], c)]; draw() }
    // Past the edge of the sheet, it scrolls on, as selecting does.
    const tick = setInterval(() => { if (!at) return; const [a, b] = at, dr = b > cv.clientHeight ? 1 : b < G.cutY && b < HH() ? -1 : 0, dc = a > cv.clientWidth ? 1 : a < HW() ? -1 : 0; if (dr || dc) { scrollTo(G.tr + dr * 2, G.tc + dc); to() } }, 60)
    cv.onpointermove = m => { at = spot(m); ctrl = m.ctrlKey; to() }; cv.onpointerup = () => { clearInterval(tick); cv.onpointermove = cv.onpointerup = null; const to = G.fillTo; G.fillTo = null; if (to) { act('fill', { q, to, copy: ctrl }); pick(to, G.a) } draw() }; return }
  select(h, e); if (h.r >= 0 && h.c >= 0) drag(e, (r, c, first) => { if (!first) go(r, c, true) }, h); else drag(e, (r, c, first) => { if (first) return; const q = h.r < 0 ? norm(0, h.c, MAXR - 1, Math.max(0, c)) : norm(h.r, 0, Math.max(0, r), MAXC - 1); G.sel = [...G.sel.slice(0, -1), q]; chosen(); draw() }, h)
})
function select(h, e) { if (h.r < 0 && h.c < 0) pick([0, 0, MAXR - 1, MAXC - 1], [G.tr, G.tc]); else if (h.r < 0) pick(e.shiftKey ? norm(0, G.a[1], MAXR - 1, h.c) : [0, h.c, MAXR - 1, h.c], e.shiftKey ? G.a : [G.tr, h.c], e.ctrlKey); else if (h.c < 0) pick(e.shiftKey ? norm(G.a[0], 0, h.r, MAXC - 1) : [h.r, 0, h.r, MAXC - 1], e.shiftKey ? G.a : [h.r, G.tc], e.ctrlKey); else if (e.shiftKey) go(h.r, h.c, true); else if (e.ctrlKey) pick([h.r, h.c, h.r, h.c], null, true); else go(h.r, h.c); draw() }
function drag(e, f, h) { cv.setPointerCapture(e.pointerId); f(h.r, h.c, true); let at = null; const tick = setInterval(() => { if (!at) return; const [x, y] = at, dr = y > cv.clientHeight ? 1 : y < G.cutY && y < HH() ? -1 : 0, dc = x > cv.clientWidth ? 1 : x < HW() ? -1 : 0; if (dr || dc) { scrollTo(G.tr + dr * 2, G.tc + dc); const t = hit(Math.min(x, cv.clientWidth - 2), Math.min(y, cv.clientHeight - 2)); f(Math.max(0, t.r), Math.max(0, t.c)) } }, 60); let was = ''; cv.onpointermove = m => { at = spot(m); const t = hit(Math.min(at[0], cv.clientWidth - 2), Math.min(at[1], cv.clientHeight - 2)), k = t.r + ',' + t.c; if (k !== was) { was = k; if (t.r !== h.r || t.c !== h.c || at.moved) { at.moved = true; f(h.r < 0 ? t.r : Math.max(0, t.r), h.c < 0 ? t.c : Math.max(0, t.c)) } } }; cv.onpointerup = () => { clearInterval(tick); cv.onpointermove = cv.onpointerup = null } }
cv.addEventListener('pointermove', e => { if (e.buttons) return; const [x, y] = spot(e), g = edgeAt(x, y), h = hit(x, y); cv.style.cursor = g ? g.col !== undefined ? 'col-resize' : 'row-resize' : onHandle(x, y) ? 'crosshair' : h.r < 0 || h.c < 0 ? 'default' : e.ctrlKey && cellAt(h.r, h.c)?.[5] & 2 ? 'pointer' : 'cell'; tip(h) })
cv.addEventListener('pointerleave', () => $('#tip').hidden = true)
cv.addEventListener('dblclick', e => { const [x, y] = spot(e), g = edgeAt(x, y), h = hit(x, y); if (g) return g.col !== undefined ? autoCols(G.sel.some(q => q[0] === 0 && q[2] === MAXR - 1 && g.col >= q[1] && g.col <= q[3]) ? undefined : [g.col, g.col]) : autoRows([g.row, g.row]); if (onHandle(x, y)) return fillDown(); if (h.r >= 0 && h.c >= 0 && !G.edit) edit('edit') })
cv.addEventListener('contextmenu', e => { e.preventDefault(); const [x, y] = spot(e); cellMenu(hit(x, y), e.clientX, e.clientY) })
let tipAt = ''; async function tip(h) { const k = h.r + ',' + h.c, c = h.r >= 0 && h.c >= 0 && cellAt(h.r, h.c), t = $('#tip'); if (tipAt === k) return; tipAt = k; t.hidden = true; if (!c || !(c[5] & 187)) return; const parts = []; if (c[5] & 128) { const th = (await api('comments', { s: S.sheet.id })).find(x => x.r === h.r && x.c === h.c); if (th) { const [p, ...more] = th.posts; parts.push(`${p.who}${th.done ? ' (resolved)' : ''}\n${p.text}${more.length ? `\n\n${more.length} ${more.length > 1 ? 'replies' : 'reply'}. Review, Show comments to read and reply.` : ''}`) } } if (c[5] & 3) { const v = await api('cell', { s: S.sheet.id, r: h.r, c: h.c }); if (v.note) parts.push(v.note); if (v.link) parts.push(v.link + '\nCtrl+click to open') } if (c[5] & 32) parts.push(c[8]); else if (c[5] & 16) parts.push('Waiting for an answer.'); else if (c[5] & 8) parts.push('Out of date: this instruction, or a cell it uses, has changed since the answer. Refresh it on the AI tab.'); if (tipAt !== k || !parts.length) return; t.textContent = parts.join('\n\n'); const b = box([h.r, h.c, h.r, h.c]); t.hidden = false; t.style.left = sx(Math.min(b[0] + b[2] + 6, cv.clientWidth - 240), RTL() ? Math.min(240, t.offsetWidth) : 0) + 'px'; t.style.top = Math.min(b[1], cv.clientHeight - t.offsetHeight - 4) + 'px' }
cv.addEventListener('click', async e => { if (!e.ctrlKey) return; const [x, y] = spot(e), h = hit(x, y); if (h.r < 0 || h.c < 0 || !(cellAt(h.r, h.c)?.[5] & 2)) return; const v = await api('cell', { s: S.sheet.id, r: h.r, c: h.c }); if (v.link) browse(v.link) })

// ---------------------------------------------------------------- typing
// The cell's text box always has the keyboard, so other input methods work and nothing typed is lost.
function place() { const e = G.edit, k = ed.style; if (e && e.s !== S.sheet.id) { k.left = '-9999px'; return } const q = merged(...(e ? [e.r, e.c] : G.a)) || (e ? [e.r, e.c, e.r, e.c] : [...G.a, ...G.a]), [x, y, w, h] = box(q); if (!e) { k.left = sx(Math.max(0, Math.min(x, cv.clientWidth - 5)), 1) + 'px'; k.top = Math.max(0, Math.min(y, cv.clientHeight - 5)) + 'px'; k.width = '1px'; k.height = '1px'; k.opacity = 0; ed.classList.remove('on'); return }
  const s = e.style || PLAIN, f = fontOf(s); k.font = f; k.opacity = 1; ed.classList.add('on'); k.color = s.color || '#000'; k.background = s.fill || '#fff'; const L = ed.value.split('\n'), need = Math.max(...L.map(l => wide(l, f))) + 14 * G.z; const wd = Math.min(Math.max(w + 1, need), Math.max(w + 1, cv.clientWidth - x)); k.left = sx(x - 1, wd) + 'px'; k.top = y - 1 + 'px'; k.width = wd + 'px'; k.height = 'auto'; k.height = Math.max(h + 1, ed.scrollHeight) + 'px' }
async function edit(mode, text, inBar) {
  if (G.edit) return; const [r, c] = G.a, at = G.edit = { r, c, s: S.sheet.id, mode, style: G.styles[cellAt(r, c)?.[3]], place: G.sel.map(q => q.slice()) }; G.ants = null
  if (text === undefined) { const v = await api('cell', { s: at.s, r, c }); if (G.edit !== at) return; ed.value = see(v.input, r, c); at.style = v.style } else if (ed.value !== text) ed.value = text
  if (mode === 'enter' && Prefs.complete !== false) api('words', { s: at.s, r, c }).then(w => { if (G.edit === at) { at.words = w; complete() } }, () => { })
  bar.value = ed.value; at.bar = !!inBar; if (inBar) { bar.focus(); if (text === undefined && !inBar.kept) bar.setSelectionRange(bar.value.length, bar.value.length) } else { ed.focus(); ed.setSelectionRange(ed.value.length, ed.value.length) } typed()
}
const box2 = () => G.edit?.bar ? bar : ed
function stop() { G.edit = null; G.marks = []; ed.value = ''; $('#ac').hidden = $('#hint').hidden = true; $('#yes').hidden = $('#no').hidden = true; $('#mode').textContent = 'Ready' }
async function cancel() { const e = G.edit; stop(); if (e && e.s !== S.sheet.id) await openSheet(e.s); ed.focus(); chosen(); draw() }
/** Finish typing. Resolves to false if the entry was refused and is still open. */
async function commit(how) {
  const e = G.edit; if (!e || e.busy) return !e; let v = box2().value; e.busy = true; v = e.words?.find(w => w.toLowerCase() === v.toLowerCase()) ?? v
  if (v.startsWith('=') || v.startsWith('+')) { let t = v.startsWith('+') ? '=' + v.slice(1) : v; if (v.startsWith('+') && !isNaN(v.slice(1))) t = v; const p = t.startsWith('=') && t.length > 1 ? await api('try', { s: e.s, r: e.r, c: e.c, text: engineText(closeUp(t), e.r, e.c) }).catch(x => ({ problem: String(x) })) : {}; if (p.problem) { e.busy = false; say(p.problem, true); box2().focus(); return false } var text = t.startsWith('=') ? engineText(closeUp(t), e.r, e.c) : t } else var text = engineText(v, e.r, e.c)
  stop(); if (e.s !== S.sheet.id) await openSheet(e.s); ed.focus(); draw()
  try { await (how === 'all' ? act('enter_all', { s: e.s, r: e.r, c: e.c, areas: e.place, text }) : act('enter', { s: e.s, cells: [[e.r, e.c, text]] })) } catch { G.a = [e.r, e.c]; G.sel = [[e.r, e.c, e.r, e.c]]; edit('edit', v); return false } return true
}
const closeUp = t => { let n = 0, q = false; for (const c of t) { if (c === '"') q = !q; else if (!q) n += c === '(' ? 1 : c === ')' ? -1 : 0 } return (q ? t + '"' : t) + ')'.repeat(Math.max(0, n)) }
function typed() {
  const e = G.edit; if (!e) return; const b = box2(); (b === ed ? bar : ed).value = b.value; $('#yes').hidden = $('#no').hidden = false; $('#mode').textContent = e.point ? 'Point' : e.mode === 'enter' ? 'Enter' : 'Edit'; marks(); suggest(); draw()
}
/** The cells an entry mentions, outlined in colours. */
function marks() { const v = box2().value, e = G.edit; G.marks = /^[=+{]/.test(v) ? refsIn(v, e.s, e.r, e.c) : [] }
function refsIn(v, home, row, col) { const out = [], add = (n, t, at, len) => { n = n ? n.slice(0, -1).replace(/^'|'$/g, '').replace(/''/g, "'") : null; const s = n ? S.sheets.find(x => x[1].toLowerCase() === n.toLowerCase())?.[0] : home, q = parseArea(t); if (q && s !== undefined && !out.some(k => k.s === s && String(k.q) === String(q))) out.push({ q, s, at, n: len }) }
  if (Prefs.rc && v[0] !== '{') { const L = RC.all(v, row, col); for (let i = 0; i < L.length; i++) { const k = L[i], b = L[i + 1], two = b && b.at === k.at + k.n + 1 && v[b.at - 1] === ':', n = /((?:'(?:[^']|'')+'|[A-Za-z_][\w.]*)!)$/.exec(v.slice(0, k.at))?.[1] || ''; add(n, two ? k.a1 + ':' + b.a1 : k.a1, k.at - n.length, n.length + (two ? b.at + b.n - k.at : k.n)); if (two) i++ } return out }
  const re = /"(?:[^"]|"")*"|((?:'(?:[^']|'')+'|[A-Za-z_][\w.]*)!)?(\$?[A-Za-z]{1,3}\$?\d+(?::\$?[A-Za-z]{1,3}\$?\d+)?|\$?[A-Za-z]{1,3}:\$?[A-Za-z]{1,3}|\$?\d+:\$?\d+)(?![\w(])/g; let m; while (m = re.exec(v)) { if (!m[2] || /[\w.$]/.test(v[m.index - 1] || '')) continue; if (v[0] === '{' && m[2] !== m[2].toUpperCase()) continue; add(m[1], m[2], m.index, m[0].length) } return out }
const canPoint = () => { const b = box2(), v = b.value; if (G.edit.point) return true; if (v[0] === '{') return !v.trimEnd().endsWith('}') || b.selectionStart < v.lastIndexOf('}') + 1; if (!/^[=+]/.test(v)) return false; const p = v.slice(0, b.selectionStart).trimEnd(); return /[=+\-*/^&<>(,:;{%]$/.test(p) && ((p.match(/"/g) || []).length % 2 === 0) }
function pointTo(q) { const e = G.edit, b = box2(), p = e.point, a = p ? p.at : b.selectionStart, z = p ? p.at + p.n : b.selectionEnd, name = S.sheet.id === e.s ? '' : (/^[A-Za-z_]\w*$/.test(S.sheets.find(s => s[0] === S.sheet.id)[1]) && !parseArea(S.sheets.find(s => s[0] === S.sheet.id)[1]) ? S.sheets.find(s => s[0] === S.sheet.id)[1] : "'" + S.sheets.find(s => s[0] === S.sheet.id)[1].replace(/'/g, "''") + "'") + '!', m = q[0] === q[2] && q[1] === q[3] && merged(q[0], q[1]); if (q[0] < 0) q = [0, q[1], MAXR - 1, q[3]]; if (q[1] < 0) q = [q[0], 0, q[2], MAXC - 1]; const w = area(m ? [m[0], m[1], m[0], m[1]] : q), t = name + (Prefs.rc && b.value[0] !== '{' ? RC.to(w, e.r, e.c) : w); b.value = b.value.slice(0, a) + t + b.value.slice(z); e.point = { at: a, n: t.length, q, s: S.sheet.id }; b.setSelectionRange(a + t.length, a + t.length); b.focus(); typed() }
for (const b of [ed, bar]) {
  b.addEventListener('input', e => { if (!G.edit) { if (b === ed) { const t = ed.value; if (t) edit('enter', t) } return } G.edit.point = null; G.edit.bar = b === bar; G.edit.grew = e.inputType === 'insertText'; complete(); typed() })
  b.addEventListener('pointerdown', () => { if (G.edit) { G.edit.point = null; G.edit.mode = 'edit'; G.edit.bar = b === bar } })
}
bar.addEventListener('focus', () => { if (!G.edit) { const p = [bar.selectionStart, bar.selectionEnd]; edit('edit', undefined, { kept: true }).then(() => { }) } else G.edit.bar = true })
$('#yes').onpointerdown = e => { e.preventDefault(); commit() }; $('#no').onpointerdown = e => { e.preventDefault(); cancel() }

// ------------------------------------------------- function names as you type
let acAt = 0, acList = []
function suggest() {
  const b = box2(), v = b.value.slice(0, b.selectionStart), ul = $('#ac'), hint = $('#hint'); ul.hidden = hint.hidden = true; acList = []; if (!/^[=+]/.test(v) || !window.FUN) return; const quotes = (v.match(/"/g) || []).length % 2; if (quotes) return
  const m = /(?:^|[=+\-*/^&<>(,;{ :])([A-Za-z][A-Za-z0-9.]*)$/.exec(v); const [x, y] = b === ed ? [ed.offsetLeft, ed.offsetTop + ed.offsetHeight + 2] : [$('#sheet').clientWidth > 600 ? 180 : 4, 2]
  if (m && !G.edit.point) { const w = m[1].toUpperCase(); acList = [...FUN.filter(f => f[0].startsWith(w)).slice(0, 60).map(f => [f[0], f[3], '(']), ...S.names.filter(n => n[0].toUpperCase().startsWith(w)).map(n => [n[0], 'Name: ' + n[1], ''])]; if (acList.length && !(acList.length === 1 && acList[0][0] === w && !acList[0][2])) { acAt = 0; ul.replaceChildren(...acList.map((f, i) => { const l = document.createElement('li'); l.role = 'option'; l.textContent = f[0]; l.title = f[1]; l.onpointerdown = e => { e.preventDefault(); acAt = i; accept() }; return l })); ul.hidden = false; ul.style.left = Math.min(x, $('#sheet').clientWidth - 230) + 'px'; ul.style.top = Math.min(y, $('#sheet').clientHeight - 190) + 'px'; mark() } }
  let d = 0, i = v.length - 1, args = 0; for (; i >= 0; i--) { const c = v[i]; if (c === ')') d++; else if (c === '(') { if (!d) break; d-- } else if (c === ',' && !d) args++ } if (i > 0) { const n = /([A-Za-z][A-Za-z0-9.]*)$/.exec(v.slice(0, i)); const f = n && FUN.find(f => f[0] === n[1].toUpperCase()); if (f && ul.hidden) { const parts = f[1].slice(f[0].length + 1, -1).split(','), k = Math.min(args, parts.length - 1); hint.replaceChildren(f[0] + '(', ...parts.flatMap((p, j) => { const s = document.createElement(j === k ? 'b' : 'span'); s.textContent = p; return j ? [', ', s] : [s] }), ')'); hint.hidden = false; hint.style.left = Math.min(x, $('#sheet').clientWidth - 320) + 'px'; hint.style.top = y + 'px' } }
}
/** Excel's AutoComplete: when what is typed begins just one of the entries already in this column, the rest is offered, selected, so typing on replaces it. */
function complete() { const e = G.edit, b = box2(), v = b.value; if (!e?.words || e.grew === false || !v || /^[=+\-\d.{']/.test(v) || b.selectionStart !== v.length) return; const L = e.words.filter(w => w.length > v.length && w.toLowerCase().startsWith(v.toLowerCase())); if (L.length !== 1) return; b.value = v + L[0].slice(v.length); b.setSelectionRange(v.length, b.value.length); (b === ed ? bar : ed).value = b.value; place() }
function mark() { const ul = $('#ac');[...ul.children].forEach((l, i) => l.ariaSelected = i === acAt); ul.children[acAt]?.scrollIntoView({ block: 'nearest' }) }
function accept() { const b = box2(), p = b.selectionStart, v = b.value.slice(0, p), n = /([A-Za-z][A-Za-z0-9.]*)$/.exec(v)[1].length, f = acList[acAt], t = f[0] + f[2]; b.value = v.slice(0, p - n) + t + b.value.slice(p); b.setSelectionRange(p - n + t.length, p - n + t.length); typed() }
/** A1, $A$1, A$1, $A1 and round again. */
const turn = t => { const k = /(\$?)([A-Za-z]+)(\$?)(\d+)/.exec(t), n = { 0: 3, 3: 1, 1: 2, 2: 0 }[(k[1] ? 2 : 0) + (k[3] ? 1 : 0)]; return (n & 2 ? '$' : '') + k[2] + (n & 1 ? '$' : '') + k[4] }
function f4() { const b = box2(), v = b.value, p = b.selectionStart, at = G.edit.point
  // Cells just pointed at turn together, both ends of a range.
  if (at) { const w = v.slice(at.at, at.at + at.n), i = w.lastIndexOf('!') + 1, E = G.edit, rc = Prefs.rc && v[0] !== '{', x = rc ? RC.from(w.slice(i), E.r, E.c) : w.slice(i), y = x.replace(/\$?[A-Za-z]{1,3}\$?\d+/g, turn), t = w.slice(0, i) + (rc ? RC.to(y, E.r, E.c) : y); b.value = v.slice(0, at.at) + t + v.slice(at.at + at.n); at.n = t.length; b.setSelectionRange(at.at + t.length, at.at + t.length); return typed() }
  if (Prefs.rc) { const E = G.edit, m = RC.all(v, E.r, E.c).find(m => p >= m.at && p <= m.at + m.n && !m.a1.includes(':')); if (!m) return; const t = RC.to(turn(m.a1), E.r, E.c); b.value = v.slice(0, m.at) + t + v.slice(m.at + m.n); b.setSelectionRange(m.at + t.length, m.at + t.length); E.point = null; return typed() } const re = /\$?[A-Za-z]{1,3}\$?\d+/g; let m; while (m = re.exec(v)) if (p >= m.index && p <= m.index + m[0].length) { const t = turn(m[0]); b.value = v.slice(0, m.index) + t + v.slice(m.index + m[0].length); b.setSelectionRange(m.index + t.length, m.index + t.length); if (G.edit.point) G.edit.point = null; typed(); return } }
