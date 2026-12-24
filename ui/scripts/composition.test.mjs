// `lib/health/composition.ts`: the body composition lens's pure parts -- standing
// words and tones, meter geometry, source lines, values in the person's
// units, trends, the line that says what is missing, the "Use these" patch,
// and which reviewed lab rows are scan figures.
//
// Dates are fixed days, or an instant built at local noon so the day it falls
// on does not depend on the machine's zone. English (US), so the examples
// read as the plan writes them ("Dec 6", "1,631").

import { load, makeCheck } from './harness.mjs'

// `locale()` reads `navigator.language`; Node's own is a getter-only
// property, so it is redefined rather than assigned.
Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'node', language: 'en-US' },
  configurable: true,
})

const { check, ok, finish } = makeCheck()
const { module: c, close } = await load('/src/lib/health/composition.ts')
const { module: health } = await load('/src/lib/health/health.ts')

const {
  dayLabel,
  formatEnergy,
  formatFigure,
  formatGrams,
  gapsLine,
  isScanFigure,
  meterOf,
  sourceLine,
  standingTone,
  standingWord,
  targetsPatch,
  trendOf,
} = c
const { DEFAULT_UNITS } = health

const lb = { ...DEFAULT_UNITS, weight: 'lb' }
const kj = { ...DEFAULT_UNITS, energy: 'kJ' }
const today = '2026-12-20'

function close2(what, got, want) {
  ok(`${what}: got ${got}, want ${want}`, Math.abs(got - want) < 0.01)
}

// ── standing ────────────────────────────────────────────────────────────

check(
  'body fat words',
  ['below', 'within', 'above', 'wellAbove'].map((s) => standingWord('bodyFat', s)),
  ['Low', 'Healthy', 'Raised', 'High'],
)
check(
  'waist-to-height words are body fat words',
  ['below', 'within', 'above', 'wellAbove'].map((s) => standingWord('waistToHeight', s)),
  ['Low', 'Healthy', 'Raised', 'High'],
)
check(
  'lean mass index words',
  ['below', 'within', 'above', 'wellAbove'].map((s) => standingWord('leanMassIndex', s)),
  ['Low', 'Typical', 'Above typical', 'Above typical'],
)
check(
  'no standing, no word',
  [standingWord('bodyFat', null), standingWord('bodyFat', undefined)],
  ['', ''],
)
check(
  'body fat tones',
  ['below', 'within', 'above', 'wellAbove'].map((s) => standingTone('bodyFat', s)),
  ['caution', 'good', 'caution', 'warn'],
)
check(
  'lean mass index: low is caution, above typical is good',
  ['below', 'within', 'above', 'wellAbove'].map((s) => standingTone('leanMassIndex', s)),
  ['caution', 'good', 'good', 'good'],
)
check('a narrow waist is no concern', standingTone('waistToHeight', 'below'), 'good')

// ── the meter ───────────────────────────────────────────────────────────

const fatBands = { min: 3, max: 40, low: 11, high: 21, veryHigh: 28, basis: 'Men 40–59' }
const fatMeter = meterOf(fatBands, 24.6)
close2('healthy band starts at low', fatMeter.healthyLeft, (8 / 37) * 100)
close2('healthy band is low..high wide', fatMeter.healthyWidth, (10 / 37) * 100)
close2('raised zone starts where healthy ends', fatMeter.raisedLeft, (18 / 37) * 100)
close2('raised zone is high..veryHigh wide', fatMeter.raisedWidth, (7 / 37) * 100)
close2('marker is the value', fatMeter.markerLeft, (21.6 / 37) * 100)

