'use strict'
// Page setup: the Page Layout tab's commands and the Page setup window, as in Excel 2007, without themes.
const CM = () => homePaper() !== 1, UNIT = () => CM() ? 'cm' : 'in', toUnit = v => +(CM() ? v * 2.54 : v).toFixed(2), fromUnit = v => CM() ? v / 2.54 : v
const MARGINS = [['Normal', [0.7, 0.7, 0.75, 0.75, 0.3, 0.3]], ['Wide', [1, 1, 1, 1, 0.5, 0.5]], ['Narrow', [0.25, 0.25, 0.75, 0.75, 0.3, 0.3]]]
const page = () => S.sheet.page, setPage = set => act('page', { set })
// Excel's header and footer codes, shown as words in brackets so they can be read and typed.
const TAGS = [['&P', '&[Page]'], ['&N', '&[Pages]'], ['&D', '&[Date]'], ['&T', '&[Time]'], ['&F', '&[File]'], ['&A', '&[Sheet]'], ['&Z', '&[Path]']]
const hfShown = c => { let t = ''; for (let i = 0; i < c.length; i++) { if (c[i] !== '&') { t += c[i]; continue } const two = c.slice(i, i + 2), k = TAGS.find(x => x[0] === two); if (k) { t += k[1]; i++ } else if (two === '&&') { t += '&'; i++ } else t += '&' } return t }
const coded = t => { let o = ''; for (let i = 0; i < t.length; i++) { const k = TAGS.find(x => t.startsWith(x[1], i)); if (k) { o += k[0]; i += k[1].length - 1 } else o += t[i] === '&' ? '&&' : t[i] } return o }
const parts = c => { const o = { L: '', C: '', R: '' }; let at = 'C', i = 0; while (i < c.length) { if (c[i] === '&' && 'LCR'.includes(c[i + 1]) && c[i + 1]) { at = c[i + 1]; i += 2; continue } if (c[i] === '&' && c[i + 1]) { o[at] += c.slice(i, i + 2); i += 2; continue } o[at] += c[i++] } return o }
const joined = o => ['L', 'C', 'R'].filter(k => o[k]).map(k => '&' + k + o[k]).join('')
const PRESETS = () => [['', '(none)'], ['&CPage &P', 'Page 1'], ['&CPage &P of &N', 'Page 1 of ?'], ['&C&A', 'Sheet name'], ['&C&F', 'File name'], ['&L&A&RPage &P', 'Sheet name, page'], ['&L&F&RPage &P of &N', 'File name, page 1 of ?'], ['&LConfidential&C&D&RPage &P', 'Confidential, date, page']]
const pageWord = p => p.fit ? `Fit to ${p.fit[0] || 'automatic'} × ${p.fit[1] || 'automatic'} pages` : `${p.scale}%`
const ROWS_REF = q => Prefs.rc ? `R${q[0] + 1}:R${q[1] + 1}` : `$${q[0] + 1}:$${q[1] + 1}`, COLS_REF = q => Prefs.rc ? `C${q[0] + 1}:C${q[1] + 1}` : `$${colName(q[0])}:$${colName(q[1])}`
function readSpan(t, rows) { t = t.trim().replace(/\$/g, ''); if (!t) return null; if (Prefs.rc) { const m = rows ? /^R(\d+)(?::R(\d+))?$/i.exec(t) : /^C(\d+)(?::C(\d+))?$/i.exec(t); if (!m) throw 0; return [m[1] - 1, (m[2] || m[1]) - 1] } const m = rows ? /^(\d+)(?::(\d+))?$/.exec(t) : /^([A-Za-z]{1,3})(?::([A-Za-z]{1,3}))?$/.exec(t); if (!m) throw 0; const a = rows ? m[1] - 1 : colNum(m[1]), b = rows ? (m[2] || m[1]) - 1 : colNum(m[2] || m[1]); if (a < 0 || b < 0) throw 0; return [Math.min(a, b), Math.max(a, b)] }

