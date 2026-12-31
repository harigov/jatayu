// Apple Health on an iPhone, the page's side (`workout-health.svelte.ts`): what
// the shell is told of the workout in Health's logger, what counts as a session
// being recorded, and the switch -- driven through the mock phone as an iPhone.

import { load, makeCheck, stubBrowser } from './harness.mjs'

globalThis.addEventListener = () => {}
globalThis.removeEventListener = () => {}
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
  location: { search: '?mobile&ios&unlocked', href: 'http://localhost/' },
})
Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'node', language: 'en-GB' },
  configurable: true,
})

const {
  modules: [storeModule, syncModule, apiModule],
  close,
} = await load(
  [
    '/src/lib/phone/workout-health.svelte.ts',
    '/src/lib/phone/phonesync.svelte.ts',
    '/src/lib/api.ts',
  ],
  { svelte: true },
)
const { workoutHealth, toTell } = storeModule
const { phoneSync } = syncModule
const { api } = apiModule
const { check, ok, finish } = makeCheck()

// ── what the shell is told of the logger ──
const opened = {
  id: 'w1',
  activity: 'strength',
  name: 'Strength',
  start: '2026-12-28T10:00:00Z',
  end: '2026-12-28T10:00:00Z',
  sourceId: null,
  exercises: [],
}
const set = { reps: 5, weightKg: 60, doneAt: null }
const squats = (...sets) => [{ exercise: 'Barbell_Squat', name: 'Squat', sets }]
check('opened, with nothing done, is not told', toTell(null, opened, null), null)
check('nor with a set typed', toTell(null, { ...opened, exercises: squats(set) }, null), null)
// The first set done moves the start to it, and that is the start told.
const begunAt = '2026-12-28T10:02:00Z'
const open = {
  ...opened,
  start: begunAt,
  end: begunAt,
  exercises: squats({ ...set, doneAt: begunAt }),
}
const first = toTell(null, open, null)
check('its first set done', first, {
  id: 'w1',
  activity: 'strength',
  name: 'Strength',
  start: open.start,
  end: open.end,
  done: false,
  imported: false,
})
check(
  'a set typed changes nothing it was told',
  toTell(first, { ...open, exercises: squats(open.exercises[0].sets[0], set) }, null),
  null,
)
const later = toTell(first, { ...open, end: '2026-12-28T10:20:00Z' }, null)
check('the end moved', later?.end, '2026-12-28T10:20:00Z')
const moved = toTell(later, { ...open, id: 'watch', sourceId: 'hsrc-watch' }, null)
check('moved onto a watch’s workout', [moved?.id, moved?.imported], ['watch', true])
check('closed without finishing', toTell(later, null, null), null)
const done = toTell(later, null, { ...open, end: later.end })
check('finished', [done?.id, done?.done], ['w1', true])
check('finished is said once', toTell(done, null, { ...open, end: later.end }), null)
check(
  'finished, moved on the last save',
  toTell(later, null, { ...open, id: 'watch' })?.id,
  'watch',
)
check('a summary never followed', toTell(null, null, open), null)

// ── the store ──
const sitting = { id: 's1', activity: 'strength' }
ok('not an iPhone until the shell says', !workoutHealth.here)
await workoutHealth.load()
check('so nothing is read', workoutHealth.status, null)

await phoneSync.load()
ok('an iPhone', workoutHealth.here)
await workoutHealth.load()
check('on by default', workoutHealth.status, {
  on: true,
  access: 'allowed',
  state: null,
  key: null,
})

await api.phoneShowSitting(sitting, false)
await workoutHealth.load()
ok('the session under way is recorded', workoutHealth.recording(sitting))
ok('and no other', !workoutHealth.recording({ id: 's2' }))

await workoutHealth.setOn(false)
ok('off: nothing is recorded', !workoutHealth.recording(sitting))
check('off is kept', workoutHealth.status?.on, false)
await workoutHealth.setOn(true)
workoutHealth.status = { on: true, access: 'allowed', state: 'later', key: 'sitting:s1' }
ok('saved later counts', workoutHealth.recording(sitting))

await api.phoneShowSitting(null, false)
await api.phoneFollowWorkout(first)
await workoutHealth.load()
check('the logger’s workout', workoutHealth.status?.key, 'workout:w1')
await api.phoneFollowWorkout(done)
await workoutHealth.load()
check('finished', workoutHealth.status?.key, null)

// ── connected to read, and never asked about saving ──
location.search = '?mobile&ios&unlocked&saveunasked'
await workoutHealth.load()
check('allowed earlier in this run', workoutHealth.status?.access, 'allowed')
const fresh = await load(
  [
    '/src/lib/phone/workout-health.svelte.ts',
    '/src/lib/phone/phonesync.svelte.ts',
    '/src/lib/api.ts',
  ],
  { svelte: true },
)
const [again, sync, calls] = fresh.modules
await sync.phoneSync.load()
await calls.api.phoneShowSitting(sitting, false)
await again.workoutHealth.load()
check('not asked yet', again.workoutHealth.status, {
  on: true,
  access: 'ask',
  state: 'later',
  key: 'sitting:s1',
})
await again.workoutHealth.setOn(true)
check('the button asks', again.workoutHealth.status?.access, 'allowed')
ok('and the session is recorded', again.workoutHealth.recording(sitting))
await fresh.close()

await close()
finish('workout-health')
