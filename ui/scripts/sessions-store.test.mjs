// Behaviour checks for `sessions.svelte.ts`, driven through the mock backend
// (`mock-sessions.ts`): a press shows at once, what is pressed with no signal
// is kept and sent, a sitting that has gone takes its presses with it, the
// newer copy wins, and the lock forgets what the vault held.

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
  modules: [sessionsModule, stateModule, apiModule, typesModule, pressModule, notifyModule],
  close,
} = await load(
  [
    '/src/lib/sessions/sessions.svelte.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/api.ts',
    '/src/lib/types.ts',
    '/src/lib/sessions/press.ts',
    '/src/lib/ui/notify.svelte.ts',
  ],
  { svelte: true },
)
const { sessions } = sessionsModule
const { app } = stateModule
const { pillPress } = pressModule
const { api } = apiModule
const { VaultError } = typesModule
const { notify } = notifyModule

const UNSENT = 'jatayu.sessions.unsent'
const unsent = () => JSON.parse(stored.get(UNSENT) ?? '[]')
const tick = () => new Promise((r) => setTimeout(r, 20))
/** The mock takes a moment to answer. */
async function until(what, condition) {
  for (let i = 0; i < 200; i++) {
    if (condition()) return
    await tick()
  }
  assert.fail(`never happened: ${what}`)
}
const set = (s, n) => s.steps.filter((step) => step.kind === 'set')[n]

await app.start()
assert.equal(app.screen, 'main', 'the mock vault should open unlocked')

await sessions.refresh()
const row = sessions.overview.saved.find((r) => r.name === 'Workout A')
assert.ok(row, 'the seed has Workout A')

const started = await sessions.start(row.from)
assert.equal(sessions.place, 'now')
assert.equal(sessions.front.id, started.id)
await sessions.refresh()

// ── a press shows before it has been answered ───────────────────────

const act = api.actOnSitting
let release
api.actOnSitting = async (...args) => {
  await new Promise((r) => (release = r))
  return act(...args)
}
sessions.done()
assert.equal(set(sessions.front, 0).state, 'done', 'at once')
assert.equal(sessions.waiting, 1)
release()
await until('answered', () => sessions.waiting === 0)
assert.equal(set(sessions.front, 0).state, 'done')

// ── with no signal it is kept, and sent later ───────────────────────

const unreachable = async () => {
  throw new VaultError('unreachable', 'no signal')
}
api.actOnSitting = unreachable
sessions.skip() // the rest
sessions.done()
await tick()
assert.equal(set(sessions.front, 1).state, 'done')
assert.equal(sessions.waiting, 2)
assert.equal(unsent().length, 2, 'written down')

// A computer that is asleep lets the wait run out, which is no answer either.
api.actOnSitting = async () => {
  throw new VaultError('network', 'timed out')
}
sessions.more(30)
await sessions.refresh()
await tick()
assert.ok(sessions.waiting >= 2, 'kept as well')
const waited = sessions.waiting
api.actOnSitting = unreachable

// Words are never written down: they are sent or refused at once.
sessions.say({ effort: 7 })
sessions.say({ felt: 'Heavy going' })
await sessions.finish()
await sessions.refresh()
await tick()
assert.ok(sessions.front, 'still under way')
assert.equal(sessions.waiting, waited)
assert.ok(!stored.get(UNSENT).includes('Heavy'))
assert.deepEqual(
  [sessions.ending.effort, sessions.ending.felt],
  [7, 'Heavy going'],
  'what was typed is still there to be sent',
)

// A lock screen is not told what may yet be refused.
const shown = sessions.standing.rev
let refuse
api.actOnSitting = () => new Promise((_, no) => (refuse = no))
const [squat] = sessions.front.exercises
sessions.press({
  type: 'change',
  change: { exercises: [{ id: squat.id, name: squat.name, sets: 5, reps: 5, weightKg: 20 }] },
})
assert.equal(sessions.front.exercises.length, 1, 'at once, here')
assert.ok(sessions.standing.exercises.length > 1, 'and not there')
await until('sent', () => refuse)
refuse(new VaultError('unreachable', 'no signal'))
await until('refused', () => sessions.front.exercises.length > 1)
assert.equal(sessions.standing.rev, shown)

const batches = []
api.actOnSitting = (id, acts) => {
  batches.push(acts.length)
  return act(id, acts)
}
sessions.done()
await until('all sent', () => sessions.waiting === 0)
assert.deepEqual(batches, [waited + 1], 'all that waited, in one call')
assert.equal(stored.has(UNSENT), false)

// ── the higher rev wins ─────────────────────────────────────────────

const rev = sessions.front.rev
const overview = api.sessionsOverview
api.sessionsOverview = async () => {
  const answer = await overview()
  return { ...answer, open: answer.open.map((s) => ({ ...s, rev: 0, name: 'Stale' })) }
}
await sessions.refresh()
assert.equal(sessions.front.rev, rev)
assert.equal(sessions.front.name, 'Workout A')
api.sessionsOverview = overview

// ── what is entered goes with whichever Done is pressed ─────────────

const asked = (kind) =>
  sessions.front.steps.find((s) => s.id === sessions.front.current)?.kind === kind
if (asked('rest')) sessions.done()
const lifting = sessions.front.current
sessions.enter({ did: { reps: 3 } })
pillPress('done')
assert.equal(sessions.front.steps.find((s) => s.id === lifting).did.reps, 3)
assert.deepEqual(sessions.entered, { did: {}, answer: '' }, 'the next starts from what it asks')
await until('sent', () => sessions.waiting === 0)
const workout = sessions.front.id

