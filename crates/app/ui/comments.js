'use strict'
// Comments with replies, as in Excel 365: the Comments pane, and the Review tab's commands.
const talkAt = (r, c) => S.sheet.talk?.find(t => t[0] === r && t[1] === c)
const me = () => Prefs.author || 'Me'
const nowIso = () => { const d = new Date(), p = n => String(n).padStart(2, '0'); return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}` }
const whenText = t => { const d = t && new Date(t.replace(/\.\d+$/, '')); return !d || isNaN(d) ? '' : d.toLocaleString(undefined, { day: 'numeric', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit' }) }
let talkKey = '', talkNew = null
/** Opens the Comments pane; with `fresh`, a box for a new comment on the selected cell is at the top. */
function talkPane(fresh) { const p = $('#tpane'); $('#pane').hidden = $('#cpane').hidden = true; p.hidden = false; talkNew = fresh && !talkAt(...G.a) ? [...G.a] : null; talkKey = ''; talkFresh(fresh ? [...G.a] : null); draw(); fetchView() }
function talkClose() { $('#tpane').hidden = true; talkNew = null; draw(); fetchView(); ed.focus() }
const say2 = e => say(String(e), true)
async function talkFresh(focus) {
  const p = $('#tpane'); if (p.hidden) return; talkKey = S.sheet.id + JSON.stringify(S.sheet.talk); const list = await api('comments', { s: S.sheet.id })
  const x = el('button', { className: 'x', ariaLabel: 'Close', textContent: '✕' }); x.onclick = talkClose
  const box = (label, send, hint) => { const t = el('textarea', { rows: 3, ariaLabel: label, placeholder: hint }), b = el('button', { className: 'main', textContent: label }); const go = async () => { if (!t.value.trim()) return t.focus(); b.disabled = true; try { await send(t.value) } catch (e) { b.disabled = false } }; b.onclick = go; t.onkeydown = e => { if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); go() } if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); ed.focus() } e.stopPropagation() }; return [t, el('div', { className: 'btns' }, b)] }
  const cards = list.map(th => {
    const here = nm([th.r, th.c, th.r, th.c]), card = el('section', { className: 'talk' + (th.done ? ' done' : ''), ariaLabel: `Comment on ${here}` })
    const jump = el('button', { className: 'link cellname', textContent: here, title: 'Go to the cell' }); jump.onclick = () => go(th.r, th.c)
    const resolve = el('button', { textContent: th.done ? 'Reopen' : 'Resolve' }); resolve.onclick = () => act('comment_resolve', { r: th.r, c: th.c, done: !th.done }).then(() => talkFresh(), () => 0)
    const del = el('button', { textContent: 'Delete thread' }); del.onclick = () => act('comment_delete', { r: th.r, c: th.c }).then(() => { talkFresh(); say('Comment deleted. Ctrl+Z puts it back.') }, () => 0)
    card.append(el('header', {}, jump, th.done ? el('span', { className: 'tag', textContent: 'Resolved' }) : '', el('span', { className: 'grow' }), resolve, del))
    th.posts.forEach((q, i) => {
      const t = el('div', { className: 'said', textContent: q.text }), edit = el('button', { className: 'link', textContent: 'Edit' }), rm = el('button', { className: 'link', textContent: 'Delete' })
      edit.onclick = () => { const [ta, row] = box('Save', v => act('comment_edit', { r: th.r, c: th.c, i, text: v }).then(() => talkFresh()), ''); ta.value = q.text; t.replaceWith(el('div', {}, ta, row)); ta.focus() }
      rm.onclick = () => act('comment_delete', { r: th.r, c: th.c, i }).then(() => { talkFresh(); say(i ? 'Reply deleted. Ctrl+Z puts it back.' : 'Comment deleted. Ctrl+Z puts it back.') }, () => 0)
      card.append(el('div', { className: 'post' }, el('div', { className: 'who' }, el('b', { textContent: q.who }), el('small', { textContent: whenText(q.when) })), t, el('div', { className: 'acts' }, edit, rm)))
    })
    if (!th.done) card.append(...box('Reply', v => act('comment', { r: th.r, c: th.c, text: v, who: me(), when: nowIso() }).then(() => talkFresh([th.r, th.c])), 'Reply…'))
    card.dataset.at = th.r + ',' + th.c; return card
  })
  let top = []; if (talkNew && !talkAt(...talkNew)) { const [r, c] = talkNew; top = [el('section', { className: 'talk new', ariaLabel: 'New comment' }, el('header', {}, el('b', { textContent: `New comment on ${nm([r, c, r, c])}` })), ...box('Post', v => act('comment', { r, c, text: v, who: me(), when: nowIso() }).then(() => { talkNew = null; talkFresh([r, c]) }), `Type a comment. ${me()} is the name shown.`))] }
  const body = el('div', { className: 'body' }, ...top, ...cards, ...(!cards.length && !top.length ? [el('p', { className: 'howto', textContent: 'No comments on this sheet. Select a cell and choose New comment (Ctrl+Alt+M) to start one.' })] : []))
  p.replaceChildren(el('header', {}, el('h2', { textContent: 'Comments' }), x), body)
  const f = focus && (top.length ? body.querySelector('.new textarea') : body.querySelector(`[data-at="${focus[0]},${focus[1]}"]`)); if (f) { f.scrollIntoView({ block: 'nearest' }); (f.matches('textarea') ? f : f.querySelector('textarea') || f).focus?.() }
}
/** Keeps the pane in step when comments change elsewhere: undo, another sheet, rows put in. */
setInterval(() => { if (!$('#tpane').hidden && talkKey !== S.sheet.id + JSON.stringify(S.sheet.talk) && !$('#tpane').contains(document.activeElement)) talkFresh() }, 400)
function newComment() { if (G.now?.note) return say('This cell has a note. Review, Convert to comments turns it into a comment.', true); talkPane(true) }
async function deleteComment() { const cells = []; for (const q of G.sel) for (const t of S.sheet.talk || []) if (t[0] >= q[0] && t[0] <= q[2] && t[1] >= q[1] && t[1] <= q[3]) cells.push([t[0], t[1]]); if (!cells.length) return say('There is no comment in the selection.', true); try { await act('comment_delete', { cells }); say(cells.length > 1 ? `${cells.length} comments deleted. Ctrl+Z puts them back.` : 'Comment deleted. Ctrl+Z puts it back.'); talkFresh() } catch { } }
function stepComment(back) { const L = S.sheet.talk || []; if (!L.length) return say('There are no comments on this sheet.', true); const [r, c] = G.a, k = t => t[0] * 1e5 + t[1], here = r * 1e5 + c; const t = back ? [...L].reverse().find(t => k(t) < here) || L[L.length - 1] : L.find(t => k(t) > here) || L[0]; go(t[0], t[1]); if (!$('#tpane').hidden) talkFresh([t[0], t[1]]) }
const convertNotes = () => act('notes_to_comments', { who: me(), when: nowIso() }).then(() => { say('The notes are comments now. Ctrl+Z puts them back.'); if (!$('#tpane').hidden) talkFresh() }, () => 0)
