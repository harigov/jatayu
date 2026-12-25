// The rules of a press, in `lib/sessions/sitting.ts`, held to the vault's:
// every case of the fixture `jatayu_core::sitting`'s tests write is played
// here, and the whole sitting compared after each press.

import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { load } from './harness.mjs'

const cases = JSON.parse(
  readFileSync(
    new URL('../../crates/jatayu-core/tests/fixtures/sittings.json', import.meta.url),
    'utf8',
  ),
)

const { module: rules, close } = await load('/src/lib/sessions/sitting.ts')
const { act, settle } = rules

/** A field left out and one holding nothing are one and the same. */
function said(value) {
  if (Array.isArray(value)) return value.map(said)
  if (typeof value !== 'object' || value === null) return value
  return Object.fromEntries(
    Object.entries(value)
      .filter(([, v]) => v !== undefined && v !== null && v !== false && v !== '')
      .filter(([, v]) => !(Array.isArray(v) && v.length === 0))
      .map(([key, v]) => [key, said(v)]),
  )
}

assert.ok(cases.length > 0)
for (const { name, start, presses } of cases) {
  const sitting = structuredClone(start)
  presses.forEach((press, i) => {
    const changed = press.settle
      ? settle(sitting, Date.parse(press.settle))
      : act(sitting, press.act)
    const what = `${name}, press ${i + 1} (${press.act?.act.type ?? 'time passing'})`
    assert.equal(changed, press.changed, `${what}: whether it changed anything`)
    assert.deepEqual(said(sitting), said(press.after), what)
  })
}

await close()
console.log('sittings: all checks passed')