const leanBands = { min: 13, max: 27, low: 17, high: 22, basis: 'Men' }
const leanMeter = meterOf(leanBands, 18.6)
check(
  'no raised zone without a very high line',
  [leanMeter.raisedLeft, leanMeter.raisedWidth],
  [null, 0],
)
check(
  'marker clamps to the ends',
  [meterOf(fatBands, 1).markerLeft, meterOf(fatBands, 99).markerLeft],
  [0, 100],
)
check('no span, no meter', meterOf({ ...fatBands, max: 3 }, 10), null)
check('inverted span, no meter', meterOf({ ...fatBands, max: 1 }, 10), null)
check('no bands, no meter', [meterOf(null, 10), meterOf(undefined, 10)], [null, null])
check('a value that is not a number, no meter', meterOf(fatBands, NaN), null)
check(
  'bands wider than the span are clamped',
  meterOf({ min: 10, max: 20, low: 5, high: 25, basis: 'x' }, 15).healthyWidth,
  100,
)

// ── dates and source lines ──────────────────────────────────────────────

check('a day', dayLabel('2026-12-06', today), 'Dec 6')
check('another year shows its year', dayLabel('2025-12-06', today), 'Dec 6, 2025')
check('an instant at local noon', dayLabel(new Date(2026, 11, 6, 12).toISOString(), today), 'Dec 6')
check(
  'no date',
  [dayLabel(null, today), dayLabel('', today), dayLabel('nonsense', today)],
  ['', '', ''],
)

const at = '2026-12-06'
const figure = (source, extra = {}) => ({ value: 1, at, source, device: '', ...extra })
check('scan line', sourceLine('bodyFat', figure('scan'), today), 'From your scan on Dec 6')
check(
  'photo line',
  sourceLine('bodyFat', figure('checkin', { at: '2026-12-18' }), today),
  'Estimated from photos on Dec 18',
)
check(
  'reading line names the device',
  sourceLine('bodyFat', figure('reading', { device: 'Withings' }), today),
  'From Withings',
)
check(
  'reading line without a device',
  sourceLine('bodyFat', figure('reading'), today),
  'From a reading on Dec 6',
)
check(
  'worked lean mass',
  sourceLine('leanMass', figure('worked'), today),
  'Worked out from your weight and body fat',
)
check(
  'resting energy from lean mass',
  sourceLine('restingEnergy', figure('worked'), today, 'leanMass'),
  'Worked out from your lean mass',
)
check(
  'resting energy from the profile',
  sourceLine('restingEnergy', figure('worked'), today, 'profile'),
  'Worked out from your weight, height and age',
)
check(
  'waist over height',
  sourceLine('waistToHeight', figure('worked'), today),
  'Your waist divided by your height',
)
check(
  'scan line without a date',
  sourceLine('boneDensity', figure('scan', { at: null }), today),
  'From your scan',
)

// ── values in the person's units ────────────────────────────────────────

check('body fat', formatFigure('bodyFat', 24.6, DEFAULT_UNITS), '24.6 %')
check('lean mass in kg', formatFigure('leanMass', 58.4, DEFAULT_UNITS), '58.4 kg')
check('lean mass in lb', formatFigure('leanMass', 60, lb), '132.3 lb')
check('visceral fat in kg', formatFigure('visceralFat', 1.18, DEFAULT_UNITS), '1.18 kg')
check('visceral fat in lb', formatFigure('visceralFat', 1.18, lb), '2.6 lb')
check('bone density', formatFigure('boneDensity', 1.21, lb), '1.21 g/cm²')
check('lean mass index', formatFigure('leanMassIndex', 18.64, DEFAULT_UNITS), '18.6 kg/m²')
check('waist-to-height has no unit', formatFigure('waistToHeight', 0.534, DEFAULT_UNITS), '0.53')
check('resting energy', formatFigure('restingEnergy', 1631.4, DEFAULT_UNITS), '1,631 kcal')
check('energy in kJ', formatEnergy(1631, kj), '6,824 kJ')
check('energy suggestion', formatEnergy(2400, DEFAULT_UNITS), '2,400 kcal')
check('protein', [formatGrams(115), formatGrams(NaN)], ['115 g', ''])
check('not a number', formatFigure('bodyFat', NaN, DEFAULT_UNITS), '')

