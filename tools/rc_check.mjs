// Checks the R1C1 names against what Excel itself says. Make the answers with excel_rc.py, then: node tools/rc_check.mjs
import { readFileSync } from 'fs'; import { createRequire } from 'module'
import vm from 'vm'
const box = { module: {} }; vm.runInNewContext(readFileSync(new URL('../crates/app/ui/rc.js', import.meta.url), 'utf8'), box); const RC = box.module.exports
let n = 0, bad = 0; const is = (what, got, want) => { n++; if (got !== want) { bad++; console.log(`${what}\n  got  ${got}\n  want ${want}`) } }
for (const [r, c, a, z] of JSON.parse(readFileSync(new URL('rc_by_excel.json', import.meta.url)))) { is(`${a} in row ${r + 1}, column ${c + 1}`, RC.to(a, r, c), z); is(`${z} back`, RC.from(z, r, c), a) }
// Typing: small letters, either style, and words that only look like names.
for (const [t, want] of [['=r1c1+rc[-1]', '=$A$1+B5'], ['=R[-1]C*2', '=C4*2'], ['=SUM(R)', '=SUM(5:5)'], ['=SUM(C[1])', '=SUM(D:D)'], ['=A1+R2C2', '=A1+$B$2'], ['="R1C1"&R1C1', '="R1C1"&$A$1'], ["='R1C1'!R1C1", "='R1C1'!$A$1"], ['=RC10', '=$J5'], ['=RATE(1,2,3)', '=RATE(1,2,3)'], ['=CR1+Rate1', '=CR1+Rate1'], ['=COUNT(R1C1:R9C1)', '=COUNT($A$1:$A$9)'], ['=R0C1', '=R0C1'], ['=ROUND(RC[-1],2)', '=ROUND(B5,2)']]) is(t, RC.from(t, 4, 2), want)
is('places', JSON.stringify(RC.all('=R1C1+SUM(RC[-2]:R[3]C[-1])', 4, 2)), JSON.stringify([{ at: 1, n: 4, a1: '$A$1' }, { at: 10, n: 6, a1: 'A5' }, { at: 17, n: 9, a1: 'B8' }]))
console.log(`${n - bad} of ${n} right`); process.exit(bad ? 1 : 0)
