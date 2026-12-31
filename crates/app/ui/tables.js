'use strict'
// Tables (Insert, Table, or Ctrl+T): a block with a heading row that has a name, banded colours and filter buttons.
// Formulas call its columns by name, as in =SUM(Sales[Amount]), and follow the table as rows are added.
const TABLE_LOOKS = [['Blue', 'TableStyleMedium2', '#4472c4', '#d9e1f2'], ['Orange', 'TableStyleMedium3', '#ed7d31', '#fce4d6'], ['Grey', 'TableStyleMedium4', '#7b7b7b', '#ededed'], ['Gold', 'TableStyleMedium5', '#bf9000', '#fff2cc'], ['Light blue', 'TableStyleMedium6', '#5b9bd5', '#ddebf7'], ['Green', 'TableStyleMedium7', '#70ad47', '#e2efda'], ['Dark', 'TableStyleMedium1', '#404040', '#d9d9d9'], ['No colours', 'None', '#ffffff', '#ffffff']]
const tableAt = (r, c) => (S.sheet.tables || []).find(t => has(t.q, r, c))
const lookOf = style => { if (!style || /^none$/i.test(style)) return 'None'; const n = +(/(\d+)$/.exec(style)?.[1] || 2); return 'TableStyleMedium' + ((n - 1) % 7 + 1) }
async function tableDialog(style) {
  const t = tableAt(...G.a); if (t) return style ? act('table_set', { r: G.a[0], c: G.a[1], style }).then(fetchView) : tableEdit(t)
  let q = last(); if (q[0] === q[2] && q[1] === q[3]) q = await api('region', { s: S.sheet.id, r: q[0], c: q[1] })
  const v = await form('Create table', [{ k: 'q', label: 'Where is the data for your table?', value: nm(q) }, { k: 'head', label: 'My table has headers', type: 'checkbox', value: true }, { k: 'style', label: 'Colour', options: TABLE_LOOKS.map(l => [l[1], l[0]]), value: style || 'TableStyleMedium2' }], 'OK'); if (!v) return
  const area = typedArea(v.q.replace(/\$/g, '')); if (!area) return say('That is not a range of cells. Write it as, say, ' + nm([0, 0, 9, 3]) + '.', true)
  const r = await act('table_new', { q: area, head: v.head, style: v.style }); if (r) { const made = S.sheet.tables.find(t => has(t.q, area[0], area[1])); if (made) { pick(made.q, [made.q[0], made.q[1]]); say(`${made.name} is a table. Formulas can call its columns by name, as in =SUM(${made.name}[${made.cols.at(-1)}]).`) } fetchView() }
}
async function tableEdit(t) {
  const at = { r: t.q[0], c: t.q[1] }, off = el('button', { type: 'button', textContent: 'Convert to ordinary cells' }); let gone = false; off.onclick = () => { gone = true; off.closest('dialog').close('') }
  const v = await form('Table', [{ k: 'name', label: 'Name', value: t.name }, { k: 'style', label: 'Colour', options: TABLE_LOOKS.map(l => [l[1], l[0]]), value: lookOf(t.style) }, { k: 'stripes', label: 'Shade every other row', type: 'checkbox', value: t.stripes }], 'OK', [el('p', { textContent: `${nm(t.q)}, ${t.cols.length} columns. Type under the last row or beside the last column and the table grows to take it in.` }), off])
  if (gone) { const r = await act('table_off', at); if (r) say(`${t.name} is ordinary cells again. Formulas that called its columns by name now point at the cells.`); return fetchView() }
  if (v) { await act('table_set', { ...at, name: v.name, style: v.style, stripes: v.stripes }); fetchView() }
}
const tableMenu = b => drop(b, [...TABLE_LOOKS.map(([n, style, h, f]) => { const k = el('button', { className: 'look band', role: 'menuitem', ariaLabel: n }); k.append(el('span', { className: 'bh' }), el('span'), el('span', { className: 'bf' }), el('span')); k.style.setProperty('--h', h); k.style.setProperty('--f', f); k.title = n; k.onclick = () => { closeMenus(); tableDialog(style); ed.focus() }; return k }), null, ['Table settings…', () => tableDialog()]])