// ── trends ──────────────────────────────────────────────────────────────

check('body fat down is good', trendOf('bodyFat', 24.6, 26.1, DEFAULT_UNITS), {
  text: '-1.5 points',
  good: true,
})
check('body fat up one point', trendOf('bodyFat', 25, 24, DEFAULT_UNITS), {
  text: '+1 point',
  good: false,
})
check('lean mass up is good', trendOf('leanMass', 58.4, 57.6, DEFAULT_UNITS), {
  text: '+0.8 kg',
  good: true,
})
check('lean mass down is not', trendOf('leanMass', 57.6, 58.4, DEFAULT_UNITS), {
  text: '-0.8 kg',
  good: false,
})
check('lean mass change in lb', trendOf('leanMass', 60, 59, lb), { text: '+2.2 lb', good: true })
check('visceral fat down is good', trendOf('visceralFat', 1.18, 1.31, DEFAULT_UNITS), {
  text: '-0.13 kg',
  good: true,
})
check('bone density up is good', trendOf('boneDensity', 1.21, 1.19, DEFAULT_UNITS), {
  text: '+0.02 g/cm²',
  good: true,
})
check('waist-to-height down is good', trendOf('waistToHeight', 0.53, 0.55, DEFAULT_UNITS), {
  text: '-0.02',
  good: true,
})
check('lean mass index up is good', trendOf('leanMassIndex', 18.9, 18.6, DEFAULT_UNITS), {
  text: '+0.3 kg/m²',
  good: true,
})
check('a change too small to show is none', trendOf('bodyFat', 24.62, 24.6, DEFAULT_UNITS), {
  text: 'No change',
  good: null,
})
check(
  'nothing to compare with',
  [
    trendOf('bodyFat', 24.6, null, DEFAULT_UNITS),
    trendOf('bodyFat', 24.6, undefined, DEFAULT_UNITS),
    trendOf('bodyFat', NaN, 24.6, DEFAULT_UNITS),
  ],
  [null, null, null],
)

// ── what is missing ─────────────────────────────────────────────────────

const base = { on: today, suggested: {}, gaps: [] }
const bare = { value: 24.6, source: 'scan', device: '' }

check(
  'sex and birth date, with a figure that has no range',
  gapsLine({ ...base, gaps: ['sex', 'birthDate'], bodyFat: bare }),
  'Add your sex and birth date in Settings to see ranges.',
)
check(
  'birth date alone',
  gapsLine({ ...base, gaps: ['birthDate'], bodyFat: bare }),
  'Add your birth date in Settings to see ranges.',
)
check(
  'no ranges to want when the range is there',
  gapsLine({ ...base, gaps: ['sex', 'birthDate'], bodyFat: { ...bare, bands: fatBands } }),
  null,
)
check('a gap that blocks nothing shown says nothing', gapsLine({ ...base, gaps: ['sex'] }), null)
check(
  'height blocks lean mass index and waist-to-height',
  gapsLine({ ...base, gaps: ['height'], leanMass: bare }),
  'Add your height in Settings to see lean mass index and waist-to-height.',
)
check(
  'height and waist both missing',
  gapsLine({ ...base, gaps: ['height', 'waist'], leanMass: bare }),
  'Add your height in Settings to see lean mass index. Log a waist measurement to see waist-to-height.',
)
check(
  'waist',
  gapsLine({ ...base, gaps: ['waist'] }),
  'Log a waist measurement to see waist-to-height.',
)
check(
  'weight, for resting energy',
  gapsLine({ ...base, gaps: ['weight'] }),
  'Log your weight to see resting energy.',
)
check(
  'weight is no gap when resting energy is there',
  gapsLine({ ...base, gaps: ['weight'], restingEnergy: bare }),
  null,
)
check(
  'body fat',
  gapsLine({ ...base, gaps: ['bodyFat'] }),
  'Add a scan report or a check-in to see body fat.',
)
check('no gaps', gapsLine(base), null)

