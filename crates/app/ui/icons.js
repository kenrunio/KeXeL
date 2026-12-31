'use strict'
// Ribbon icons, drawn here in the manner of current Office: thin grey outlines, white faces and one
// coloured part that says what the button does. They are our own drawings, not copies of Excel's.
const P = { b: '#1f6fc5', g: '#107c41', o: '#ca5010', r: '#d13438', y: '#ffc83d', k: '#424242', w: '#fff', l: '#dcebfa', s: '#5f5f5f', m: '#b3b3b3', v: '#7a4cc2' }
const svg = (n, d) => `<svg viewBox="0 0 24 24" width="${n}" height="${n}" aria-hidden="true">${d}</svg>`
const pa = (d, f = 'none', s = P.s, w = 1.2) => `<path d="${d}" fill="${f}" stroke="${s}" stroke-width="${w}" stroke-linejoin="round" stroke-linecap="round"/>`
const ln = (d, s = P.s, w = 1.3) => pa(d, 'none', s, w)
const tx = (t, x, y, s, f = P.k, e = '') => `<text x="${x}" y="${y}" font-size="${s}" fill="${f}" font-family="Segoe UI" text-anchor="middle" ${e}>${t}</text>`
const Rb = (x, y, w, h, f) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${f}"/>`
const dot = (x, y, r, f, s = 'none', w = 1.2) => `<circle cx="${x}" cy="${y}" r="${r}" fill="${f}" stroke="${s}" stroke-width="${w}"/>`
const lines_ = ln('M9 4v16M15 4v16M3 9.3h18M3 14.7h18', P.m, 1), frame_ = pa('M3 4h18v16H3z', 'none')
const table_ = pa('M3 4h18v16H3z', P.w) + lines_ + frame_, sheet_ = pa('M6 2.5h12v19H6z', P.w)
const plus_ = (x, y, c = P.g) => dot(x, y, 4, P.w, c) + ln(`M${x} ${y - 2.2}v4.4M${x - 2.2} ${y}h4.4`, c, 1.5)
const cross_ = (x, y) => dot(x, y, 4, P.w, P.r) + ln(`M${x - 1.7} ${y - 1.7}l3.4 3.4M${x + 1.7} ${y - 1.7}l-3.4 3.4`, P.r, 1.5)
const bubble_ = pa('M3 4.5h18v11.5H11l-5 4.5v-4.5H3z', P.w), funnel_ = pa('M3 4.5h15l-5.5 6.5v6l-4 2.5v-8.5z', P.w)
const axis_ = ln('M3 3v18h18', P.s, 1.1), IC = { b: '#4472c4', o: '#ed7d31', g: '#a5a5a5', y: '#ffc000', n: '#70ad47' }
const I = {
  paste: pa('M5 4.5h12v16H5z', '#f2f2f2') + pa('M8.5 3h5v3h-5z', P.b, P.b, 1) + pa('M10.5 9.5h9v11.5h-9z', P.w) + ln('M12.5 13h5M12.5 15.5h5M12.5 18h3', '#9a9a9a', 1),
  cut: ln('M8.5 3.5l6.5 11M15.5 3.5l-6.5 11', P.s, 1.4) + dot(7.5, 17.5, 2.8, 'none', P.b, 1.5) + dot(16.5, 17.5, 2.8, 'none', P.b, 1.5),
  copy: pa('M5 3h7.5l2.5 2.5V16H5z', P.w) + pa('M9 8h7.5l2.5 2.5V21H9z', P.w) + ln('M11.5 13.5h5M11.5 16h5M11.5 18.5h3', '#9a9a9a', 1),
  brush: ln('M20 3.5l-6 6', P.s, 2.2) + pa('M12.5 7.5l4 4-5 5-4-4z', P.y, '#a87000', 1.1) + pa('M7.5 12.5l4 4-4 4.5-4.5-4.5z', '#ffe6a0', '#a87000', 1.1),
  sum: ln('M17.5 6.5V4.5h-11l6 7.5-6 7.5h11v-2', P.k, 1.6), fx: tx('fx', 12, 17, 14, P.k, 'font-style="italic"'),
  sort: tx('A', 7, 10.5, 9, P.b, 'font-weight="600"') + tx('Z', 7, 21, 9, P.k, 'font-weight="600"') + ln('M17 4v15M13.5 15.5L17 19l3.5-3.5', P.k, 1.4),
  sortd: tx('Z', 7, 10.5, 9, P.k, 'font-weight="600"') + tx('A', 7, 21, 9, P.b, 'font-weight="600"') + ln('M17 4v15M13.5 15.5L17 19l3.5-3.5', P.k, 1.4),
  sorts: pa('M3.5 3.5h17v17h-17z', P.w) + ln('M12 3.5v17', P.m, 1) + tx('A', 7.8, 11, 7.5, P.b) + tx('Z', 7.8, 18.5, 7.5, P.k) + ln('M16.2 6v11M14 14.8l2.2 2.2 2.2-2.2', P.b, 1.2),
  filter: pa('M3.5 4.5h17l-6.5 7.5v6.5l-4 2v-8.5z', P.l), find: dot(10, 10, 6, P.w, P.s, 1.4) + ln('M14.5 14.5l6 6', P.s, 2.4),
  erase: pa('M3.5 15.5l9-9.5 7.5 7-7.5 8h-5z', '#f7c6d8', '#b8396f', 1.1) + ln('M8 11l6.5 6', '#b8396f', 1.1) + ln('M13.5 21h7', P.s, 1.1),
  ins: pa('M3 4h18v16H3z', P.w) + Rb(3, 9.3, 18, 5.4, P.l) + lines_ + frame_ + plus_(18.5, 18.5),
  del: pa('M3 4h18v16H3z', P.w) + Rb(3, 9.3, 18, 5.4, '#fde0e0') + lines_ + frame_ + cross_(18.5, 18.5),
  size: pa('M3 6h18v14H3z', P.w) + ln('M9 6v14M15 6v14M3 10.7h18M3 15.3h18', P.m, 1) + pa('M3 6h18v14H3z') + ln('M4 2.5h16M4 2.5l2-1.5M4 2.5l2 1.5M20 2.5l-2-1.5M20 2.5l-2 1.5', P.b, 1.2),
  cond: pa('M3 4h18v16H3z', P.w) + Rb(3, 4, 6, 5.3, '#f4a7a7') + Rb(9, 9.3, 6, 5.4, '#ffe08a') + Rb(15, 14.7, 6, 5.3, '#a9d18e') + lines_ + frame_,
  fill: pa('M4 4h16v16H4z', P.w) + ln('M12 7v9M8.5 12.5L12 16l3.5-3.5', P.b, 1.6),
  link: ln('M10 14l4-4M9 9l2-2a4 4 0 016 6l-2 2M15 15l-2 2a4 4 0 01-6-6l2-2', P.s, 1.6),
  note: pa('M4 4h16v10l-6 6H4z', '#fff4c2', '#a88400', 1.1) + pa('M14 20v-6h6', '#ffe58a', '#a88400', 1.1),
  names: pa('M3 7.5h11.5l5.5 4.5-5.5 4.5H3z', P.w) + dot(7, 12, 1.5, P.b),
  calc: pa('M5.5 2.5h13v19h-13z', P.w) + pa('M8 5h8v3.5H8z', P.l, P.b, 1) + ln('M8.5 12h.5M12 12h.5M15.5 12h.5M8.5 15.5h.5M12 15.5h.5M15.5 15.5h.5M8.5 19h.5M12 19h.5M15.5 19h.5', P.s, 1.8),
  freeze: pa('M3 4h18v16H3z', P.w) + Rb(3, 4, 18, 5.3, P.l) + Rb(3, 9.3, 6, 10.7, P.l) + lines_ + frame_ + ln('M3 9.3h18M9 4v16', P.b, 1.3),
  formulas: sheet_ + tx('fx', 12, 15.5, 8, P.b, 'font-style="italic"'),
  split: pa('M3 4h18v16H3z', P.w) + ln('M12 4v16M3 12h18', P.b, 1.3),
  dup: pa('M3 4h13v4H3zM3 10h13v4H3z', P.w) + pa('M3 16h13v4H3z', '#fde0e0', P.r, 1.1) + cross_(19, 18),
  lock: pa('M7.5 11V8a4.5 4.5 0 0 1 9 0v3', 'none', P.s, 1.6) + pa('M5 11h14v10H5z', P.y, '#b8860b') + pa('M12 14.5v3', 'none', P.k, 1.6),
  unlock: pa('M7.5 11V8a4.5 4.5 0 0 1 8.6-1.8', 'none', P.s, 1.6) + pa('M5 11h14v10H5z', P.w) + pa('M12 14.5v3', 'none', P.k, 1.6),
  table: pa('M3 4h18v16H3z', P.w) + `<rect x="3.6" y="4.6" width="16.8" height="4" fill="${P.b}"/><rect x="3.6" y="13" width="16.8" height="3.4" fill="${P.l}"/>` + ln('M9 4v16M15 4v16', P.s, 1) + pa('M3 4h18v16H3z'),
  panes: pa('M3 4h18v16H3z', P.w) + ln('M3 11.5h18M10.5 4v16', P.b, 2) + pa('M3 4h18v16H3z'),
  bands: pa('M3 4h18v16H3z', P.w) + `<rect x="3.6" y="4.6" width="16.8" height="3.6" fill="${P.b}"/><rect x="3.6" y="11.2" width="16.8" height="3" fill="${P.l}"/><rect x="3.6" y="16.8" width="16.8" height="2.6" fill="${P.l}"/>` + pa('M3 4h18v16H3z'),
  web: `<circle cx="12" cy="12" r="8.5" fill="#e8f1fb" stroke="${P.b}" stroke-width="1.2"/>` + pa('M3.5 12h17M12 3.5c-3 3-3 14 0 17M12 3.5c3 3 3 14 0 17M5.5 7.5h13M5.5 16.5h13', 'none', P.b, 1),
  text: sheet_ + tx('a,b', 12, 12, 6.5, P.k) + ln('M9.5 16.5h5M12.5 14.5l2 2-2 2', P.b, 1.2),
  print: pa('M7 3.5h10v5H7z', P.w) + pa('M3.5 8.5h17v8h-17z', '#ececec') + pa('M7 13.5h10v7H7z', P.w) + dot(17.3, 11, .9, P.g, 'none') + ln('M9 16.5h6M9 18.5h4', P.m, 1),
  ai: pa('M12 2.5l2.2 6.3 6.3 2.2-6.3 2.2L12 19.5l-2.2-6.3L3.5 11l6.3-2.2z', '#d9cdf5', P.v, 1.1) + pa('M19 16l.8 2.2 2.2.8-2.2.8-.8 2.2-.8-2.2-2.2-.8 2.2-.8z', P.y, '#a87000', .9),
  refresh: ln('M19 8a8 8 0 10.8 6M19.5 3v5.5H14', P.g, 1.7),
  stop: pa('M8 3h8l5 5v8l-5 5H8l-5-5V8z', P.r, '#a4262c', 1) + ln('M9 9l6 6M15 9l-6 6', P.w, 1.8),
  ask: bubble_ + tx('?', 12, 13.5, 9.5, P.v, 'font-weight="700"'),
  save: pa('M4 4h13.5L20 6.5V20H4z', P.b, '#15579b', 1.1) + pa('M7.5 4h8v5h-8z', P.w, '#15579b', 1) + pa('M7 13h10v7H7z', P.w, '#15579b', 1),
  undo: ln('M5 9h9.5a5 5 0 010 10H10M9 4.5L4.5 9 9 13.5', P.s, 1.6), redo: ln('M19 9H9.5a5 5 0 000 10H14M15 4.5L19.5 9 15 13.5', P.s, 1.6),
  border: '<path d="M4 4h16v16H4zM4 12h16M12 4v16" fill="none" stroke="#9a9a9a" stroke-width="1" stroke-dasharray="1.6 1.4"/>' + ln('M4 20h16', P.k, 2),
  bucket: pa('M5 11.5l6.5-6.5 7 7-6.5 6.5z', P.w) + ln('M8.5 3l3 3', P.s, 1.2) + pa('M19.5 14c1.3 1.8 1.3 3.5 0 3.5s-1.3-1.7 0-3.5z', P.b, P.b, 1),
  merge: pa('M3 4h18v16H3z', P.w) + Rb(3, 9.3, 18, 5.4, P.l) + ln('M9 4v5.3M15 4v5.3M9 14.7V20M15 14.7V20M3 9.3h18M3 14.7h18', P.m, 1) + frame_ + ln('M6.5 12h11M6.5 12l2-2M6.5 12l2 2M17.5 12l-2-2M17.5 12l-2 2', P.b, 1.2),
  spell: ln('M3.5 12l3.5-8.5L10.5 12M4.8 9h4.4M13 4.5h3a2 2 0 010 4h-3zM13 8.5h3.5a1.75 1.75 0 010 3.5H13z', P.k, 1.3) + ln('M8 17.5l3 3 6.5-6.5', P.b, 1.8),
  angle: ln('M5 19L16 8', P.k, 1.6) + ln('M11.5 6.5h6v6', P.b, 1.4),
  wrap: ln('M3.5 6h17M3.5 18h6', P.k, 1.4) + ln('M3.5 12h13.5a3 3 0 010 6h-3.5M15.5 15.5L13 18l2.5 2.5', P.b, 1.4),
  left: ln('M4 5h16M4 9.5h10M4 14h16M4 18.5h10', P.k, 1.4), centre: ln('M4 5h16M7 9.5h10M4 14h16M7 18.5h10', P.k, 1.4), right: ln('M4 5h16M10 9.5h10M4 14h16M10 18.5h10', P.k, 1.4),
  top: ln('M4 4h16', P.b, 1.6) + ln('M7 8h10M7 11.5h10', P.k, 1.4), middle: ln('M3.5 12h2.5M18 12h2.5', P.b, 1.6) + ln('M8 10h8M8 14h8', P.k, 1.4), bottom: ln('M4 20h16', P.b, 1.6) + ln('M7 12.5h10M7 16h10', P.k, 1.4),
  in: ln('M11 5h9M11 10h9M11 15h9M4 20h16', P.k, 1.3) + pa('M4 7l4 3-4 3z', P.b, P.b, 1), out: ln('M11 5h9M11 10h9M11 15h9M4 20h16', P.k, 1.3) + pa('M8 7l-4 3 4 3z', P.b, P.b, 1),
  more: tx('.0', 7, 11, 9) + tx('.00', 9, 21, 9) + ln('M21 8h-7M16 5.5L13.5 8l2.5 2.5', P.b, 1.3), fewer: tx('.00', 9, 11, 9) + tx('.0', 7, 21, 9) + ln('M14 17h7M18.5 14.5L21 17l-2.5 2.5', P.b, 1.3),
  ccol: Rb(5.5, 11, 3.5, 9, IC.b) + Rb(10.5, 6, 3.5, 14, IC.o) + Rb(15.5, 9, 3.5, 11, IC.g) + axis_, cline: axis_ + ln('M5 16l4.5-6 4 3 6.5-8', IC.b, 1.7) + ln('M5 19l4.5-3 4 1 6.5-5', IC.o, 1.7),
  cpie: pa('M12 12V3a9 9 0 11-8.5 12z', IC.b, P.w, 1) + pa('M12 12V3a9 9 0 00-8.5 12z', IC.o, P.w, 1), cbar: Rb(4, 5, 12, 3.5, IC.b) + Rb(4, 10.25, 16, 3.5, IC.o) + Rb(4, 15.5, 8, 3.5, IC.g) + axis_,
  carea: pa('M3.5 20.5v-7l5-5 5 4 7-7v15z', IC.b, 'none') + pa('M3.5 20.5v-3l5-3 5 2 7-4v8z', IC.o, 'none') + axis_,
  cscat: axis_ + [[7, 15], [10, 10], [13, 13], [16, 7], [18, 11], [9, 17.5]].map(([x, y]) => dot(x, y, 1.6, IC.b)).join(''),
  cmore: dot(12, 12, 6.5, 'none', IC.b, 4) + ln('M12 5.5a6.5 6.5 0 016.5 6.5', IC.o, 4), call: Rb(3, 3, 8, 8, IC.b) + Rb(13, 3, 8, 8, IC.o) + Rb(3, 13, 8, 8, IC.n) + Rb(13, 13, 8, 8, IC.y),
  cfin: Rb(4.5, 12, 3.5, 8, IC.b) + Rb(9, 7, 3.5, 5, IC.n) + Rb(13.5, 7, 3.5, 7, IC.o) + Rb(18, 14, 3, 6, IC.b) + axis_, cstat: pa('M3.5 20.5c5 0 5-15 8.5-15s4 15 9 15z', P.l, IC.b, 1.1) + axis_,
  spl: ln('M2 15l5-6 4 4 5-8 6 6', IC.b, 1.7), spc: Rb(3, 12, 3, 8, IC.b) + Rb(8, 7, 3, 13, IC.b) + Rb(13, 10, 3, 10, IC.b) + Rb(18, 4, 3, 16, IC.b),
  spw: Rb(3, 5, 3, 6, IC.b) + Rb(8, 13, 3, 6, P.r) + Rb(13, 5, 3, 6, IC.b) + Rb(18, 5, 3, 6, IC.b),
  gear: dot(12, 12, 6, 'none', P.s, 3.2).replace('/>', ' stroke-dasharray="3.6 2.7"/>') + dot(12, 12, 3.6, P.w, P.s, 1.3),
  pic: pa('M3 4h18v16H3z', P.w) + pa('M4 19l6-8 4 5 3-3 4 6z', IC.n, 'none') + dot(16.5, 8.5, 2, IC.y),
  turn: ln('M4 9V4h9M13 4l-3-2.5M13 4l-3 2.5M20 15v5h-9M11 20l3-2.5M11 20l3 2.5', P.b, 1.4),
  styles: pa('M3 4h18v16H3z', P.w) + Rb(3, 4, 18, 5.3, '#c6efce') + Rb(3, 9.3, 18, 5.4, '#ffc7ce') + Rb(3, 14.7, 18, 5.3, '#ffeb9c') + ln('M3 9.3h18M3 14.7h18M12 4v16', P.m, 1) + frame_,
  cmt: bubble_ + ln('M7 8.5h8M7 11.5h5', P.m, 1) + plus_(18.5, 16.5), cmtx: bubble_ + ln('M9.5 7.5l5 5M14.5 7.5l-5 5', P.r, 1.5),
  cprev: bubble_ + ln('M13.5 7l-3 3 3 3', P.b, 1.5), cnext: bubble_ + ln('M10.5 7l3 3-3 3', P.b, 1.5),
  cpane: pa('M3 3h18v18H3z', P.w) + ln('M14 3v18', P.s, 1.2) + pa('M15.5 6h4v3h-2l-1 1v-1h-1z', P.l, P.b, 1),
  clearf: funnel_ + cross_(18, 17.5), reapply: funnel_ + ln('M21 15.5a3.5 3.5 0 11-1.6-3M21 10.5v2.5h-2.5', P.g, 1.4),
  margins: sheet_ + ln('M6 6h12M6 18h12M9 2.5v19M15 2.5v19', P.b, 1),
  turn2: pa('M3 7.5h11v13.5H3z', P.w) + pa('M10 3h11v8', 'none') + ln('M15.5 14.5a5 5 0 005-5M18.5 10.5l2-1.5 1.5 2', P.b, 1.3),
  paper: sheet_ + ln('M9 7h6M9 10h6M9 13h4', P.m, 1) + ln('M2.5 21l3-3M2.5 21h3M2.5 21v-3', P.b, 1.3),
  area: sheet_ + '<path d="M8.5 6h7v8h-7z" fill="#dcebfa" stroke="#1f6fc5" stroke-width="1.1" stroke-dasharray="1.6 1.2"/>',
  breaks: pa('M5 2.5h14v8H5zM5 13.5h14v8H5z', P.w) + '<path d="M2 12h20" stroke="#1f6fc5" stroke-width="1.4" stroke-dasharray="2.2 1.6"/>',
  titles: sheet_ + pa('M6 2.5h12v4H6z', P.l, P.b, 1) + ln('M9 10h6M9 13h6M9 16h6', P.m, 1),
  rtl: sheet_ + ln('M14 8.5l-3.5 3.5 3.5 3.5', P.b, 1.6),
  group: ln('M5 4v16M5 4h3M5 20h3', P.b, 1.4) + ln('M11 6h9M11 10h9M11 14h9M11 18h9', P.m, 1.3) + pa('M2 9.5h6v5H2z', P.w, P.b, 1) + ln('M3.5 12h3', P.k, 1),
  ungroup: ln('M11 6h9M11 10h9M11 14h9M11 18h9', P.m, 1.3) + ln('M3 8l5 8M8 8l-5 8', P.r, 1.5),
  plus: pa('M4 4h16v16H4z', P.w) + ln('M8 12h8M12 8v8', P.k, 1.5), minus: pa('M4 4h16v16H4z', P.w) + ln('M8 12h8', P.k, 1.5),
  new: pa('M5.5 2.5H14l4.5 4.5v14.5h-13z', P.w) + pa('M14 2.5V7h4.5'),
  open: pa('M3 5.5h6l2 2h8.5v3H3z', '#ffd36b', '#a87000', 1.1) + pa('M3 19.5l2.5-9h16l-2.5 9z', '#ffe7a3', '#a87000', 1.1),
  mail: pa('M3 6h18v13H3z', P.w) + ln('M3 6l9 7.5L21 6', P.s, 1.2)
}
I.drop = pa('M3 6.5h18v11H3z', P.w) + pa('M14.5 6.5v11', 'none') + pa('M16.3 11l1.7 2 1.7-2z', P.b, P.b, 1) + ln('M6 12h5.5', P.m, 1.2)
I.tick = pa('M5 5h14v14H5z', P.b, '#15579b', 1.1) + ln('M8.3 12.2l2.6 2.6 5-5.6', P.w, 1.8)
I.saveas = I.save + pa('M13 21l1-4 6-6 3 3-6 6z', P.y, '#a87000', 1)
