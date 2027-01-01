// Behaviour checks for `howto.svelte.ts`: how a thing is done is read once and
// kept, one question is out at a time, a refusal is kept as its sentence,
// "another" asks for another, the lock forgets it all, and hiding the cues
// stays.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

const stored = new Map()
stubBrowser({
  window: globalThis,
  localStorage: {
    getItem: (key) => stored.get(key) ?? null,
    setItem: (key, value) => void stored.set(key, String(value)),
    removeItem: (key) => void stored.delete(key),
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
  createObjectURL: () => 'blob:stub',
})
Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'node', language: 'en-US' },
  configurable: true,
})

const {
  modules: [howtoModule, stateModule, apiModule, typesModule],
  close,
} = await load(
  [
    '/src/lib/sessions/howto.svelte.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/api.ts',
    '/src/lib/types.ts',
  ],
  { svelte: true },
)
const { howto } = howtoModule
const { app } = stateModule
const { api } = apiModule
const { VaultError } = typesModule

await app.start()
assert.equal(app.screen, 'main', 'the mock vault should open unlocked')

const card = (id) => ({ url: `https://youtu.be/${id}`, title: id, site: 'YouTube' })
let reads = 0
api.howTo = async (what) => {
  reads++
  const exercise = { name: what, cues: ['Brace'] }
  return { exercise, lines: [], video: null, search: what, looking: false }
}
const asked = []
let answer
api.howToVideo = (what, exercise, another) => {
  asked.push([what, exercise, another])
  return new Promise((resolve, reject) => (answer = { resolve, reject }))
}

// ── read once, and kept ─────────────────────────────────────────────
assert.equal(howto.of('Squat', 'squat').read, false)
await Promise.all([howto.read('Squat', 'squat'), howto.read('Squat', 'squat')])
await howto.read('Squat', 'squat')
assert.equal(reads, 1)
assert.deepEqual(howto.of('Squat', 'squat').exercise.cues, ['Brace'])
await howto.read('Squat', null)
assert.equal(reads, 2, 'a step of the same words is not the exercise')

// ── one question out at a time ──────────────────────────────────────
const first = howto.find('Squat', 'squat')
await howto.find('Squat', 'squat')
assert.equal(asked.length, 1)
assert.equal(howto.of('Squat', 'squat').busy, true)
answer.resolve(card('one'))
await first
assert.equal(howto.of('Squat', 'squat').busy, false)
assert.equal(howto.of('Squat', 'squat').video.title, 'one')

// ── another, refused, then tried again ──────────────────────────────
const second = howto.find('Squat', 'squat', true)
assert.deepEqual(asked.at(-1), ['Squat', 'squat', true])
answer.reject(new VaultError('not_found', 'YouTube has no other video of this.'))
await second
const refused = howto.of('Squat', 'squat')
assert.equal(refused.error, 'YouTube has no other video of this.')
assert.equal(refused.another, true)
assert.equal(refused.video.title, 'one', 'the one there stays')
const third = howto.find('Squat', 'squat', refused.another)
assert.equal(howto.of('Squat', 'squat').error, '')
answer.resolve(card('two'))
await third
assert.equal(howto.of('Squat', 'squat').video.title, 'two')

// ── a read that failed is asked again ───────────────────────────────
const working = api.howTo
api.howTo = async () => {
  throw new VaultError('network', 'no')
}
await howto.read('Press', 'press')
assert.equal(howto.of('Press', 'press').read, true)
assert.equal(howto.of('Press', 'press').exercise, null)
api.howTo = working
await howto.read('Press', 'press')
assert.equal(howto.of('Press', 'press').exercise.name, 'Press')

// ── what is being looked up is read again, and a start makes it stale ─
let looking = true
api.howTo = async () => {
  reads++
  const lines = looking ? [] : ['Brace']
  return { exercise: null, lines, video: null, search: 'hold a plank', looking }
}
const later = []
const wait = globalThis.setTimeout
globalThis.setTimeout = (run) => later.push(run)
await howto.read('Plank', null)
assert.equal(howto.of('Plank', null).looking, true)
looking = false
assert.equal(later.length, 1)
later[0]()
globalThis.setTimeout = wait
await new Promise((r) => setTimeout(r, 0))
assert.deepEqual(howto.of('Plank', null).lines, ['Brace'])
assert.equal(howto.of('Plank', null).looking, false)
assert.equal(later.length, 1, 'known now, so not again')
const once = reads
await howto.read('Plank', null)
assert.equal(reads, once)
howto.stale()
await howto.read('Squat', 'squat')
assert.equal(reads, once, 'one with a video is as good as it was')
await howto.read('Plank', null)
assert.equal(reads, once + 1)

// ── a computer with an older Jatayu says nothing of lines ───────────
api.howTo = async () => ({ exercise: null, video: null })
await howto.read('Lunge', null)
assert.deepEqual(howto.of('Lunge', null).lines, [])
assert.equal(howto.of('Lunge', null).looking, false)
api.howTo = working

// ── hidden stays hidden ─────────────────────────────────────────────
assert.equal(howto.shown, true)
howto.shown = false
assert.equal(stored.get('jatayu.sessions.cues'), 'off')

// ── the lock forgets, and nothing lands after it ────────────────────
const late = howto.find('Squat', 'squat', true)
await app.lock()
assert.equal(howto.of('Squat', 'squat').read, false)
answer.resolve(card('late'))
await late
assert.equal(howto.of('Squat', 'squat').video, null)
await app.unlock('jatayu')
const before = reads
await howto.read('Squat', 'squat')
assert.equal(reads, before + 1)

await app.lock()
await close()
console.log('howto: all checks passed')
process.exit(0)
