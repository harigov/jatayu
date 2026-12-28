// Pure helpers for Health: ranges, units, names, colours and nutrition
// arithmetic. No state and no `api` -- `health.svelte.ts` and the
// components import these, and `ui/scripts/health.test.mjs` tests them.
//
// The names and signatures below are the contract the components are
// written against (docs/plans/health.md, "The contract"). Members added
// since are marked as such in their own comments.
//
// Two rules run through the file:
//
//   1. The vault stores every value in its metric's canonical unit
//      (kilograms, metres, kilocalories, mg/dL, degrees Celsius) and this is
//      the one place that converts for display and back, the way
//      `jatayu_core::health::units` does on the Rust side. A glucose of
//      5.5 typed as mg/dL when it was mmol/L is a reading eighteen times too
//      low, so there is exactly one table of what converts and how.
//   2. Days travel as `YYYY-MM-DD` in the reader's local zone, as in every
//      other app; arithmetic on them is `time.ts`'s and what a reader sees
//      is `format.ts`'s cached `Intl` formatters.

import { dateFormat, formatClock } from '../format'
import { ICONS, type IconName } from '../icons'
import { addDays, daysApart, isoDate, locale, startOfDay } from '../time'
import type { HealthRange } from './health.svelte'
import type {
  Activity,
  BucketSize,
  Condition,
  Connector,
  ConnectorInfo,
  DailyValues,
  DocKind,
  ExerciseInfo,
  ExerciseLog,
  BodyRegion,
  ExerciseMeasure,
  Food,
  HealthEntry,
  Instrument,
  Side,
  FoodMatch,
  HealthProfile,
  HealthUnits,
  LabResult,
  Meal,
  MealItem,
  MealSlot,
  MedRule,
  MedSchedule,
  Medication,
  MicroInfo,
  Metric,
  MetricEntry,
  Muscle,
  Nutrients,
  OwnExercise,
  SetKind,
  SizeGroup,
  SleepStage,
  TrainingRoutine,
  Workout,
  WorkSet,
} from '../types'

/** The colour the window tints itself while Health is open. */
export const HEALTH_ACCENT = 'var(--app-health)'

// ── ranges ───────────────────────────────────────────────────────────────

/** How many days each window spans. */
const WINDOW_DAYS: Record<HealthRange, number> = { week: 7, month: 30, quarter: 91, year: 365 }

/**
 * First and last day of the `range` window ending on `anchor`.
 *
 * Rolling, not calendar: a body does not start again on Monday, and a
 * calendar week opened on a Sunday would hold one day -- the resting heart
 * rate measured yesterday would read as "nothing recorded". So "week" is
 * the seven days ending on `anchor`, "month" thirty, "quarter" ninety-one,
 * "year" three hundred and sixty-five. `weekStart` is kept for the
 * signature the components were written against and has nothing to decide.
 */
export function rangeOf(
  range: HealthRange,
  anchor: string,
  weekStart: number,
): { from: string; to: string } {
  void weekStart
  return { from: addDays(anchor, 1 - WINDOW_DAYS[range]), to: anchor }
}

/** `anchor` moved by `delta` whole windows. */
export function stepAnchor(range: HealthRange, anchor: string, delta: number): string {
  return addDays(anchor, WINDOW_DAYS[range] * delta)
}

/** Is this a `YYYY-MM-DD` that names a real day? */
function isDay(value: string): boolean {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) return false
  return isoDate(startOfDay(value)) === value
}

/** "Last 7 days" (or 30, 3 months, 12 months) for a window ending today;
 *  otherwise its dates, "3–9 Nov", with the year only when it is not
 *  `today`'s. */
export function rangeLabel(range: HealthRange, from: string, to: string, today: string): string {
  if (!isDay(from) || !isDay(to)) return ''
  if (to === today) {
    const last: Record<HealthRange, string> = {
      week: 'Last 7 days',
      month: 'Last 30 days',
      quarter: 'Last 3 months',
      year: 'Last 12 months',
    }
    return last[range]
  }
  const year = (d: string) => d.slice(0, 4)
  const otherYear = year(from) !== year(today) || year(to) !== year(today)
  // `formatRange` knows which parts two dates share in this locale -- the
  // month once in "3–9 Nov", twice in "28 Oct – 3 Nov".
  return dateFormat({
    day: 'numeric',
    month: 'short',
    year: otherYear ? 'numeric' : undefined,
  }).formatRange(startOfDay(from), startOfDay(to))
}

/**
 * The local days `from..=to` as instants: midnight at the start of `from` to
 * midnight at the start of the day after `to`. What the commands that take
 * instants (workouts, meals, doses, deleting samples) are given for a range
 * of days. Added after the skeleton.
 */
export function dayInstants(from: string, to: string): { from: string; to: string } {
  return { from: startOfDay(from).toISOString(), to: startOfDay(addDays(to, 1)).toISOString() }
}

/**
 * How wide one point of a series is for a window of `from..=to`: a day up to
 * 92 days (a quarter), a week up to a year, a month beyond -- so a chart
 * never draws more than about a hundred points. Added after the skeleton.
 */
export function bucketFor(from: string, to: string): BucketSize {
  const days = daysApart(from, to) + 1
  if (days <= 92) return 'day'
  if (days <= 366) return 'week'
  return 'month'
}

// ── units ────────────────────────────────────────────────────────────────

/** What a person is shown when they have chosen nothing: the same as
 *  `HealthUnits::default` in the core. */
export const DEFAULT_UNITS: HealthUnits = {
  glucose: 'mg/dL',
  weight: 'kg',
  distance: 'km',
  energy: 'kcal',
  temperature: 'C',
  length: 'cm',
}

/** Which of the person's unit choices a metric answers to. The rest have
 *  none: a heart rate is in beats per minute whoever is looking. */
const UNIT_KIND: Partial<Record<Metric, Exclude<keyof HealthUnits, 'lifting'>>> = {
  blood_glucose: 'glucose',
  weight: 'weight',
  lean_body_mass: 'weight',
  visceral_fat: 'weight',
  walking_running_distance: 'distance',
  cycling_distance: 'distance',
  swimming_distance: 'distance',
  active_energy: 'energy',
  basal_energy: 'energy',
  dietary_energy: 'energy',
  body_temperature: 'temperature',
  wrist_temperature: 'temperature',
  height: 'length',
  waist_circumference: 'length',
  neck_circumference: 'length',
  chest_circumference: 'length',
  hip_circumference: 'length',
  upper_arm_circumference: 'length',
  forearm_circumference: 'length',
  thigh_circumference: 'length',
  calf_circumference: 'length',
}

/** mg/dL in one mmol/L of glucose. */
const MG_DL_PER_MMOL_L = 18.0156
const LB_PER_KG = 2.2046226218
const M_PER_MILE = 1609.344
const KJ_PER_KCAL = 4.184
const M_PER_INCH = 0.0254

/** What a metric's unit is called on screen, where the vault's own spelling
 *  (`count`, `count/min`, `IU`) is not what a reader would say -- chosen by
 *  metric, so it holds whatever the catalogue calls the unit. An empty one is
 *  deliberate: a body mass index has no unit worth writing. */
const LABEL_BY_METRIC: Partial<Record<Metric, string>> = {
  steps: 'steps',
  flights_climbed: 'floors',
  stand_hour: 'hours',
  bmi: '',
  heart_rate: 'bpm',
  resting_heart_rate: 'bpm',
  walking_heart_rate: 'bpm',
  heart_rate_recovery: 'bpm',
  respiratory_rate: 'breaths/min',
  oxygen_saturation: '%',
  body_fat: '%',
  heart_rate_variability: 'ms',
  vo2_max: 'mL/kg/min',
  insulin_basal: 'U',
  insulin_bolus: 'U',
}

