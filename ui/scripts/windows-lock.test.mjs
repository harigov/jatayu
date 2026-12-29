// The lock over a computer's windows: locking a screen locks them all, a page
// started under it opens on the lock screen though the vault is open, and one
// password opens it again. The mock stands in for the shell.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({
  window: {
    addEventListener: () => {},
    removeEventListener: () => {},
    innerWidth: 1440,
    matchMedia: () => ({ matches: false, addEventListener: () => {} }),
  },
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
  location: { search: '?unlocked', href: 'http://localhost/' },
})
const stored = new Map()
globalThis.localStorage = {
  getItem: (key) => stored.get(key) ?? null,
  setItem: (key, value) => void stored.set(key, String(value)),
  removeItem: (key) => void stored.delete(key),
}
Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'node', language: 'en-GB' },
  configurable: true,
})

const {
  modules: [stateModule, apiModule],
  close,
} = await load(['/src/lib/state.svelte.ts', '/src/lib/api.ts'], { svelte: true })
const { app } = stateModule
const { api } = apiModule
const windowsLocked = async () => (await api.bootstrap()).windowsLocked

await app.start()
assert.equal(app.screen, 'main', 'the mock vault opens unlocked')
assert.equal(await windowsLocked(), false)

await app.lockScreen()
assert.equal(app.screen, 'locked')
assert.equal(app.screenOnly, true, 'the vault is left open')
assert.equal(await windowsLocked(), true, 'and the shell was told')

// A page started under the lock, and one told the vault was unlocked
// somewhere else, stay on the lock screen.
app.screenOnly = false
await app.start()
assert.equal(app.screen, 'locked')
assert.equal(app.screenOnly, true, 'asking who is there, not opening the vault again')

await app.unlock('jatayu')
assert.equal(app.screen, 'main')
assert.equal(await windowsLocked(), false)

// Locked from another window: the same, with nothing said back to the shell.
await app.onWindowsLocked(true)
assert.equal(app.screen, 'locked')
assert.equal(app.screenOnly, true)
assert.equal(await windowsLocked(), false, 'the shell is not told again')

// And lifted there: this one starts again.
await app.onWindowsLocked(false)
assert.equal(app.screen, 'main')

// The vault locked elsewhere under the windows' lock: the password opens it.
await app.lockScreen()
await api.lock()
await app.lockedElsewhere()
assert.equal(app.screenOnly, false)
await app.unlock('jatayu')
assert.equal(app.screen, 'main')
assert.equal((await api.status()).unlocked, true)

// The Lock button locks the windows and the vault.
await app.lockNow()
assert.equal(app.screen, 'locked')
assert.equal(app.screenOnly, false)
assert.equal(await windowsLocked(), true)
assert.equal((await api.status()).unlocked, false)
await app.unlock('jatayu')
assert.equal(app.screen, 'main')
assert.equal(await windowsLocked(), false)

// A vault with no password has no such lock: the shell says so, and this window
// alone hides, as one always could.
const { lockWindows, windowHidden } = api
api.lockWindows = async () => false
await app.lockScreen()
assert.equal(app.screen, 'locked')
assert.equal(await windowsLocked(), false)
await app.unlock('jatayu')
api.lockWindows = lockWindows

// A recovery code on screen stays, or it would be lost, and the lock takes hold
// when the person is done with it.
let went = 0
const show = () => app.showRecovery('CODE', async () => void (went++, (app.screen = 'main')))
show()
await api.lockWindows(false)
await app.onWindowsLocked(true)
assert.equal(app.screen, 'recovery')
assert.equal(app.recovery.code, 'CODE')
await Promise.all([app.finishRecovery(), app.finishRecovery()])
assert.equal(app.screen, 'locked', 'not into the vault')
assert.equal(app.screenOnly, true)
assert.equal(app.recovery, null)
assert.equal(went, 0)
await app.unlock('jatayu')
assert.equal(app.screen, 'main')

// Unless it was lifted meanwhile, or was never set.
show()
await app.onWindowsLocked(true)
await app.finishRecovery()
assert.equal(app.screen, 'main')
show()
await app.finishRecovery()
assert.equal(app.screen, 'main')
assert.equal(went, 2)

// Setting up is covered as the apps are.
app.screen = 'onboarding'
await app.onWindowsLocked(true)
assert.equal(app.screen, 'locked')
await app.unlock('jatayu')

// Opening by itself is every window's to know, since one window's timer locks
// them all: what another was told last counts, and not what this one was.
app.noteOpensItself(true)
assert.equal(localStorage.getItem('jatayu.opensItself'), 'here')
app.status = { ...app.status, autoLockSeconds: 1 }
const idle = new Date(Date.now() + 3_600_000).getTime()
const { now } = Date
Date.now = () => idle
app.opensItself = false
assert.equal(app.wheelWanted(), false, 'another window turned it on')
localStorage.setItem('jatayu.opensItself', '')
app.opensItself = true
assert.equal(app.wheelWanted(), true, 'and off again')
Date.now = now

// Another window locking the vault waits for this one, which answers when it
// has written what was typed in it and not before.
const heard = []
let written
app.onFlush(() => new Promise((done) => (written = done)).then(() => heard.push('written')))
api.windowHidden = async () => void heard.push('hidden')
const hidden = app.onWindowsLocked(true)
await new Promise((r) => setTimeout(r, 20))
assert.deepEqual(heard, [], 'still writing')
written()
await hidden
assert.deepEqual(heard, ['written', 'hidden'])
// Asked again on the lock screen, it answers at once.
await app.onWindowsLocked(true)
assert.deepEqual(heard, ['written', 'hidden', 'hidden'])
api.windowHidden = windowHidden

close()
console.log('windows-lock: all checks passed')

// `app.start()` arms the idle-vault poll, which would hold this process open.
process.exit(0)
