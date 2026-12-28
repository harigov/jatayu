// The words and numbers every surface says about a session:
// `lib/sessions/sessions.ts`.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({ localStorage: true })
Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'node', language: 'en-US', languages: ['en-US'] },
  configurable: true,
})

const { module: words, close } = await load('/src/lib/sessions/sessions.ts')

const at = (seconds) => new Date(Date.UTC(2026, 11, 28, 18, 0, seconds)).toISOString()
const now = (seconds) => Date.parse(at(seconds))

const set = (id, n, state = 'waiting') => ({
  id,
  kind: 'set',
  what: 'Squat',
  exercise: 1,
  n,
  of: 5,
  amount: { reps: 5, weightKg: 60 },
  state,
})
const rest = { id: 2, kind: 'rest', what: 'Rest', exercise: 1, n: 1, of: 1, seconds: 180 }

const exercise = {
  id: 1,
  name: 'Squat',
  measure: 'weightReps',
  planned: { sets: 5, reps: 5, weightKg: 80 },
  restSeconds: 180,
  eased: true,
}

const workout = {
  id: 's',
  name: 'Workout A',
  look: 'workout',
  from: { type: 'workout', id: 'a' },
  steps: [set(1, 1, 'done'), { ...rest, state: 'waiting' }, set(3, 2)],
  exercises: [exercise],
  current: 2,
  clock: { startedAt: at(0), endsAt: at(180), seconds: 180 },
  startedAt: at(0),
  pausedSeconds: 0,
  lastAt: at(0),
  rev: 1,
  updatedAt: at(0),
}

// ── clocks ──────────────────────────────────────────────────────────

assert.equal(words.clockWords(134), '2:14')
assert.equal(words.clockWords(3734), '1:02:14')
assert.equal(words.clockLeft(workout, now(46)), 134)
assert.equal(words.clockLeft(workout, now(500)), 0, 'never below nothing')
assert.equal(words.overBy(workout, now(500)), null, 'a rest ends by itself')
assert.equal(words.elapsedSeconds({ ...workout, pausedSeconds: 10 }, now(70)), 60)
assert.equal(words.elapsedSeconds({ ...workout, pausedAt: at(30) }, now(70)), 30)

const focus = {
  ...workout,
  look: 'focus',
  steps: [{ id: 1, kind: 'do', what: 'Focus', n: 2, of: 4, seconds: 60, state: 'waiting' }],
  exercises: undefined,
  current: 1,
  clock: { startedAt: at(0), endsAt: at(60), seconds: 60 },
}
assert.equal(words.overBy(focus, now(72)), 12)

// ── steps ───────────────────────────────────────────────────────────

assert.equal(words.amountWords({ reps: 5, weightKg: 60 }, 'kg'), '60 kg × 5')
assert.equal(words.amountWords({ seconds: 45 }, 'kg'), '45 s')
assert.equal(words.amountWords({ metres: 5000 }, 'kg'), '5 km')
assert.equal(words.amountWords({ reps: 5, weightKg: 45.359237 }, 'lb'), '100 lb × 5')

assert.equal(words.stepTitle(workout, workout.steps[2]), 'Squat')
assert.equal(words.stepPlace(workout, workout.steps[2]), 'Set 2 of 5')
assert.equal(words.stepPlace(focus, focus.steps[0]), 'Round 2 of 4')
assert.equal(words.progressWords(workout), '1 of 2 sets done')

assert.deepEqual(words.pillWords(workout, now(46), 'kg'), {
  title: 'Rest',
  note: '2:14',
  action: 'skipRest',
})
assert.deepEqual(words.pillWords({ ...workout, current: 3, clock: undefined }, now(46), 'kg'), {
  title: 'Squat',
  note: 'set 2 of 5 · 60 kg × 5',
  action: 'done',
})
assert.equal(
  words.pillWords({ ...workout, current: undefined, clock: undefined }, now(0), 'kg').action,
  'finish',
)
assert.equal(words.pillWords({ ...focus, look: 'clock' }, now(10), 'kg').action, 'stop')

// ── warming up ──────────────────────────────────────────────────────

const warm = (id, n, of, state = 'waiting') => ({
  ...set(id, n, state),
  of,
  warmup: true,
  amount: { reps: 5, weightKg: 20 },
})
const warmRest = { ...rest, id: 11, warmup: true, seconds: 60 }
const warming = {
  ...workout,
  steps: [warm(10, 1, 3, 'done'), warmRest, warm(12, 2, 3), set(13, 1), set(14, 2)],
  current: 12,
  clock: undefined,
}
assert.equal(words.stepPlace(warming, warming.steps[2]), 'Warm-up 2 of 3')
assert.equal(words.stepPlace(warming, warm(12, 1, 1)), 'Warm-up')
assert.equal(words.progressWords(warming), '0 of 2 sets done', 'those that count')
assert.equal(words.pillWords(warming, now(0), 'kg').note, 'warm-up 2 of 3 · 20 kg × 5')
assert.equal(words.workingAhead(warming).id, 13)
assert.equal(words.workingAhead({ ...warming, current: 11 }).id, 13, 'resting from one too')
assert.equal(words.workingAhead({ ...warming, current: 13 }), undefined)
assert.deepEqual(words.todayExercises(warming), [
  {
    id: 1,
    name: 'Squat',
    exercise: undefined,
    measure: 'weightReps',
    sets: 2,
    reps: 5,
    weightKg: 60,
  },
])

