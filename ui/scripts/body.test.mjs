// `lib/health/body.ts`: the body's pure arithmetic -- profile to shape, BMI and lean
// mass to the weight and muscle sliders, height matching against the mesh's
// measured heights, the muscle tint table, and injuries against exercises.
// Also checks the built body.json and the glb's size against the plan.

import { readFileSync, statSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { load, makeCheck } from './harness.mjs'

const { check, ok, finish } = makeCheck()
const { module: body, close } = await load('/src/lib/health/body.ts')
const { module: health } = await load('/src/lib/health/health.ts')

const {
  GROWTH_PERIODS,
  GROWTH_TINT_FAINT,
  GROWTH_TINT_FULL,
  MUSCLE_TINT_TABLE,
  NEUTRAL_SHAPE,
  bmiOf,
  bmiToWeight,
  bodyFatToWeight,
  buildForSex,
  checkinOn,
  groupChange,
  growthSpan,
  growthTint,
  growthTintStrength,
  heightMatch,
  injuriesMetBy,
  morphInfluences,
  muscleFromLean,
  musclesForRegion,
  readingsFromLatest,
  regionForMuscle,
  shapeFromProfile,
} = body

const heights = {
  female: { min: 120, base: 160, max: 230 },
  male: { min: 136, base: 173, max: 245 },
}

// ── BMI and weight ──────────────────────────────────────────────────────

check('bmiOf 80 kg at 180 cm', Number(bmiOf(80, 180).toFixed(2)), 24.69)
check('bmiOf rejects bad input', [bmiOf(0, 180), bmiOf(80, 0), bmiOf(NaN, 180)], [null, null, null])
check('bmiToWeight 17 -> -1', bmiToWeight(17), -1)
check('bmiToWeight 22 -> 0', bmiToWeight(22), 0)
check('bmiToWeight 35 -> +1', bmiToWeight(35), 1)
check('bmiToWeight 19.5 is halfway down', bmiToWeight(19.5), -0.5)
check('bmiToWeight 28.5 is halfway up', bmiToWeight(28.5), 0.5)
check('bmiToWeight clamps', [bmiToWeight(12), bmiToWeight(50)], [-1, 1])

check('bodyFatToWeight neutral feminine 28%', bodyFatToWeight(28, 0), 0)
check('bodyFatToWeight neutral masculine 18%', bodyFatToWeight(18, 1), 0)
check('bodyFatToWeight neutral follows build', bodyFatToWeight(23, 0.5), 0)
check(
  'bodyFatToWeight +12 points is +1',
  [bodyFatToWeight(40, 0), bodyFatToWeight(35, 0.5), bodyFatToWeight(30, 1)],
  [1, 1, 1],
)
check(
  'bodyFatToWeight -12 points is -1',
  [bodyFatToWeight(16, 0), bodyFatToWeight(11, 0.5), bodyFatToWeight(6, 1)],
  [-1, -1, -1],
)
check('bodyFatToWeight halfway', bodyFatToWeight(29, 0.5), 0.5)
check(
  'bodyFatToWeight clamps and rejects bad input',
  [bodyFatToWeight(80, 0), bodyFatToWeight(0, 0), bodyFatToWeight(NaN, 0.5)],
  [1, -1, 0],
)

ok(
  'muscleFromLean rises with lean mass',
  muscleFromLean(40, 170, 0.5) < muscleFromLean(70, 170, 0.5),
)
check(
  'muscleFromLean is 0 for a neutral build',
  Math.abs(muscleFromLean(17 * 1.7 * 1.7, 170, 0.5)) < 1e-9,
  true,
)
ok('muscleFromLean clamps', muscleFromLean(500, 170, 0.5) <= 1 && muscleFromLean(1, 170, 0.5) >= -1)

// ── Height matching ─────────────────────────────────────────────────────

check('heightMatch average uses neither tall nor short', heightMatch(0, 160, heights), {
  tall: 0,
  short: 0,
  scale: 1,
})
check('heightMatch mid tall', heightMatch(0, 195, heights), { tall: 0.5, short: 0, scale: 1 })
check('heightMatch mid short', heightMatch(0, 140, heights), { tall: 0, short: 0.5, scale: 1 })
check('heightMatch above range clamps and scales', heightMatch(0, 253, heights), {
  tall: 1,
  short: 0,
  scale: 253 / 230,
})
check('heightMatch below range clamps and scales', heightMatch(0, 60, heights), {
  tall: 0,
  short: 1,
  scale: 60 / 120,
})
check('heightMatch follows build for sex heights', heightMatch(1, 173, heights), {
  tall: 0,
  short: 0,
  scale: 1,
})
check('heightMatch null height is neutral', heightMatch(0.5, null, heights), {
  tall: 0,
  short: 0,
  scale: 1,
})

// ── Shape to morph influences ───────────────────────────────────────────

check('buildForSex', [buildForSex('female'), buildForSex('male'), buildForSex(null)], [0, 1, 0.5])

const neutral = morphInfluences(NEUTRAL_SHAPE, heights)
check('neutral shape has male 0.5', neutral.influences.male, 0.5)
check(
  'neutral shape splits age over both sexes',
  Number((neutral.influences.f_old + neutral.influences.m_old).toFixed(4)),
  Number(((35 - 25) / 65).toFixed(4)),
)
check(
  'neutral shape has no weight, muscle or height morphs',
  [
    neutral.influences.f_heavy,
    neutral.influences.m_light,
    neutral.influences.f_muscular,
    neutral.influences.m_slight,
    neutral.influences.f_tall,
  ],
  [0, 0, 0, 0, 0],
)

const femaleOldHeavy = morphInfluences(
  {
    build: 0,
    age: 90,
    heightCm: 195,
    weight: 1,
    muscle: -1,
  },
  heights,
)
check(
  'female old heavy tall slight',
  [
    femaleOldHeavy.influences.male,
    femaleOldHeavy.influences.f_old,
    femaleOldHeavy.influences.m_old,
    femaleOldHeavy.influences.f_heavy,
    femaleOldHeavy.influences.m_heavy,
    femaleOldHeavy.influences.f_slight,
    femaleOldHeavy.influences.m_slight,
    femaleOldHeavy.influences.f_tall,
    femaleOldHeavy.influences.m_tall,
  ],
  [0, 1, 0, 1, 0, 1, 0, 0.5, 0],
)
check('female old heavy height scale is 1 within range', femaleOldHeavy.scale, 1)

const maleSplit = morphInfluences(
  {
    build: 0.25,
    age: 90,
    heightCm: 245,
    weight: 0.5,
    muscle: 0.5,
  },
  heights,
)
check(
  'influences split by build',
  [
    Number(maleSplit.influences.f_old.toFixed(2)),
    Number(maleSplit.influences.m_old.toFixed(2)),
    Number(maleSplit.influences.f_muscular.toFixed(2)),
    Number(maleSplit.influences.m_muscular.toFixed(2)),
  ],
  [0.75, 0.25, 0.38, 0.13],
)
check('male tall at build 0.25 uses interpolated height', maleSplit.influences.m_tall > 0, true)

const sized = morphInfluences(
  {
    ...NEUTRAL_SHAPE,
    sizes: { chest: 0.6, arms: -0.4, waist: 2, thighs: -3 },
  },
  heights,
)
check(
  'size influences split up and down and clamp',
  [
    sized.influences.chest_up,
    sized.influences.chest_down,
    sized.influences.arms_up,
    sized.influences.arms_down,
    sized.influences.waist_up,
    sized.influences.waist_down,
    sized.influences.thighs_up,
    sized.influences.thighs_down,
    sized.influences.back_up,
    sized.influences.back_down,
    sized.influences.calves_up,
    sized.influences.calves_down,
  ],
  [0.6, 0, 0, 0.4, 1, 0, 0, 1, 0, 0, 0, 0],
)

// ── Profile to shape ────────────────────────────────────────────────────

const blank = shapeFromProfile(null)
check('no profile is neutral', blank, {
  build: 0.5,
  age: 35,
  heightCm: null,
  weight: 0,
  muscle: 0,
  sizes: {},
  bodyFatPct: null,
})

const profile = {
  sex: 'male',
  birthDate: '1980-06-15',
  heightCm: 180,
  skinTone: 5,
  look: { build: null, shapeFromWeight: false },
}
const shaped = shapeFromProfile(profile, { weightKg: 90, leanMassKg: 65 }, '2026-12-18')
check('profile sex sets build when build is null', shaped.build, 1)
check('profile age from birth date', shaped.age, 46)
check('profile height', shaped.heightCm, 180)
check('shapeFromWeight off ignores readings', [shaped.weight, shaped.muscle], [0, 0])
check(
  'profile shape without a check-in has no sizes or fat',
  [shaped.sizes, shaped.bodyFatPct],
  [{}, null],
)

const weighted = shapeFromProfile(
  { ...profile, look: { ...profile.look, shapeFromWeight: true } },
  { weightKg: 90, leanMassKg: 65 },
  '2026-12-18',
)
const bmi = bmiOf(90, 180)
check('shapeFromWeight uses BMI', weighted.weight, bmiToWeight(bmi))
check('shapeFromWeight uses lean mass', weighted.muscle, muscleFromLean(65, 180, 1))

const directBmi = shapeFromProfile(
  { ...profile, look: { build: 1, shapeFromWeight: true } },
  { bmi: 35 },
  '2026-12-18',
)
check('a direct BMI reading is used', directBmi.weight, 1)

const latest = readingsFromLatest([
  { metric: 'weight', value: 72, at: '2026-12-17T08:00:00Z', source: 'manual' },
  { metric: 'height', value: 1.78, at: '2026-12-17T08:00:00Z', source: 'manual' },
  { metric: 'lean_body_mass', value: 55, at: '2026-12-17T08:00:00Z', source: 'manual' },
  { metric: 'bmi', value: 22.7, at: '2026-12-17T08:00:00Z', source: 'manual' },
])
check('readingsFromLatest converts height to cm', latest.heightCm, 178)
check(
  'readingsFromLatest keeps weight and lean mass',
  [latest.weightKg, latest.leanMassKg],
  [72, 55],
)
check('readingsFromLatest keeps BMI', latest.bmi, 22.7)

const latestFat = readingsFromLatest([
  { metric: 'body_fat', value: 19.5, at: '2026-12-16T08:00:00Z', source: 'manual' },
])
check(
  'readingsFromLatest maps body_fat with its date',
  [latestFat.bodyFatPct, latestFat.bodyFatAt],
  [19.5, '2026-12-16T08:00:00Z'],
)
check('readingsFromLatest dates the newest weighing', latest.weightAt, '2026-12-17T08:00:00Z')

// A body-fat reading two years behind the scale does not hold the body at
// that weight: BMI shapes it, as before body fat was read.
const staleFat = shapeFromProfile(
  { ...profile, look: { build: 1, shapeFromWeight: true } },
  {
    weightKg: 72,
    heightCm: 178,
    bodyFatPct: 30,
    bodyFatAt: '2024-12-01T08:00:00Z',
    weightAt: '2026-12-17T08:00:00Z',
  },
  '2026-12-18',
)
check('a body-fat reading far older than the weight is left out', staleFat.bodyFatPct, null)
check(
  'BMI shapes the body instead',
  staleFat.weight,
  shapeFromProfile(
    { ...profile, look: { build: 1, shapeFromWeight: true } },
    { weightKg: 72, heightCm: 178, weightAt: '2026-12-17T08:00:00Z' },
    '2026-12-18',
  ).weight,
)

function makeCheckin(id, at, extra = {}) {
  return {
    id,
    at,
    offsetMin: 0,
    source: 'hand',
    photos: [],
    bodyFatPct: null,
    sizes: {},
    summary: '',
    note: '',
    createdAt: at,
    updatedAt: at,
    ...extra,
  }
}

const fatCheckin = makeCheckin('c1', '2026-12-10T10:00:00Z', {
  bodyFatPct: 25,
  sizes: { arms: 0.4, waist: -0.2 },
})
const checkinShape = shapeFromProfile(
  profile,
  { weightKg: 90, bodyFatPct: 15, bodyFatAt: '2026-12-17T08:00:00Z' },
  '2026-12-18',
  fatCheckin,
)
check('a check-in shapes sizes whether shapeFromWeight is on or off', checkinShape.sizes, {
  arms: 0.4,
  waist: -0.2,
})
check('check-in body fat is used when the setting is off', checkinShape.bodyFatPct, 25)
check('body fat sets weight instead of BMI', checkinShape.weight, bodyFatToWeight(25, 1))
check('readings still do not set muscle when shapeFromWeight is off', checkinShape.muscle, 0)

const clampedCheckin = makeCheckin('c2', '2026-12-10T10:00:00Z', {
  sizes: { arms: 5, back: NaN, calves: -2 },
})
check(
  'check-in sizes clamp and drop non-finite values',
  shapeFromProfile(profile, null, '2026-12-18', clampedCheckin).sizes,
  { arms: 1, calves: -1 },
)

const weightedProfile = { ...profile, look: { ...profile.look, shapeFromWeight: true } }
const newerReading = shapeFromProfile(
  weightedProfile,
  {
    weightKg: 90,
    bmi: 27.7,
    bodyFatPct: 15,
    bodyFatAt: '2026-12-17T08:00:00Z',
  },
  '2026-12-18',
  fatCheckin,
)
check('a newer body-fat reading wins over the check-in', newerReading.bodyFatPct, 15)
check(
  'body fat sets weight instead of BMI with shapeFromWeight on',
  newerReading.weight,
  bodyFatToWeight(15, 1),
)
check(
  'muscle comes from weight and body fat when no lean mass reading is present',
  newerReading.muscle,
  muscleFromLean(90 * (1 - 15 / 100), 180, 1),
)

const olderReading = shapeFromProfile(
  weightedProfile,
  {
    weightKg: 90,
    bmi: 27.7,
    bodyFatPct: 15,
    bodyFatAt: '2026-12-01T08:00:00Z',
  },
  '2026-12-18',
  fatCheckin,
)
check('an older body-fat reading does not beat the check-in', olderReading.bodyFatPct, 25)

// A check-in months behind the scale does not hold the body at its body fat
// either: with weights read, BMI shapes it.
const oldCheckin = makeCheckin('c3', '2026-06-10T10:00:00Z', { bodyFatPct: 30 })
const scaleSince = { weightKg: 72, heightCm: 178, bmi: 22.7, weightAt: '2026-12-17T08:00:00Z' }
const pastCheckin = shapeFromProfile(weightedProfile, scaleSince, '2026-12-18', oldCheckin)
check('a check-in far older than the weight leaves out its body fat', pastCheckin.bodyFatPct, null)
check(
  'and BMI sets the weight',
  pastCheckin.weight,
  shapeFromProfile(weightedProfile, scaleSince, '2026-12-18').weight,
)
check(
  'with the setting off no weight is read, so the check-in still leads',
  shapeFromProfile(profile, scaleSince, '2026-12-18', oldCheckin).bodyFatPct,
  30,
)

const leanReading = shapeFromProfile(
  weightedProfile,
  {
    weightKg: 90,
    leanMassKg: 65,
    bodyFatPct: 30,
    bodyFatAt: '2026-12-17T08:00:00Z',
  },
  '2026-12-18',
)
check(
  'a lean mass reading is preferred to one worked out from weight and fat',
  leanReading.muscle,
  muscleFromLean(65, 180, 1),
)
check(
  'body fat from a reading sets weight without a check-in',
  leanReading.weight,
  bodyFatToWeight(30, 1),
)

const checkins = [
  makeCheckin('late', '2026-12-10T23:30:00Z', { offsetMin: 120 }),
  makeCheckin('mid', '2026-12-15T12:00:00Z'),
  makeCheckin('future', '2026-12-20T08:00:00Z'),
]
check('checkinOn ignores check-ins after the day', checkinOn(checkins, '2026-12-18')?.id, 'mid')
check('checkinOn uses the check-in on that day', checkinOn(checkins, '2026-12-15')?.id, 'mid')
check('checkinOn uses its own offset for the local day', checkinOn(checkins, '2026-12-10'), null)
check('checkinOn finds the earlier local day', checkinOn(checkins, '2026-12-11')?.id, 'late')
check('checkinOn picks the newest by instant', checkinOn(checkins, '2026-12-25')?.id, 'future')

// ── Growth ──────────────────────────────────────────────────────────────

check(
  'growthPeriods lists the four spans in order',
  GROWTH_PERIODS.map((item) => item.value),
  ['4w', '3m', '1y', 'all'],
)

const gCheckins = [
  makeCheckin('old', '2026-09-01T10:00:00Z', {
    bodyFatPct: 23,
    sizes: { arms: 0.1, waist: 0.2 },
  }),
  makeCheckin('mid', '2026-11-01T10:00:00Z', {
    bodyFatPct: 21,
    sizes: { arms: 0.15, waist: 0.1 },
  }),
  makeCheckin('new', '2026-12-15T10:00:00Z', {
    bodyFatPct: 19,
    sizes: { arms: 0.25, waist: 0.02 },
  }),
]
const span3m = growthSpan(gCheckins, '3m')
check(
  'growthSpan 3m takes the newest before the start',
  [span3m.then?.id, span3m.now?.id, span3m.count],
  ['old', 'new', 3],
)
const span4w = growthSpan(gCheckins, '4w')
check(
  'growthSpan 4w takes the newest before its start',
  [span4w.then?.id, span4w.now?.id, span4w.count],
  ['mid', 'new', 2],
)
const spanAll = growthSpan(gCheckins, 'all')
check('growthSpan all starts at the first check-in', [spanAll.then?.id, spanAll.count], ['old', 3])
const spanYear = growthSpan(gCheckins, '1y')
check(
  'growthSpan takes the first inside when none is before the start',
  [spanYear.then?.id, spanYear.now?.id, spanYear.count],
  ['old', 'new', 3],
)
const insideOnly = [
  makeCheckin('first', '2026-11-20T10:00:00Z'),
  makeCheckin('now', '2026-12-15T10:00:00Z'),
]
const spanInside = growthSpan(insideOnly, '4w')
check(
  'growthSpan falls back to the first check-in inside the period',
  [spanInside.then?.id, spanInside.now?.id, spanInside.count],
  ['first', 'now', 2],
)
const spanOlder = growthSpan(gCheckins, '4w', 'mid')
check(
  'growthSpan with a picked now ignores later check-ins',
  [spanOlder.then?.id, spanOlder.now?.id, spanOlder.count],
  ['old', 'mid', 2],
)
check(
  'growthSpan sorts unordered check-ins',
  growthSpan([...gCheckins].reverse(), '4w').then?.id,
  'mid',
)
check(
  'growthSpan ignores an invalid timestamp',
  growthSpan([...gCheckins, makeCheckin('bad', 'not-a-date')], '4w').now?.id,
  'new',
)
const oneCheckin = growthSpan([makeCheckin('only', '2026-12-15T10:00:00Z')], '3m')
check(
  'growthSpan with one check-in has no then',
  [oneCheckin.then, oneCheckin.now?.id, oneCheckin.count],
  [null, 'only', 1],
)
check('growthSpan with no check-ins is empty', growthSpan([], '3m'), {
  then: null,
  now: null,
  count: 0,
})

const armsUp = groupChange('arms', { arms: 0.1 }, { arms: 0.17 })
check(
  'groupChange arms growth is fuller and good',
  [armsUp.word, armsUp.good, Number(armsUp.delta.toFixed(2))],
  ['fuller', true, 0.07],
)
check('groupChange intensity is delta over 0.3', Number(armsUp.intensity.toFixed(3)), 0.233)
check(
  'groupChange good direction wears success',
  [armsUp.tint?.color, armsUp.tint?.strength === growthTintStrength(0.07)],
  ['var(--success)', true],
)
const waistLeaner = groupChange('waist', { waist: 0.06 }, { waist: 0 })
check(
  'waist smaller is leaner and good',
  [waistLeaner.word, waistLeaner.good, waistLeaner.tint?.color],
  ['leaner', true, 'var(--success)'],
)
const waistFuller = groupChange('waist', { waist: 0.06 }, { waist: 0.1 })
check(
  'waist bigger is fuller and a warning',
  [waistFuller.word, waistFuller.good, waistFuller.tint?.color],
  ['fuller', false, 'var(--warning)'],
)
const armsDown = groupChange('arms', { arms: 0.2 }, { arms: 0.1 })
check(
  'a smaller muscle is a warning',
  [armsDown.word, armsDown.good, armsDown.tint?.color],
  ['leaner', false, 'var(--warning)'],
)
const sameChange = groupChange('chest', { chest: 0.2 }, { chest: 0.22 })
check(
  'a tiny change is same with no tint',
  [sameChange.word, sameChange.good, sameChange.intensity, sameChange.tint],
  ['same', null, 0, null],
)
const unknownChange = groupChange('back', { back: 0.2 }, {})
check(
  'a missing size is unknown',
  [unknownChange.delta, unknownChange.word, unknownChange.tint],
  [null, 'unknown', null],
)
const bigChange = groupChange('arms', { arms: -0.5 }, { arms: 0.5 })
check('groupChange intensity clamps to 1', bigChange.intensity, 1)

check(
  'growth tint strength is 0 at rest or with bad input',
  [growthTintStrength(0), growthTintStrength(null), growthTintStrength(NaN)],
  [0, 0, 0],
)
check('growth tint strength 0.05 is faint', growthTintStrength(0.05), GROWTH_TINT_FAINT)
check('growth tint strength 0.3 is full', growthTintStrength(0.3), GROWTH_TINT_FULL)
check(
  'growth tint strength clamps and is symmetric',
  [growthTintStrength(0.9), growthTintStrength(-0.3), Number(growthTintStrength(0.15).toFixed(3))],
  [
    GROWTH_TINT_FULL,
    GROWTH_TINT_FULL,
    Number((GROWTH_TINT_FAINT + (GROWTH_TINT_FULL - GROWTH_TINT_FAINT) * 0.4).toFixed(3)),
  ],
)
ok(
  'growth tint strength rises with the change',
  growthTintStrength(0.1) < growthTintStrength(0.2) &&
    growthTintStrength(0.2) < growthTintStrength(0.3),
)
check(
  'growth tint good direction is success',
  [growthTint('arms', 0.2)?.color, growthTint('waist', -0.2)?.color],
  ['var(--success)', 'var(--success)'],
)
check(
  'growth tint other direction is warning',
  [growthTint('arms', -0.2)?.color, growthTint('waist', 0.2)?.color],
  ['var(--warning)', 'var(--warning)'],
)
ok(
  'a warning is faint',
  growthTint('arms', -0.2).strength > 0 && growthTint('arms', -0.2).strength < 0.3,
)
check(
  'growth tint is nothing when unchanged',
  [growthTint('arms', 0), growthTint('arms', null)],
  [null, null],
)

// ── Tints, muscles and injuries ─────────────────────────────────────────

check(
  'pain tint table tokens',
  [
    MUSCLE_TINT_TABLE.fatigued?.color,
    MUSCLE_TINT_TABLE.recovering?.color,
    MUSCLE_TINT_TABLE.fresh?.color,
    MUSCLE_TINT_TABLE.untrained,
  ],
  ['var(--danger)', 'var(--warning)', 'var(--success)', null],
)
ok(
  'tint strengths are visible but not opaque',
  Object.values(MUSCLE_TINT_TABLE).every((t) => !t || (t.strength > 0 && t.strength < 0.7)),
)
check(
  'muscle to region names',
  [regionForMuscle('lower_back'), regionForMuscle('middle_back'), regionForMuscle('biceps')],
  ['lowerBack', 'middleBack', 'biceps'],
)
check(
  'knee joint maps to its muscles',
  [...musclesForRegion('knee')],
  ['quadriceps', 'hamstrings', 'calves'],
)
check(
  'elbow joint maps to its muscles',
  [...musclesForRegion('elbow')],
  ['biceps', 'triceps', 'forearms'],
)
check(
  'hip joint maps to its muscles',
  [...musclesForRegion('hip')],
  ['glutes', 'adductors', 'abductors', 'hamstrings'],
)
check('lower back joint maps to lower back', [...musclesForRegion('lowerBack')], ['lower_back'])
check(
  'an exercise meeting an injury is flagged',
  injuriesMetBy({ primary: ['triceps'], secondary: [] }, [
    { region: 'elbow', name: 'Tennis elbow' },
  ]).map((injury) => injury.name),
  ['Tennis elbow'],
)
check(
  'an exercise not meeting an injury is clear',
  injuriesMetBy({ primary: ['quadriceps'], secondary: ['calves'] }, [
    { region: 'elbow', name: 'Tennis elbow' },
  ]),
  [],
)

// ── Built assets ────────────────────────────────────────────────────────

const metaUrl = new URL('../public/body/body.json', import.meta.url)
const glbUrl = new URL('../public/body/body.glb', import.meta.url)
const meta = JSON.parse(readFileSync(fileURLToPath(metaUrl), 'utf8'))
const glbSize = statSync(fileURLToPath(glbUrl)).size
ok(`body.glb is under 1.9 MB (${(glbSize / 1e6).toFixed(3)} MB)`, glbSize < 1_900_000)
check(
  'body.json has every morph target',
  [...meta.targetNames].sort(),
  [
    'f_heavy',
    'f_light',
    'f_muscular',
    'f_old',
    'f_short',
    'f_slight',
    'f_tall',
    'm_heavy',
    'm_light',
    'm_muscular',
    'm_old',
    'm_short',
    'm_slight',
    'm_tall',
    'male',
    'chest_up',
    'chest_down',
    'back_up',
    'back_down',
    'shoulders_up',
    'shoulders_down',
    'arms_up',
    'arms_down',
    'forearms_up',
    'forearms_down',
    'waist_up',
    'waist_down',
    'glutes_up',
    'glutes_down',
    'thighs_up',
    'thighs_down',
    'calves_up',
    'calves_down',
  ].sort(),
)
check(
  'morphInfluences names match body.json',
  Object.keys(morphInfluences(NEUTRAL_SHAPE, heights).influences).sort(),
  [...meta.targetNames].sort(),
)
check(
  'body.json heights for both sexes',
  [
    Boolean(meta.heights.female.min > 0 && meta.heights.female.base > meta.heights.female.min),
    Boolean(meta.heights.female.max > meta.heights.female.base),
    Boolean(meta.heights.male.min > 0 && meta.heights.male.base > meta.heights.male.min),
    Boolean(meta.heights.male.max > meta.heights.male.base),
  ],
  [true, true, true, true],
)
check(
  'body.json lists 25 regions in the Rust order',
  meta.regions.map((r) => r.region),
  health.BODY_REGIONS,
)
check('SIZE_GROUPS has the nine groups in the Rust order and labels', health.SIZE_GROUPS, [
  { value: 'chest', label: 'Chest' },
  { value: 'back', label: 'Back' },
  { value: 'shoulders', label: 'Shoulders' },
  { value: 'arms', label: 'Arms' },
  { value: 'forearms', label: 'Forearms' },
  { value: 'waist', label: 'Waist' },
  { value: 'glutes', label: 'Glutes' },
  { value: 'thighs', label: 'Thighs' },
  { value: 'calves', label: 'Calves' },
])
check('SIZE_GROUP_REGIONS matches the Rust regions', health.SIZE_GROUP_REGIONS, {
  chest: ['chest'],
  back: ['lats', 'middleBack'],
  shoulders: ['shoulders'],
  arms: ['biceps', 'triceps'],
  forearms: ['forearms'],
  waist: ['abdominals'],
  glutes: ['glutes'],
  thighs: ['quadriceps', 'hamstrings', 'adductors', 'abductors'],
  calves: ['calves'],
})
check(
  'body.json has heart and lungs anchors',
  [meta.anchors.heart.length, meta.anchors.lungs.length, meta.leftAxis],
  [3, 3, '+x'],
)

// Every morph influence target has a delta. Sanity-check the extreme shapes
// the pipeline measured: base is in the normal standing range, tall is
// taller, short is shorter.
ok(
  'female base height is a standing adult',
  meta.heights.female.base > 145 && meta.heights.female.base < 180,
)
ok('male base is taller than female base', meta.heights.male.base > meta.heights.female.base)

await close()
finish('body')
