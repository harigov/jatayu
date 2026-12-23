// Behaviour checks for `keep-up.ts`: a tracker with something asked of it is
// saved with a Keeping-up goal that holds the target, since targets live on
// goals and no longer on trackers. Driven through the real mock backend.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({
  window: globalThis,
  localStorage: true,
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
  navigator: { userAgent: 'node', language: 'en-GB' },
  location: new URL('http://localhost/?unlocked=1'),
  createObjectURL: () => 'blob:stub',
})

const {
  modules: [keepModule, presetModule, apiModule, stateModule],
  close,
} = await load(
  [
    '/src/lib/journal/keep-up.ts',
    '/src/lib/trackers/tracker-presets.ts',
    '/src/lib/api.ts',
    '/src/lib/state.svelte.ts',
  ],
  { svelte: true },
)
const { keepUp } = keepModule
const { TRACKER_PRESETS, fromPreset, presetTargets } = presetModule
const { api } = apiModule
const { app } = stateModule

await app.start()
assert.equal(app.screen, 'main', 'the mock vault should open unlocked')

// A preset no longer puts a target on its tracker.
const steps = TRACKER_PRESETS.find((p) => p.name === 'Steps')
assert.ok(steps?.target, 'the Steps preset asks something of itself')
assert.deepEqual(presetTargets(steps), [{ min: steps.target, per: 'day', tally: 'value' }])
assert.deepEqual(presetTargets({ name: 'Walk', kind: 'check', icon: 'walk', color: '#000' }), [])
const minted = await api.newTracker('x', steps.kind)
assert.equal(fromPreset(minted, steps).targets, undefined, 'the tracker carries none')

// A tracker with a target gets a Keeping-up goal that holds it.
const tracker = fromPreset(await api.newTracker('x', steps.kind), steps)
const goal = await keepUp(tracker, presetTargets(steps))
assert.ok(goal, 'a goal was made')
const stored = await api.goal(goal.id)
assert.equal(stored.title, 'Steps', 'it is named for the tracker')
assert.equal(stored.horizon ?? null, null, 'it has no date, so it is Keeping up')
assert.equal(stored.attention, 'quiet', 'and counts without nagging')
assert.deepEqual(stored.targets, [
  { metric: tracker.id, target: { min: steps.target, per: 'day', tally: 'value' } },
])
const savedTracker = (await api.trackers()).find((t) => t.id === tracker.id)
assert.deepEqual(
  savedTracker.purpose,
  { type: 'goal', id: goal.id },
  'the tracker is filed under it',
)

// Karma rides on the first target.
const habit = await api.newTracker('Floss', 'check')
const flossed = await keepUp(habit, [{ min: 5, per: 'week', tally: 'days' }], 8)
assert.equal((await api.goal(flossed.id)).targets[0].karma, 8)

// Nothing asked of a tracker, no goal.
const plain = await api.newTracker('Mood', 'scale')
assert.equal(await keepUp(plain, []), null, 'no target, no goal')
assert.ok(
  (await api.trackers()).some((t) => t.id === plain.id),
  'but the tracker is saved',
)

await close()
console.log('keep-up: all checks passed')
process.exit(0)
