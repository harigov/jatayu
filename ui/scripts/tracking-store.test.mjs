// Which day a reading is filed under.
//
// The arithmetic is `tracking.test.mjs`. This is the store, driven through the
// mock backend: a habit ticked on Home and a line typed in the bar are about
// today, whatever page the Journal had open last, and before it has had one.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

const stored = new Map()

stubBrowser({
  window: globalThis,
  localStorage: {
    getItem: (key) => stored.get(key) ?? null,
    setItem: (key, value) => stored.set(key, String(value)),
    removeItem: (key) => stored.delete(key),
  },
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
  location: new URL('http://localhost/?unlocked=1'),
})
Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'node', language: 'en-GB' },
  configurable: true,
})

const {
  modules: [{ tracking }, { app }, { api }, { addDays, todayIso }],
  close,
} = await load(
  [
    '/src/lib/trackers/tracking.svelte.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/api.ts',
    '/src/lib/time.ts',
  ],
  { svelte: true },
)

await app.start()
await tracking.load(true)

const today = todayIso()
const past = addDays(today, -40)
const journalId = app.journals[0].id
const tracker = await tracking.addTracker('Stretch', 'check')

/** What was sent, newest last. */
const sent = []
const real = api.logReading.bind(api)
api.logReading = (reading) => {
  sent.push(reading)
  return real(reading)
}

// Nothing opened in the Journal yet: `date` in the store is empty.
assert.equal(tracking.date, '')
await tracking.log(tracker, 1, null, today)
assert.equal(sent.at(-1).date, today, 'a habit ticked on Home')
await tracking.log(tracker, 1)
assert.equal(sent.at(-1).date, today, 'and one with no day said at all')
assert.ok(await tracking.logLine('stretch'))
assert.equal(sent.at(-1).date, today, 'a line in the bar')

// An old page is open.
await tracking.open(journalId, past)
await tracking.log(tracker, 1)
assert.equal(sent.at(-1).date, past, 'a chip on the page is about that page')
assert.equal(sent.at(-1).journalId, journalId)
await tracking.log(tracker, 1, null, today)
assert.equal(sent.at(-1).date, today, 'Home is about today all the same')
assert.equal(sent.at(-1).journalId, null, 'and was ticked on no page')
assert.equal(sent.at(-1).entryId, null)
assert.ok(await tracking.logLine('stretch'))
assert.equal(sent.at(-1).date, today, 'so is the bar')
assert.ok(await tracking.logLine('stretch', { journalId, date: past }))
assert.equal(sent.at(-1).date, past, 'a line on the page is about that page')

await close()
console.log('tracking-store: all checks passed')

// `app.start()` arms the idle-vault poll, which would hold this open for ever.
process.exit(0)