/** The Page setup window. Resolves to true if anything was changed. */
async function pageDialog(at = 'Page') {
  const p = JSON.parse(JSON.stringify(page())), hp = parts(p.header), fp = parts(p.footer), u = UNIT()
  const L = (label, input, hint) => el('label', { className: 'prow' }, el('span', { textContent: label }), input, ...(hint ? [el('small', { textContent: hint })] : []))
  const num = (v, min, max, step = 1) => el('input', { type: 'number', value: v, min, max, step })
  const sel = (opts, v) => { const s = el('select'); for (const [k, t] of opts) s.append(el('option', { value: k, textContent: t })); s.value = v; return s }
  const tick = (label, on) => { const i = el('input', { type: 'checkbox', checked: !!on }); return [i, el('label', { className: 'tick' }, i, label)] }
  const I = {
    wide: sel([['0', 'Portrait'], ['1', 'Landscape']], p.wide ? '1' : '0'), how: sel([['scale', 'Adjust to'], ['fit', 'Fit to']], p.fit ? 'fit' : 'scale'), scale: num(p.scale, 10, 400), fw: num(p.fit ? p.fit[0] || '' : 1, 0, 999), fh: num(p.fit ? p.fit[1] || '' : '', 0, 999),
    paper: sel(Object.entries(PAPERS).map(([n, v]) => [n, v[0]]), String(p.paper || homePaper())), first: el('input', { type: 'text', value: p.first || 'Automatic', ariaLabel: 'First page number' }),
    m: p.margins.map(v => num(toUnit(v), 0, CM() ? 25 : 10, CM() ? .1 : .05)), ch: tick('Horizontally', p.centre_h), cv: tick('Vertically', p.centre_v),
    hd: sel([...PRESETS(), ['…', 'Custom']], PRESETS().some(x => x[0] === p.header) ? p.header : '…'), ft: sel([...PRESETS(), ['…', 'Custom']], PRESETS().some(x => x[0] === p.footer) ? p.footer : '…'),
    h3: ['L', 'C', 'R'].map(k => el('input', { type: 'text', value: hfShown(hp[k]), ariaLabel: 'Header ' + { L: 'left', C: 'centre', R: 'right' }[k] })), f3: ['L', 'C', 'R'].map(k => el('input', { type: 'text', value: hfShown(fp[k]), ariaLabel: 'Footer ' + { L: 'left', C: 'centre', R: 'right' }[k] })),
    area: el('input', { type: 'text', value: p.area ? nm(p.area) : '', placeholder: 'The whole sheet' }), rows: el('input', { type: 'text', value: p.rows ? ROWS_REF(p.rows) : '', placeholder: Prefs.rc ? 'For example R1:R2' : 'For example $1:$2' }), cols: el('input', { type: 'text', value: p.cols ? COLS_REF(p.cols) : '', placeholder: Prefs.rc ? 'For example C1' : 'For example $A:$A' }),
    grid: tick('Gridlines', p.grid), heads: tick('Row and column headings', p.heads), order: sel([['0', 'Down, then over'], ['1', 'Over, then down']], p.across ? '1' : '0'),
  }
  const syncHF = () => { for (const [s, v] of [[I.hd, I.h3], [I.ft, I.f3]]) if (s.value !== '…') { const x = parts(s.value); ['L', 'C', 'R'].forEach((k, i) => v[i].value = hfShown(x[k])) } }; I.hd.onchange = I.ft.onchange = syncHF
  const custom = (s, v) => v.forEach(i => i.oninput = () => s.value = '…'); custom(I.hd, I.h3); custom(I.ft, I.f3)
  const frozen = el('button', { type: 'button', textContent: 'Use the frozen rows and columns', className: 'link' }); frozen.onclick = () => { const [r, c] = S.sheet.freeze; I.rows.value = r ? ROWS_REF([0, r - 1]) : ''; I.cols.value = c ? COLS_REF([0, c - 1]) : '' }
  const three = v => el('div', { className: 'three' }, ...v)
  const PAGES = {
    Page: () => [L('Direction', I.wide), el('div', { className: 'prow' }, el('span', { textContent: 'Scaling' }), el('div', { className: 'inl' }, I.how, I.scale, el('span', { textContent: '% of full size, or' }), I.fw, el('span', { textContent: 'pages wide by' }), I.fh, el('span', { textContent: 'tall' })), el('small', { textContent: 'Leave a number of pages empty for as many as it takes.' })), L('Paper', I.paper), L('First page number', I.first)],
    Margins: () => [...['Left', 'Right', 'Top', 'Bottom', 'Header', 'Footer'].map((n, i) => L(`${n} (${u})`, I.m[i])), el('div', { className: 'prow' }, el('span', { textContent: 'Centre on the page' }), el('div', {}, I.ch[1], I.cv[1]))],
    'Header and footer': () => [L('Header', I.hd), el('div', { className: 'prow' }, el('span', { textContent: 'Left, centre, right' }), three(I.h3)), L('Footer', I.ft), el('div', { className: 'prow' }, el('span', { textContent: 'Left, centre, right' }), three(I.f3)), el('p', { className: 'howto', textContent: 'Type words, or these: &[Page], &[Pages], &[Date], &[Time], &[File], &[Sheet].' })],
    Sheet: () => [L('Print area', I.area), L('Rows to repeat at top', I.rows), L('Columns to repeat at left', I.cols), ...(S.sheet.freeze[0] || S.sheet.freeze[1] ? [frozen] : []), el('div', { className: 'prow' }, el('span', { textContent: 'Print' }), el('div', {}, I.grid[1], I.heads[1])), L('Page order', I.order)],
  }
  const tabs = el('div', { className: 'ptabs', role: 'tablist', ariaLabel: 'Page setup' }), body = el('div', { className: 'ppage', role: 'tabpanel' }), built = {}
  const go = n => { [...tabs.children].forEach(b => { b.ariaSelected = b.textContent === n; b.tabIndex = b.textContent === n ? 0 : -1 }); built[n] ??= PAGES[n](); body.replaceChildren(...built[n]); body.ariaLabel = n }
  for (const n of Object.keys(PAGES)) { const b = el('button', { type: 'button', role: 'tab', textContent: n }); b.onclick = () => go(n); tabs.append(b) } go(at)
  let set = null
  const r = await dialog('Page setup', el('div', { className: 'prefs' }, tabs, body), [['OK', 'ok'], ['Cancel', '']], d => { d.classList.add('wide'); const ok = d.querySelector('.main'); ok.addEventListener('click', e => {
    const err = d.querySelector('.err'); const no = t => { e.stopImmediatePropagation(); e.preventDefault(); err.textContent = t }
    const m = I.m.map((i, k) => +i.value === toUnit(p.margins[k]) ? p.margins[k] : fromUnit(+i.value)); if (m.some(v => !(v >= 0 && v <= 10))) return no('Each margin must be a number from 0 to ' + (CM() ? '25 cm.' : '10 inches.'))
    let area = null, rows = null, cols = null; try { area = I.area.value.trim() ? typedArea(I.area.value) : null; if (I.area.value.trim() && !area) throw 0 } catch { go('Sheet'); return no('The print area must be cells, for example ' + (Prefs.rc ? 'R1C1:R20C5.' : 'A1:E20.')) }
    try { rows = readSpan(I.rows.value, true) } catch { go('Sheet'); return no('Rows to repeat must be rows, for example ' + (Prefs.rc ? 'R1:R2.' : '$1:$2.')) } try { cols = readSpan(I.cols.value, false) } catch { go('Sheet'); return no('Columns to repeat must be columns, for example ' + (Prefs.rc ? 'C1.' : '$A:$A.')) }
    const sc = +I.scale.value; if (I.how.value === 'scale' && !(sc >= 10 && sc <= 400)) { go('Page'); return no('The scale must be from 10% to 400%.') }
    const fst = I.first.value.trim(), first = !fst || /^auto/i.test(fst) ? null : +fst; if (first !== null && !(Number.isInteger(first) && first >= 1)) { go('Page'); return no('The first page number must be a whole number, or Automatic.') }
    const hf3 = v => joined(Object.fromEntries(['L', 'C', 'R'].map((k, i) => [k, coded(v[i].value)])))
    set = { wide: I.wide.value === '1', paper: !p.paper && +I.paper.value === homePaper() ? 0 : +I.paper.value, margins: m, centre_h: I.ch[0].checked, centre_v: I.cv[0].checked, header: hf3(I.h3), footer: hf3(I.f3), area, rows, cols, grid: I.grid[0].checked, heads: I.heads[0].checked, across: I.order.value === '1', first, ...(I.how.value === 'fit' ? { fit: [+I.fw.value || 0, +I.fh.value || 0] } : { scale: sc, fit: null }) }
    if (set.fit && !set.fit[0] && !set.fit[1]) set.fit = [1, 0]
  }, { capture: true }) })
  if (r !== 'ok' || !set) return false; for (const k of Object.keys(set)) if (JSON.stringify(set[k]) === JSON.stringify(p[k])) delete set[k]; if (set.fit && 'scale' in set) delete set.scale; if (!Object.keys(set).length) return true; await setPage(set); return true
}
// ---------------------------------------------------------------- the ribbon's commands
const marginsMenu = b => drop(b, [...MARGINS.map(([n, m]) => [`${n}: top ${toUnit(m[2])}, bottom ${toUnit(m[3])}, left ${toUnit(m[0])}, right ${toUnit(m[1])} ${UNIT()}`, () => setPage({ margins: m }), 0, { on: JSON.stringify(page().margins) === JSON.stringify(m) }]), null, ['Custom margins…', () => pageDialog('Margins')]])
const turnMenu = b => drop(b, [['Portrait', () => setPage({ wide: false }), 0, { on: !page().wide }], ['Landscape', () => setPage({ wide: true }), 0, { on: page().wide }]])
const paperMenu = b => drop(b, [...Object.entries(PAPERS).map(([n, [name, w, h]]) => [`${name}: ${CM() ? `${(w / 10).toFixed(1)} × ${(h / 10).toFixed(1)} cm` : `${(w / IN).toFixed(1)} × ${(h / IN).toFixed(1)} in`}`, () => setPage({ paper: +n }), 0, { on: (page().paper || homePaper()) === +n }]), null, ['More paper sizes…', () => pageDialog('Page')]])
const areaMenu = b => drop(b, [['Set print area', () => setPage({ area: last() })], ['Clear print area', () => setPage({ area: null }), !page().area]])
function breakAt(on) { const [r, c] = G.a, p = page(), R = new Set(p.brows), C = new Set(p.bcols); if (on) { if (r > 0) R.add(r); if (c > 0) C.add(c); if (!r && !c) return say('A page break goes above and to the left of the selected cell. Select a cell below row 1 or right of column A.', true) } else { if (!R.has(r) && !C.has(c)) return say('There is no page break by the selected cell.', true); R.delete(r); C.delete(c) } setPage({ brows: [...R], bcols: [...C] }) }
const breaksMenu = b => drop(b, [['Insert page break', () => breakAt(true)], ['Remove page break', () => breakAt(false), !page().brows.includes(G.a[0]) && !page().bcols.includes(G.a[1])], ['Reset all page breaks', () => setPage({ brows: [], bcols: [] }), !page().brows.length && !page().bcols.length]])
const fitMenu = (b, i) => drop(b, [['Automatic', () => { const f = [...(page().fit || [0, 0])]; f[i] = 0; setPage(f[0] || f[1] ? { fit: f } : { fit: null, scale: 100 }) }, 0, { on: !page().fit?.[i] }], ...[1, 2, 3, 4, 5, 6, 7, 8, 9].map(n => [`${n} page${n > 1 ? 's' : ''}`, () => { const f = [...(page().fit || [0, 0])]; f[i] = n; setPage({ fit: f }) }, 0, { on: page().fit?.[i] === n }]), null, ['More pages…', () => pageDialog('Page')]])
async function scaleDialog() { const v = await form('Scale', [{ k: 's', label: 'Percent of full size, 10 to 400', value: page().fit ? 100 : page().scale, type: 'number' }], 'Set'); if (v) setPage({ scale: Math.round(+v.s) }) }
const rtlIcon = '<path d="M20 5H9M20 9.5H13M20 14H9M20 18.5H13" fill="none" stroke="#444" stroke-width="1.8"/><path d="M8 9l-4 3 4 3z" fill="#3b6ea5"/>'