// ── stretching ──────────────────────────────────────────────────────

const hold = (id, n, of, how) => ({
  id,
  kind: 'set',
  what: 'Calf stretch',
  how,
  exercise: 1,
  n,
  of,
  seconds: 30,
  amount: { seconds: 30 },
  state: 'waiting',
})
const sided = [hold(1, 1, 2, 'Left side'), hold(2, 2, 2, 'Right side')]
const stretching = {
  ...workout,
  look: 'stretch',
  steps: sided,
  exercises: [{ ...exercise, measure: 'time', stretch: true, sides: true, eased: false }],
  current: 1,
  clock: { startedAt: at(5), endsAt: at(35), seconds: 30 },
}
assert.equal(words.lookOf('stretch').label, 'Stretch')
assert.equal(words.stepPlace(stretching, sided[1]), 'Right side')
assert.equal(words.stepPlace(stretching, hold(3, 3, 4, 'Left side')), 'Left side, set 3 of 4')
const nine = Array.from({ length: 9 }, (_, i) => hold(i + 1, 1, 1))
assert.equal(words.stepPlace({ ...stretching, steps: nine }, nine[2]), '3 of 9')
assert.equal(words.stepPlace({ ...stretching, steps: [nine[0]] }, nine[0]), '')
assert.equal(words.progressWords(stretching), '0 of 2 sets done')

assert.equal(words.leadLeft(stretching, now(0)), 5)
assert.equal(words.leadLeft(stretching, now(3)), 2)
assert.equal(words.leadLeft(stretching, now(5)), null, 'the hold has begun')
assert.equal(words.leadLeft(focus, now(10)), null)
assert.equal(words.leadLeft(warming, now(0)), null)
assert.equal(words.clockLeft(stretching, now(0)), 30, 'not more than the whole of it')
assert.equal(words.clockLeft(stretching, now(15)), 20)
assert.equal(
  words.pillWords(stretching, now(2), 'kg').note,
  'get into place 0:03 · left side · 30 s',
)
assert.equal(words.pillWords(stretching, now(15), 'kg').note, '0:20 · left side · 30 s')

// ── rows ────────────────────────────────────────────────────────────

const row = { from: { type: 'saved', id: 'x' }, name: 'x', look: 'other', steps: 1, rounds: 1 }
// The time's space is a narrow one in newer versions of the language data.
assert.match(
  words.rowWords({ ...row, time: '18:00:00', seconds: 2835, exercises: ['Squat'] }, '2026-12-28'),
  /^6\sPM · about 50 min$/,
)
assert.equal(
  words.rowWords({ ...row, rounds: 4, eachSeconds: 1500, seconds: 6900 }, '2026-12-28'),
  '4 × 25 min, with breaks',
)
assert.equal(
  words.rowWords({ ...row, exercises: ['Squat', 'Overhead press', 'Deadlift'] }, '2026-12-28'),
  'Squat, overhead press, deadlift',
)
assert.equal(
  words.rowWords(
    { ...row, steps: 7, lastDone: new Date(2026, 11, 27, 12).toISOString() },
    '2026-12-29',
  ),
  '7 steps · last done Sunday',
)
assert.equal(words.rowWords({ ...row, steps: 12 }, '2026-12-28'), '12 steps')

// ── weights ─────────────────────────────────────────────────────────

assert.equal(
  words.whyWords({ ...exercise, why: { kind: 'up', lastKg: 80, short: 0 } }, 'kg'),
  'Up from 80 kg: every rep was made last time',
)
assert.equal(words.whyWords(exercise, 'kg'), '')
assert.equal(words.easedWords(workout, 'kg'), 'Lighter today. Next time starts from 80 kg again.')
assert.equal(words.easedWords(focus, 'kg'), '')

// ── what is started from where ──────────────────────────────────────

const saved = { ...row, name: 'Weekly review', from: { type: 'saved', id: 'w' } }
const overview = { open: [], today: [], saved: [saved], ready: [] }
assert.deepEqual(words.sessionForTitle(' weekly REVIEW ', overview), saved.from)
assert.equal(words.sessionForTitle('Weekly', overview), null)
assert.ok(words.sameFrom({ type: 'saved', id: 'w' }, saved.from))
assert.ok(!words.sameFrom({ type: 'task', id: 'w' }, saved.from))

const block = { subject: { type: 'task', id: 't' }, title: 'Weekly review' }
assert.deepEqual(words.fromForBlock(block, overview), { type: 'task', id: 't' })
const adhoc = { subject: { type: 'adhoc' }, title: 'Weekly review' }
assert.deepEqual(words.fromForBlock(adhoc, overview), saved.from)
assert.deepEqual(words.fromForBlock({ ...adhoc, title: 'Call' }, overview), {
  type: 'clock',
  subject: { type: 'adhoc' },
  title: 'Call',
})

await close()
console.log('sessions-words: all checks passed')
