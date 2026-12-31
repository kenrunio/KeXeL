'use strict'
// Filter conditions, as in Excel's Text, Number and Date filters, Top 10, and Filter by colour.
const RULE_OPS = {
  text: [['equal', 'equals'], ['notEqual', 'does not equal'], ['begins', 'begins with'], ['ends', 'ends with'], ['contains', 'contains'], ['notContains', 'does not contain']],
  number: [['equal', 'equals'], ['notEqual', 'does not equal'], ['greaterThan', 'is greater than'], ['greaterThanOrEqual', 'is greater than or equal to'], ['lessThan', 'is less than'], ['lessThanOrEqual', 'is less than or equal to']],
  date: [['equal', 'is on'], ['notEqual', 'is not on'], ['lessThan', 'is before'], ['lessThanOrEqual', 'is on or before'], ['greaterThan', 'is after'], ['greaterThanOrEqual', 'is on or after']]
}
const KIND_WORD = { text: 'Text', number: 'Number', date: 'Date' }
// Words like "begins with" are kept the way Excel keeps them: equals, with * wildcards.
const toWild = ([op, v]) => op === 'begins' ? ['equal', v + '*'] : op === 'ends' ? ['equal', '*' + v] : op === 'contains' ? ['equal', '*' + v + '*'] : op === 'notContains' ? ['notEqual', '*' + v + '*'] : [op, v]
const fromWild = ([op, v], kind) => { if (kind !== 'text' || !/^(equal|notEqual)$/.test(op)) return [op, v]; const a = v.startsWith('*'), z = v.endsWith('*') && v.length > 1, t = v.slice(a ? 1 : 0, z ? -1 : undefined); return a && z ? [op === 'equal' ? 'contains' : 'notContains', t] : op === 'equal' && z ? ['begins', t] : op === 'equal' && a ? ['ends', t] : [op, v] }
const serialDate = n => { const d = new Date(Date.UTC(1899, 11, 30) + Math.round(+n * 864e5)); return d.toISOString().slice(0, 10) }
/** The Custom filter dialog. `start` picks the first condition's word, as Excel's Between… or Greater than… do. */
async function ruleDialog(col, r, start) {
  const kind = r.kind, now = r.rule?.kind === 'custom' ? r.rule : null, list = el('datalist', { id: 'fvals' }); r.v.slice(0, 500).forEach(([t]) => t && list.append(el('option', { value: t })))
  const shown = v => kind === 'date' && /^-?\d+(\.\d+)?$/.test(v) ? serialDate(v) : v
  const row = (p, n) => { const o = el('select', { ariaLabel: `Condition ${n}` }), v = el('input', { type: kind === 'date' ? 'date' : 'text', ariaLabel: `Value ${n}`, value: p ? shown(p[1]) : '' }); if (kind !== 'date') v.setAttribute('list', 'fvals'); if (n === 2) o.append(el('option', { value: '', textContent: '(none)' })); RULE_OPS[kind].forEach(([k, t]) => o.append(el('option', { value: k, textContent: t }))); o.value = p ? p[0] : n === 2 ? '' : 'equal'; return [o, v] }
  const p1 = now ? fromWild(now.a, kind) : start ? [start[0], ''] : null, p2 = now?.b ? fromWild(now.b, kind) : start?.[1] ? [start[1], ''] : null, [o1, v1] = row(p1, 1), [o2, v2] = row(p2, 2)
  const and = el('input', { type: 'radio', name: 'andor', checked: now ? now.and : true }), or = el('input', { type: 'radio', name: 'andor', checked: now ? !now.and : false })
  const body = [el('p', { textContent: 'Show rows where the value:' }), el('div', { className: 'two' }, o1, v1), el('div', { className: 'inl' }, el('label', { className: 'tick' }, and, 'And'), el('label', { className: 'tick' }, or, 'Or')), el('div', { className: 'two' }, o2, v2), list, ...(kind === 'text' ? [el('p', { className: 'howto', textContent: 'Use ? for any one letter and * for any run of letters.' })] : [])]
  const ready = () => { (p1 && !start ? v1 : v1).focus() }
  for (;;) {
    if (await dialog(`Custom filter: ${KIND_WORD[kind].toLowerCase()}`, body, [['OK', 'ok'], ['Cancel', '']], ready) !== 'ok') return
    if (!v1.value.trim() && o1.value !== 'equal' && o1.value !== 'notEqual') { say('Type a value to compare with.', true); continue }
    const a = toWild([o1.value, v1.value]), b = o2.value ? toWild([o2.value, v2.value]) : null
    try { return await act('cond', { col, rule: { kind: 'custom', and: and.checked, a, b } }) } catch { return }
  }
}
async function topDialog(col, r) {
  const t = r.rule?.kind === 'top' ? r.rule : { top: true, n: 10, percent: false }
  const v = await form('Top 10', [{ k: 'top', label: 'Show the', options: [['1', 'Top'], ['0', 'Bottom']], value: t.top ? '1' : '0' }, { k: 'n', label: 'How many', type: 'number', value: t.n, min: 1, max: 500 }, { k: 'p', label: 'Counted in', options: [['0', 'Items'], ['1', 'Percent']], value: t.percent ? '1' : '0' }], 'OK'); if (!v) return
  try { await act('cond', { col, rule: { kind: 'top', top: v.top === '1', n: +v.n, percent: v.p === '1' } }) } catch { }
}
async function colourDialog(col, r) {
  const sw = (c, font) => { const b = el('button', { type: 'button', className: 'swatch' + (font ? ' ink' : ''), title: c == null ? (font ? 'Automatic text colour' : 'No fill') : '#' + c.toString(16).padStart(6, '0'), ariaLabel: c == null ? (font ? 'Automatic text colour' : 'No fill') : (font ? 'Text colour ' : 'Fill ') + (0 ? '' : '#' + c.toString(16).padStart(6, '0')) }); b.style.setProperty('--c', c == null ? (font ? '#000' : '#fff') : '#' + c.toString(16).padStart(6, '0')); b.textContent = font ? 'A' : ''; b.onclick = () => { b.closest('dialog').close(); act('cond', { col, rule: { kind: 'colour', font, color: c } }).catch(() => 0) }; return b }
  const body = [...(r.fills.length ? [el('p', { textContent: 'Fill' }), el('div', { className: 'swatches' }, ...r.fills.map(c => sw(c, false)))] : []), ...(r.inks.length ? [el('p', { textContent: 'Text colour' }), el('div', { className: 'swatches' }, ...r.inks.map(c => sw(c, true)))] : [])]
  await dialog('Filter by colour', body, [['Cancel', '']])
}
/** The part of the filter drop-down for conditions. */
function ruleItems(col, r) {
  const k = r.kind, w = KIND_WORD[k], rule = r.rule?.kind, mark = { on: !!r.rule }
  const its = [[`${w} filters…`, () => ruleDialog(col, r), 0, mark]]
  if (k === 'text') its.push(['Begins with…', () => ruleDialog(col, { ...r, rule: null }, ['begins'])], ['Contains…', () => ruleDialog(col, { ...r, rule: null }, ['contains'])])
  else its.push([k === 'date' ? 'Between two dates…' : 'Between…', () => ruleDialog(col, { ...r, rule: null }, ['greaterThanOrEqual', 'lessThanOrEqual'])], ['Top 10…', () => topDialog(col, r), 0, { on: rule === 'top' }], ['Above average', () => act('cond', { col, rule: { kind: 'average', above: true } }), 0, { on: rule === 'average' && r.rule.above }], ['Below average', () => act('cond', { col, rule: { kind: 'average', above: false } }), 0, { on: rule === 'average' && !r.rule.above }])
  if (r.fills.length || r.inks.length) its.push(['Filter by colour…', () => colourDialog(col, r), 0, { on: rule === 'colour' }])
  return its
}
const clearFilters = () => S.sheet.filter ? act('unfilter_all') : say('There is no filter on this sheet.', true)
const reapplyFilter = () => S.sheet.filter ? act('refilter') : say('There is no filter on this sheet.', true)
