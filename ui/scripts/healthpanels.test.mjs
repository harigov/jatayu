// `lib/health/healthpanels.ts`: when a Health card has something to show, the
// sleep and activity arithmetic behind the cards, and which day a card on the
// Overview owns up to.

import { load, makeCheck } from './harness.mjs'

const { check, ok, finish } = makeCheck()
const { module: hp, close } = await load('/src/lib/health/healthpanels.ts')

const {
  DAY_PANELS,
  MOST_READINGS,
  ateAnything,
  hasActivity,
  hasFood,
  hasGlucose,
  healthPanelHasContent,
  otherDay,
  ratio,
  readingLatest,
  sleepStrip,
  stageTotals,
  uncounted,
  uncountedLine,
} = hp

const groupOf = (m) =>
  ({
    heart_rate: 'heart',
    blood_pressure_systolic: 'vitals',
    blood_pressure_diastolic: 'vitals',
    steps: 'activity',
  })[m]

const day = (over = {}) => ({
  date: '2026-12-18',
  activity: { activeKcal: 0, exerciseMin: 0, standHours: 0, steps: 0, distanceM: 0 },
  goals: {},
  sleep: null,
  latest: [],
  dosesDue: [],
  nutrition: { meals: 0, unfilled: 0, logged: {}, imported: {} },
  workouts: [],
  glucose: null,
  alerts: [],
  labsDue: [],
  staleSources: [],
  ...over,
})

// ── ratio and activity ──────────────────────────────────────────────────

check('ratio against a goal', ratio(50, 200), 0.25)
check('ratio with no goal is 0', ratio(50, 0), 0)
check('ratio with a missing goal is 0', ratio(50, null), 0)
check('nothing moved is no activity', hasActivity(day().activity), false)
check('steps alone are activity', hasActivity({ ...day().activity, steps: 40 }), true)
check('a missing day has no activity', hasActivity(null), false)

// ── sleep ───────────────────────────────────────────────────────────────

const night = {
  asleepMin: 420,
  coreMin: 240,
  deepMin: 60,
  remMin: 90,
  awakeMin: 20,
  segments: [
    { stage: 'inBed', start: '2026-12-17T22:00:00Z', end: '2026-12-17T23:00:00Z' },
    { stage: 'core', start: '2026-12-17T23:00:00Z', end: '2026-12-18T00:00:00Z' },
    { stage: 'deep', start: '2026-12-18T00:00:00Z', end: '2026-12-18T00:00:00Z' },
  ],
}
check('the strip leaves out in-bed and empty stages', sleepStrip(night), [
  { stage: 'core', min: 60 },
])
check(
  'stage totals name the plain remainder and keep the order',
  stageTotals(night).map(([s, m]) => `${s}:${m}`),
  ['deep:60', 'core:240', 'rem:90', 'asleep:30', 'awake:20'],
)
check(
  'a stage with no minutes is left out',
  stageTotals({ ...night, awakeMin: 0 }).some(([s]) => s === 'awake'),
  false,
)
check('no night, no stages', stageTotals(null), [])

// ── readings ────────────────────────────────────────────────────────────

const latest = [
  { metric: 'heart_rate', value: 60 },
  { metric: 'blood_pressure_systolic', value: 120 },
  { metric: 'blood_pressure_diastolic', value: 80 },
  { metric: 'steps', value: 5 },
]
check(
  'readings drop diastolic and non-reading groups',
  readingLatest(latest, groupOf).map((l) => l.metric),
  ['heart_rate', 'blood_pressure_systolic'],
)
check('the card shows a handful', MOST_READINGS, 8)

// ── food and glucose ────────────────────────────────────────────────────

const waiting = day({ nutrition: { meals: 1, unfilled: 1 } })
check('a logged meal is food', ateAnything(day({ nutrition: { meals: 1, unfilled: 0 } }), 0), true)
check('a meal with no foods yet is not counted as eaten', ateAnything(waiting, 0), false)
check('but it was written down', hasFood(waiting, 0), true)
check('it is counted as waiting', uncounted(waiting), 1)
check('one meal waiting', uncountedLine(1), '1 meal isn’t counted yet')
check('two meals waiting', uncountedLine(2), '2 meals aren’t counted yet')
check('imported calories are food', ateAnything(day(), 300), true)
check('nothing logged is not food', ateAnything(day(), 0), false)
check('no readings, no glucose', hasGlucose(day({ glucose: { readings: 0 } })), false)
check('readings make a glucose card', hasGlucose(day({ glucose: { readings: 12 } })), true)

// ── which cards have content ────────────────────────────────────────────

// The day above is today's, unless a check says it is a later one now.
const has = (type, d, dash = null, kcal = 0, today = '2026-12-18') =>
  healthPanelHasContent(type, d, dash, kcal, groupOf, today)
const past = (type, d, kcal = 0) => has(type, d, null, kcal, '2026-12-19')
const dash = { trends: [], insights: [] }

check('with no day nothing has content', has('healthGlance', null), false)
check('the strip is there on any day', has('healthGlance', day()), true)
check('the body is there on any day', has('healthBody', day()), true)
check('trends wait for the dashboard', has('healthTrends', day()), false)
check('trends come with the dashboard', has('healthTrends', day(), dash), true)
check('insights come with the dashboard', has('healthInsights', day(), dash), true)
check('doses need a dose due', has('healthDoses', day()), false)
check('a dose due shows the card', has('healthDoses', day({ dosesDue: [{}] })), true)
check('an empty day hides activity', has('healthActivity', day()), false)
check('a night shows sleep', has('healthSleep', day({ sleep: night })), true)
check('readings show vitals', has('healthVitals', day({ latest })), true)
check('no readings hides vitals', has('healthVitals', day()), false)
check('food is there today before the first meal', has('healthFood', day()), true)
check('another day’s food needs food', past('healthFood', day()), false)
check('calories show food', past('healthFood', day(), 200), true)
check('a meal waiting for its foods shows food', past('healthFood', waiting), true)
check('alerts show timing', has('healthTiming', day({ alerts: [{}] })), true)
check('labs due show labs', has('healthLabs', day({ labsDue: [{}] })), true)
check('workouts show workouts', has('healthWorkouts', day({ workouts: [{}] })), true)
ok(
  'an empty day has no day cards',
  DAY_PANELS.every((t) => !past(t, day())),
)
ok(
  'an empty today has only the food card',
  DAY_PANELS.every((t) => has(t, day()) === (t === 'healthFood')),
)

// ── which day ───────────────────────────────────────────────────────────

check('today needs no mention', otherDay('2026-12-19', '2026-12-19'), null)
check('another day is named', otherDay('2026-12-18', '2026-12-19'), '2026-12-18')
check('no date, no mention', otherDay(null, '2026-12-19'), null)

await close()
finish('healthpanels')
