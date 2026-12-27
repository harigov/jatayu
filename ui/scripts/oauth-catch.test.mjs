// `lib/accounts/oauth-catch.ts`: reading the address a browser landed on. It is
// pasted by a person, so what matters is what it refuses. And what ends a
// sign-in: this app's own cancel, not a phone's sheet somebody closed.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({ window: globalThis, localStorage: true, matchMedia: true, document: true })
globalThis.location = new URL('http://localhost/')

// The app's shell, whose wait ends the way each case below says.
let ends = async () => ({ state: 's', code: 'c' })
const asked = []
globalThis.__TAURI_INTERNALS__ = {
  transformCallback: () => 0,
  invoke: async (cmd) => {
    asked.push(cmd)
    if (cmd === 'oauth_catch_begin') return { catchId: 'c1', redirect: 'http://127.0.0.1:1/cb' }
    if (cmd === 'oauth_catch_wait') return ends()
    return null
  },
}

const { module, close } = await load('/src/lib/accounts/oauth-catch.ts', { svelte: true })
const { parsePastedAddress, returnsToLoopback, beginCatching, catchesHere } = module

// Another computer's vault, or a phone either way; not a desktop on its own.
assert.equal(catchesHere(true, false), true)
assert.equal(catchesHere(false, true), true)
assert.equal(catchesHere(true, true), true)
assert.equal(catchesHere(false, false), false)

assert.deepEqual(parsePastedAddress('http://127.0.0.1:41234/callback?code=4%2Fabc&state=xyz'), {
  code: '4/abc',
  state: 'xyz',
})
assert.deepEqual(parsePastedAddress('  http://localhost:1/cb?state=s&code=c&scope=a+b \n'), {
  code: 'c',
  state: 's',
})
assert.deepEqual(parsePastedAddress('http://[::1]:9/cb?code=c&state=s#frag'), {
  code: 'c',
  state: 's',
})
assert.deepEqual(parsePastedAddress('?code=c&state=s'), { code: 'c', state: 's' })

const denied = parsePastedAddress(
  'http://127.0.0.1:1/cb?error=access_denied&error_description=User+said+no&state=s',
)
assert.ok('error' in denied && denied.error.includes('User said no'))
assert.ok('error' in parsePastedAddress('http://127.0.0.1:1/cb?error=access_denied'))
assert.ok('error' in parsePastedAddress('http://127.0.0.1:1/cb?code=c'))
assert.ok('error' in parsePastedAddress('http://127.0.0.1:1/cb?state=s'))
assert.ok('error' in parsePastedAddress('   '))
assert.ok('error' in parsePastedAddress('hello there'))

// A browser is told the page it lands on won't load only when it is sent back
// to a loopback address.
const sent = (to) => `https://provider.example/authorize?redirect_uri=${encodeURIComponent(to)}`
assert.ok(returnsToLoopback(sent('http://127.0.0.1:41234/callback')))
assert.ok(!returnsToLoopback(sent('https://vault.example/v1/oauth/callback')))
assert.ok(!returnsToLoopback('https://provider.example/authorize'))
assert.ok(!returnsToLoopback('not an address'))

const url = `https://provider.example/auth?redirect_uri=${encodeURIComponent('http://127.0.0.1:1/cb')}`
const refuse = (code) => async () => {
  throw Object.assign(new Error(code), { code })
}

// A phone's sheet that was closed leaves the server waiting, for the address
// somebody may be about to paste. So does a wait that ran out.
for (const code of ['cancelled', 'timeout']) {
  ends = refuse(code)
  const { catcher } = await beginCatching(true, async () => ({ url }))
  assert.ok(catcher, 'this shell can catch')
  await catcher.deliver(url)
}

// Cancel, pressed here, ends it.
{
  let end
  ends = () => new Promise((_, reject) => (end = reject))
  const { catcher } = await beginCatching(true, async () => ({ url }))
  const delivering = catcher.deliver(url)
  await new Promise((r) => setTimeout(r, 0))
  catcher.cancel()
  end(Object.assign(new Error('canceled'), { code: 'cancelled' }))
  await assert.rejects(delivering, (e) => e.code === 'cancelled')
  await new Promise((r) => setTimeout(r, 0))
  assert.ok(asked.includes('oauth_catch_cancel'))
}

await close()
console.log('oauth-catch ok')
