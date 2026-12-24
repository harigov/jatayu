// Behaviour checks for `screener.svelte.ts`: reading the mock Screener,
// deciding about a sender, changing its settings, and opening its view.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({
  window: globalThis,
  localStorage: true,
  matchMedia: true,
  document: {
    querySelector: () => null,
    documentElement: {
      style: { setProperty: () => {} },
      classList: { toggle: () => {} },
      setAttribute: () => {},
      removeAttribute: () => {},
    },
    addEventListener: () => {},
  },
  navigator: { userAgent: 'node', language: 'en-GB' },
  location: new URL('http://localhost/?unlocked=1'),
  createObjectURL: () => 'blob:stub',
})

const {
  modules: [screenerModule, stateModule],
  close,
} = await load(['/src/lib/mail/screener.svelte.ts', '/src/lib/state.svelte.ts'], { svelte: true })

const { screener } = screenerModule
const { app } = stateModule

await app.start()
assert.equal(app.screen, 'main', 'the mock vault should open unlocked')

await screener.start()
assert.ok(screener.view, 'the Screener view is loaded')
assert.equal(screener.count, screener.view.waiting.length, 'the badge counts the waiting senders')
assert.ok(screener.waiting.length >= 4, 'the mock seeds a few senders waiting')

const faded = screener.waiting.find((w) => typeof w.reason === 'object')
assert.ok(faded, 'one of the mock senders is a faded one')
assert.equal(faded.reason.faded.days, 90)

const ordered = screener.waiting.map((w) => w.since)
assert.deepEqual(ordered, [...ordered].sort().reverse(), 'cards are newest waiting first')

const first = screener.waiting[0]
const before = screener.count
assert.equal(await screener.allow(first), true, 'allow succeeds')
assert.equal(screener.count, before - 1, 'the count drops')
assert.ok(
  !screener.waiting.some(
    (w) => w.account === first.account && w.email.toLowerCase() === first.email.toLowerCase(),
  ),
  'the allowed sender leaves the waiting list',
)

assert.equal(await screener.setSettings({ publicDomainsAdded: ['custom.test'] }), true)
assert.deepEqual(screener.view.publicDomains.added, ['custom.test'])
assert.equal(await screener.setSettings({ on: true, letUrgentThrough: false }), true)
assert.equal(screener.view.on, true)
assert.equal(screener.view.letUrgentThrough, false)
assert.equal(await screener.setSettings({ publicDomainsAdded: [] }), true)
assert.deepEqual(screener.view.publicDomains.added, [])

screener.show()
assert.equal(screener.open, true, 'showing opens the list view')
screener.close()
assert.equal(screener.open, false, 'closing leaves it')

await close()
console.log('screener-store: all checks passed')

// `app.start()` arms the idle-vault poll.
process.exit(0)