/** The words a canonical unit is shown as, for a metric the table above has no word for. */
function unitLabel(metric: Metric, canonical: string): string {
  const own = LABEL_BY_METRIC[metric]
  if (own !== undefined) return own
  switch (canonical) {
    case 'count/min':
      return 'bpm'
    case 'degC':
      return '°C'
    case 'degF':
      return '°F'
    case 'IU':
      return 'U'
    // A bare count is not a unit anyone says out loud.
    case 'count':
    case 'stage':
      return ''
    default:
      return canonical
  }
}

/** The one of a unit that is said for exactly one: "1 step", "1 floor". */
const SINGULAR: Record<string, string> = { steps: 'step', floors: 'floor', hours: 'hour' }

/** The unit `metric` is shown in under `units`; the canonical one (as a
 *  reader writes it: `bpm`, `°C`) when the person has no choice about it. */
export function unitFor(metric: Metric, units: HealthUnits, catalog: MetricEntry[]): string {
  const kind = UNIT_KIND[metric]
  if (kind === 'temperature') return units.temperature === 'F' ? '°F' : '°C'
  if (kind === 'energy') return energyUnit(units)
  if (kind) return units[kind]
  return unitLabel(metric, catalog.find((m) => m.metric === metric)?.unit ?? '')
}

/** What the energy unit is called on screen. Somebody who weighs in pounds
 *  reads "cal", as food labels in the US do; the stored and sent unit stays
 *  `kcal`, so only what is drawn changes. */
export function energyUnit(units: HealthUnits): string {
  if (units.energy !== 'kcal') return units.energy
  return units.weight === 'lb' ? 'cal' : 'kcal'
}

/** A height in whole feet and inches. Rounded to the inch before it is split,
 *  so it never reads 5′ 12″. */
export function feetAndInches(cm: number): { ft: number; inches: number } {
  const total = Math.max(0, Math.round(cm / (M_PER_INCH * 100)))
  return { ft: Math.floor(total / 12), inches: total % 12 }
}

/** Feet and inches as centimeters, which is what a height is stored in. */
export function cmFromFeet(ft: number, inches: number): number {
  return (ft * 12 + inches) * M_PER_INCH * 100
}

/** A height as the person reads it: "5′ 10″" where length is in inches, and
 *  "178 cm" otherwise. */
export function showHeight(cm: number, units: HealthUnits): string {
  if (units.length !== 'in') return `${formatNumber(cm, 0)} cm`
  const { ft, inches } = feetAndInches(cm)
  return `${ft}′ ${inches}″`
}

/** The two answers to "Units" in settings, and what each one sets. Glucose
 *  follows neither, so it is not here. */
const UNIT_SYSTEMS = {
  us: { weight: 'lb', distance: 'mi', temperature: 'F', length: 'in', energy: 'kcal' },
  metric: { weight: 'kg', distance: 'km', temperature: 'C', length: 'cm', energy: 'kcal' },
} as const

export type UnitSystem = keyof typeof UNIT_SYSTEMS | 'own'

/** Which system `units` are, or `own` when they match neither. Kilojoules
 *  match neither, so that the row that chose them stays on screen. */
export function unitSystem(units: HealthUnits): UnitSystem {
  for (const system of ['us', 'metric'] as const) {
    const wanted = Object.entries(UNIT_SYSTEMS[system]) as [keyof HealthUnits, string][]
    if (wanted.every(([key, value]) => units[key] === value)) return system
  }
  return 'own'
}

/** `units` set to all of `system`, keeping the glucose unit. What is lifted
 *  goes along: choosing a system is choosing it for the plates too. */
export function withSystem(units: HealthUnits, system: 'us' | 'metric'): HealthUnits {
  return { ...units, ...UNIT_SYSTEMS[system], lifting: null }
}

/** What weights lifted are said in: their own unit, else the body's. */
export function liftingUnit(units: HealthUnits): 'kg' | 'lb' {
  return (units.lifting ?? units.weight).startsWith('lb') ? 'lb' : 'kg'
}

/** Kilograms lifted, in the shown unit. Exact, as `toDisplay` is. */
export function toLifted(kg: number, units: HealthUnits): number {
  return liftingUnit(units) === 'lb' ? kg * LB_PER_KG : kg
}

/** A lifted weight typed in the shown unit, back to kilograms. */
export function fromLifted(n: number, units: HealthUnits): number {
  return liftingUnit(units) === 'lb' ? n / LB_PER_KG : n
}

/** A canonical value in the shown unit. Exact: `fromDisplay` undoes it, and
 *  rounding is `formatMetric`'s job. */
export function toDisplay(metric: Metric, value: number, units: HealthUnits): number {
  switch (UNIT_KIND[metric]) {
    case 'glucose':
      return units.glucose === 'mmol/L' ? value / MG_DL_PER_MMOL_L : value
    case 'weight':
      return units.weight === 'lb' ? value * LB_PER_KG : value
    case 'distance':
      // Canonical metres.
      return units.distance === 'mi' ? value / M_PER_MILE : value / 1000
    case 'energy':
      return units.energy === 'kJ' ? value * KJ_PER_KCAL : value
    case 'temperature':
      if (units.temperature !== 'F') return value
      // A wrist reading is a deviation from baseline, not a temperature: a
      // degree warmer is 1.8 degrees warmer in Fahrenheit, and 32 is not
      // added to a difference.
      return metric === 'wrist_temperature' ? value * 1.8 : value * 1.8 + 32
    case 'length':
      // Canonical metres.
      return units.length === 'in' ? value / M_PER_INCH : value * 100
    default:
      return value
  }
}

/** A value typed in the shown unit, back to canonical. */
export function fromDisplay(metric: Metric, value: number, units: HealthUnits): number {
  switch (UNIT_KIND[metric]) {
    case 'glucose':
      return units.glucose === 'mmol/L' ? value * MG_DL_PER_MMOL_L : value
    case 'weight':
      return units.weight === 'lb' ? value / LB_PER_KG : value
    case 'distance':
      return units.distance === 'mi' ? value * M_PER_MILE : value * 1000
    case 'energy':
      return units.energy === 'kJ' ? value / KJ_PER_KCAL : value
    case 'temperature':
      if (units.temperature !== 'F') return value
      return metric === 'wrist_temperature' ? value / 1.8 : (value - 32) / 1.8
    case 'length':
      return units.length === 'in' ? value * M_PER_INCH : value / 100
    default:
      return value
  }
}

/** Most decimals a metric is shown with: enough to see it move, not so many
 *  that the watch's own noise is. Trailing zeros are not drawn. */
const DIGITS: Partial<Record<Metric, number>> = {
  vo2_max: 1,
  respiratory_rate: 1,
  weight: 1,
  body_fat: 1,
  lean_body_mass: 1,
  visceral_fat: 2,
  bone_density: 2,
  bmi: 1,
  body_temperature: 1,
  wrist_temperature: 2,
  insulin_basal: 1,
  insulin_bolus: 1,
  dietary_fiber: 1,
  waist_circumference: 1,
  neck_circumference: 1,
  chest_circumference: 1,
  hip_circumference: 1,
  upper_arm_circumference: 1,
  forearm_circumference: 1,
  thigh_circumference: 1,
  calf_circumference: 1,
}

/** How many decimals `metric` is shown with under `units`. */
export function digitsFor(metric: Metric, units: HealthUnits): number {
  const kind = UNIT_KIND[metric]
  if (kind === 'glucose') return units.glucose === 'mmol/L' ? 1 : 0
  if (kind === 'distance') return 2
  if (kind === 'length' && metric === 'height') return units.length === 'in' ? 1 : 0
  if (kind === 'temperature') return metric === 'wrist_temperature' ? 2 : 1
  return DIGITS[metric] ?? 0
}

const numbers = new Map<string, Intl.NumberFormat>()

/** `value` with at most `digits` decimals, grouped the reader's way: "8,432",
 *  "81.4". Built once per language and width, as `format.ts`'s formatters are. */
export function formatNumber(value: number, digits = 0): string {
  const key = `${locale()}\u0000${digits}`
  let made = numbers.get(key)
  if (!made) {
    made = new Intl.NumberFormat(locale(), { maximumFractionDigits: digits })
    numbers.set(key, made)
  }
  return made.format(value)
}

