'use strict'
// Everyday Excel 365 commands: Go To Special, Fill series, Goal Seek, zoom, hidden sheets, recent workbooks.
const shownSheets = () => S.sheets.filter(s => !s[2])
const KINDS = [['blanks', 'Blanks'], ['constants', 'Constants (typed values)'], ['formulas', 'Formulas'], ['errors', 'Errors'], ['notes', 'Notes and comments'], ['choices', 'Drop-down lists and tick boxes'], ['rules', 'Conditional formats'], ['visible', 'Visible cells only'], ['region', 'Current region'], ['last', 'Last cell']]
async function specialDialog() { const v = await form('Go to special', [{ k: 'what', label: 'Select', options: KINDS }], 'OK', [el('p', { textContent: 'With one cell selected, the whole sheet is searched.' })]); if (v) special(v.what) }
/** Selects the cells of one kind. One cell selected means the whole sheet, as in Excel. */
async function special(what) {
  if (what === 'region') { pick(await api('region', { s: S.sheet.id, r: G.a[0], c: G.a[1] }), G.a); return draw() }
  const q = last(), one = G.sel.length === 1 && (q[0] === q[2] && q[1] === q[3] || String(merged(...G.a)) === String(q)), areas = one && what !== 'visible' ? [[0, 0, MAXR - 1, MAXC - 1]] : G.sel
  const r = await api('special', { s: S.sheet.id, areas, what }); if (!r.areas.length) return say('No cells were found.')
  const k = r.areas.findIndex(a => has(a, ...G.a)), at = k < 0 ? [r.areas[0][0], r.areas[0][1]] : G.a; G.sel = k < 0 ? [...r.areas.slice(1), r.areas[0]] : [...r.areas.filter((_, i) => i !== k), r.areas[k]]; G.a = at; G.from = at.slice(); show(...at); chosen(); draw(); if (r.more) say('Showing the first 2,000 blocks of cells.')
}
/** The next cell after this one that shows an error. */
async function nextError() { const r = await api('special', { s: S.sheet.id, areas: [[0, 0, MAXR - 1, MAXC - 1]], what: 'errors' }); const L = r.areas.flatMap(a => a[2] - a[0] + a[3] - a[1] > 400 ? [[a[0], a[1]]] : Array.from({ length: (a[2] - a[0] + 1) * (a[3] - a[1] + 1) }, (_, i) => [a[0] + i % (a[2] - a[0] + 1), a[1] + Math.floor(i / (a[2] - a[0] + 1))])).sort((p, q) => p[0] - q[0] || p[1] - q[1]); if (!L.length) return say('No errors on this sheet.'); const [r0, c0] = G.a, n = L.find(p => p[0] > r0 || p[0] === r0 && p[1] > c0) || L[0]; go(...n); say(`${L.length.toLocaleString()}${r.more ? ' or more' : ''} ${L.length === 1 ? 'place shows' : 'places show'} an error.`) }
async function seriesDialog() {
  const q = last(), tall = q[2] - q[0] >= q[3] - q[1]
  const v = await form('Series', [{ k: 'dir', label: 'Series in', options: [['col', 'Columns (downwards)'], ['row', 'Rows (across)']], value: tall ? 'col' : 'row' }, { k: 'type', label: 'Type', options: [['linear', 'Linear: add the step each time'], ['growth', 'Growth: multiply by the step each time'], ['day', 'Date: by day'], ['weekday', 'Date: by weekday'], ['month', 'Date: by month'], ['year', 'Date: by year']] }, { k: 'step', label: 'Step value', value: '1' }, { k: 'stop', label: 'Stop value', placeholder: 'Optional' }], 'OK', [el('p', { textContent: 'Carries on from the first selected cell. With a stop value, one cell is enough.' })]); if (!v) return
  if (v.step.trim() === '' || isNaN(v.step)) return say('The step must be a number.', true); if (v.stop.trim() !== '' && isNaN(v.stop)) return say('The stop value must be a number.', true)
  const r = await act('series', { q, down: v.dir === 'col', type: v.type, step: +v.step, stop: v.stop.trim() === '' ? null : +v.stop }); if (r.extra?.area) { pick(r.extra.area, [q[0], q[1]]); draw() }
}
/** Fill up or left: the last row or column of the selection is copied over the rest. */
const fillBack = up => { const q = last(); if (up ? q[0] === q[2] : q[1] === q[3]) { const p = up ? [q[2] + 1, q[1], q[2] + 1, q[3]] : [q[0], q[3] + 1, q[2], q[3] + 1]; return act('fill', { q: p, to: norm(q[0], q[1], p[2], p[3]), copy: true }) } act('fill', { q: up ? [q[2], q[1], q[2], q[3]] : [q[0], q[3], q[2], q[3]], to: q, copy: true }) }
async function goalDialog() {
  const v = await form('Goal seek', [{ k: 'set', label: 'Set cell (a formula)', value: nm([...G.a, ...G.a]) }, { k: 'to', label: 'To value' }, { k: 'by', label: 'By changing cell' }], 'OK', [el('p', { textContent: 'Changes one cell until the formula gives the value you want.' })]); if (!v) return
  const f = typedArea(v.set.trim()), x = typedArea(v.by.trim()); if (!f || !x) return say('Give both cells by name, such as B4.', true); if (v.to.trim() === '' || isNaN(v.to)) return say('The value to reach must be a number.', true)
  const r = await act('goal', { r: f[0], c: f[1], xr: x[0], xc: x[1], to: +v.to }); go(x[0], x[1]); say(`Goal seek found an answer: ${+r.extra.found.toPrecision(12)}. Ctrl+Z puts the old value back.`)
}
async function zoomDialog() { const v = await form('Zoom', [{ k: 'z', label: 'Percent, from 25 to 300', type: 'number', value: Math.round(G.z * 100) }], 'OK'); if (v && +v.z) zoom(+v.z) }
async function unhideDialog() { const L = S.sheets.filter(s => s[2]); if (!L.length) return say('No sheets are hidden.'); const v = await form('Unhide sheet', [{ k: 's', label: 'Sheet', options: L.map(s => [s[0], s[1]]) }], 'Unhide'); if (v) act('unhide_sheet', { s: +v.s }) }
const hideSheet = () => act('hide_sheet')
function tabColour(b, id) { colours(b, 'No colour', c => act('tab_colour', { s: id, colour: c || null })) }
async function openRecent(p) { if (G.edit && !await commit()) return; const r = await act('open', { path: p }); if (r.elsewhere) return say('Opened in a new window'); if (r.state) opened() }
// Review, Spelling (F7): each misspelt word in turn, with the suggestions of Windows' own dictionaries.
async function spellDialog() {
  const q0 = G.sel[0], areas = G.sel.length > 1 || q0[0] !== q0[2] || q0[1] !== q0[3] ? G.sel : undefined, ignore = [], once = new Set(), every = new Map(); let n = 0
  for (;;) {
    let v; try { v = await api('spell', { s: S.sheet.id, areas, ignore }) } catch (e) { return say(e, true) }
    const p = v.wrong.find(p => !once.has(`${p.r},${p.c},${p.at},${p.word}`)), id = p && `${p.r},${p.c},${p.at},${p.word}`
    if (!p) return say(n ? `The spelling check is complete: ${n} corrected.` : v.cells ? 'The spelling check is complete: nothing to correct.' : 'There is no text to check here.')
    const fix = async w => { const r = await act('respell', { r: p.r, c: p.c, at: p.at, n: p.n, with: w }); if (r) n++; else once.add(id) }
    if (every.has(p.word)) { await fix(every.get(p.word)); continue }
    pick([p.r, p.c, p.r, p.c], [p.r, p.c]); show(p.r, p.c); draw()
    const to = el('input', { value: p.try[0] || p.word }), list = el('select', { size: Math.min(6, Math.max(2, p.try.length)) }); for (const t of p.try) list.append(el('option', { textContent: t })); list.onchange = () => { to.value = list.value }; if (p.try.length) list.selectedIndex = 0
    const where = el('p', {}, p.text.slice(Math.max(0, p.at - 40), p.at), el('b', { textContent: p.word, className: 'wrong' }), p.text.slice(p.at + p.n, p.at + p.n + 40))
    const r = await dialog('Spelling', [el('p', { textContent: `Not in the dictionary, in ${nm([p.r, p.c, p.r, p.c])}:` }), where, el('label', {}, 'Change to', to), p.try.length ? el('label', {}, 'Suggestions', list) : el('p', { textContent: 'There are no suggestions for this word.' })], [['Change', 'one'], ['Change all', 'all'], ['Ignore', 'skip'], ['Ignore all', 'skipall'], ['Add to dictionary', 'add'], ['Close', '']])
    if (!r) return n ? say(`${n} corrected.`) : undefined
    if (r === 'one' || r === 'all') { const w = to.value; if (!w || w === p.word) { once.add(id); continue } if (r === 'all') every.set(p.word, w); await fix(w) }
    else if (r === 'skip') once.add(id); else if (r === 'skipall') ignore.push(p.word); else { try { await api('spell_add', { word: p.word }) } catch (e) { say(e, true) } ignore.push(p.word) }
  }
}
