// Two versions of Jatayu too far apart: the lock screen and the error screen
// are told which side to update rather than left with a sentence, and it is
// forgotten when something else goes wrong or everything goes right.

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
      toggleAttribute: () => {},
    },
    addEventListener: () => {},
  },
  navigator: { userAgent: 'node', language: 'en-US' },
  location: new URL('http://localhost/?gap=here'),
  createObjectURL: () => 'blob:stub',
})

const {
  modules: [{ app }, errors, { VaultError }, web],
  close,
} = await load(
  ['/src/lib/state.svelte.ts', '/src/lib/errors.ts', '/src/lib/types.ts', '/src/lib/web.ts'],
  { svelte: true },
)

await app.start()
assert.equal(app.screen, 'locked')
assert.equal(app.gap, null)

await assert.rejects(app.unlock('jatayu'))
assert.equal(app.gap, 'here', 'the lock screen offers the update')
assert.ok(app.error)

await assert.rejects(app.unlock('wrong'))
assert.equal(app.gap, null, 'a wrong password is not a version')

await assert.rejects(app.resetWithRecovery('code', 'a new password'))
await errors.handle(new VaultError('update_there', 'older'))
assert.equal(app.gap, 'there', 'a call from any app says so as well')
await errors.handle(new VaultError('network', 'gone'))
assert.equal(app.gap, null)
assert.equal(app.error, 'Gone')

// It goes with the message it came with: dismissed, or replaced by an error
// set directly, there is nothing left to offer an update for.
await errors.handle(new VaultError('update_here', 'older'))
assert.equal(app.gap, 'here')
app.error = 'That picture could not be read.'
assert.equal(app.gap, null)
app.error = null
assert.equal(app.gap, null)

// Unable to connect at all: the error screen, with the same way out.
globalThis.location = new URL('http://localhost/?gap=here&unreached')
await app.retry()
assert.equal(app.screen, 'error')
assert.equal(app.gap, 'here')
globalThis.location = new URL('http://localhost/')
await app.retry()
assert.equal(app.screen, 'locked')
assert.equal(app.gap, null, 'and gone once it connects')

// A desktop that could not reach another computer tries that one again, not
// its own vault, and can go back to its own instead.
await app.reconnectRemote('home')
assert.equal(app.screen, 'error')
assert.deepEqual(app.failedRemote, { id: 'home' })
await app.retry()
assert.equal(app.screen, 'error', 'the same connection, which still fails')
assert.deepEqual(app.failedRemote, { id: 'home' })
await app.goBack()
assert.equal(app.screen, 'locked')
assert.equal(app.failedRemote, null)
await app.connectRemote('not a link', '')
assert.deepEqual(app.failedRemote, { id: null }, 'a pairing has no connection to go back to')
await app.goBack()

// A browser's page from before the server was updated is reloaded, not
// updated: the server's words are for the app on another device.
globalThis.fetch = async () =>
  new Response(JSON.stringify({ code: 'protocol', message: 'Update Jatayu on this device' }), {
    status: 426,
  })
const refused = await web.webInvoke('list_journals').catch((e) => e)
assert.equal(errors.gapOf(refused), 'page')
assert.doesNotMatch(refused.message, /this device/)

// A command the answering copy does not have is said in words, by whose copy
// it is, and keeps the code callers look for.
const missing = new VaultError('unknown_command', 'no command called "start_session"')
assert.equal(errors.errorMessage(missing), 'Jatayu can’t do that yet. Update it, then try again.')
app.remote = { id: 'home' }
assert.equal(
  errors.errorMessage(missing),
  'The computer that holds your vault has an older Jatayu that can’t do this yet. Update it there.',
)
assert.equal(missing.code, 'unknown_command')
assert.equal(errors.gapOf(missing), null, 'one missing command does not replace the screen')
app.remote = null

await close()
console.log('version-gap: ok')