/** "72 bpm", "81.4 kg", "8,432 steps", "7 h 12 min", "97 %". */
export function formatMetric(
  metric: Metric,
  value: number,
  units: HealthUnits,
  catalog: MetricEntry[],
): string {
  if (!Number.isFinite(value)) return ''
  if (metric === 'sleep_stage') {
    const stage = STAGE_CODES[Math.round(value)]
    return stage ? stageName(stage) : ''
  }
  // Minutes are read as a duration: 72 minutes is "1 h 12 min".
  if (catalog.find((m) => m.metric === metric)?.unit === 'min') return durationText(value)
  // Canonical metres; feet and inches are two numbers, not a decimal one.
  if (metric === 'height' && units.length === 'in') return showHeight(value * 100, units)
  const digits = digitsFor(metric, units)
  const shown = toDisplay(metric, value, units)
  const text = formatNumber(shown, digits)
  const unit = unitFor(metric, units, catalog)
  if (!unit) return text
  const scale = 10 ** digits
  return `${text} ${Math.round(shown * scale) / scale === 1 ? (SINGULAR[unit] ?? unit) : unit}`
}

/** "7 h 12 min", "45 min". */
export function durationText(minutes: number): string {
  const total = Math.max(0, Math.round(Number.isFinite(minutes) ? minutes : 0))
  if (total < 60) return `${total} min`
  const hours = Math.floor(total / 60)
  const rest = total % 60
  return rest === 0 ? `${hours} h` : `${hours} h ${String(rest).padStart(2, '0')} min`
}

// ── names and colours ────────────────────────────────────────────────────

const ACTIVITY_NAMES: Record<Activity, string> = {
  walking: 'Walking',
  running: 'Running',
  cycling: 'Cycling',
  swimming: 'Swimming',
  hiking: 'Hiking',
  rowing: 'Rowing',
  elliptical: 'Elliptical',
  stair_climbing: 'Stair climbing',
  strength_training: 'Strength training',
  functional_training: 'Functional training',
  core_training: 'Core training',
  hiit: 'HIIT',
  yoga: 'Yoga',
  pilates: 'Pilates',
  dance: 'Dance',
  martial_arts: 'Martial arts',
  tennis: 'Tennis',
  soccer: 'Soccer',
  basketball: 'Basketball',
  golf: 'Golf',
  cooldown: 'Cooldown',
  mindfulness: 'Mindfulness',
  flexibility: 'Flexibility',
  other: 'Workout',
}

export function activityName(activity: Activity): string {
  return ACTIVITY_NAMES[activity] ?? 'Workout'
}

const STAGE_NAMES: Record<SleepStage, string> = {
  inBed: 'In bed',
  awake: 'Awake',
  asleep: 'Asleep',
  core: 'Core',
  deep: 'Deep',
  rem: 'REM',
}

/** The stages by the number a sleep-stage sample stores (`SleepStage::code`). */
const STAGE_CODES: Record<number, SleepStage> = {
  0: 'inBed',
  1: 'awake',
  2: 'asleep',
  3: 'core',
  4: 'deep',
  5: 'rem',
}

export function stageName(stage: SleepStage): string {
  return STAGE_NAMES[stage] ?? stage
}

// Colour is never the only thing telling two of these apart -- a hypnogram's
// stage is also its height, a glucose band its place in the bar -- but where
// it is the thing, it is chosen to survive a red-green colour-vision
// difference: the pairs that difference confuses (red with green, orange with
// olive) are never neighbours, and every neighbouring pair differs in
// lightness as well as hue. All of them are the theme's own tokens, so they
// follow it into dark and glass themes.

/** Each sleep stage's colour, as a CSS value. Blues for sleep, deepening with
 *  depth; purple for REM; amber for being awake; grey for lying in bed. The
 *  night a card is painted as has its own (`--stage-*`, in `scenes.css`). */
export const SLEEP_STAGE_COLORS: Record<SleepStage, string> = {
  inBed: 'var(--fg-faint)',
  awake: 'var(--stage-awake, var(--warning))',
  asleep: 'var(--stage-core, color-mix(in oklab, var(--info) 45%, var(--bg-raised)))',
  core: 'var(--stage-core, var(--info))',
  deep: 'var(--stage-deep, color-mix(in oklab, var(--info) 55%, var(--fg)))',
  rem: 'var(--stage-rem, var(--aqi-5))',
}

export type GlucoseBand = 'veryLow' | 'low' | 'inRange' | 'high' | 'veryHigh'

/** Which consensus band a reading in mg/dL falls in: under 54 very low, 54 to
 *  69 low, 70 to 180 in range, 181 to 250 high, over 250 very high (Battelino
 *  et al., 2019 -- the bands `glucose.rs` counts time in). */
export function glucoseBand(mgdl: number): GlucoseBand {
  if (mgdl < 54) return 'veryLow'
  if (mgdl < 70) return 'low'
  if (mgdl <= 180) return 'inRange'
  if (mgdl <= 250) return 'high'
  return 'veryHigh'
}

/** The bands in the order a bar stacks them, lowest first. */
export const GLUCOSE_BANDS: readonly GlucoseBand[] = [
  'veryLow',
  'low',
  'inRange',
  'high',
  'veryHigh',
]

/** Reds below range, blue in it, gold and purple above: in range is blue, not
 *  green, so it is never the colour next to red that a red-green difference
 *  would merge. */
export const GLUCOSE_COLORS: Record<GlucoseBand, string> = {
  veryLow: 'var(--aqi-6)',
  low: 'var(--danger)',
  inRange: 'var(--info)',
  high: 'var(--star)',
  veryHigh: 'var(--aqi-5)',
}

const GLUCOSE_BAND_NAMES: Record<GlucoseBand, string> = {
  veryLow: 'Very low',
  low: 'Low',
  inRange: 'In range',
  high: 'High',
  veryHigh: 'Very high',
}

/** "Very low", "In range". Added after the skeleton. */
export function glucoseBandName(band: GlucoseBand): string {
  return GLUCOSE_BAND_NAMES[band]
}

const SLOT_NAMES: Record<MealSlot, string> = {
  breakfast: 'Breakfast',
  lunch: 'Lunch',
  dinner: 'Dinner',
  snack: 'Snack',
}

export function slotName(slot: MealSlot): string {
  return SLOT_NAMES[slot] ?? slot
}

const DOC_KIND_NAMES: Record<DocKind, string> = {
  labReport: 'Lab report',
  visitNote: 'Visit note',
  imaging: 'Imaging',
  discharge: 'Discharge summary',
  prescription: 'Prescription',
  immunization: 'Immunization',
  insurance: 'Insurance',
  fhir: 'Health record',
  ecg: 'ECG',
  other: 'Document',
}

export function docKindName(kind: DocKind): string {
  return DOC_KIND_NAMES[kind] ?? 'Document'
}

/** "Mon" for 1, "Sun" for 7, in the reader's language. */
function weekdayName(day: number): string {
  // 1 January 2024 was a Monday.
  return dateFormat({ weekday: 'short' }).format(new Date(2024, 0, day))
}

function joinList(items: string[]): string {
  return new Intl.ListFormat(locale(), { style: 'long', type: 'conjunction' }).format(items)
}

/** "Every day at 7:00 AM and 7:00 PM", "Mon, Wed, Fri at 8:00 AM",
 *  "As needed" -- times in the reader's own clock. */
