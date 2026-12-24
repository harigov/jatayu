// Adding a mailbox (`src/lib/accounts/mailbox.svelte.ts`), and connecting a
// provider (`src/lib/models/connect.ts`): what is left when one goes wrong. A
// failed attempt that stays behind shows as an account, and one that says
// nothing leaves somebody pressing the same button.
//
// Driven through the mock backend, with only the answer that matters replaced.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({
  window: globalThis,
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
globalThis.open = () => null
Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'node', language: 'en-GB' },
  configurable: true,
})

const {
  modules: [{ Mailbox }, { accounts }, { api }, connect, { models }],
  close,
} = await load(
  [
    '/src/lib/accounts/mailbox.svelte.ts',
    '/src/lib/accounts/accounts.svelte.ts',
    '/src/lib/api.ts',
    '/src/lib/models/connect.ts',
    '/src/lib/models/models.svelte.ts',
  ],
  { svelte: true },
)

await accounts.load()
await accounts.loadPresets()
await models.load()
const kept = accounts.list.length
const real = { ...api }
const services = { mail: true, calendar: true }

function custom() {
  const box = new Mailbox(services)
  box.address = 'alma@new-studio.example'
  box.next()
  assert.equal(box.stage, 'who')
  box.choose('custom')
  assert.equal(box.stage, 'servers')
  box.password = 'secret'
  return box
}

// A server that refuses leaves no account, and the next attempt is a new one:
// a phone may not change the servers of an account that exists.
{
  const box = custom()
  const first = box.id
  api.checkReceiving = async () => {
    throw new Error('no such host is known')
  }
  await box.connect()
  assert.equal(box.stage, 'servers', 'the incoming server is tried too')
  assert.match(box.error, new RegExp(box.servers.imap.host), 'and named when it is the one')
  assert.equal(accounts.list.length, kept, 'nothing is left behind')
  assert.notEqual(box.id, first)
  api.checkReceiving = real.checkReceiving
  box.servers.imap.host = 'mail.new-studio.example'
  await box.connect()
  assert.equal(box.error, null)
  assert.equal(box.stage, 'connected')
  assert.equal(accounts.account(box.id).imap.host, 'mail.new-studio.example')
  await accounts.remove(box.id)
}

// Back while it is signing in does nothing: the answer would come to whatever
// screen was next.
{
  const box = custom()
  let answer
  api.checkSending = () => new Promise((resolve) => (answer = resolve))
  const trying = box.connect()
  while (!answer) await new Promise((r) => setTimeout(r, 1))
  box.back()
  assert.equal(box.stage, 'servers')
  answer()
  await trying
  assert.equal(box.stage, 'connected')
  api.checkSending = real.checkSending
  await accounts.remove(box.id)
}

// The provider's own page: an error before it opens is said, and stopping is
// not an error.
{
  const box = new Mailbox(services)
  box.address = 'alma.new@gmail.com'
  box.choose('google')
  box.stage = 'signIn'
  box.clientId = 'id'
  api.beginOauthSignIn = async () => {
    throw new Error('The network is unreachable.')
  }
  await box.signInThere()
  assert.match(box.error, /network is unreachable/i)
  assert.equal(accounts.list.length, kept)
  api.beginOauthSignIn = real.beginOauthSignIn

  let refuse
  api.awaitOauthSignIn = () => new Promise((_, reject) => (refuse = reject))
  const waiting = box.signInThere()
  while (!refuse || box.busy) await new Promise((r) => setTimeout(r, 1))
  assert.equal(box.stage, 'waiting')
  box.stopWaiting()
  box.back()
  const after = box.stage
  refuse(new Error('cancelled'))
  await waiting
  assert.equal(box.error, null)
  assert.equal(box.stage, after, 'and whoever has moved on is left there')
  assert.equal(accounts.list.length, kept)
  api.awaitOauthSignIn = real.awaitOauthSignIn
}

// A key that is refused costs nobody the provider that works.
{
  const base = await connect.settingsNow()
  await connect.connectKey('anthropic', 'sk-good', base)
  const working = JSON.stringify(await connect.settingsNow())
  api.listModels = async () => {
    throw new Error('401 unauthorized: invalid api key')
  }
  await assert.rejects(connect.connectKey('google', 'sk-bad', base))
  assert.equal(JSON.stringify(await connect.settingsNow()), working)
  api.listModels = real.listModels
  await connect.connectKey('google', 'sk-good', base)
  const now = await connect.settingsNow()
  assert.match(now.medium.baseUrl, /google/)
  assert.doesNotMatch(JSON.stringify(now), /anthropic/, 'the second replaces the first')
}

await close()
console.log('mailbox: ok')
process.exit(0)
