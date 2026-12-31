'use strict'
// Drop-down lists and tick boxes in cells. A drop-down shows its value as a coloured label, each choice
// its own colour, with an arrow that opens the list; a tick box is clicked, or Space ticks the selection.
const CHIPS = ['#dbe8fb', '#d9f2df', '#fdf0c4', '#fbe0ec', '#e8e0fb', '#d6eef8', '#fde3cf', '#e6ebf1', '#e6f5cf', '#f5dff8', '#d2f2ec', '#fbdcdc', '#e1e4ea', '#faf3c8', '#dfe3fb']
function tickBox(x, y, w, h, on) {
  const z = Math.min(13 * G.z, h - 4, w - 4); if (z < 6) return; const bx = Math.round(x + (w - z) / 2) + .5, by = Math.round(y + (h - z) / 2) + .5
  cx.beginPath(); cx.roundRect(bx, by, z, z, 2 * G.z); if (on) { cx.fillStyle = '#1f6fc5'; cx.fill() } else { cx.fillStyle = '#fff'; cx.fill(); cx.strokeStyle = '#6b6b6b'; cx.lineWidth = 1; cx.stroke() }
  if (on) { cx.strokeStyle = '#fff'; cx.lineWidth = 1.6 * G.z; cx.beginPath(); cx.moveTo(bx + z * .22, by + z * .52); cx.lineTo(bx + z * .42, by + z * .72); cx.lineTo(bx + z * .78, by + z * .3); cx.stroke() }
}
function chipArrow(x, y, h, col) { const a = 3 * G.z, m = y + h / 2; cx.fillStyle = col; cx.beginPath(); cx.moveTo(x - a, m - a / 2); cx.lineTo(x + a, m - a / 2); cx.lineTo(x, m + a / 2); cx.fill() }
function chip(x, y, w, h, v, fl, f) {
  const ax = x + w - 9 * G.z; if (!v) return chipArrow(ax, y, h, '#6b6b6b'); const i = (fl >> 12) & 15, bad = fl & 256, ph = Math.min(h - 4, 18 * G.z), py = y + (h - ph) / 2, px = x + 3 * G.z, pw = w - 6 * G.z
  cx.beginPath(); cx.roundRect(px, py, pw, ph, ph / 2); cx.fillStyle = bad ? '#fff' : CHIPS[(i - 1 + 15) % 15]; cx.fill(); if (bad) { cx.setLineDash([3, 2]); cx.strokeStyle = '#c42b1c'; cx.lineWidth = 1; cx.stroke(); cx.setLineDash([]) }
  cx.save(); cx.beginPath(); cx.rect(px, py, pw - 12 * G.z, ph); cx.clip(); cx.font = f; cx.fillStyle = bad ? '#a4262c' : '#1f2937'; cx.textBaseline = 'middle'; cx.fillText(v, px + 7 * G.z, py + ph / 2 + .5); cx.restore(); chipArrow(ax - 1 * G.z, y, h, bad ? '#a4262c' : '#4b5563')
}
// Called from the grid's drawing for each cell; true when the cell is drawn here.
function drawChoice(k, x, y, w, h, f) { const fl = k[5]; if (G.formulas || !(fl & 1536) || w < 10) return false; if (fl & 1024) tickBox(x, y, w, h, k[2] === 'TRUE'); else chip(x, y, w, h, k[2] || '', fl, f); return true }
// Called by the grid when a cell is pressed; true when the press was taken here.
function pressChoice(h, x, e) {
  const k = !G.edit && h.r >= 0 && h.c >= 0 && cellAt(h.r, h.c); if (!k || !(k[5] & 1536) || e.shiftKey || e.ctrlKey) return false; const c = G.colsV.find(q => q.i === h.c); if (!c) return false
  if (k[5] & 1024 ? Math.abs(x - (c.p + c.n / 2)) > 10 * G.z : x < c.p + c.n - 22 * G.z) return false
  select(h, e); if (k[5] & 1024) act('tick', { areas: [[h.r, h.c, h.r, h.c]] }); else choiceMenu(h.r, h.c, e.clientX, e.clientY); return true
}
async function choiceMenu(r, c, x, y) {
  const l = await api('choice_list', { s: S.sheet.id, r, c }); if (l.none || l.tick) return; if (x === undefined) { const b = cv.getBoundingClientRect(), col = G.colsV.find(q => q.i === c), row = G.rowsV.find(q => q.i === r); x = b.left + (col ? col.p : 0); y = b.top + (row ? row.p + row.n : 0) }
  const now = cellAt(r, c)?.[2] || ''; if (!l.list.length) return say('This list has no choices yet: the cells it takes them from are empty.')
  menu(x, y, [...l.list.slice(0, 200).map(v => [v, () => act('enter', { cells: [[r, c, v]] }), 0, { on: v.toLowerCase() === now.toLowerCase() }]), null, ['Clear', () => act('enter', { cells: [[r, c, '']] })]])
}
async function dropDialog() {
  const [r, c] = G.a, old = await api('choice_list', { s: S.sheet.id, r, c }), from = !old.none && old.from ? old.from : ''
  const v = await form('Drop-down list', [{ k: 'list', label: 'Choices, one to a line', area: true, value: !old.none && !old.tick ? (old.typed || []).join('\n') : '' }, { k: 'from', label: 'Or take them from cells, such as =$A$1:$A$9', value: from }, { k: 'strict', label: 'Refuse anything that is not a choice', type: 'checkbox', value: old.none || old.strict }], 'OK')
  if (!v) return; await act('choice_set', { areas: G.sel, list: v.from.trim() ? [] : v.list.split('\n'), from: v.from, strict: v.strict }); fetchView()
}
// Data, Validation rule: what may be typed in the selected cells.
const RULE_KINDS = [['whole', 'A whole number'], ['decimal', 'A number'], ['date', 'A date'], ['time', 'A time'], ['textLength', 'Text of a certain length'], ['custom', 'Anything for which a formula comes out true']]
const ENTRY_OPS = [['between', 'between'], ['notBetween', 'not between'], ['equal', 'equal to'], ['notEqual', 'not equal to'], ['greaterThan', 'greater than'], ['lessThan', 'less than'], ['greaterThanOrEqual', 'greater than or equal to'], ['lessThanOrEqual', 'less than or equal to']]
async function entryRuleDialog() {
  const [r, c] = G.a, old = await api('choice_list', { s: S.sheet.id, r, c }), u = !old.none && old.rule || {}
  const v = await form('Validation rule', [{ k: 'kind', label: 'Allow', options: RULE_KINDS, value: u.kind || 'whole' }, { k: 'op', label: 'That is', options: ENTRY_OPS, value: u.op || 'between' }, { k: 'a', label: 'Value, lowest value, or the formula', value: u.a || '', placeholder: 'such as 1, 31/12/2026 or =B1' }, { k: 'b', label: 'Highest value (for between)', value: u.b || '' },
    { k: 'pm', label: 'Message when the cell is selected (optional)', value: old.prompt?.[1] || '' }, { k: 'am', label: 'Message when an entry is refused (optional)', value: old.alert?.[1] || '' }, { k: 'strict', label: 'Refuse entries that break the rule (otherwise they are let in and marked)', type: 'checkbox', value: old.none || !old.rule || old.strict }], 'OK')
  if (!v) return; const two = v.kind !== 'custom' && /etween/.test(v.op); await act('rule_set', { areas: G.sel, kind: v.kind, op: v.op, a: v.a, b: two ? v.b : '', strict: v.strict, prompt: [old.prompt?.[0] || '', v.pm], alert: [old.alert?.[0] || '', v.am] }); fetchView()
}
// The message a cell asks to show while it is selected, under the cell as Excel shows it.
function hintDraw() {
  const hs = S.sheet.hints; if (!hs?.length || G.edit) return; const [r, c] = G.a, k = hs.findLast(q => has(q, r, c)); if (!k) return; const [x, y, w, h] = box(merged(r, c) || [r, c, r, c]), f = '12px "Segoe UI", sans-serif'
  const ls = [...(k[4] ? [[k[4], 'bold ' + f]] : []), ...lines(k[5], f, 220).filter(l => l).map(l => [l, f])]; if (!ls.length) return; const bw = Math.max(...ls.map(l => wide(l[0], l[1]))) + 14, bh = ls.length * 16 + 8, bx = Math.round(x + Math.min(w / 2, 40)), by = y + h + 4
  cx.fillStyle = '#ffffe1'; cx.fillRect(bx, by, bw, bh); cx.strokeStyle = '#767676'; cx.lineWidth = 1; cx.setLineDash([]); cx.strokeRect(bx + .5, by + .5, bw - 1, bh - 1); cx.fillStyle = '#000'; cx.textBaseline = 'alphabetic'; ls.forEach((l, i) => { cx.font = l[1]; cx.fillText(l[0], bx + 7, by + 16 * i + 16) })
}
const tickBoxes = () => act('choice_set', { areas: G.sel, tick: true }).then(fetchView)
const unchoose = () => act('choice_clear', { areas: G.sel }).then(fetchView)
const dropMenu = b => drop(b, [['Drop-down list…', dropDialog], ['Tick boxes', tickBoxes], ['Validation rule…', entryRuleDialog], null, ['Remove from the selection', unchoose]])
// Alt+Down opens the list; Space ticks or unticks the selected tick boxes.
addEventListener('keydown', e => {
  if (G.edit || document.querySelector('dialog[open], .menu') || e.target !== ed) return; const k = cellAt(G.a[0], G.a[1])
  if (e.key === 'ArrowDown' && e.altKey && k && k[5] & 512) { e.preventDefault(); e.stopPropagation(); choiceMenu(G.a[0], G.a[1]) }
  else if (e.key === ' ' && !e.ctrlKey && !e.shiftKey && !e.altKey && k && k[5] & 1024) { e.preventDefault(); e.stopPropagation(); act('tick', { areas: G.sel }) }
}, true)
// Alternating colours: a header row in a strong colour, then every other row lightly shaded. They are kept as
// conditional formatting, so they stay right after sorting, filtering and inserting rows, and Excel shows them too.
const BANDS = [['Blue', '#2f5597', '#ddebf7'], ['Green', '#3a7d44', '#e2efda'], ['Orange', '#c55a11', '#fce4d6'], ['Grey', '#595959', '#ededed'], ['Purple', '#6f4c9b', '#e9e1f2'], ['Teal', '#1e7b82', '#ddf0f0']]
async function bands(i = 0, head) { const [n, h, f] = BANDS[i]; const r = await act('bands', { q: G.sel[0], head_fill: h, head_color: '#ffffff', fill: f, ...(head === undefined ? {} : { head }) }); if (r?.extra?.area) { G.sel = [r.extra.area]; G.a = [r.extra.area[0], r.extra.area[1]] } fetchView() }
const unband = () => act('bands', { q: G.sel[0], off: true }).then(fetchView)
const bandMenu = b => drop(b, [...BANDS.map(([n, h, f], i) => { const k = el('button', { className: 'look band', role: 'menuitem', ariaLabel: n }); k.append(el('span', { className: 'bh' }), el('span'), el('span', { className: 'bf' }), el('span')); k.style.setProperty('--h', h); k.style.setProperty('--f', f); k.title = n; k.onclick = () => { closeMenus(); bands(i); ed.focus() }; return k }), null, ['With a header row', () => bands(0, true)], ['Without a header row', () => bands(0, false)], null, ['Remove alternating colours', unband]])
// Protected ranges: cells that cannot be changed by mistake until the protection is taken off.
async function protectDialog() { const q = G.sel[0], v = await form('Protect range', [{ k: 'note', label: `What ${nm(q)} holds, to say when someone tries to change it (optional)`, value: '' }], 'Protect'); if (!v) return; const r = await act('protect', { areas: G.sel, note: v.note }); if (r) say(`${G.sel.map(nm).join(', ')} is protected. Nothing in it can be changed until the protection is removed.`) }
async function unprotect(areas = G.sel) { const r = await act('unprotect', { areas }); if (r) say('The protection is removed.') }
async function locksDialog() {
  const L = el('div', { className: 'list' }); const draw = () => L.replaceChildren(...(S.sheet.locks || []).map(l => { const g = el('button', { type: 'button', textContent: 'Go to' }), x = el('button', { type: 'button', textContent: 'Remove' }); g.onclick = () => { L.closest('dialog')?.close(); G.sel = [l.q]; G.a = [l.q[0], l.q[1]]; scrollTo(l.q[0], l.q[1]); refresh() }; x.onclick = async () => { await unprotect([l.q]); draw() }; return el('div', {}, el('b', { textContent: nm(l.q) }), el('span', { textContent: l.note || '' }), el('span', { className: 'two' }, g, x)) }))
  draw(); await dialog('Protected ranges', L, [['Close', '']])
}
