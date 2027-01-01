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
  modules: [
    sessionsModule,
    stateModule,
    apiModule,
    typesModule,
    pressModule,
    notifyModule,
    goModule,
  ],
  close,
} = await load(
  [
    '/src/lib/sessions/sessions.svelte.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/api.ts',
    '/src/lib/types.ts',
    '/src/lib/sessions/press.ts',
    '/src/lib/ui/notify.svelte.ts',
    '/src/lib/sessions/go.ts',
  ],
  { svelte: true },
)
const { sessions } = sessionsModule
const { app } = stateModule
const { pillPress } = pressModule
const { api } = apiModule
const { VaultError } = typesModule
const { notify } = notifyModule
const { openSessionsPage } = goModule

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

// ── a Finish with words waits on its screen until the vault has it ───

api.actOnSitting = unreachable
sessions.say({ effort: 7 })
sessions.say({ felt: 'Heavy going' })
await sessions.finish()
await sessions.refresh()
await tick()
assert.ok(sessions.front, 'still under way')
assert.equal(sessions.waiting, 1)
assert.ok(sessions.closing && sessions.away, 'and said to be waiting')
assert.ok(sessions.standing, 'the lock screen is told nothing of it')
await sessions.finish()
assert.equal(sessions.waiting, 1, 'pressed again, it is the same one')
assert.equal(stored.has(UNSENT), false, 'words are never written down')
assert.deepEqual(
  [sessions.ending.effort, sessions.ending.felt],
  [7, 'Heavy going'],
  'what was typed is still on the screen',
)
// Sent by itself, with nobody pressing anything, and the next session begins.
const ended = sessions.front.id
api.actOnSitting = act
await until('finished', () => !sessions.open.some((s) => s.id === ended))
assert.ok(!sessions.closing && !sessions.away)
assert.deepEqual(sessions.ending, { effort: null, felt: '' })
assert.equal(sessions.expanded, false, 'its screen is put away')
assert.equal(stored.has(UNSENT), false)
const felt = (await api.sitting(ended)).felt
assert.equal(felt, 'Heavy going')
await sessions.start(row.from)

// ── what was pressed on a phone's lock screen is done here too ──────

const pressed = { op: 'lock-1', at: new Date().toISOString(), sitting: sessions.front.id }
const outside = [{ ...pressed, act: { type: 'done', step: sessions.front.current } }]
api.actOnSitting = unreachable
sessions.pressedOutside(outside)
sessions.pressedOutside(outside)
assert.equal(set(sessions.front, 0).state, 'done', 'before the vault has answered')
assert.equal(sessions.waiting, 1)
// The phone's shell gets through first, and this copy counts for nothing more.
const told = await act(pressed.sitting, outside)
sessions.heard(told)
api.actOnSitting = act
await until('sent', () => sessions.waiting === 0)
assert.equal(sessions.front.rev, told.rev)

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

// ── the vault trims what it keeps, and the screen is left alone ─────

const inVault = async (id) => (await api.savedSessions()).find((s) => s.id === id)
const whats = (s) => s.steps.map((step) => step.what)
await sessions.startNew()
const one = sessions.editing.id
sessions.change((s) => {
  s.name = 'Evenings '
  s.look = 'windDown'
  s.rounds = 2
  s.steps[0].what = 'Breathe '
})
await until('kept the first time', () => sessions.stored)
await sessions.refresh()
assert.equal(sessions.editing.name, 'Evenings ', 'our own save is no change')
assert.deepEqual(whats(sessions.editing), ['Breathe '])
assert.deepEqual(whats(await inVault(one)), ['Breathe'])

sessions.change((s) => void s.steps.push({ what: '' }))
await settled()
await sessions.refresh()
assert.deepEqual(whats(sessions.editing), ['Breathe ', ''], 'a blank step stays')

// Typed while a save is on its way: the vault has it, and has not answered.
const save = api.saveSavedSession
let answer
api.saveSavedSession = async (session) => {
  const held = await save(session)
  await new Promise((r) => (answer = r))
  return held
}
sessions.change((s) => (s.steps[1].what = 'Stretch'))
await until('sent', () => answer)
await sessions.refresh()
assert.deepEqual(whats(sessions.editing), ['Breathe ', 'Stretch'])
sessions.change((s) => (s.steps[1].what = 'Stretch out '))
api.saveSavedSession = save
answer()
await settled()
await sessions.refresh()
assert.deepEqual(whats(sessions.editing), ['Breathe ', 'Stretch out '])
assert.deepEqual(whats(await inVault(one)), ['Breathe', 'Stretch out'], 'the later one is kept')