// ── "Use these" ─────────────────────────────────────────────────────────

check(
  'energy and protein are replaced, the rest left',
  targetsPatch({ kcal: 2000, proteinG: 100, fatG: 70 }, { kcal: 2400, proteinG: 115 }),
  { targets: { kcal: 2400, proteinG: 115, fatG: 70 }, changes: true },
)
check(
  'targets that were not set are filled in',
  targetsPatch({ fatG: 70 }, { kcal: 2400, proteinG: 115 }),
  { targets: { fatG: 70, kcal: 2400, proteinG: 115 }, changes: true },
)
check(
  'the same targets change nothing',
  targetsPatch({ kcal: 2400, proteinG: 115 }, { kcal: 2400, proteinG: 115 }).changes,
  false,
)
check(
  'one differing target is a change',
  targetsPatch({ kcal: 2400, proteinG: 100 }, { kcal: 2400, proteinG: 115 }).changes,
  true,
)
check(
  'a missing suggestion leaves the target alone',
  targetsPatch({ kcal: 2000, proteinG: 100 }, { kcal: null, proteinG: 115 }),
  { targets: { kcal: 2000, proteinG: 115 }, changes: true },
)
check('no suggestion at all', targetsPatch({ kcal: 2000 }, {}).changes, false)

// ── scan figures among reviewed results ─────────────────────────────────

const lab = (name, unit, value = 20) => ({ name, unit, value })
check(
  'whole-body figures are scan figures',
  [
    isScanFigure(lab('Total Body Fat %', '%')),
    isScanFigure(lab('Body fat', '%')),
    isScanFigure(lab('Total body fat', 'percent')),
    isScanFigure(lab('Body fat percentage (%)', '')),
    isScanFigure(lab('Total Lean Mass', 'kg')),
    isScanFigure(lab('Fat-free mass', 'lb')),
    isScanFigure(lab('FFM', 'kg')),
    isScanFigure(lab('Visceral fat (VAT) mass', 'kg')),
    isScanFigure(lab('VAT', 'g')),
    isScanFigure(lab('Total BMD', 'g/cm²')),
    isScanFigure(lab('Bone mineral density', 'g/cm2')),
  ],
  [true, true, true, true, true, true, true, true, true, true, true],
)
check(
  'regional and derived rows are not',
  [
    isScanFigure(lab('Arms Lean Mass', 'kg')),
    isScanFigure(lab('Right Leg Fat %', '%')),
    isScanFigure(lab('Trunk fat', '%')),
    isScanFigure(lab('Android fat %', '%')),
    isScanFigure(lab('Lean + BMC', 'kg')),
    isScanFigure(lab('Lean mass index', 'kg/m²')),
    isScanFigure(lab('Fat mass ratio', '')),
    isScanFigure(lab('Spine BMD', 'g/cm²')),
    isScanFigure(lab('Total BMD T-score', '')),
    isScanFigure(lab('Total BMD Z-score', '')),
    isScanFigure(lab('Appendicular lean mass', 'kg')),
  ],
  [false, false, false, false, false, false, false, false, false, false, false],
)
check(
  'a unit that cannot be told, or the wrong kind, is refused',
  [
    isScanFigure(lab('Lean mass', '')),
    isScanFigure(lab('Visceral fat', '')),
    isScanFigure(lab('Visceral fat area', 'cm2')),
    isScanFigure(lab('Total BMD', '')),
    isScanFigure(lab('Body fat', 'kg')),
  ],
  [false, false, false, false, false],
)
check(
  'ordinary labs and rows without a number are not',
  [
    isScanFigure(lab('Hemoglobin A1c', '%')),
    isScanFigure(lab('LDL cholesterol', 'mg/dL')),
    isScanFigure({ name: 'Total body fat', unit: '%', value: null }),
    isScanFigure({ name: 'Total body fat', unit: '%' }),
  ],
  [false, false, false, false],
)

await close()
finish('composition')
