'use strict'
// Tables copied in other programs. Word and web pages put the table on the clipboard as HTML; text files and
// PDFs give only lines of text, so the columns are worked out from how the lines are set out.
const asTsv = rows => rows.map(r => r.map(x => /[\t\n"]/.test(x) ? '"' + x.replace(/"/g, '""') + '"' : x).join('\t')).join('\r\n')
function tableFromHtml(html) {
  // Excel and Google Sheets also send tab-separated text that is already right, with numbers as typed.
  if (!html || !/<table[\s>]/i.test(html) || /schemas-microsoft-com:office:excel|google-sheets-html-origin/i.test(html)) return null
  const doc = new DOMParser().parseFromString(html, 'text/html'), rows = [], SKIP = /^(STYLE|SCRIPT|HEAD|TITLE|META|LINK)$/
  const txt = n => { let o = ''; const go = k => { for (const c of k.childNodes) { if (c.nodeType === 3) o += c.nodeValue.replace(/\s+/g, ' '); else if (c.nodeType === 1 && !SKIP.test(c.tagName)) { if (c.tagName === 'BR') { o += '\n'; continue } const blk = /^(P|DIV|LI|H[1-6]|TR|TABLE)$/.test(c.tagName); if (blk && o && !o.endsWith('\n')) o += '\n'; go(c); if (blk && !o.endsWith('\n')) o += '\n' } } }; go(n); return o.split('\n').map(l => l.replace(/\u00a0/g, ' ').trim()).filter(l => l).join('\n') }
  // A cell that spans several rows or columns keeps its text in its first cell; the others stay empty, so the columns still line up.
  const table = t => { const out = [], held = []; for (const tr of t.rows) { const row = []; let c = 0; for (const td of tr.cells) { while (held[c] > 0) { held[c]--; row[c++] = '' } const cs = Math.min(td.colSpan || 1, 500), rs = Math.min(td.rowSpan || 1, 5000); row[c] = txt(td); for (let i = 0; i < cs; i++) { if (i) row[c + i] = ''; held[c + i] = rs - 1 } c += cs } for (; c < held.length; c++) if (held[c] > 0) { held[c]--; row[c] = '' } out.push(Array.from(row, x => x ?? '')) } return out }
  const walk = n => { for (const c of n.children) { if (c.tagName === 'TABLE') rows.push(...table(c)); else if (c.querySelector('table')) walk(c); else if (!SKIP.test(c.tagName)) { const t = txt(c); if (t) for (const l of t.split('\n')) rows.push([l]) } } }
  walk(doc.body); return rows.some(r => r.length > 1) ? rows : null
}
const NUMBERISH = /^(?:[(+\-−–]?[$€£₪¥]?\d[\d,.]*%?\)?[A-Za-z%]{0,3}|[-–—]|n\/a|N\/A)$/
function tableFromText(text) {
  if (!text || text.includes('\t')) return null; const L = text.replace(/\r/g, '').split('\n').map(l => l.replace(/\u00a0/g, ' ').trimEnd()); while (L.length && !L.at(-1).trim()) L.pop(); const full = L.filter(l => l.trim()); if (full.length < 2) return null
  const mode = v => { const m = new Map(); for (const x of v) m.set(x, (m.get(x) || 0) + 1); return [...m].sort((a, b) => b[1] - a[1] || b[0] - a[0])[0] }
  // Lines ruled with | marks, as in plain-text and Markdown tables.
  if (full.filter(l => /\|/.test(l)).length >= full.length * .8) { const rows = L.filter(l => l.trim() && !/^[\s+\-=|:]+$/.test(l)).map(l => l.trim().replace(/^\|/, '').replace(/\|$/, '').split('|').map(x => x.trim())); if (rows.length && rows.some(r => r.length > 1)) return rows }
  // Columns lined up with spaces, as in a text file: a column of spaces at least two wide that runs down every line.
  { const w = Math.max(...full.map(l => l.length)), gap = []; for (let i = 0; i < w; i++) gap[i] = full.every(l => i >= l.length || l[i] === ' '); const cuts = []; let i = 0; while (i < w) { if (!gap[i]) { i++; continue } let j = i; while (j < w && gap[j]) j++; if (j - i >= 2 && i > 0 && j < w) cuts.push([i, j]); i = j }
    if (cuts.length && full.length >= 3) return L.map(l => { const o = []; let a = 0; for (const [p, q] of cuts) { o.push(l.slice(a, p).trim()); a = q } o.push(l.slice(a).trim()); return o }) }
  // Columns set apart by two or more spaces, though not lined up.
  { const n = full.map(l => l.trim().split(/ {2,}/).length), [k, hits] = mode(n); if (k >= 2 && hits >= full.length * .6) return L.map(l => l.trim() ? l.trim().split(/ {2,}/) : ['']) }
  // Lines copied from a PDF: a name, then figures with one space between. The figures at the end of each line become columns.
  { const T = full.map(l => l.trim().split(/ +/)), tail = T.map(t => { let k = 0; while (k < t.length - 1 && NUMBERISH.test(t[t.length - 1 - k])) k++; return k === t.length - 1 && NUMBERISH.test(t[0]) ? t.length : k }), some = tail.filter(k => k > 0), [k, hits] = some.length ? mode(some) : [0, 0]
    if ((k >= 2 && hits >= 2 && some.length >= full.length * .6) || (k >= 1 && full.length >= 4 && some.length >= full.length * .8)) { const most = Math.max(...some)
      return L.map(l => { const t = l.trim().split(/ +/); if (!l.trim()) return ['']; let n = 0; while (n < t.length - 1 && NUMBERISH.test(t[t.length - 1 - n])) n++; if (n === t.length - 1 && NUMBERISH.test(t[0])) n = t.length
        // A line of headings has no figures: if it has a word for each column, each word heads one.
        if (!n) return t.length === most + 1 ? t : t.length === most ? ['', ...t] : [t.join(' ')]
        const name = t.slice(0, t.length - n).join(' '), nums = t.slice(t.length - n); return [name, ...Array(Math.max(0, most - nums.length)).fill(''), ...nums].slice(n === t.length && n > most ? 1 : 0) }) } }
  return null
}
// The clipboard's table as tab-separated text, or the text as it came when no table is seen in it.
function tabled(html, text) { let rows = null; try { rows = tableFromHtml(html) } catch { } rows ||= tableFromText(text); return rows ? asTsv(rows) : text }
async function clipHtml() { try { for (const it of await navigator.clipboard.read()) if (it.types.includes('text/html')) return await (await it.getType('text/html')).text() } catch { } return '' }
if (typeof module !== 'undefined') module.exports = { tableFromText, asTsv }
