// Behaviour checks for `updates.svelte.ts`: a new version of the app, as the
// top bar and Settings → General offer it. Through the real mock, with a new
// version out and the backup before it failing (`?update&nobackup`).

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({
  window: globalThis,
  localStorage: true,
  matchMedia: true,
  document: {
    visibilityState: 'visible',
    querySelector: () => null,
    documentElement: {
      style: { setProperty: () => {} },
      classList: { toggle: () => {} },
      setAttribute: () => {},
      removeAttribute: () => {},
    },
    addEventListener: () => {},
  },
  navigator: { userAgent: 'node', language: 'en-US' },
  location: new URL('http://localhost/?unlocked=1&update&nobackup'),
  createObjectURL: () => 'blob:stub',
})

const {
  modules: [{ updates }],
  close,
} = await load(['/src/lib/shell/updates.svelte.ts'], { svelte: true })

assert.equal(updates.ready, false, 'nothing is said before the shell has answered')
await updates.load()
assert.equal(updates.ready, true)

assert.equal(updates.status.checkedAt, null)
await updates.check()
assert.ok(updates.status.checkedAt, 'a check can still be asked for while a version is on offer')
assert.equal(updates.ready, true, 'and keeps what was on offer')

await updates.skip(true)
assert.equal(updates.status.available.skipped, true)
assert.equal(updates.ready, false, 'a version that was declined is not mentioned')
await updates.setCheck(false)
assert.equal(updates.status.check, false)
assert.equal(updates.ready, false, 'and is still declined after another setting changed')
updates.status = { ...updates.status, available: null }
await updates.setCheck(true)
assert.equal(updates.status.skipped, '1.1.0', 'even with nothing on offer to go by')
await updates.setCheck(false)
await updates.load()
await updates.skip(false)
assert.equal(updates.ready, true)
assert.equal(updates.status.check, false, 'nor does that change the other')

await updates.install()
assert.match(updates.noBackup, /could not be backed up/, 'asks before going on without a backup')
assert.equal(updates.error, null)
await updates.load()
assert.equal(updates.status.progress, null)
await updates.install(true)
assert.equal(updates.noBackup, null)
await updates.load()
assert.equal(updates.status.progress.step, 'installing')

updates.start()
await updates.load()
updates.status = null
updates.start()
for (let i = 0; i < 100 && !updates.status; i++) await new Promise((r) => setTimeout(r, 20))
assert.ok(updates.status, 'opening the section again reads what may have changed since')

await close()
console.log('updates: ok')
