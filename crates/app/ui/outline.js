'use strict'
// Grouping rows and columns, as on Excel's Data tab: Group, Ungroup, Subtotal, Show detail and Hide detail.
const levelAt = (L, i) => { for (const [a, b, l] of L) if (i >= a && i <= b) return l; return 0 }
async function groupIt(on) {
  const q = last(), whole = q[1] === 0 && q[3] === MAXC - 1, wholeC = q[0] === 0 && q[2] === MAXR - 1; let rows = whole || !wholeC
  if (!whole && !wholeC) { const v = await form(on ? 'Group' : 'Ungroup', [{ k: 'w', label: on ? 'Group these' : 'Ungroup these', options: [['r', 'Rows'], ['c', 'Columns']] }], 'OK'); if (!v) return; rows = v.w === 'r' }
  try { await act(on ? 'group' : 'ungroup', { rows, from: rows ? q[0] : q[1], to: rows ? q[2] : q[3] }) } catch { }
}
async function clearOutline() { if (!S.sheet.lr.length && !S.sheet.lc.length) return say('There are no groups on this sheet.', true); if (S.sheet.lr.length) await act('unoutline', { rows: true }); if (S.sheet.lc.length) await act('unoutline', { rows: false }) }
/** Show or hide the detail of the group the selected cell is in, or whose total it is. */
async function detailAt(open) {
  for (const rows of [true, false]) {
    const L = rows ? S.sheet.lr : S.sheet.lc, i = rows ? G.a[0] : G.a[1], before = rows ? S.sheet.above : S.sheet.left; if (!L.length) continue
    const has = t => { const l = levelAt(L, t), n = before ? t + 1 : t - 1; return n >= 0 && levelAt(L, n) > l }
    let t = has(i) ? i : null; if (t === null && levelAt(L, i)) { const l = levelAt(L, i); let j = i; while (levelAt(L, before ? j - 1 : j + 1) >= l && j > 0) j += before ? -1 : 1; t = before ? j - 1 : j + 1 }
    if (t !== null && t >= 0) { try { return await act('fold', { rows, at: t, open }) } catch { return } }
  }
  say(open ? 'There is no group to show here.' : 'There is no group to hide here.', true)
}
async function outlineSettings() { const v = await form('Outline settings', [{ k: 'b', label: 'Total rows below the rows they total', type: 'checkbox', value: !S.sheet.above }, { k: 'r', label: 'Total columns to the right of the columns they total', type: 'checkbox', value: !S.sheet.left }], 'OK'); if (v) act('summary_where', { above: !v.b, left: !v.r }) }
const TOTALS = [[9, 'Sum'], [3, 'Count'], [1, 'Average'], [4, 'Max'], [5, 'Min'], [6, 'Product'], [2, 'Count numbers'], [7, 'Standard deviation'], [8, 'Standard deviation of everyone'], [10, 'Variance'], [11, 'Variance of everyone']]
async function subtotalDialog() {
  const q = await table(); if (!q || q[2] <= q[0]) return say('Select a table with a heading row and at least one row under it.', true); pick(q, G.a); draw()
  const v = await api('view', { s: S.sheet.id, areas: [[q[0], q[1], q[0], q[3]]] }), head = c => v.cells.find(x => x[1] === c)?.[2] || `Column ${colHead(c)}`, cols = []; for (let c = q[1]; c <= q[3]; c++) cols.push(c)
  const ticks = cols.map((c, i) => { const k = el('input', { type: 'checkbox', checked: i === cols.length - 1, value: c }); return [k, el('label', { className: 'tick' }, k, head(c))] })
  const by = el('select'), how = el('select'); cols.forEach(c => by.append(el('option', { value: c, textContent: head(c) }))); TOTALS.forEach(([n, t]) => how.append(el('option', { value: n, textContent: t })))
  const r = await dialog('Subtotal', [el('label', {}, 'At each change in', by), el('label', {}, 'Use', how), el('fieldset', { className: 'ticks' }, el('legend', { textContent: 'Add a total to' }), ...ticks.map(t => t[1])), el('p', { className: 'howto', textContent: 'Sort the table by that column first, so each value is in one run. Totals made here before are replaced.' })], [['OK', 'ok'], ['Remove all', 'off'], ['Cancel', '']])
  if (r === 'off') return act('unsubtotal', { q }); if (r !== 'ok') return; const pickd = ticks.filter(t => t[0].checked).map(t => +t[0].value); if (!pickd.length) return say('Tick at least one column to total.', true)
  try { await act('subtotal', { q, by: +by.value, fn: +how.value, cols: pickd }) } catch { }
}
