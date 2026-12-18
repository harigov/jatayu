// `lib/body.ts`: the body's pure arithmetic -- profile to shape, BMI and lean
// mass to the weight and muscle sliders, height matching against the mesh's
// measured heights, the muscle tint table, and injuries against exercises.
// Also checks the built body.json and the glb's size against the plan.

import { readFileSync, statSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { load, makeCheck } from './harness.mjs'

const { check, ok, finish } = makeCheck()
const { module: body, close } = await load('/src/lib/body.ts')
const { module: health } = await load('/src/lib/health.ts')

const {
  MUSCLE_TINT_TABLE,
  NEUTRAL_SHAPE,
  bmiOf,
  bmiToWeight,
  buildForSex,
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
    skin: NEUTRAL_SHAPE.skin,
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
    skin: NEUTRAL_SHAPE.skin,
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

// ── Profile to shape ────────────────────────────────────────────────────

const blank = shapeFromProfile(null)
check('no profile is neutral', blank, {
  build: 0.5,
  age: 35,
  heightCm: null,
  weight: 0,
  muscle: 0,
  skin: health.SKIN_TONES[2].color,
})

const profile = {
  sex: 'male',
  birthDate: '1980-06-15',
  heightCm: 180,
  skinTone: 5,
  look: { build: null, shapeFromWeight: false, style: 'skin' },
}
const shaped = shapeFromProfile(profile, { weightKg: 90, leanMassKg: 65 }, '2026-12-18')
check('profile sex sets build when build is null', shaped.build, 1)
check('profile age from birth date', shaped.age, 46)
check(
  'profile height and skin tone',
  [shaped.heightCm, shaped.skin],
  [180, health.SKIN_TONES[4].color],
)
check('shapeFromWeight off ignores readings', [shaped.weight, shaped.muscle], [0, 0])

const weighted = shapeFromProfile(
  { ...profile, look: { ...profile.look, shapeFromWeight: true } },
  { weightKg: 90, leanMassKg: 65 },
  '2026-12-18',
)
const bmi = bmiOf(90, 180)
check('shapeFromWeight uses BMI', weighted.weight, bmiToWeight(bmi))
check('shapeFromWeight uses lean mass', weighted.muscle, muscleFromLean(65, 180, 1))

const directBmi = shapeFromProfile(
  { ...profile, look: { build: 1, shapeFromWeight: true, style: 'skin' } },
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
ok(`body.glb is under 1.5 MB (${(glbSize / 1e6).toFixed(3)} MB)`, glbSize < 1_500_000)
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
