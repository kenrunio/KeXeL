'use strict'
// Saving as you go, and the earlier versions of the workbook (File, Version history).
// A moment after each change the program keeps a copy, and saves into the workbook's .xlsx file if it has one.
let autoT = null, autoBusy = false, autoRev = 0, autoTold = ''
function autoSoon(ms = 3000) { clearTimeout(autoT); autoT = setTimeout(autoNow, ms) }
async function autoNow() {
  if (autoBusy || G.edit) return autoSoon(2000); autoBusy = true
  try { await line; let r = await api('autosave', { s: S.sheet.id, draws: true }); if (r.draw) r = await api('autosave', { s: S.sheet.id, pics: await shots(r.draw) }); if (r.state) take(r.state); if (r.note && r.note !== autoTold) { autoTold = r.note; say(`${r.note.replace(/ Your work is still open here\.$/, '')}. Copies are still being kept; it will save when it can.`, true) } if (r.saved) autoTold = ''; if (r.pending) autoSoon(61000) }
  catch (e) { say(e, true) } finally { autoBusy = false }
}
{ const was = take; take = s => { was(s); if (s.rev !== autoRev) { autoRev = s.rev; if (s.dirty) autoSoon() } } }

const when = t => { const d = new Date(t * 1000), n = new Date(), day = x => x.toDateString(), y = new Date(n - 86400000), hm = d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false }); return day(d) === day(n) ? `Today ${hm}` : day(d) === day(y) ? `Yesterday ${hm}` : `${d.toLocaleDateString([], { weekday: 'short', day: 'numeric', month: 'short', ...(d.getFullYear() !== n.getFullYear() ? { year: 'numeric' } : {}) })} ${hm}` }
const kb = z => z < 1e6 ? `${Math.max(1, Math.round(z / 1024))} KB` : `${(z / 1048576).toFixed(1)} MB`
async function versionsDialog() {
  const v = await api('versions'), body = [], open = async (at, folder) => { const r = await act('version_open', folder ? { at, folder } : { at }); if (r.elsewhere) say('It opened in a new window.'); else { draw(); fetchView(); say(`The version from ${when(at)} is open. It goes into the file when the workbook is next saved.`) } }
  const auto = el('label', { className: 'tick' }, el('input', { type: 'checkbox', checked: v.autosave }), v.to_file ? 'Save into this workbook\'s file as I work' : 'Save into the workbook\'s file as I work (once it is saved as .xlsx)')
  auto.firstChild.onchange = e => api('prefs_set', { autosave: e.target.checked }).catch(x => say(x, true)); body.push(auto)
  if (!v.keeping) body.push(el('p', { textContent: 'Keeping earlier versions is turned off. Turn it on in File, Preferences, General.' + (v.versions.length ? ' The copies kept before are below.' : '') }))
  else body.push(el('p', { textContent: v.versions.length ? 'A copy is kept as you work. Open one to put it in place of what is open now; the file changes only when it is next saved.' : 'No copies of this workbook are kept yet. One is kept a moment after you change it.' }))
  const list = el('div', { className: 'versions' }); for (const x of v.versions) { const b = el('button', { type: 'button', textContent: 'Open' }); b.onclick = () => { b.closest('dialog').close(''); open(x.at) }; list.append(el('div', { className: 'vrow' }, el('span', { textContent: when(x.at) }), el('span', { className: 'dim', textContent: kb(x.size) }), b)) }
  if (v.versions.length) body.push(list)
  if (v.unsaved.length) { body.push(el('h3', { textContent: 'Workbooks that were never saved' })); const u = el('div', { className: 'versions' }); for (const x of v.unsaved) { const o = el('button', { type: 'button', textContent: 'Open' }), f = el('button', { type: 'button', textContent: 'Remove' }); o.onclick = () => { o.closest('dialog').close(''); open(x.at, x.folder) }; f.onclick = async () => { await api('version_forget', { folder: x.folder }).catch(e => say(e, true)); f.closest('.vrow').remove() }; u.append(el('div', { className: 'vrow' }, el('span', { textContent: `Last changed ${when(x.at)}` }), el('span', { className: 'dim', textContent: `${x.count} ${x.count === 1 ? 'copy' : 'copies'}` }), o, f)) } body.push(u) }
  await dialog('Version history', body, [['Close', '']])
}
// Left behind by a window that closed without saving, or by a crash.
setTimeout(async () => { try { const v = await api('versions'); if (v.unsaved.length) say(`${v.unsaved.length === 1 ? 'A workbook that was never saved is' : `${v.unsaved.length} workbooks that were never saved are`} kept. File, Version history opens ${v.unsaved.length === 1 ? 'it' : 'them'}.`) } catch { } }, 2500)
