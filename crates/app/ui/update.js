'use strict'
// Once a week, and never in the first week, the program asks GitHub whether a newer KeXeL is out and offers to install it.
// `tell` is given by the button in Preferences, which looks whatever the date and says what it found.
async function newVersion(tell) {
  let r; try { r = await api('update_check', tell ? { now: true } : {}) } catch (e) { if (tell) tell(`GitHub could not be asked: ${e}`); return }
  if (!r.version) { if (tell) tell(`You have the newest version, ${r.mine}.`); return }
  if (tell) tell(`KeXeL ${r.version} is out. You have ${r.mine}.`); else while (document.querySelector('dialog[open]') || G.edit) await new Promise(f => setTimeout(f, 5000))
  if (await ask(`KeXeL ${r.version} is out`, `You have ${r.mine}. Installing takes about a minute, and KeXeL opens again when it is done.`, ['Install now', 'go'], ['Later', '']) === 'go') installNew()
}
async function installNew(anyway) {
  try {
    if (G.edit && !await commit()) return; say('Downloading the new version…'); const r = await api('update_install', anyway ? { anyway: true } : {})
    if (r.unsaved) { const a = await ask('Save your changes?', `${S.file} has changes that are not saved.`, ['Save', 'save'], ['Install without saving', 'no'], ['Cancel', '']); if (a === 'save' ? await save() : a === 'no') await installNew(true); return }
    if (T) T.core.invoke('leave'); else say(`The installer for ${r.version} has started.`)
  } catch (e) { say(e, true); if (document.querySelector('dialog[open]')) await ask('The new version was not installed', String(e), ['OK', '']) }
}
setTimeout(() => newVersion(), 30000)