export function scheduleText(schedule: MedSchedule): string {
  if (schedule.type === 'asNeeded') return 'As needed'
  const times = [...schedule.times].sort()
  const at = times.length > 0 ? ` at ${joinList(times.map(formatClock))}` : ''
  switch (schedule.type) {
    case 'daily':
      return `Every day${at}`
    case 'weekly': {
      const days = [...new Set(schedule.days)].filter((d) => d >= 1 && d <= 7).sort((a, b) => a - b)
      if (days.length === 0 || days.length === 7) return `Every day${at}`
      if (days.join() === '1,2,3,4,5') return `Weekdays${at}`
      if (days.join() === '6,7') return `Weekends${at}`
      return `${days.map(weekdayName).join(', ')}${at}`
    }
    case 'everyNDays':
      if (schedule.n <= 1) return `Every day${at}`
      return schedule.n === 2 ? `Every other day${at}` : `Every ${schedule.n} days${at}`
  }
}

/** "Empty stomach: nothing to eat for 30 min after", "4 h apart from
 *  calcium, iron". */
export function ruleText(rule: MedRule): string {
  switch (rule.type) {
    case 'emptyStomach':
      return `Empty stomach: nothing to eat for ${formatNumber(rule.minutes)} min after`
    case 'withFood':
      return `With food: a meal within ${formatNumber(rule.minutes)} min`
    case 'apartFrom':
      return `${formatNumber(rule.hours, 1)} h apart from ${rule.tags.join(', ')}`
  }
}

/** What a lab result's trend groups by: its LOINC code, or its name. */
export function labKey(lab: LabResult): string {
  return lab.code || `name:${lab.name.toLowerCase()}`
}

/** Is a result outside its own reference range (or flagged so)? A lab's own
 *  flag wins where it gave one; with none, the numbers decide. */
export function labOutOfRange(lab: LabResult): boolean {
  if (
    lab.flag === 'low' ||
    lab.flag === 'high' ||
    lab.flag === 'abnormal' ||
    lab.flag === 'critical'
  ) {
    return true
  }
  if (lab.flag === 'normal') return false
  if (lab.value === null || lab.value === undefined) return false
  if (lab.refLow !== null && lab.refLow !== undefined && lab.value < lab.refLow) return true
  return lab.refHigh !== null && lab.refHigh !== undefined && lab.value > lab.refHigh
}

// ── what the app is about, in lists ──────────────────────────────────────

/** Every metric, in catalogue order -- to tell a stored one from anything else
 *  (a remembered choice from a build with different metrics). Added after
 *  the skeleton. */
export const METRICS: readonly Metric[] = [
  'steps',
  'walking_running_distance',
  'cycling_distance',
  'swimming_distance',
  'active_energy',
  'basal_energy',
  'exercise_time',
  'stand_time',
  'stand_hour',
  'flights_climbed',
  'time_in_daylight',
  'heart_rate',
  'resting_heart_rate',
  'walking_heart_rate',
  'heart_rate_variability',
  'heart_rate_recovery',
  'vo2_max',
  'respiratory_rate',
  'oxygen_saturation',
  'weight',
  'body_fat',
  'lean_body_mass',
  'visceral_fat',
  'bone_density',
  'bmi',
  'height',
  'waist_circumference',
  'neck_circumference',
  'chest_circumference',
  'hip_circumference',
  'upper_arm_circumference',
  'forearm_circumference',
  'thigh_circumference',
  'calf_circumference',
  'body_temperature',
  'wrist_temperature',
  'blood_pressure_systolic',
  'blood_pressure_diastolic',
  'blood_glucose',
  'insulin_basal',
  'insulin_bolus',
  'dietary_energy',
  'dietary_carbs',
  'dietary_protein',
  'dietary_fat',
  'dietary_fiber',
  'dietary_sugar',
  'dietary_sodium',
  'dietary_caffeine',
  'water',
  'sleep_stage',
  'mindful_minutes',
]

/** The metrics the Vitals pane lists and reads the latest value of, in the
 *  order its tiles are drawn. Added after the skeleton. */
export const VITALS_METRICS: readonly Metric[] = [
  'resting_heart_rate',
  'heart_rate',
  'heart_rate_variability',
  'blood_pressure_systolic',
  'blood_pressure_diastolic',
  'oxygen_saturation',
  'respiratory_rate',
  'body_temperature',
  'wrist_temperature',
  'blood_glucose',
  'weight',
  'body_fat',
  'bmi',
  'vo2_max',
  'walking_heart_rate',
]

/** Is this condition one a glucose dashboard belongs to: diabetes by its
 *  template, or any condition whose plan watches blood glucose? Added after
 *  the skeleton. */
export function isGlucoseCondition(condition: Condition): boolean {
  if (condition.template === 'type1Diabetes' || condition.template === 'type2Diabetes') return true
  return condition.plan.watch.some((m) => m.type === 'metric' && m.metric === 'blood_glucose')
}

// ── nutrition ────────────────────────────────────────────────────────────

export const NO_NUTRIENTS: Nutrients = { kcal: 0, proteinG: 0, carbsG: 0, fatG: 0, extra: {} }

/** The six Fitzpatrick skin tones, for the swatches in Settings and the body
 *  drawn on the dashboard. Data, not theme colours: a person's skin does not
 *  change with the interface's light or dark theme. */
export const SKIN_TONES: readonly { tone: number; label: string; color: string }[] = [
  { tone: 1, label: 'I', color: '#ffdbb4' },
  { tone: 2, label: 'II', color: '#edb98a' },
  { tone: 3, label: 'III', color: '#d08b5b' },
  { tone: 4, label: 'IV', color: '#ae5d29' },
  { tone: 5, label: 'V', color: '#694d3a' },
  { tone: 6, label: 'VI', color: '#2c1b18' },
]

/** Whole years old on `today`, as the vault works it out: zero for a date in
 *  the future, and a birthday later in the year not yet counted. */
export function ageYears(birthDate: string, today: string): number | null {
  const born = birthDate.split('-').map(Number)
  const now = today.split('-').map(Number)
  if (born.length !== 3 || now.length !== 3 || born.some((n) => !Number.isFinite(n))) {
    return null
  }
  const [by, bm, bd] = born as [number, number, number]
  const [ty, tm, td] = now as [number, number, number]
  let age = ty - by
  if (tm < bm || (tm === bm && td < bd)) age -= 1
  return Math.max(0, age)
}

/** Which yardstick of daily figures applies: the person's own choice, or the
 *  one their sex and age imply. No sex is the food label's Daily Values, as
 *  `HealthSettings::daily_values` does on the Rust side. */
export function dailyValuesFor(
  profile: HealthProfile | null | undefined,
  today: string,
): DailyValues {
  const sex = profile?.sex ?? null
  if (!sex) return 'label'
  const age = profile?.birthDate ? ageYears(profile.birthDate, today) : null
  const plus = age !== null && age >= 51
  if (sex === 'female') return plus ? 'woman51Plus' : 'womanUnder51'
  return plus ? 'man51Plus' : 'manUnder51'
}

/** The day's figure for `micro` under `values`, or `null` when it has none
 *  (every `Info` nutrient, and anything the catalogue leaves out). */
export function microDaily(micro: MicroInfo, values: DailyValues): number | null {
  return micro.daily[values] ?? null
}

/** Whether `values` is the over-51 yardstick, for choosing an upper limit. */
function overFifty(values: DailyValues): boolean {
  return values === 'man51Plus' || values === 'woman51Plus'
}

/** The upper limit for `micro` under `values`, or `null` where it has none.
 *  The label's Daily Values use the under-51 limit, as the core does. */
export function microUpper(micro: MicroInfo, values: DailyValues): number | null {
  const upper = micro.upper
  if (!upper) return null
  return overFifty(values) ? upper.from51 : upper.under51
}

/** Whether a supplement's contents hold anything worth counting. */
export function hasContents(contents: Nutrients | null | undefined): boolean {
  if (!contents) return false
  if (contents.kcal > 0 || contents.proteinG > 0 || contents.carbsG > 0 || contents.fatG > 0) {
    return true
  }
  for (const key of ['fiberG', 'sugarG', 'satFatG', 'sodiumMg'] as const) {
    if ((contents[key] ?? 0) > 0) return true
  }
  return Object.values(contents.extra ?? {}).some((v) => v > 0)
}

