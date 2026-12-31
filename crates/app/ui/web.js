// Data from the web (IMPORTHTML, GOOGLEFINANCE and the rest). The program fetches in the background; this
// asks after each change, keeps asking while pages are on their way, and now and then for fresh prices.
let webT = 0, webRev, webAsked = false, webBusy = false
async function webPoll(again) {
  clearTimeout(webT); if (webBusy) return; webBusy = true
  try {
    let r = await api('web', again ? { again: true } : {})
    if (r.ask?.length && !webAsked && !document.querySelector('dialog')) {
      webAsked = true; const sites = r.ask.slice(0, 6).join(', ') + (r.ask.length > 6 ? ` and ${r.ask.length - 6} more` : '')
      const y = await ask('Get data from the web?', `This workbook has formulas that get data from ${sites}. Those sites will see that the data was asked for.`, ['Get the data', 'ok'], ['Not now', ''])
      if (y === 'ok') r = await api('web', { allow: true }); else say('The web formulas show what they showed before. Data, Refresh web data gets it.')
    }
    if (r.rev !== S.rev) await sync()
    if (r.failed?.length && again) say(`${r.failed[0].url.split('/')[2]}: ${r.failed[0].why}`, true)
    webT = setTimeout(webPoll, r.pending ? 700 : r.has ? 60000 : 0); if (!r.pending && !r.has) clearTimeout(webT)
  } catch (e) { } finally { webBusy = false }
}
async function webRefresh() { webAsked = false; const r = await api('web', { again: true, allow: true }); if (!r.pending && !r.has) say('There are no web formulas in this workbook.'); webPoll() }
{ const was = take; take = s => { was(s); if (s.rev !== webRev) { webRev = s.rev; clearTimeout(webT); webT = setTimeout(webPoll, 120) } } }