// Changed on another device, with nothing unsaved here.
const theirs = await inVault(one)
await save({ ...theirs, rounds: 3, steps: [...theirs.steps, { what: 'From the phone' }] })
await sessions.refresh()
await until('arrived', () => sessions.editing.rounds === 3)
assert.deepEqual(whats(sessions.editing), ['Breathe', 'Stretch out', 'From the phone'])
assert.equal(sessions.editing.look, 'windDown')
assert.equal(sessions.editing.id, one)

// ── a step taken out comes back, whatever is open by then ───────────

const undo = () => notify.toasts.find((t) => t.key === 'session-step-gone').action.run()
sessions.removeStep(0)
sessions.close()
undo()
await settled()
assert.deepEqual(whats(await inVault(one)), ['Breathe', 'Stretch out', 'From the phone'])
assert.equal(sessions.expanded, false, 'and nothing is opened for it')

await sessions.openSaved(one)
sessions.removeStep(2)
sessions.change((s) => void s.steps.splice(0, 1))
await sessions.startNew()
undo()
await settled()
assert.deepEqual(
  whats(await inVault(one)),
  ['Stretch out', 'From the phone'],
  'at the end of a list that is shorter now',
)
assert.equal(sessions.stored, false, 'the other one stays open')

await sessions.openSaved(one)
sessions.removeStep(0)
sessions.close()
await sessions.openSaved(one)
undo()
assert.deepEqual(whats(sessions.editing), ['Stretch out', 'From the phone'], 'on the screen')
await settled()

// With no name the removal can't be kept, so there is nothing to put back.
sessions.change((s) => (s.name = ''))
sessions.removeStep(0)
sessions.close()
undo()
await settled()
assert.deepEqual(whats(await inVault(one)), ['Stretch out', 'From the phone'], 'not twice')
await sessions.remove(one)

// ── changing today and finishing outlast the screen that draws them ──

sessions.bring(workout)
sessions.changeToday({ type: 'add' })
assert.equal(sessions.place, 'today')
assert.equal(sessions.changing.id, workout)
sessions.draft = { sitting: workout, adding: 'Stretch' }
sessions.backFromToday()
assert.equal(sessions.place, 'now')
assert.equal(sessions.changing, null)
assert.equal(sessions.draft, null)
sessions.finishing = workout
sessions.bring(workout)
assert.equal(sessions.finishing, workout, 'the same one stays as it was')
sessions.changeToday(null)
sessions.draft = { sitting: workout, adding: 'Stretch' }
sessions.close()
assert.equal(sessions.finishing, null)
assert.equal(sessions.changing, null)
assert.equal(sessions.draft, null)

// ── shut while it is being read again, it stays shut ────────────────

const showing = sessions.show()
assert.ok(sessions.expanded, 'at once')
sessions.close()
await showing
assert.equal(sessions.expanded, false)

// ── with Tasks put away the pane lists them ─────────────────────────

const setup = app.setup
app.setup = { done: [], skipped: [], finished: true, ...setup, appsOff: ['todo'] }
await openSessionsPage()
assert.ok(sessions.expanded)
assert.equal(sessions.place, 'list')
sessions.close()
app.setup = setup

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

// ── an older reading does not undo a newer one ──────────────────────

await sessions.openSaved(sessions.overview.saved[0].from.id)
assert.ok(sessions.editing)
const readSaved = api.savedSessions
let letGo
api.savedSessions = async () => {
  await new Promise((r) => (letGo = r))
  return readSaved()
}
const older = sessions.refresh()
await until('asked for', () => letGo)
api.savedSessions = readSaved
api.sessionsOverview = async () => ({ ...(await overview()), open: [] })
await sessions.refresh()
assert.equal(sessions.open.length, 0)
api.sessionsOverview = overview
letGo()
await older
assert.equal(sessions.open.length, 0, 'the older one had it open')
await sessions.refresh()
assert.ok(sessions.open.length > 0)
sessions.close()

// ── warming up ──────────────────────────────────────────────────────

await sessions.start({ type: 'workout', id: 'routine:workout-b' })
const step = () => sessions.front.steps.find((s) => s.id === sessions.front.current)
const warmUps = () =>
  sessions.front.steps.filter((s) => s.kind === 'set' && s.warmup && s.exercise === 1)
const had = warmUps().length
assert.ok(had > 0, 'a heavy bar is worked up to')
assert.ok(step().warmup)
assert.ok(sessions.canAddWarmUp)