/** A label's serving, "2 softgels" or "1 tablet": its count and its unit as
 *  printed, or `null` when it does not start with a number. */
export function parseServing(serving: string): { count: number; unit: string } | null {
  const m = /^\s*(\d+(?:[.,]\d+)?)\s*(.*?)\s*$/.exec(serving)
  if (!m) return null
  const count = Number((m[1] ?? '').replace(',', '.'))
  if (!Number.isFinite(count) || count <= 0) return null
  return { count, unit: m[2] ?? '' }
}

/** Whether two dose units name the same thing, one or many: "softgel" and
 *  "Softgels", "gummy" and "gummies". */
export function sameDoseUnit(a: string, b: string): boolean {
  const one = (u: string) =>
    u
      .trim()
      .toLowerCase()
      .replace(/ies$/, 'y')
      .replace(/([^s])s$/, '$1')
  return one(a) === one(b)
}

/** `contents` times `factor`, kept to the millionth: what a label gives for a
 *  serving of two, for a dose of one. */
export function scaleContents(contents: Nutrients, factor: number): Nutrients {
  const f = (n: number) => Math.round(n * factor * 1_000_000) / 1_000_000
  const out: Nutrients = {
    kcal: f(contents.kcal),
    proteinG: f(contents.proteinG),
    carbsG: f(contents.carbsG),
    fatG: f(contents.fatG),
    extra: {},
  }
  for (const key of ['fiberG', 'sugarG', 'satFatG', 'sodiumMg'] as const) {
    const value = contents[key]
    if (value !== null && value !== undefined) out[key] = f(value)
  }
  for (const [key, value] of Object.entries(contents.extra ?? {})) out.extra[key] = f(value)
  return out
}

/** An item given the USDA table's food for its weight: the table's nutrients
 *  replace the item's vitamins and minerals (`tableKeys`, the catalogue's
 *  keys; any other extra it carried stays), and fill the optional ones the
 *  item did not have (fibre, sugar, saturated fat, sodium), leaving its
 *  energy and macronutrients as they were logged. An item that already had
 *  a row is changing rows: the new row's optional values replace the old
 *  row's, since what it filled cannot be told from what was typed. */
export function applyFoodReference(
  item: MealItem,
  match: FoodMatch,
  tableKeys: readonly string[],
): MealItem {
  const changing = item.reference != null
  const base = changing ? clearFoodReference(item, tableKeys) : item
  const scaled = scaleNutrients(match.food.per100g, base.grams ?? 0)
  const nutrients: Nutrients = {
    ...base.nutrients,
    extra: { ...base.nutrients.extra, ...scaled.extra },
  }
  for (const key of ['fiberG', 'sugarG', 'satFatG', 'sodiumMg'] as const) {
    if (scaled[key] == null) continue
    if (changing || nutrients[key] === null || nutrients[key] === undefined) {
      nutrients[key] = scaled[key]
    }
  }
  return {
    ...base,
    nutrients,
    reference: { fdcId: match.food.fdcId, name: match.food.name },
  }
}

/** An item taken off the USDA table: the table's nutrient keys are cleared
 *  from `extra` (anything else it carried stays) and its reference is gone. */
export function clearFoodReference(item: MealItem, keys: readonly string[]): MealItem {
  const extra = { ...item.nutrients.extra }
  for (const key of keys) delete extra[key]
  return {
    ...item,
    nutrients: { ...item.nutrients, extra },
    reference: null,
  }
}

/** To the hundredth: what a plate's arithmetic is worth, and no floating-point
 *  tail (`0.1 + 0.2`) in what is stored. */
function hundredths(n: number): number {
  return Math.round(n * 100) / 100
}

/** An optional nutrient scaled, or left absent when the food does not say. */
function scaleOptional(value: number | null | undefined, factor: number): number | null {
  return value === null || value === undefined ? null : hundredths(value * factor)
}

/** `per100g` for `grams`: a food's nutrients are per 100 g (or 100 ml). */
export function scaleNutrients(per100g: Nutrients, grams: number): Nutrients {
  const factor = (Number.isFinite(grams) ? Math.max(0, grams) : 0) / 100
  const out: Nutrients = {
    kcal: hundredths(per100g.kcal * factor),
    proteinG: hundredths(per100g.proteinG * factor),
    carbsG: hundredths(per100g.carbsG * factor),
    fatG: hundredths(per100g.fatG * factor),
    extra: {},
  }
  for (const key of ['fiberG', 'sugarG', 'satFatG', 'sodiumMg'] as const) {
    const scaled = scaleOptional(per100g[key], factor)
    if (scaled !== null) out[key] = scaled
  }
  for (const [name, value] of Object.entries(per100g.extra ?? {})) {
    out.extra[name] = hundredths(value * factor)
  }
  return out
}

/** The sum. An optional nutrient is summed wherever any item has it, so a
 *  meal of one item that knows its fibre and one that does not still has a
 *  fibre figure -- a lower bound, which is what "logged" means. */
export function sumNutrients(all: Nutrients[]): Nutrients {
  const out: Nutrients = { kcal: 0, proteinG: 0, carbsG: 0, fatG: 0, extra: {} }
  for (const n of all) {
    out.kcal += n.kcal
    out.proteinG += n.proteinG
    out.carbsG += n.carbsG
    out.fatG += n.fatG
    for (const key of ['fiberG', 'sugarG', 'satFatG', 'sodiumMg'] as const) {
      const value = n[key]
      if (value !== null && value !== undefined) out[key] = (out[key] ?? 0) + value
    }
    for (const [name, value] of Object.entries(n.extra ?? {})) {
      out.extra[name] = (out.extra[name] ?? 0) + value
    }
  }
  out.kcal = hundredths(out.kcal)
  out.proteinG = hundredths(out.proteinG)
  out.carbsG = hundredths(out.carbsG)
  out.fatG = hundredths(out.fatG)
  for (const key of ['fiberG', 'sugarG', 'satFatG', 'sodiumMg'] as const) {
    const value = out[key]
    if (value !== null && value !== undefined) out[key] = hundredths(value)
  }
  for (const name of Object.keys(out.extra)) out.extra[name] = hundredths(out.extra[name] ?? 0)
  return out
}

/** Grams in `amount` of `unit` for `food` (`g`, `ml`, or a serving's name);
 *  `null` for a unit the food has no serving called, or a nonsense amount. */
export function gramsOf(food: Food, amount: number, unit: string): number | null {
  if (!Number.isFinite(amount) || amount < 0) return null
  const wanted = unit.trim().toLowerCase()
  // A millilitre is a gram, which is how a drink's "per 100 ml" is read.
  if (wanted === 'g' || wanted === 'ml') return amount
  const serving = food.servings.find((s) => s.name.trim().toLowerCase() === wanted)
  return serving ? amount * serving.grams : null
}

/** A meal item for `amount` of `unit` of `food`, nutrients worked out now --
 *  so editing the food later does not rewrite what was eaten. Named and
 *  spelt as the vault's `nutrition::item` does: the brand in brackets after
 *  the name, `g` and `ml` in lower case, a serving under its own name. */
export function itemFor(food: Food, amount: number, unit: string): MealItem | null {
  const grams = gramsOf(food, amount, unit)
  if (grams === null) return null
  const wanted = unit.trim().toLowerCase()
  const kept =
    wanted === 'g' || wanted === 'ml'
      ? wanted
      : (food.servings.find((s) => s.name.trim().toLowerCase() === wanted)?.name ?? unit)
  const brand = food.brand.trim()
  return {
    foodId: food.id,
    name: brand ? `${food.name} (${brand})` : food.name,
    amount,
    unit: kept,
    grams,
    nutrients: scaleNutrients(food.per100g, grams),
    estimated: food.source.type === 'estimate',
  }
}

// ── making things ────────────────────────────────────────────────────────
//
// Added after the skeleton: the blank record an editor starts from. The vault
// takes a record's id from the interface (`save_*` is a plain upsert), as
// Money's and Screen time's do.