const line = { what: 'One line', ask: { to: 'journal' } }
const weigh = { what: 'Weight', ask: { to: 'tracker', id: 'trk-weight' } }
await sessions.start({ type: 'steps', name: 'Evening', steps: [line, weigh, { what: 'Bed' }] })
const stepNow = () => sessions.front.steps.find((s) => s.id === sessions.front.current).what
sessions.close()
pillPress('done')
assert.equal(stepNow(), 'One line', 'a question is not passed by unseen')
assert.ok(sessions.expanded, 'it is shown instead')
sessions.enter({ answer: ' A long walk. ' })
sessions.close()
pillPress('done')
assert.equal(sessions.front.steps[0].did.text, 'A long walk.')
sessions.enter({ answer: 'heavy' })
sessions.done()
assert.equal(stepNow(), 'Weight', 'not a number, and said so')
sessions.enter({ answer: '72,5' })
sessions.done()
assert.equal(sessions.front.steps[1].did.value, 72.5)
await sessions.drop()
await until('thrown away', () => sessions.front?.id === workout)

// ── a clock stopped from the bar closes nothing else ────────────────

await sessions.clockOn({ type: 'adhoc' }, 'Reading')
await sessions.startNew()
await sessions.stopClock()
await until('stopped', () => sessions.front?.id === workout)
assert.equal(sessions.place, 'saved', 'a session half written stays open')
assert.ok(sessions.editing)

// ── a list is saved once ────────────────────────────────────────────

const packing = { type: 'steps', name: 'Packing', steps: [{ what: 'Socks' }, { what: 'Shoes' }] }
await sessions.look(packing)
assert.ok(sessions.canKeep(sessions.ready.from))
await Promise.all([sessions.keep(sessions.ready.sitting), sessions.keep(sessions.ready.sitting)])
assert.ok(!sessions.canKeep(packing), 'whichever screen asks')
assert.equal(sessions.overview.saved.filter((r) => r.name === 'Packing').length, 1)

// ── a saved one is kept as it is changed ────────────────────────────

/** Long enough for the wait after a change, and the mock's answer. */
const settled = () => new Promise((r) => setTimeout(r, 900))
await sessions.startNew()
const fresh = sessions.editing.id
const held = async () => (await api.savedSessions()).find((s) => s.id === fresh)
sessions.change((s) => (s.name = 'Unpacking'))
await settled()
assert.equal(await held(), undefined, 'not with a name alone')
assert.equal(sessions.startable, false)
sessions.change((s) => (s.steps[0].what = 'Open the case'))
assert.equal(await held(), undefined, 'not before the wait is over')
await until('kept', () => sessions.stored)
assert.equal((await held()).steps.length, 1)

sessions.change((s) => void s.steps.push({ what: '' }))
await settled()
assert.equal((await held()).steps.length, 1, 'a blank step is not sent')
assert.equal(sessions.editing.steps.length, 2, 'and stays on the screen')

sessions.change((s) => (s.steps[1].what = 'Hang the coats'))
sessions.removeStep(0)
assert.deepEqual(
  sessions.editing.steps.map((s) => s.what),
  ['Hang the coats'],
)
notify.toasts.find((t) => t.key === 'session-step-gone').action.run()
assert.deepEqual(
  sessions.editing.steps.map((s) => s.what),
  ['Open the case', 'Hang the coats'],
  'and put back where it was',
)

await sessions.adjust()
assert.equal(sessions.place, 'today')
assert.ok(sessions.ready)
sessions.backFromToday()
assert.equal(sessions.place, 'saved')
assert.equal(sessions.ready, null)

await sessions.remove(fresh)
assert.equal(sessions.editing, null)
assert.ok(!sessions.overview.saved.some((r) => r.from.id === fresh))
await sessions.openSaved(fresh)
assert.equal(sessions.editing, null, 'one that was deleted is not opened')

// ── a task ticked is another list for today ─────────────────────────

let reads = 0
api.sessionsOverview = () => {
  reads++
  return overview()
}
sessions.noteChange('task')
sessions.noteChange('task')
sessions.noteChange('note')
await until('read again', () => reads > 0)
assert.equal(reads, 1, 'once for a run of them')
api.sessionsOverview = overview

// ── the lock forgets what the vault held ────────────────────────────

api.actOnSitting = unreachable
sessions.skip()
await tick()
assert.equal(sessions.waiting, 1)
await sessions.openSaved(sessions.overview.saved[0].from.id)
assert.ok(sessions.editing)
await app.lock()
assert.equal(sessions.editing, null)
assert.equal(sessions.open.length, 0)
assert.equal(sessions.front, null)
assert.equal(sessions.overview, null)
assert.equal(sessions.waiting, 0)
assert.equal(sessions.expanded, false)
assert.equal(unsent().length, 1, 'what waits has no words in it, and is still to be sent')

// ── one that has gone takes its presses with it ─────────────────────

await app.unlock('jatayu')
assert.equal(app.screen, 'main')
api.actOnSitting = async () => {
  throw new VaultError('not_found', 'gone')
}
await sessions.refresh()
await until('dropped', () => unsent().length === 0)
assert.equal(sessions.waiting, 0)

// The lock stops the clock and the retry, so that nothing is left running.
await app.lock()
await close()
console.log('sessions-store: all checks passed')
process.exit(0)
