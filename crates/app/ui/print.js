/* Printing and PDF. The screen's own painter draws each page onto a pen that writes shapes and text instead of pixels,
   so paper matches the screen and stays sharp at any size. */
const MM = 96 / 25.4
let penId = 0
const xml = t => String(t).replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
class Pen {
  constructor() { this.o = []; this.defs = new Map(); this.p = ''; this.st = []; Object.assign(this, { fillStyle: '#000', strokeStyle: '#000', lineWidth: 1, font: '11px Calibri', dash: [], box: null }) }
  save() { this.st.push([this.fillStyle, this.strokeStyle, this.lineWidth, this.font, this.dash, this.box]) }
  restore() { [this.fillStyle, this.strokeStyle, this.lineWidth, this.font, this.dash, this.box] = this.st.pop() }
  beginPath() { this.p = ''; this.last = null } moveTo(x, y) { this.p += `M${x} ${y}` } lineTo(x, y) { this.p += `L${x} ${y}` } rect(x, y, w, h) { this.last = [x, y, x + w, y + h]; this.p += `M${x} ${y}h${w}v${h}h${-w}Z` }
  arc(x, y, r) { this.p += `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0Z` } closePath() { this.p += 'Z' } setLineDash(d) { this.dash = d }
  clip() { const b = this.box, l = this.last; this.box = b ? [Math.max(b[0], l[0]), Math.max(b[1], l[1]), Math.min(b[2], l[2]), Math.min(b[3], l[3])] : l }
  def(k, f) { let i = this.defs.get(k); if (!i) { i = 'pen' + ++penId; this.defs.set(k, i); this.o.push(f(i)) } return `url(#${i})` }
  cut() { const [x, y, X, Y] = this.box; return ` clip-path="${this.def('c' + this.box, i => `<clipPath id="${i}"><rect x="${x}" y="${y}" width="${Math.max(0, X - x)}" height="${Math.max(0, Y - y)}"/></clipPath>`)}"` }
  ink(c) { return typeof c === 'string' ? c : this.def(JSON.stringify(c), i => `<linearGradient id="${i}" gradientUnits="userSpaceOnUse" x1="${c.v[0]}" y1="0" x2="${c.v[2]}" y2="0">${c.s.map(([p, k]) => `<stop offset="${p}" stop-color="${k}"/>`).join('')}</linearGradient>`) }
  createLinearGradient(...v) { const g = { v, s: [] }; Object.defineProperty(g, 'addColorStop', { value: (p, c) => g.s.push([p, c]) }); return g }
  fillRect(x, y, w, h) { let X = x + w, Y = y + h; const b = this.box; if (b) { x = Math.max(x, b[0]); y = Math.max(y, b[1]); X = Math.min(X, b[2]); Y = Math.min(Y, b[3]) } if (X > x && Y > y) this.o.push(`<rect x="${x}" y="${y}" width="${X - x}" height="${Y - y}" fill="${this.ink(this.fillStyle)}"/>`) }
  fill() { this.o.push(`<path d="${this.p}" fill="${this.ink(this.fillStyle)}"${this.box ? this.cut() : ''}/>`) }
  stroke() { this.o.push(`<path d="${this.p}" fill="none" stroke="${this.strokeStyle}" stroke-width="${this.lineWidth}"${this.dash.length ? ` stroke-dasharray="${this.dash}"` : ''}${this.lineJoin ? ' stroke-linejoin="round"' : ''}${this.box ? this.cut() : ''}/>`) }
  measureText(t) { cx0.font = this.font; return cx0.measureText(t) }
  fillText(t, x, y) { if (!t) return; const b = this.box, w = wide(t, this.font), size = parseFloat(/([\d.]+)px/.exec(this.font)[1]), out = b && (x < b[0] || x + w > b[2] + .5 || y - size > b[1] + size || y > b[3] || y - size * .75 < b[1]); if (b && (x > b[2] || x + w < b[0])) return; const tx = `<text x="${x}" y="${y}" fill="${this.fillStyle}" style="font:${xml(this.font)}"${this.flip ? ` transform="translate(${2 * x + w} 0) scale(-1 1)"` : out ? this.cut() : ''}>${xml(t)}</text>`; this.o.push(this.flip && out ? `<g${this.cut()}>${tx}</g>` : tx) }
}
/** Everything one sheet needs for paper: its cells, sizes and charts. */
async function sheetFor(id) {
  const s = (await api('state', { s: id })).state.sheet, rows = new Axis(20, MAXR, s.heights, s.hr), cols = new Axis(64, MAXC, s.widths, s.hc), ch = s.charts.length ? await api('charts', { s: id, have: {} }) : {}
  return { id, s, rows, cols, ch, name: S.sheets.find(x => x[0] === id)[1] }
}
async function cellsFor(k, q) {
  const all = !q; let a = q; if (all) { a = await api('print', { s: k.id }); for (const c of k.s.charts) { const e = [k.rows.at(c.y + c.h - 1), k.cols.at(c.x + c.w - 1)]; a = a ? [0, 0, Math.max(a[2], e[0]), Math.max(a[3], e[1])] : [0, 0, ...e] } if (!a) return null }
  else { const u = await api('print', { s: k.id }); a = [a[0], a[1], a[2] >= MAXR - 1 ? Math.max(a[0], u?.[2] ?? 0) : a[2], a[3] >= MAXC - 1 ? Math.max(a[1], u?.[3] ?? 0) : a[3]] }
  const from = Math.max(0, a[1] - 12), to = Math.min(MAXC - 1, a[3] + 6), n = to - from + 1; if ((a[2] - a[0] + 1) * (a[3] - a[1] + 1) > 200000) throw `${k.name} is too much to print at once. Select fewer rows, then try again.`
  const areas = [], step = Math.max(1, Math.floor(50000 / n)); for (let r = a[0]; r <= a[2]; r += step) areas.push([r, from, Math.min(a[2], r + step - 1), to]); for (const m of k.s.merges) if (meets(m, a) && !has(a, m[0], m[1])) areas.push([m[0], m[1], m[0], m[1]]); const TR = k.s.page.rows, TC = k.s.page.cols; if (TR) areas.push([TR[0], from, TR[1], to]); if (TC) areas.push([a[0], TC[0], a[2], TC[1]]); if (TR && TC) areas.push([TR[0], TC[0], TR[1], TC[1]])
  k.data = new Map(); k.styles = {}; k.sparks = new Map(); for (let i = 0; i < areas.length; i += 4) for (const v of await Promise.all(areas.slice(i, i + 4).map(x => api('view', { s: k.id, areas: [x], formulas: G.formulas })))) { for (const c of v.cells) { c[5] &= 64; k.data.set(key(c[0], c[1]), c) } Object.assign(k.styles, v.styles); for (const x of v.sparks) k.sparks.set(key(x[0], x[1]), x) }
  // Text that runs past the last column still belongs on the page.
  if (all) { let e = k.cols.pos(a[3] + 1); for (const c of k.data.values()) { const y = k.styles[c[3]]; if (c[2] && c[4] === 0 && !y.wrap && y.h !== 3) e = Math.max(e, k.cols.pos(c[1]) + Math.min(1200, wide(c[2], fontAt(y)) + 6)) } a = [a[0], a[1], a[2], Math.max(a[3], k.cols.at(e - 1))] }
  return a
}
const fontAt = s => { const z = G.z; G.z = 1; const f = fontOf(s); G.z = z; return f }
const IN = 25.4, PAPERS = { 1: ['Letter', 215.9, 279.4], 5: ['Legal', 215.9, 355.6], 8: ['A3', 297, 420], 9: ['A4', 210, 297], 11: ['A5', 148, 210] }
/** The paper this computer usually uses: Letter in most of the Americas, A4 elsewhere. */
const homePaper = () => /^America\/(?!Argentina|Sao_Paulo|Lima|Montevideo|Asuncion|La_Paz|Guayaquil)/.test(Intl.DateTimeFormat().resolvedOptions().timeZone) ? 1 : 9
const paperOf = p => PAPERS[p.paper] || PAPERS[homePaper()]
/** Which rows and columns go on which page, and how large. Rows and columns that repeat are left room for on every page after their own. */
function split(k, a, p) {
  const [, w0, h0] = paperOf(p), [pw, ph] = p.wide ? [h0, w0] : [w0, h0], m = p.margins.map(x => x * IN), W = (pw - m[0] - m[1]) * MM, H = (ph - m[2] - m[3]) * MM
  const hx = p.heads ? Math.max(30, String(a[2] + 1).length * 8 + 12) : 0, hy = p.heads ? 20 : 0, span = (ax, [x, y]) => ax.pos(y + 1) - ax.pos(x)
  const tr = p.rows && p.rows[0] <= a[2] ? p.rows : null, tc = p.cols && p.cols[0] <= a[3] ? p.cols : null, ty = tr ? span(k.rows, tr) : 0, tx = tc ? span(k.cols, tc) : 0
  let z = p.scale / 100; if (p.fit) { const [fw, fh] = p.fit; z = 1; if (fw) z = Math.min(z, W * fw / (span(k.cols, [a[1], a[3]]) + fw * (hx + tx + 1))); if (fh) z = Math.min(z, H * fh / (span(k.rows, [a[0], a[2]]) + fh * (hy + ty + 1))); z = Math.max(.1, z) }
  // As in Excel, breaks put in by hand are passed over when the sheet is fitted to a number of pages.
  const cut = (ax, a0, end, room, t, ts, B) => { const v = []; let w = 0, from = a0; for (let i = a0; i <= end; i++) { const x = ax.size(i), r = room - (t && from > t[1] ? ts : 0); if (w > 0 && (w + x > r || !p.fit && B.has(i))) { v.push([from, i - 1]); from = i; w = 0 } w += x } if (w > 0 || from <= end) v.push([from, end]); return v }
  const C = cut(k.cols, a[1], a[3], W / z - hx - 1, tc, tx, new Set(p.bcols)), R = cut(k.rows, a[0], a[2], H / z - hy - 1, tr, ty, new Set(p.brows)), pages = [], one = (r, c) => pages.push({ k, r, c, tr: tr && r[0] > tr[1] ? tr : null, tc: tc && c[0] > tc[1] ? tc : null })
  if (p.across) for (const r of R) for (const c of C) one(r, c); else for (const c of C) for (const r of R) one(r, c)
  return { pages, z, pw, ph, m, hx, hy, W, H, p }
}
/** Excel's header and footer codes, as text for one page. */
function hf(code, page, pages, name) {
  const out = { L: '', C: '', R: '' }; let at = 'C', i = 0; const now = new Date()
  while (i < code.length) { const ch = code[i]; if (ch !== '&') { out[at] += ch; i++; continue } const n = code[i + 1] || ''; i += 2
    if (n === 'L' || n === 'C' || n === 'R') at = n; else if (n === 'P') out[at] += page; else if (n === 'N') out[at] += pages; else if (n === 'D') out[at] += now.toLocaleDateString(); else if (n === 'T') out[at] += now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }); else if (n === 'F') out[at] += S.file; else if (n === 'A') out[at] += name; else if (n === 'Z') out[at] += (S.path || '').replace(/[^\\/]*$/, ''); else if (n === '&') out[at] += '&'
    else if (n === '"') { const e = code.indexOf('"', i); i = e < 0 ? code.length : e + 1 } else if (n === 'K') i += 6; else if (/\d/.test(n)) while (/\d/.test(code[i] || '')) i++ }
  return out
}
function drawPage({ k, r, c, tr, tc }, f, page, pages) {
  const p = f.p, was = { ...G }, sheet = S.sheet, pen = new Pen(), line = (ax, [a, b], at) => { const v = []; for (let i = a; i <= b; i++) { const n = Math.round(ax.size(i)); if (n) { v.push({ i, p: at, n }); at += n } } return v }, end = L => L.length ? L.at(-1).p + L.at(-1).n : null; let out = '', Wc = 0, Hc = 0
  try {
    Object.assign(G, { data: k.data, styles: k.styles, sparks: k.sparks, z: 1, headings: false, fr: 0, fc: 0, f0r: 0, f0c: 0, split: null, rows: k.rows, cols: k.cols }); S.sheet = { ...k.s, grid: p.grid, lr: [], lc: [] }; cx = pen
    const TC = tc ? line(k.cols, tc, f.hx) : [], C = line(k.cols, c, end(TC) ?? f.hx), TR = tr ? line(k.rows, tr, f.hy) : [], R = line(k.rows, r, end(TR) ?? f.hy); if (!C.length || !R.length) return ''
    Wc = end(C); Hc = end(R); pen.flip = !!k.s.rtl
    const part = (R, C) => { if (!R.length || !C.length) return; const x = C[0].p, y = R[0].p, X = end(C), Y = end(R); Object.assign(G, { tr: R[0].i, tc: C[0].i, cutX: x, cutY: y }); pen.save(); pen.beginPath(); pen.rect(x - 1, y - 1, X - x + 2, Y - y + 2); pen.clip(); if (p.grid) { pen.fillStyle = '#d0d7e5'; pen.fillRect(x - 1, y - 1, X - x + 1, 1); pen.fillRect(x - 1, y - 1, 1, Y - y + 1) } pane(R, C, x, y, X, Y); pen.restore()
      const b = [k.cols.pos(C[0].i), k.rows.pos(R[0].i), X - x, Y - y], L = k.s.charts.filter(h => h.x < b[0] + b[2] && h.x + h.w > b[0] && h.y < b[1] + b[3] && h.y + h.h > b[1]); if (L.length) { const svg = `<svg x="${x}" y="${y}" width="${b[2]}" height="${b[3]}" viewBox="${b.join(' ')}" overflow="hidden">${L.map(h => Charts.draw(h.kind, h.opts, k.ch[h.id].d, h.w, h.h).replace(/ data-t="[^"]*"/g, '').replace('<svg ', `<svg x="${h.x}" y="${h.y}" `)).join('')}</svg>`; pen.o.push(pen.flip ? `<g transform="translate(${2 * x + b[2]} 0) scale(-1 1)">${svg}</g>` : svg) } }
    part(R, C); part(TR, C); part(R, TC); part(TR, TC)
    if (p.heads) { pen.font = '12px Calibri, sans-serif'; const cell = (x, y, w, h, t) => { pen.fillStyle = '#e4ecf7'; pen.fillRect(x, y, w, h); pen.strokeStyle = '#9eb6ce'; pen.lineWidth = 1; pen.beginPath(); pen.rect(x - .5, y - .5, w, h); pen.stroke(); pen.fillStyle = '#000'; pen.fillText(t, x + (w - wide(t, pen.font)) / 2, y + h / 2 + 4) }; for (const q of [...TC, ...C]) cell(q.p, 0, q.n, f.hy, colHead(q.i)); for (const q of [...TR, ...R]) cell(0, q.p, f.hx, q.n, String(q.i + 1)) }
    out = pen.o.join(''); if (pen.flip) out = `<g transform="translate(${Wc} 0) scale(-1 1)">${out}</g>`
  } finally { cx = cx0; S.sheet = sheet; Object.assign(G, was) }
  const w = f.pw * MM, h = f.ph * MM, ox = f.m[0] * MM + (p.centre_h ? Math.max(0, (f.W - Wc * f.z) / 2) : k.s.rtl ? Math.max(0, f.W - Wc * f.z) : 0), oy = f.m[2] * MM + (p.centre_v ? Math.max(0, (f.H - Hc * f.z) / 2) : 0)
  const words = (code, y) => { if (!code) return ''; const t = hf(code, page, pages, k.name), at = [[t.L, f.m[0] * MM, 'start'], [t.C, w / 2, 'middle'], [t.R, w - f.m[1] * MM, 'end']]; return at.filter(x => x[0]).map(([s, x, a]) => `<text x="${x}" y="${y}" text-anchor="${a}" fill="#000" style="font:14.67px Calibri,sans-serif">${xml(s)}</text>`).join('') }
  return `<div class="page" style="width:${f.pw}mm;height:calc(${f.ph}mm - 1px)"><svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><g transform="translate(${ox} ${oy}) scale(${f.z})">${out}</g>${words(p.header, f.m[4] * MM + 12)}${words(p.footer, h - f.m[5] * MM - 3)}</svg></div>`
}
/** The page settings the Print window offers, turned into the sheet's own. */
const SIZES_FIT = [['own', ''], ['100', 'Actual size'], ['cols', 'Fit all columns on one page'], ['rows', 'Fit all rows on one page'], ['one', 'Fit the sheet on one page']]
const fitOf = p => !p.fit && p.scale === 100 ? '100' : p.fit?.[0] === 1 && p.fit?.[1] === 0 ? 'cols' : p.fit?.[0] === 0 && p.fit?.[1] === 1 ? 'rows' : p.fit?.[0] === 1 && p.fit?.[1] === 1 ? 'one' : 'own'
const fitDesc = p => p.fit ? `fit to ${p.fit[0] || 'any number of'} page${p.fit[0] === 1 ? '' : 's'} wide by ${p.fit[1] || 'any number'} tall` : `${p.scale}% of full size`
/** The Print and Save as PDF windows. `to` is a file already chosen in Save as. */
async function paper(pdf, to) {
  if (G.edit && !await commit()) return; const q = last(), many = q[0] !== q[2] || q[1] !== q[3], kept = new Map(), here = S.sheet.id, own = S.sheet.page; let plan, turn = 0
  const read = d => Object.fromEntries([...d.querySelectorAll('[name]')].map(i => [i.name, i.type === 'checkbox' ? i.checked : i.value]))
  const mine = o => { const p = { ...own, paper: !own.paper && +o.paper === homePaper() ? 0 : +o.paper, wide: o.turn === 'wide', grid: o.grid, heads: o.heads }; if (o.size === '100') Object.assign(p, { scale: 100, fit: null }); else if (o.size === 'cols') p.fit = [1, 0]; else if (o.size === 'rows') p.fit = [0, 1]; else if (o.size === 'one') p.fit = [1, 1]; return p }
  const work = async o => { const ids = o.what === 'book' ? shownSheets().map(s => s[0]) : [here], pages = []; for (const id of ids) { const h = id + (o.what === 'sel' ? 's' : ''); if (!kept.has(h)) { const k = await sheetFor(id); kept.set(h, [k, await cellsFor(k, o.what === 'sel' ? q : k.s.page.area)]) } const [k, a] = kept.get(h); if (a) { const f = split(k, a, id === here ? mine(o) : k.s.page); pages.push(...f.pages.map(p => [p, f])) } } if (!pages.length) throw o.what === 'book' ? 'There is nothing in this workbook to print.' : 'There is nothing on this sheet to print.'; if (pages.length > 1000) throw `That would be ${pages.length.toLocaleString()} pages. Select fewer rows, then try again.`; return { pages, o } }
  const note = el('p', { className: 'pages', textContent: 'Working out the pages…' }); note.setAttribute('aria-live', 'polite')
  const F = [{ k: 'what', label: pdf ? 'What to save' : 'What to print', value: many ? 'sel' : 'sheet', options: [['sheet', own.area ? `This sheet's print area (${nm(own.area)})` : 'This sheet'], ...(many ? [['sel', `Selected cells (${nm(q)})`]] : []), ...(S.sheets.length > 1 ? [['book', 'Whole workbook']] : [])] }, { k: 'paper', label: 'Paper', value: String(own.paper || homePaper()), options: Object.entries(PAPERS).map(([n, v]) => [n, v[0]]) }, { k: 'turn', label: 'Direction', value: own.wide ? 'wide' : 'tall', options: [['tall', 'Portrait'], ['wide', 'Landscape']] }, { k: 'size', label: 'Size', value: fitOf(own), options: SIZES_FIT.filter(x => x[0] !== 'own' || fitOf(own) === 'own').map(x => x[0] === 'own' ? ['own', 'As in page setup: ' + fitDesc(own)] : x) }, { k: 'grid', label: 'Gridlines', type: 'checkbox', value: own.grid }, { k: 'heads', label: 'Row and column headings', type: 'checkbox', value: own.heads }]
  const r = await dialog(pdf ? 'Save as PDF' : 'Print', [...F.map(field), note], [[pdf ? 'Save as PDF' : 'Print…', 'ok'], ['Page setup…', 'setup'], ['Cancel', '']], d => { const ok = d.querySelector('.main'), go = async () => { const me = ++turn; plan = null; ok.disabled = true; try { const p = await work(read(d)); if (me !== turn) return; plan = p; ok.disabled = false; const n = p.pages.length, z = Math.min(...p.pages.map(x => x[1].z)); note.textContent = `${n} page${n > 1 ? 's' : ''}${z < 1 ? `, at ${Math.round(z * 100)}% of full size` : ''}` } catch (e) { if (me === turn) note.textContent = typeof e === 'string' ? e : 'The pages could not be worked out.'; if (typeof e !== 'string') console.error(e) } }; d.addEventListener('change', go); go() })
  if (r === 'setup') { if (await pageDialog()) return paper(pdf, to); return } if (r !== 'ok' || !plan) return
  // What was chosen here becomes the sheet's own page setup, as in Excel.
  { const p = mine(plan.o), set = {}; for (const k of ['paper', 'wide', 'grid', 'heads', 'scale', 'fit']) if (JSON.stringify(p[k]) !== JSON.stringify(own[k])) set[k] = p[k]; if (set.fit === null && !('scale' in set)) set.scale = p.scale; if (Object.keys(set).length) await act('page', { set }) }
  const { pages, o } = plan, n = pages.length
  try {
    if (pdf && T && !to) { const f = await api('pdf_path', { name: o.what === 'sheet' && S.sheets.length > 1 ? `${S.file.replace(/\.\w+$/, '')} ${S.sheet.name || ''}`.trim() : S.file.replace(/\.\w+$/, '') }); if (f.cancelled) return; to = f.path } if (pdf) say('Saving the PDF…')
    // Page numbers count up through each sheet, from the sheet's first page number.
    const first = new Map(); let seen = new Map(); for (const [p] of pages) seen.set(p.k.id, (seen.get(p.k.id) || 0) + 1)
    const [pw, ph] = [pages[0][1].pw, pages[0][1].ph]; $('#print').innerHTML = `<style>@page{size:${pw}mm ${ph}mm;margin:0}</style>` + pages.map(([p, f]) => { const i = (first.get(p.k.id) || 0) + 1; first.set(p.k.id, i); const start = f.p.first || 1; return drawPage(p, f, start + i - 1, start + seen.get(p.k.id) - 1) }).join(''); await document.fonts.ready
    if (pdf && T) { await T.core.invoke('pdf', { path: to, wide: pw / 25.4, high: ph / 25.4 }); say(`Saved as PDF: ${n} page${n > 1 ? 's' : ''}`) } else window.print()
  } catch (e) { say(e, true) } finally { if (pdf && T) $('#print').replaceChildren() }
}