/** A fresh id for a record that has not been saved yet. */
export function newId(): string {
  return crypto.randomUUID()
}

/** The slot a meal at this hour of the day is, until somebody says otherwise. */
export function slotAt(at: Date): MealSlot {
  const hour = at.getHours() + at.getMinutes() / 60
  if (hour >= 4 && hour < 10.5) return 'breakfast'
  if (hour >= 10.5 && hour < 15) return 'lunch'
  if (hour >= 17 && hour < 21.5) return 'dinner'
  return 'snack'
}

/** An empty meal at `at`, in the slot that hour usually is. */
export function newMeal(at: Date = new Date()): Meal {
  const now = new Date().toISOString()
  return {
    id: newId(),
    at: at.toISOString(),
    offsetMin: -at.getTimezoneOffset(),
    slot: slotAt(at),
    name: '',
    items: [],
    photo: null,
    note: '',
    createdAt: now,
    updatedAt: now,
  }
}

/** A tablet once a day at eight: what the medication editor starts from. */
export function newMedication(sortOrder = 0): Medication {
  const now = new Date().toISOString()
  return {
    id: newId(),
    name: '',
    kind: 'prescription',
    form: 'tablet',
    strength: '',
    dose: 1,
    doseUnit: 'tablet',
    schedule: { type: 'daily', times: ['08:00:00'] },
    rules: [],
    tags: [],
    status: 'active',
    started: isoDate(new Date()),
    stopped: null,
    stopReason: '',
    history: [],
    conditionIds: [],
    prescriber: '',
    pharmacy: '',
    supply: null,
    remind: true,
    codes: [],
    sourceNames: [],
    notes: '',
    sortOrder,
    createdAt: now,
    updatedAt: now,
  }
}

// ── sources ──────────────────────────────────────────────────────────────
//
// Added for the phone app (docs/plans/phone.md): two connectors that are this
// app itself, on a phone, reading the phone's own health store. The phone app
// binds its source to the phone's own pairing -- the token it reads mail and
// writes notes with -- so such a source's `tokenId` is the pairing's id, and
// revoking it would unpair the phone from the vault altogether. Deleting a
// phone source therefore never revokes that token.

/** Whether a source of this connector is the phone app: HealthKit read on an
 *  iPhone, Health Connect on Android. */
export function isPhoneApp(connector: Connector): boolean {
  return connector === 'appleHealth' || connector === 'healthConnect'
}

/** Whether a source sends by itself, unasked, and so can go quiet: the phone
 *  app, and any source a connector fetches on a timer. An export is imported
 *  when somebody imports it and readings are typed when somebody types them,
 *  so neither is ever late. A retired Health Auto Export source does not send
 *  any more. The vault's stale check says the same (`stale_sources`,
 *  `quiet_notices`). */
export function sendsOnItsOwn(source: { connector: Connector; fetched?: boolean }): boolean {
  return source.fetched === true || isPhoneApp(source.connector)
}

/** When a source was last heard from, for saying it went quiet. A fetched
 *  one answers every few minutes whether or not its device has anything new
 *  (a sensor that ended still answers), so it is heard when it last brought
 *  a reading. The vault's `HealthSource::heard_at` says the same. */
export function heardAt(source: {
  fetched?: boolean
  status: { lastReceivedAt?: string | null; newestSampleAt?: string | null }
}): string | undefined {
  const at = source.fetched ? source.status.newestSampleAt : source.status.lastReceivedAt
  return at ?? undefined
}

/** A connector's card subtitle and default name come from what it says of
 *  itself; one this app does not know (a plugin gone, an older build) is its
 *  id, so a card is never blank. */
export function connectorName(infos: readonly ConnectorInfo[], id: Connector): string {
  return infos.find((c) => c.id === id)?.name ?? id
}

/** The subtitle of a source's card. */
export function connectorDescribe(infos: readonly ConnectorInfo[], id: Connector): string {
  return infos.find((c) => c.id === id)?.describe ?? id
}

/** The icon a connector asked for, when the app's set has it; otherwise one
 *  that exists. The name comes from the server, so it is checked, not trusted. */
export function connectorIcon(infos: readonly ConnectorInfo[], id: Connector): IconName {
  const name = infos.find((c) => c.id === id)?.icon
  return name !== undefined && Object.hasOwn(ICONS, name) ? (name as IconName) : FALLBACK_ICON
}

const FALLBACK_ICON: IconName = 'heart-pulse'

/** A connector's text, split on its `**bold**` marks. The only markup a
 *  connector's words carry, and never HTML: the caller draws each part as
 *  text, bold ones in `<b>`. A `**` with no partner stays as typed. */
export function boldParts(text: string): { text: string; bold: boolean }[] {
  const parts: { text: string; bold: boolean }[] = []
  let at = 0
  while (at < text.length) {
    const open = text.indexOf('**', at)
    if (open < 0) break
    const close = text.indexOf('**', open + 2)
    if (close < 0) break
    if (open > at) parts.push({ text: text.slice(at, open), bold: false })
    if (close > open + 2) parts.push({ text: text.slice(open + 2, close), bold: true })
    at = close + 2
  }
  if (at < text.length) parts.push({ text: text.slice(at), bold: false })
  return parts
}

// ── training ─────────────────────────────────────────────────────────────
//
// Added for the Training view: the exercise names, the open-session rule and
// the arithmetic a session is shown by. Sets store kilograms; the components
// convert with `toDisplay`/`fromDisplay` for the weight metric, as every
// other number does.

/** The source a workout typed in here is filed under, as `MANUAL_SOURCE` in
 *  the core. */
export const MANUAL_SOURCE = 'Jatayu'

/** Every muscle the exercise library knows, in the core's order. */
export const MUSCLES: readonly Muscle[] = [
  'abdominals',
  'abductors',
  'adductors',
  'biceps',
  'calves',
  'chest',
  'forearms',
  'glutes',
  'hamstrings',
  'lats',
  'lower_back',
  'middle_back',
  'neck',
  'quadriceps',
  'shoulders',
  'traps',
  'triceps',
]

const MUSCLE_NAMES: Record<Muscle, string> = {
  abdominals: 'Abdominals',
  abductors: 'Abductors',
  adductors: 'Adductors',
  biceps: 'Biceps',
  calves: 'Calves',
  chest: 'Chest',
  forearms: 'Forearms',
  glutes: 'Glutes',
  hamstrings: 'Hamstrings',
  lats: 'Lats',
  lower_back: 'Lower back',
  middle_back: 'Middle back',
  neck: 'Neck',
  quadriceps: 'Quadriceps',
  shoulders: 'Shoulders',
  traps: 'Traps',
  triceps: 'Triceps',
}

/** "Lower back", "Quadriceps". */
export function muscleName(muscle: Muscle): string {
  return MUSCLE_NAMES[muscle] ?? muscle
}

const MEASURE_NAMES: Record<ExerciseMeasure, string> = {
  weightReps: 'Weight × reps',
  reps: 'Reps',
  time: 'Time',
  distanceTime: 'Distance and time',
}

/** "Weight × reps", "Reps", "Time", "Distance and time". */
export function measureName(measure: ExerciseMeasure): string {
  return MEASURE_NAMES[measure] ?? measure
}

/** Whether an exercise is a stretch, held for a time, as
 *  `ExerciseInfo::is_stretch` has it. One of the person's own says so by name. */
export function isStretch(
  info: Pick<ExerciseInfo, 'category' | 'measure' | 'own' | 'name'>,
): boolean {
  return (
    info.measure === 'time' &&
    (info.category === 'stretching' || (info.own && info.name.toLowerCase().includes('stretch')))
  )
}

/** One of the person's own exercises, in the shape the library's rows are
 *  read in -- category "custom", no instructions. */
export function ownExerciseInfo(exercise: OwnExercise): ExerciseInfo {
  return {
    id: exercise.id,
    name: exercise.name,
    category: 'custom',
    equipment: exercise.equipment,
    level: '',
    mechanic: '',
    primary: [...exercise.primary],
    secondary: [...exercise.secondary],
    measure: exercise.measure,
    common: false,
    own: true,
    instructions: [],
  }
}