sessions.skipWarmUp()
assert.ok(!step().warmup)
assert.equal(step().n, 1)
assert.ok(warmUps().every((s) => s.state === 'skipped'))

sessions.addWarmUp()
await until('sent', () => sessions.waiting === 0)
assert.equal(warmUps().length, had + 1)
assert.ok(step().warmup, 'it comes before the set that was next')

const pounds = (kg) => kg / 0.45359237
const inFives = () =>
  warmUps()
    .filter((s) => s.state === 'waiting')
    .every(
      (s) =>
        Math.abs(pounds(s.amount.weightKg) / 5 - Math.round(pounds(s.amount.weightKg) / 5)) < 1e-6,
    )
sessions.platesChanged(true)
await until('sent', () => sessions.waiting === 0)
assert.ok(sessions.front.exercises[0].ramp.pounds)
assert.ok(inFives(), 'rounded to the plates')
assert.equal(warmUps().length, had + 1)
const unchanged = sessions.front.rev
sessions.platesChanged(true)
assert.equal(sessions.waiting, 0, 'nothing to say')
assert.equal(sessions.front.rev, unchanged)

sessions.togglePause()
sessions.platesChanged(false)
await until('sent', () => sessions.waiting === 0)
assert.ok(!sessions.front.exercises[0].ramp.pounds)
assert.ok(sessions.front.pausedAt, 'switching the unit does not go on from a pause')
sessions.togglePause()

sessions.skipWarmUp()
sessions.done()
assert.ok(!sessions.canAddWarmUp, 'not once a set that counts is done')
await until('sent', () => sessions.waiting === 0)
await sessions.drop()

// ── a stretch, and how it is done ───────────────────────────────────

const stretch = await sessions.start({ type: 'kit', id: 'stretch' })
assert.equal(stretch.look, 'stretch')
assert.equal(stretch.activity, 'flexibility')
assert.ok(Date.parse(step().seconds && sessions.front.clock.startedAt) > Date.now())
assert.ok(!sessions.canAddWarmUp)
const [cat] = stretch.exercises
assert.ok((await api.howTo(cat.name, cat.exercise)).exercise.cues.length >= 3)
assert.equal((await api.howTo(cat.name, cat.exercise)).video, null)
assert.equal((await api.howTo('Dim the lights')).exercise, null)
const video = await api.howToVideo(cat.name, cat.exercise)
assert.deepEqual((await api.howTo(cat.name, cat.exercise)).video, video)
assert.notEqual((await api.howToVideo(cat.name, cat.exercise, true)).url, video.url)
await sessions.drop()

// ── the lock forgets what the vault held ────────────────────────────

api.actOnSitting = unreachable
sessions.skip()
await tick()
assert.equal(sessions.waiting, 1)
await sessions.openSaved(sessions.overview.saved[0].from.id)
assert.ok(sessions.editing)
sessions.changing = { intent: null, id: workout }
sessions.draft = { sitting: workout, adding: 'Words of mine' }
sessions.finishing = workout
await app.lock()
assert.equal(sessions.editing, null)
assert.equal(sessions.changing, null)
assert.equal(sessions.draft, null)
assert.equal(sessions.finishing, null)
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

// ── a Finish that waits outlives a lock, for the same vault only ─────

const path = app.status.path
for (const same of [false, true]) {
  api.actOnSitting = act
  await sessions.start(row.from)
  const { id } = sessions.front
  api.actOnSitting = unreachable
  sessions.say({ effort: 6, felt: 'Came out clean' })
  await sessions.finish()
  await app.lock()
  assert.deepEqual([sessions.waiting, sessions.ending.felt], [0, ''], 'nothing of it is shown')
  assert.ok(![...stored.values()].some((kept) => kept.includes('Came out')), 'nor written down')
  const sent = []
  api.actOnSitting = async (...args) => {
    sent.push(args)
    return act(...args)
  }
  await app.unlock('jatayu')
  app.status = { ...app.status, path: same ? path : '/somebody/else' }
  await sessions.refresh()
  if (same) {
    await until('finished', () => !sessions.open.some((s) => s.id === id))
    assert.equal((await api.sitting(id)).felt, 'Came out clean')
  } else {
    await tick()
    assert.deepEqual(sent, [], 'another vault is told nothing')
    app.status = { ...app.status, path }
    api.actOnSitting = act
    await sessions.drop()
  }
}

// The lock stops the clock and the retry, so that nothing is left running.
await app.lock()
await close()
console.log('sessions-store: all checks passed')
process.exit(0)
