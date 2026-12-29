// A window on a vault on another computer whose person said that signing in
// to this computer is the lock (`set_trusts_login`): its screen timer stops
// hiding it, the key's clock on the other computer is still told somebody is
// here, and the switch costs the password on the way on and nothing on the
// way off.
//
// The mock's `?remote` is such a window: a personal server, not a shared one.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

// A storage that keeps what is written: every window of the app shares one,
// and that sharing is part of what is checked here.
const stored = new Map()
const memoryStorage = {
  getItem: (k) => (stored.has(k) ? stored.get(k) : null),
  setItem: (k, v) => void stored.set(k, String(v)),
  removeItem: (k) => void stored.delete(k),
}

stubBrowser({
  window: {
    addEventListener: () => {},
    removeEventListener: () => {},
    innerWidth: 1200,
    matchMedia: () => ({ matches: false, addEventListener: () => {} }),
  },
  localStorage: memoryStorage,
  matchMedia: true,
  document: {
    visibilityState: 'visible',
    querySelector: () => null,
    documentElement: {
      style: { setProperty: () => {} },
      classList: { toggle: () => {} },
      setAttribute: () => {},
      removeAttribute: () => {},
      toggleAttribute: () => {},
    },
    addEventListener: () => {},
  },
  location: { search: '?remote&unlocked', href: 'http://localhost/' },
})
Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'node', language: 'en-GB' },
  configurable: true,
})

// The screen timer polls every five seconds against the wall clock. Both are
// taken over here: the poll is kept to be called by hand, and the clock is
// moved on instead of waited for. Every other interval runs as it would.
const IDLE_POLL_MS = 5_000
let screenTick = null
const realSetInterval = globalThis.setInterval
globalThis.setInterval = (fn, ms, ...rest) => {
  if (ms === IDLE_POLL_MS) {
    screenTick = fn
    return realSetInterval(() => {}, 1 << 30)
  }
  return realSetInterval(fn, ms, ...rest)
}
let skew = 0
const realNow = Date.now
Date.now = () => realNow() + skew

const {
  modules: [stateModule, apiModule],
  close,
} = await load(['/src/lib/state.svelte.ts', '/src/lib/api.ts'], { svelte: true })
const { app } = stateModule
const { api } = apiModule

async function until(condition, ms = 2000) {
  const stop = realNow() + ms
  while (!condition() && realNow() < stop) await new Promise((r) => setTimeout(r, 10))
}

// The mock vault's screen lock: fifteen minutes.
const LOCK = 900

/** Open the window afresh, as starting the app does, with the password where
 *  it was left locked: starting again does not get past that. */
async function open() {
  await app.start()
  if (app.screen === 'locked') await app.unlock('jatayu')
  assert.equal(app.screen, 'main', 'the vault on the other computer is open')
  assert.equal(app.status.autoLockSeconds, LOCK)
}

/**
 * Leave it alone for `seconds`, then let the screen timer look. A lock is
 * waited for generously, so a slow machine does not read as "stayed open";
 * staying open is given long enough for a lock under way to have landed.
 */
async function idle(seconds, { locks }) {
  skew += seconds * 1000
  screenTick()
  await until(() => app.screen !== 'main', locks ? 5000 : 500)
}

// Off, as it starts: the window hides itself when left alone.
await open()
assert.ok(app.remote, 'a window on another computer')
assert.equal(app.onSharedServer, false, 'one person’s vault, not a shared server')
assert.equal(app.trustsLogin, false, 'off until somebody turns it on')
await idle(LOCK + 1, { locks: true })
assert.equal(app.screen, 'locked', 'off: left alone, the window locks its screen')

// On costs the password, checked by the other computer.
await assert.rejects(api.setTrustsLogin(true, 'not it'), /incorrect password/)
assert.equal((await api.bootstrap()).trustsLogin, false, 'a wrong password changes nothing')
assert.equal(await api.setTrustsLogin(true, 'jatayu'), true)

// Started again, the window reads the choice and no longer hides itself.
await open()
assert.equal(app.trustsLogin, true, 'the window reads it at start')
await idle(LOCK + 1, { locks: false })
assert.equal(app.screen, 'main', 'on: left alone, the window stays open')
await idle(LOCK * 8, { locks: false })
assert.equal(app.screen, 'main', 'however long it is left')
// The key's clock is the other computer's and still runs: a turn of the
// wheel is still worth telling it about.
assert.equal(app.wheelWanted(), true, 'the wheel still keeps the key’s clock informed')

// Locking it by hand still works.
await app.lockScreen()
assert.equal(app.screen, 'locked', 'the lock shortcut still locks')

// Turned off in another window -- the main window's Settings, beside this
// one of one app -- counts here at once, without this window starting again.
await open()
assert.equal(app.trustsLogin, true, 'this window was told it is on')
const SHARED = 'jatayu.trustsLogin'
assert.equal(localStorage.getItem(SHARED), app.remote.id, 'and told the others')
localStorage.setItem(SHARED, '')
await idle(LOCK + 1, { locks: true })
assert.equal(app.screen, 'locked', 'off in another window: this one locks itself too')
// Another connection's choice is not this one's, even where this window was
// itself told it is on.
await open()
assert.equal(app.trustsLogin, true)
localStorage.setItem(SHARED, 'some-other-computer')
await idle(LOCK + 1, { locks: true })
assert.equal(app.screen, 'locked', 'trust given to another connection does not count here')

// Off asks nothing, and the timer is back.
assert.equal(await api.setTrustsLogin(false, null), false)
await open()
assert.equal(app.trustsLogin, false)
await idle(LOCK + 1, { locks: true })
assert.equal(app.screen, 'locked', 'off again: the window locks itself again')

close()
console.log('trusts-login: all checks passed')

// `app.start()` arms timers that would hold this process open.
process.exit(0)