/** How recently a set must have been logged for a session to be open. */
export const OPEN_SESSION_MINUTES = 90

/** When the last set of a session was: the latest set's `doneAt` (else the
 *  workout's own end). `null` when the workout has no sets. */
export function sessionLastSetAt(workout: Pick<Workout, 'end' | 'exercises'>): string | null {
  let latest: number | null = null
  for (const log of workout.exercises ?? []) {
    for (const set of log.sets ?? []) {
      const at = Date.parse(set.doneAt ?? workout.end)
      if (Number.isFinite(at) && (latest === null || at > latest)) latest = at
    }
  }
  return latest === null ? null : new Date(latest).toISOString()
}

/**
 * The session a "Resume workout" button continues: the newest workout that
 * is not hidden, has sets, and whose last set was logged under ninety minutes
 * ago. A logged session merged onto a watch workout counts too -- after the
 * merge it is simply a workout with exercises and recent sets. `now` is the
 * clock it is read against.
 */
export function openSession(
  workouts: readonly Workout[],
  now: Date | string = new Date(),
): Workout | null {
  const nowMs = typeof now === 'string' ? Date.parse(now) : now.getTime()
  if (!Number.isFinite(nowMs)) return null
  let best: { workout: Workout; last: number; updated: number } | null = null
  for (const workout of workouts) {
    if (workout.hidden) continue
    if (!workout.exercises || workout.exercises.length === 0) continue
    let last: number | null = null
    for (const log of workout.exercises) {
      for (const set of log.sets ?? []) {
        const at = Date.parse(set.doneAt ?? workout.end)
        if (Number.isFinite(at) && (last === null || at > last)) last = at
      }
    }
    if (last === null) continue
    const ago = nowMs - last
    if (ago < 0 || ago > OPEN_SESSION_MINUTES * 60_000) continue
    const updated = Date.parse(workout.updatedAt)
    const updatedMs = Number.isFinite(updated) ? updated : 0
    if (
      !best ||
      last > best.last ||
      (last === best.last && updatedMs > best.updated) ||
      (last === best.last && updatedMs === best.updated && workout.id > best.workout.id)
    ) {
      best = { workout, last, updated: updatedMs }
    }
  }
  return best?.workout ?? null
}

/** A fresh session for the logger, flagged as one typed in here. */
export function newSession(at: Date = new Date()): Workout {
  const stamp = at.toISOString()
  return {
    id: newId(),
    activity: 'strength_training',
    name: '',
    start: stamp,
    end: stamp,
    offsetMin: -at.getTimezoneOffset(),
    activeEnergyKcal: null,
    totalEnergyKcal: null,
    distanceM: null,
    elevationUpM: null,
    avgHr: null,
    maxHr: null,
    effort: null,
    indoor: null,
    source: MANUAL_SOURCE,
    sourceId: null,
    externalId: '',
    route: null,
    note: '',
    exercises: [],
    key: '',
    hidden: false,
    createdAt: stamp,
    updatedAt: stamp,
  }
}

/** When a session's first and last completed set were. The workout's own
 *  start and end stand when no set has been marked done. */
export function sessionTimes(workout: Pick<Workout, 'start' | 'end' | 'exercises'>): {
  start: string
  end: string
} {
  let first: number | null = null
  let last: number | null = null
  for (const log of workout.exercises ?? []) {
    for (const set of log.sets ?? []) {
      if (!set.doneAt) continue
      const at = Date.parse(set.doneAt)
      if (!Number.isFinite(at)) continue
      if (first === null || at < first) first = at
      if (last === null || at > last) last = at
    }
  }
  if (first === null || last === null) return { start: workout.start, end: workout.end }
  return { start: new Date(first).toISOString(), end: new Date(last).toISOString() }
}

/** Move `workout.start` and `workout.end` to its completed sets, when it has
 *  any; otherwise leave them alone. */
export function recomputeSessionTimes(workout: Workout): void {
  const hasDone = (workout.exercises ?? []).some((log) =>
    (log.sets ?? []).some((set) => !!set.doneAt),
  )
  if (!hasDone) return
  const { start, end } = sessionTimes(workout)
  workout.start = start
  workout.end = end
}

/** One exercise of a workout being logged. The same exercise can be in it
 *  twice, five heavy sets and then three light: `nth` counts from 0. */
export interface LoggedExercise {
  exercise: string
  nth: number
}

export function loggedExercise(
  workout: Pick<Workout, 'exercises'>,
  { exercise, nth }: LoggedExercise,
): ExerciseLog | undefined {
  return (workout.exercises ?? []).filter((log) => log.exercise === exercise)[nth]
}

/** Working (not warm-up, drop or failure is working too) sets done in a
 *  session; warm-ups are not counted, as `training.rs` counts them. */
export function sessionWorkingSets(workout: Pick<Workout, 'exercises'>): number {
  let count = 0
  for (const log of workout.exercises ?? []) {
    for (const set of log.sets ?? []) {
      if (set.kind !== 'warmup') count += 1
    }
  }
  return count
}

/** Kilograms lifted in a session's working sets: weight times reps where
 *  both are known. Bodyweight sets add nothing, as they need no plate. */
export function sessionVolumeKg(workout: Pick<Workout, 'exercises'>): number {
  let total = 0
  for (const log of workout.exercises ?? []) {
    for (const set of log.sets ?? []) {
      if (set.kind === 'warmup') continue
      const weight = set.weightKg
      const reps = set.reps
      if (weight != null && reps != null && weight > 0 && reps > 0) total += weight * reps
    }
  }
  return Math.round(total * 10) / 10
}

/** A blank set for a measure whose fields do not fit the row's copy. */
export function blankSet(kind: SetKind = 'working'): WorkSet {
  return {
    reps: null,
    weightKg: null,
    seconds: null,
    metres: null,
    rpe: null,
    kind,
    doneAt: null,
  }
}

/** The same numbers for a new set, not yet done. */
export function copySet(set: WorkSet): WorkSet {
  return {
    reps: set.reps ?? null,
    weightKg: set.weightKg ?? null,
    seconds: set.seconds ?? null,
    metres: set.metres ?? null,
    rpe: set.rpe ?? null,
    kind: set.kind,
    doneAt: null,
  }
}

/** A routine made from a completed session: one item per exercise, with its
 *  working-set count and the first working set's numbers. */
export function routineFromWorkout(workout: Workout, name: string): TrainingRoutine {
  const items = []
  for (const log of workout.exercises ?? []) {
    const working = (log.sets ?? []).filter((set) => set.kind !== 'warmup')
    const source = working.length > 0 ? working : (log.sets ?? [])
    const first = source[0]
    if (!first) continue
    items.push({
      exercise: log.exercise,
      name: log.name,
      sets: source.length,
      reps: first.reps ?? null,
      weightKg: first.weightKg ?? null,
      seconds: first.seconds ?? null,
    })
  }
  return { id: '', name: name.trim(), items }
}

// ── Mind ────────────────────────────────────────────────────────────────

/** The feelings chip list, in the plan's order. */
export const MOOD_FEELINGS: readonly string[] = [
  'amazed',
  'amused',
  'brave',
  'calm',
  'confident',
  'content',
  'excited',
  'grateful',
  'happy',
  'hopeful',
  'joyful',
  'passionate',
  'peaceful',
  'proud',
  'relieved',
  'satisfied',
  'angry',
  'annoyed',
  'anxious',
  'ashamed',
  'disappointed',
  'discouraged',
  'drained',
  'embarrassed',
  'frustrated',
  'guilty',
  'hopeless',
  'irritated',
  'lonely',
  'overwhelmed',
  'sad',
  'scared',
  'stressed',
  'worried',
  'indifferent',
]

