// A voice conversation cut off while the page was hidden carries on by
// itself, once; and a conversation going on keeps a phone from locking --
// `voice.svelte.ts`, `state.svelte.ts`, on the mock backend's scripted voice.

import { load, makeCheck, stubBrowser } from './harness.mjs'

const listeners = []
const doc = {
  visibilityState: 'visible',
  querySelector: () => null,
  documentElement: {
    style: { setProperty: () => {} },
    classList: { toggle: () => {} },
    setAttribute: () => {},
    removeAttribute: () => {},
    toggleAttribute: () => {},
  },
  addEventListener: (type, fn) => {
    if (type === 'visibilitychange') listeners.push(fn)
  },
  removeEventListener: () => {},
}
stubBrowser({
  window: globalThis,
  localStorage: true,
  // A finger for a pointer, whatever else is asked: `phone.on` is set by
  // hand below, and `fine` turns the finger into a mouse.
  matchMedia: (query) => ({
    matches: query === '(pointer: coarse)' && !globalThis.__finePointer,
    addEventListener: () => {},
    removeEventListener: () => {},
  }),
  document: doc,
  navigator: { userAgent: 'node', language: 'en-GB' },
  location: new URL('http://localhost/?unlocked=1'),
  createObjectURL: () => 'blob:stub',
})
// Node's own `navigator` and `document` may predate the stubs.
globalThis.document = doc

const {
  modules: [voiceModule, agentModule, stateModule, mockVoice, phoneModule, lockModule],
  close,
} = await load(
  [
    '/src/lib/voice/voice.svelte.ts',
    '/src/lib/assistant/agent.svelte.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/mock/mock-voice.ts',
    '/src/lib/phone/phone.svelte.ts',
    '/src/lib/phone/applock.svelte.ts',
  ],
  { svelte: true },
)
const { voice } = voiceModule
const { agent } = agentModule
const { app } = stateModule
const { mockVoiceEmit } = mockVoice
const { phone } = phoneModule
const { check, ok, finish } = makeCheck()

async function until(condition, ms = 6000) {
  const stop = Date.now() + ms
  while (!condition() && Date.now() < stop) await new Promise((r) => setTimeout(r, 20))
  return condition()
}
function page(state) {
  doc.visibilityState = state
  for (const fn of listeners) fn()
}

await app.start()
agent.conversationId = 'conv-1'

// ── a talking assistant keeps a phone awake, and nothing else does ────────

check('nothing talking, nothing held', app.keepsAwake(), false)
phone.on = false
await voice.start()
ok('it listens', await until(() => voice.state === 'listening'))
check('not on a desktop: the idle lock is the idle lock', app.keepsAwake(), false)
phone.on = true
globalThis.__finePointer = true
check('a computer window laid out narrow is not a phone', app.keepsAwake(), false)
globalThis.__finePointer = false
check('on a phone, a conversation counts as being there', app.keepsAwake(), true)
const off = app.keepAwakeWhile(() => false)
off()
await voice.stop()
ok('it ends', await until(() => !voice.active))
check('and no longer holds', app.keepsAwake(), false)

// ── cut off while hidden: carried on, once ───────────────────────────────

await voice.start()
ok('listening again', await until(() => voice.state === 'listening'))
await voice.toggleMute()
check('muted', voice.muted, true)

page('hidden')
mockVoiceEmit({ type: 'ended', error: 'The connection to the computer was lost.' })
check('ended, with no error shown', [voice.active, voice.error], [false, null])
// Not while hidden: one cut off in a pocket is not somebody there, and the
// vault locks as it would. Only the first seconds after the page wakes count.
check('not held awake while hidden and waiting', app.keepsAwake(), false)

page('visible')
ok('it starts again by itself', await until(() => voice.active))
ok('keeping the microphone off', await until(() => voice.muted))
ok('and listening', await until(() => voice.state === 'listening'))

// Cut off again at once: tried in this hiding already, so the error is shown.
mockVoiceEmit({ type: 'ended', error: 'The connection to the computer was lost.' })
await new Promise((r) => setTimeout(r, 50))
check(
  'no second try in the same hiding',
  [voice.active, voice.error],
  [false, 'The connection to the computer was lost.'],
)
check('and nothing is held', app.keepsAwake(), false)

// A new hiding is a new try.
await voice.start()
ok('started', await until(() => voice.state === 'listening'))
page('hidden')
page('visible')
page('hidden')
mockVoiceEmit({ type: 'ended', error: 'The connection to the computer was lost.' })
page('visible')
ok('carried on in the next hiding', await until(() => voice.active))
ok('listening', await until(() => voice.state === 'listening'))

// ── what never carries on ─────────────────────────────────────────────────

// An end that was not an error.
page('hidden')
mockVoiceEmit({ type: 'ended', error: null })
page('visible')
await new Promise((r) => setTimeout(r, 50))
check('a clean end', voice.active, false)

// Stopped by the person.
await voice.start()
ok('started', await until(() => voice.state === 'listening'))
page('hidden')
await voice.stop()
page('visible')
await new Promise((r) => setTimeout(r, 100))
check('stopped by the person', voice.active, false)

// Another conversation is open by then.
await voice.start()
ok('started', await until(() => voice.state === 'listening'))
page('hidden')
mockVoiceEmit({ type: 'ended', error: 'lost' })
agent.conversationId = 'conv-2'
page('visible')
await new Promise((r) => setTimeout(r, 50))
check(
  'another conversation: not carried on, and says why it ended',
  [voice.active, voice.error],
  [false, 'lost'],
)
agent.conversationId = 'conv-1'

// On a computer: a microphone that came on by itself would be a surprise.
phone.on = false
await voice.start()
ok('started', await until(() => voice.state === 'listening'))
page('hidden')
mockVoiceEmit({ type: 'ended', error: 'lost' })
page('visible')
await new Promise((r) => setTimeout(r, 50))
check('a computer shows why, and stays off', [voice.active, voice.error], [false, 'lost'])
phone.on = true

// The app lock's cover is up: not until the person has shown who they are.
const { appLock } = lockModule
await voice.start()
ok('started', await until(() => voice.state === 'listening'))
page('hidden')
mockVoiceEmit({ type: 'ended', error: 'lost' })
appLock.view = { seq: 1, on: true, afterSeconds: 0, locked: true }
check('covered', appLock.covered, true)
page('visible')
await new Promise((r) => setTimeout(r, 50))
check('nothing starts behind the cover', voice.active, false)
appLock.view = null
page('visible')
ok('and it carries on once it is down', await until(() => voice.state === 'listening'))
await voice.stop()
await until(() => !voice.active)

// A lock.
await voice.start()
ok('started', await until(() => voice.state === 'listening'))
page('hidden')
mockVoiceEmit({ type: 'ended', error: 'lost' })
await app.lockScreen()
page('visible')
await new Promise((r) => setTimeout(r, 50))
check('a lock never carries on', voice.active, false)

await close()
finish('voice-resume-store')
process.exit(process.exitCode ?? 0)