/** The "What's affecting you?" chip list. */
export const MOOD_ABOUT: readonly string[] = [
  'health',
  'fitness',
  'self-care',
  'hobbies',
  'identity',
  'spirituality',
  'community',
  'family',
  'friends',
  'partner',
  'dating',
  'tasks',
  'work',
  'education',
  'travel',
  'weather',
  'current events',
  'money',
]

/** Apple's seven-point mood scale, very unpleasant to very pleasant. */
export const MOOD_SCALE: readonly { valence: number; label: string; cue: string }[] = [
  { valence: -3, label: 'Very unpleasant', cue: '▼▼▼' },
  { valence: -2, label: 'Unpleasant', cue: '▼▼' },
  { valence: -1, label: 'Slightly unpleasant', cue: '▼' },
  { valence: 0, label: 'Neutral', cue: '●' },
  { valence: 1, label: 'Slightly pleasant', cue: '▲' },
  { valence: 2, label: 'Pleasant', cue: '▲▲' },
  { valence: 3, label: 'Very pleasant', cue: '▲▲▲' },
]

export function moodWord(valence: number): string {
  return MOOD_SCALE.find((m) => m.valence === Math.round(valence))?.label ?? 'Neutral'
}

/** Body regions in the Rust `BodyRegion` order (the body mesh's order). */
export const BODY_REGIONS: readonly BodyRegion[] = [
  'abdominals',
  'abductors',
  'adductors',
  'biceps',
  'calves',
  'chest',
  'forearms',
  'glutes',
  'hamstrings',
  'lats',
  'lowerBack',
  'middleBack',
  'neck',
  'quadriceps',
  'shoulders',
  'traps',
  'triceps',
  'head',
  'hand',
  'foot',
  'elbow',
  'wrist',
  'knee',
  'ankle',
  'hip',
]

const BODY_REGION_LABELS: Record<BodyRegion, string> = {
  abdominals: 'Abdominals',
  abductors: 'Abductors',
  adductors: 'Adductors',
  biceps: 'Biceps',
  calves: 'Calves',
  chest: 'Chest',
  forearms: 'Forearms',
  glutes: 'Glutes',
  hamstrings: 'Hamstrings',
  lats: 'Lats',
  lowerBack: 'Lower back',
  middleBack: 'Middle back',
  neck: 'Neck',
  quadriceps: 'Quadriceps',
  shoulders: 'Shoulders',
  traps: 'Traps',
  triceps: 'Triceps',
  head: 'Head',
  hand: 'Hand',
  foot: 'Foot',
  elbow: 'Elbow',
  wrist: 'Wrist',
  knee: 'Knee',
  ankle: 'Ankle',
  hip: 'Hip',
}

export function bodyRegionName(region: BodyRegion): string {
  return BODY_REGION_LABELS[region] ?? region
}

/** The nine shape groups, in the Rust `SizeGroup::ALL` order. */
export const SIZE_GROUPS: readonly { value: SizeGroup; label: string }[] = [
  { value: 'chest', label: 'Chest' },
  { value: 'back', label: 'Back' },
  { value: 'shoulders', label: 'Shoulders' },
  { value: 'arms', label: 'Arms' },
  { value: 'forearms', label: 'Forearms' },
  { value: 'waist', label: 'Waist' },
  { value: 'glutes', label: 'Glutes' },
  { value: 'thighs', label: 'Thighs' },
  { value: 'calves', label: 'Calves' },
]

/** The mesh regions each size group colours, matching `SizeGroup::regions`. */
export const SIZE_GROUP_REGIONS: Record<SizeGroup, readonly BodyRegion[]> = {
  chest: ['chest'],
  back: ['lats', 'middleBack'],
  shoulders: ['shoulders'],
  arms: ['biceps', 'triceps'],
  forearms: ['forearms'],
  waist: ['abdominals'],
  glutes: ['glutes'],
  thighs: ['quadriceps', 'hamstrings', 'adductors', 'abductors'],
  calves: ['calves'],
}

export const BODY_SIDES: readonly { value: Side; label: string }[] = [
  { value: 'left', label: 'Left' },
  { value: 'right', label: 'Right' },
  { value: 'both', label: 'Both' },
  { value: 'centre', label: 'Center' },
]

export function sideName(side: Side | undefined): string {
  return BODY_SIDES.find((s) => s.value === (side ?? 'both'))?.label ?? 'Both'
}

/** The two fortnightly check-ins, with their published wording and bands. */
export interface InstrumentInfo {
  instrument: Instrument
  label: string
  prompt: string
  questions: readonly string[]
  maxScore: number
  bands: readonly string[]
}

export const INSTRUMENTS: readonly InstrumentInfo[] = [
  {
    instrument: 'phq9',
    label: 'PHQ-9',
    prompt:
      'Over the last 2 weeks, how often have you been bothered by any of the following problems?',
    questions: [
      'Little interest or pleasure in doing things',
      'Feeling down, depressed, or hopeless',
      'Trouble falling or staying asleep, or sleeping too much',
      'Feeling tired or having little energy',
      'Poor appetite or overeating',
      'Feeling bad about yourself, or that you are a failure or have let yourself or your family down',
      'Trouble concentrating on things, such as reading the newspaper or watching television',
      'Moving or speaking so slowly that other people could have noticed? Or the opposite, being so fidgety or restless that you have been moving around a lot more than usual',
      'Thoughts that you would be better off dead or of hurting yourself in some way',
    ],
    maxScore: 27,
    bands: ['minimal', 'mild', 'moderate', 'moderately severe', 'severe'],
  },
  {
    instrument: 'gad7',
    label: 'GAD-7',
    prompt: 'Over the last 2 weeks, how often have you been bothered by the following problems?',
    questions: [
      'Feeling nervous, anxious, or on edge',
      'Not being able to stop or control worrying',
      'Worrying too much about different things',
      'Trouble relaxing',
      'Being so restless that it is hard to sit still',
      'Becoming easily annoyed or irritable',
      'Feeling afraid as if something awful might happen',
    ],
    maxScore: 21,
    bands: ['minimal', 'mild', 'moderate', 'severe'],
  },
]

export const CHECKIN_ANSWERS: readonly { label: string; value: number }[] = [
  { label: 'Not at all', value: 0 },
  { label: 'Several days', value: 1 },
  { label: 'More than half the days', value: 2 },
  { label: 'Nearly every day', value: 3 },
]

export const CHECKIN_DISCLAIMER = 'A screening, not a diagnosis.'

export const SUPPORT_LINES: readonly string[] = [
  'If you’re thinking about hurting yourself, you deserve support now.',
  'In the US, call or text 988.',
  'Elsewhere, findahelpline.com lists free, confidential lines.',
  'If you’re in danger, call your local emergency number.',
]

export function instrumentInfo(instrument: Instrument): InstrumentInfo {
  return INSTRUMENTS.find((i) => i.instrument === instrument) ?? INSTRUMENTS[0]!
}

export function checkinBand(instrument: Instrument, score: number): string {
  if (score <= 4) return 'minimal'
  if (score <= 9) return 'mild'
  if (score <= 14) return 'moderate'
  if (instrument === 'phq9') {
    if (score <= 19) return 'moderately severe'
    return 'severe'
  }
  return 'severe'
}

/** A PHQ-9's ninth answer above zero needs support shown at once. */
export function entryNeedsSupport(entry: HealthEntry): boolean {
  return (
    entry.kind.type === 'checkin' &&
    entry.kind.instrument === 'phq9' &&
    (entry.kind.answers[8] ?? 0) > 0
  )
}

export function checkinScore(answers: readonly number[]): number {
  return answers.reduce((sum, a) => sum + a, 0)
}

/** A number typed into a settings field, a decimal comma taken as a point;
 *  `null` for an empty or unreadable field. */
export function typedNumber(raw: string): number | null {
  const s = raw.trim().replace(',', '.')
  if (s === '') return null
  const n = Number(s)
  return Number.isFinite(n) ? n : null
}

/** `n`, kept inside `min`..`max`. */
export function clampTo(n: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, n))
}
