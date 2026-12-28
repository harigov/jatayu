// Seed health for the mock backend, and the one function `mock.ts` hands
// every Health command and `health_*` shell call to.
//
// One believable person, sixty days ending today: a man in his forties with
// type 2 diabetes and an underactive thyroid, a Dexcom on his arm and an
// Apple Watch on his wrist.
//
//   - the watch: heart rate every five minutes (lower asleep, higher on the
//     two runs a week), resting heart rate, HRV, steps, active energy,
//     exercise minutes, stand hours, nightly sleep in stages, VO2 max;
//   - weight and body fat weekly, a few blood pressures typed in;
//   - the CGM: a glucose reading every five minutes, with a spike after each
//     meal, a higher day now and then and three low nights;
//   - three meals a day (and a snack) made of twelve foods;
//   - metformin twice a day with food, levothyroxine at seven with its two
//     rules, and a calcium supplement taken one morning too close to it --
//     so there is a rule alert -- with good but imperfect adherence;
//   - two conditions applied from the templates, a levothyroxine dose change
//     five weeks ago (so a TSH is coming due), A1c every three months going
//     down, a TSH that went up, an allergy, two documents (one waiting for
//     its results to be accepted);
//   - an iPhone-app source heard from an hour ago, an Apple export
//     imported six weeks ago, settings and no food-database key;
//   - on a phone (`?mobile`), the phone app's own source once the phone mock
//     (`mock-phone.ts`) has turned Health on, as the phone shell connects
//     one on the computer; and with `?phonehealth`, another phone's.
//
// Deterministic: each day's data comes from a PRNG seeded by what it is and
// the date, so a day always looks the same whatever today is. Days are local
// days -- the `tz` a command is given is checked for being there and
// otherwise ignored, which is the one way this differs from the vault.
//
// Built the first time a command asks, not when this file loads, and no
// timers anywhere: loading it cannot hold a test process open. The import
// "runs" for a short while by comparing the clock, not by waiting.

import {
  durationText,
  heardAt,
  isPhoneApp,
  labKey,
  sendsOnItsOwn,
  checkinBand,
  connectorName,
  scaleNutrients,
  slotName,
  sumNutrients,
  itemFor,
  VITALS_METRICS,
} from '../health/health'
import { mockCatalogFile, mockFileUsed, mockFilesReleased, mockHealthFile } from './mock-files'
import { mockPhone, mockPhoneComputer } from './mock-phone'
import { addDays, daysApart, isoDate, startOfDay, startOfWeek, todayIso } from '../time'
import type {
  ConnectorInfo,
  ActivityDay,
  AgpSlot,
  Allergy,
  BodyCheckin,
  BodyComposition,
  BodyEstimate,
  CarePlan,
  CheckinPhoto,
  SizeGroup,
  Code,
  Condition,
  ConditionReport,
  Connector,
  DayTimeline,
  DocFile,
  DocKind,
  Dose,
  DueDose,
  Food,
  FoodHit,
  FoodMatch,
  FoodRef,
  MicroInfo,
  SupplementLabel,
  GlucoseEvent,
  GlucoseReport,
  HealthDashboard,
  HealthDay,
  HealthDocument,
  HealthEntry,
  HealthSettings,
  HealthSource,
  ImportStatus,
  Insight,
  LabDue,
  LabResult,
  LabTrend,
  Latest,
  ManualReading,
  Meal,
  MealEstimate,
  MealItem,
  MealResponse,
  Medication,
  MindSummary,
  Metric,
  MetricEntry,
  MetricGroup,
  MetricKind,
  Nutrients,
  NutritionDay,
  PhoneStatus,
  RoutePoint,
  RuleAlert,
  SamplePoint,
  SeriesPoint,
  SeriesQuery,
  SeriesResult,
  SleepNight,
  SleepSegment,
  SleepStage,
  Stat,
  TargetStanding,
  TemplateChoice,
  TemplateInfo,
  TemplateKey,
  VisitBrief,
  Workout,
  WorkoutDetail,
  WorkSet,
  Activity,
  BucketSize,
  CareTarget,
  LabSchedule,
  Measure,
  ExerciseInfo,
  ExerciseSession,
  Freshness,
  Muscle,
  OwnExercise,
  PersonalRecord,
  Readiness,
  TrainingRoutine,
  TrainingSummary,
  TrendPoint,
  TrendSeries,
  WorkoutZones,
} from '../types'
import { VaultError } from '../types'

const MIN = 60_000
const HOUR = 60 * MIN
const DAY = 24 * HOUR
/** How many days back the seed reaches, today included. */
const SEED_DAYS = 60
/** The longest range a report or a series may cover (`MAX_RANGE_DAYS`). */
const MAX_RANGE_DAYS = 800
/** A due time is answered by a dose within this long either side of it. */
const WINDOW_MIN = 120
/** Taken within this long of the due time counts as on time. */
const ON_TIME_MIN = 60

const WATCH = "Sam's Apple Watch"
const PHONE = 'iPhone'
const DEXCOM = 'Dexcom G7'
const TYPED = 'Jatayu'

/** A copy through JSON, which is what the real bridge does to every answer. */
function wire<T>(value: T): T {
  return value === undefined ? value : (JSON.parse(JSON.stringify(value)) as T)
}

function str(v: unknown): string {
  return typeof v === 'string' ? v : ''
}

function strOrNull(v: unknown): string | null {
  return typeof v === 'string' && v !== '' ? v : null
}

/** FNV-1a: a stable number for a string. */
function hash(seed: string): number {
  let h = 2166136261
  for (let i = 0; i < seed.length; i++) {
    h ^= seed.charCodeAt(i)
    h = Math.imul(h, 16777619)
  }
  return h >>> 0
}

/** Mulberry32: a small seeded PRNG, `[0, 1)`. */
function prng(seed: number): () => number {
  let a = seed | 0
  return () => {
    a = (a + 0x6d2b79f5) | 0
    let t = Math.imul(a ^ (a >>> 15), 1 | a)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

function invalid(message: string): VaultError {
  return new VaultError('invalid', message)
}

function notFound(what: string): VaultError {
  return new VaultError('not_found', `That ${what} no longer exists.`)
}

function isDay(value: string): boolean {
  return /^\d{4}-\d{2}-\d{2}$/.test(value) && isoDate(startOfDay(value)) === value
}

/** Local time `h:m` on local day `day`, as epoch milliseconds. */
function at(day: string, h = 0, m = 0): number {
  const d = startOfDay(day)
  d.setHours(h, m, 0, 0)
  return d.getTime()
}

function dayOf(t: number): string {
  return isoDate(new Date(t))
}

function iso(t: number): string {
  return new Date(t).toISOString()
}

function round(n: number, digits = 0): number {
  const k = 10 ** digits
  return Math.round(n * k) / k
}

function clamp(n: number, lo: number, hi: number): number {
  return Math.min(hi, Math.max(lo, n))
}

// ── the catalogue ────────────────────────────────────────────────────────

const SUM: Stat = { type: 'sum' }
const MEAN: Stat = { type: 'mean' }
const LAST: Stat = { type: 'last' }

function entry(
  metric: Metric,
  name: string,
  unit: string,
  kind: MetricKind,
  group: MetricGroup,
  stat: Stat,
): MetricEntry {
  return { metric, name, unit, kind, group, stat }
}

/** The mock's copy of `Metric::info`: canonical units and default stats. */
const CATALOG: MetricEntry[] = [
  entry('steps', 'Steps', 'count', 'cumulative', 'activity', SUM),
  entry(
    'walking_running_distance',
    'Walking and running distance',
    'm',
    'cumulative',
    'activity',
    SUM,
  ),
  entry('cycling_distance', 'Cycling distance', 'm', 'cumulative', 'activity', SUM),
  entry('swimming_distance', 'Swimming distance', 'm', 'cumulative', 'activity', SUM),
  entry('active_energy', 'Active energy', 'kcal', 'cumulative', 'activity', SUM),
  entry('basal_energy', 'Resting energy', 'kcal', 'cumulative', 'activity', SUM),
  entry('exercise_time', 'Exercise time', 'min', 'cumulative', 'activity', SUM),
  entry('stand_time', 'Stand time', 'min', 'cumulative', 'activity', SUM),
  entry('stand_hour', 'Stand hours', 'count', 'category', 'activity', SUM),
  entry('flights_climbed', 'Flights climbed', 'count', 'cumulative', 'activity', SUM),
  entry('time_in_daylight', 'Time in daylight', 'min', 'cumulative', 'activity', SUM),
  entry('heart_rate', 'Heart rate', 'count/min', 'discrete', 'heart', MEAN),
  entry('resting_heart_rate', 'Resting heart rate', 'count/min', 'discrete', 'heart', MEAN),
  entry('walking_heart_rate', 'Walking heart rate', 'count/min', 'discrete', 'heart', MEAN),
  entry('heart_rate_variability', 'Heart rate variability', 'ms', 'discrete', 'heart', MEAN),
  entry('heart_rate_recovery', 'Heart rate recovery', 'count/min', 'discrete', 'heart', MEAN),
  entry('vo2_max', 'Cardio fitness', 'mL/kg/min', 'discrete', 'heart', LAST),
  entry('respiratory_rate', 'Respiratory rate', 'count/min', 'discrete', 'respiratory', MEAN),
  entry('oxygen_saturation', 'Blood oxygen', '%', 'discrete', 'respiratory', MEAN),
  entry('weight', 'Weight', 'kg', 'discrete', 'body', LAST),
  entry('body_fat', 'Body fat', '%', 'discrete', 'body', LAST),
  entry('lean_body_mass', 'Lean body mass', 'kg', 'discrete', 'body', LAST),
  entry('visceral_fat', 'Visceral fat', 'kg', 'discrete', 'body', LAST),
  entry('bone_density', 'Bone density', 'g/cm2', 'discrete', 'body', LAST),
  entry('bmi', 'Body mass index', 'kg/m2', 'discrete', 'body', LAST),
  entry('height', 'Height', 'm', 'discrete', 'body', LAST),
  entry('waist_circumference', 'Waist circumference', 'm', 'discrete', 'body', LAST),
  entry('neck_circumference', 'Neck circumference', 'm', 'discrete', 'body', LAST),
  entry('chest_circumference', 'Chest circumference', 'm', 'discrete', 'body', LAST),
  entry('hip_circumference', 'Hip circumference', 'm', 'discrete', 'body', LAST),
  entry('upper_arm_circumference', 'Upper arm circumference', 'm', 'discrete', 'body', LAST),
  entry('forearm_circumference', 'Forearm circumference', 'm', 'discrete', 'body', LAST),
  entry('thigh_circumference', 'Thigh circumference', 'm', 'discrete', 'body', LAST),
  entry('calf_circumference', 'Calf circumference', 'm', 'discrete', 'body', LAST),
  entry('body_temperature', 'Body temperature', 'degC', 'discrete', 'vitals', MEAN),
  entry('wrist_temperature', 'Wrist temperature', 'degC', 'discrete', 'vitals', MEAN),
  entry('blood_pressure_systolic', 'Blood pressure, systolic', 'mmHg', 'discrete', 'vitals', MEAN),
  entry(
    'blood_pressure_diastolic',
    'Blood pressure, diastolic',
    'mmHg',
    'discrete',
    'vitals',
    MEAN,
  ),
  entry('blood_glucose', 'Blood glucose', 'mg/dL', 'discrete', 'metabolic', MEAN),
  entry('insulin_basal', 'Insulin, basal', 'IU', 'cumulative', 'metabolic', SUM),
  entry('insulin_bolus', 'Insulin, bolus', 'IU', 'cumulative', 'metabolic', SUM),
  entry('dietary_energy', 'Dietary energy', 'kcal', 'cumulative', 'nutrition', SUM),
  entry('dietary_carbs', 'Carbohydrates', 'g', 'cumulative', 'nutrition', SUM),
  entry('dietary_protein', 'Protein', 'g', 'cumulative', 'nutrition', SUM),
  entry('dietary_fat', 'Fat', 'g', 'cumulative', 'nutrition', SUM),
  entry('dietary_fiber', 'Fiber', 'g', 'cumulative', 'nutrition', SUM),
  entry('dietary_sugar', 'Sugar', 'g', 'cumulative', 'nutrition', SUM),
  entry('dietary_sodium', 'Sodium', 'mg', 'cumulative', 'nutrition', SUM),
  entry('dietary_caffeine', 'Caffeine', 'mg', 'cumulative', 'nutrition', SUM),
  entry('water', 'Water', 'mL', 'cumulative', 'nutrition', SUM),
  entry('sleep_stage', 'Sleep', 'stage', 'category', 'sleep', SUM),
  entry('mindful_minutes', 'Mindful minutes', 'min', 'cumulative', 'mind', SUM),
]

const ENTRY = new Map<Metric, MetricEntry>(CATALOG.map((e) => [e.metric, e]))

/** Plausible canonical ranges for what can be typed in: a value outside is a
 *  unit mix-up (the real vault refuses it the same way). */
const PLAUSIBLE: Partial<Record<Metric, [number, number]>> = {
  weight: [20, 400],
  body_fat: [2, 70],
  visceral_fat: [0, 15],
  bone_density: [0.2, 3],
  height: [0.5, 2.6],
  waist_circumference: [0.3, 2.5],
  neck_circumference: [0.2, 0.8],
  chest_circumference: [0.5, 2.0],
  hip_circumference: [0.5, 2.2],
  upper_arm_circumference: [0.15, 0.7],
  forearm_circumference: [0.12, 0.6],
  thigh_circumference: [0.3, 1.2],
  calf_circumference: [0.2, 0.8],
  body_temperature: [30, 43],
  blood_pressure_systolic: [50, 260],
  blood_pressure_diastolic: [30, 160],
  blood_glucose: [20, 700],
  resting_heart_rate: [20, 220],
  heart_rate: [20, 250],
  oxygen_saturation: [50, 100],
  steps: [0, 200_000],
  water: [0, 20_000],
}

// ── samples ──────────────────────────────────────────────────────────────

/** One sample: start and duration in milliseconds, canonical value, source. */
interface S {
  t: number
  d: number
  v: number
  src: string
}

const samples = new Map<Metric, S[]>()

function put(metric: Metric, t: number, d: number, v: number, src: string): void {
  let list = samples.get(metric)
  if (!list) samples.set(metric, (list = []))
  list.push({ t, d, v, src })
}

/** The samples of `metric` starting in `[from, to)`, in order. */
function between(metric: Metric, from: number, to: number): S[] {
  const list = samples.get(metric) ?? []
  // Lower bound by binary search: a metric may hold tens of thousands.
  let lo = 0
  let hi = list.length
  while (lo < hi) {
    const mid = (lo + hi) >> 1
    if ((list[mid] as S).t < from) lo = mid + 1
    else hi = mid
  }
  const out: S[] = []
  for (let i = lo; i < list.length && (list[i] as S).t < to; i++) out.push(list[i] as S)
  return out
}

/** The last sample of `metric` starting at or before `t`. */
function lastAtOrBefore(metric: Metric, t: number): S | undefined {
  const list = samples.get(metric) ?? []
  let lo = 0
  let hi = list.length
  while (lo < hi) {
    const mid = (lo + hi) >> 1
    if ((list[mid] as S).t <= t) lo = mid + 1
    else hi = mid
  }
  return list[lo - 1]
}

function point(s: S): SamplePoint {
  return { start: iso(s.t), end: iso(s.t + s.d), value: s.v, source: s.src }
}

// ── what the seed is made of ─────────────────────────────────────────────

let built = false
/** When the seed was built: nothing is recorded after it. */
let NOW = 0
let TODAY = ''

let settings: HealthSettings
let sources: HealthSource[] = []
let medications: Medication[] = []
let doses: Dose[] = []
let conditions: Condition[] = []
let labs: LabResult[] = []
let documents: HealthDocument[] = []
let allergies: Allergy[] = []
let foods: Food[] = []
let meals: Meal[] = []
const bodyCheckins: BodyCheckin[] = []
const mindEntries: HealthEntry[] = []
let workouts: Workout[] = []
let nights: Night[] = []
let fdcKey = ''
let imported: {
  startedAt: number
  fileName: string
  total: number
  cancelled: boolean
  /** An upload to put in the Files trash once it has been read. */
  trashAfter?: string
} | null = null
let importDone: ImportStatus | null = null
let seq = 0

function nextId(prefix: string): string {
  return `${prefix}-${++seq}`
}

interface Night {
  date: string
  bed: number
  wake: number
  segs: { stage: SleepStage; start: number; end: number }[]
  hrv: number
  resp: number
}

function ensure(): void {
  if (built) return
  built = true
  NOW = Date.now()
  TODAY = todayIso()
  buildFoods()
  buildNights()
  buildMeals()
  buildWorkouts()
  buildSamples()
  buildGlucose()
  buildMedications()
  buildDoses()
  buildCare()
  buildMind()
  buildBodyCheckins()
  buildSources()
  for (const list of samples.values()) list.sort((a, b) => a.t - b.t)
}

/** The days of the seed, oldest first, today last. */
function seedDays(): string[] {
  return Array.from({ length: SEED_DAYS }, (_, i) => addDays(TODAY, i - (SEED_DAYS - 1)))
}

// ── foods and meals ──────────────────────────────────────────────────────

function nutrients(
  kcal: number,
  proteinG: number,
  carbsG: number,
  fatG: number,
  more: Partial<Nutrients> = {},
): Nutrients {
  return { kcal, proteinG, carbsG, fatG, extra: {}, ...more }
}

function food(
  id: string,
  name: string,
  per100g: Nutrients,
  servings: { name: string; grams: number }[],
  favorite = false,
): Food {
  const stamp = iso(NOW - 70 * DAY)
  return {
    id,
    name,
    brand: '',
    barcode: '',
    source: { type: 'own' },
    per100g,
    servings,
    favorite,
    lastUsed: null,
    useCount: 0,
    createdAt: stamp,
    updatedAt: stamp,
  }
}

/** What a serving of each seed food holds beyond energy and the macros:
 *  the same MICROS keys the vault's FNDDS table uses. Copied here so the mock
 *  draws the same vitamins and minerals card as the vault. */
const FOOD_MICROS: Record<string, Record<string, number>> = {
  'f-oats': {
    calcium_mg: 10,
    iron_mg: 0.9,
    magnesium_mg: 27,
    phosphorus_mg: 77,
    potassium_mg: 70,
    zinc_mg: 1,
    copper_mg: 0.07,
    selenium_ug: 7.4,
    vitamin_e_mg: 0.08,
    thiamin_mg: 0.12,
    riboflavin_mg: 0.02,
    niacin_mg: 0.23,
    vitamin_b6_mg: 0.005,
    folate_ug: 6,
    choline_mg: 7,
  },
  'f-egg': {
    calcium_mg: 50,
    iron_mg: 1.2,
    magnesium_mg: 10,
    phosphorus_mg: 172,
    potassium_mg: 126,
    zinc_mg: 1.05,
    copper_mg: 0.013,
    selenium_ug: 30.8,
    vitamin_a_ug: 149,
    vitamin_e_mg: 1.03,
    vitamin_d_ug: 2.2,
    thiamin_mg: 0.07,
    riboflavin_mg: 0.51,
    niacin_mg: 0.06,
    vitamin_b6_mg: 0.12,
    vitamin_b12_ug: 1.1,
    folate_ug: 35,
    choline_mg: 294,
    vitamin_k_ug: 0.3,
    cholesterol_mg: 373,
  },
  'f-yogurt': {
    calcium_mg: 110,
    iron_mg: 0.05,
    magnesium_mg: 11,
    phosphorus_mg: 135,
    potassium_mg: 141,
    zinc_mg: 0.52,
    copper_mg: 0.016,
    selenium_ug: 9.9,
    vitamin_a_ug: 27,
    vitamin_e_mg: 0.03,
    vitamin_c_mg: 0.5,
    thiamin_mg: 0.04,
    riboflavin_mg: 0.28,
    niacin_mg: 0.15,
    vitamin_b6_mg: 0.06,
    vitamin_b12_ug: 0.37,
    folate_ug: 7,
    choline_mg: 15,
    vitamin_k_ug: 0.2,
    cholesterol_mg: 13,
  },
  'f-banana': {
    calcium_mg: 5,
    iron_mg: 0.26,
    magnesium_mg: 27,
    phosphorus_mg: 22,
    potassium_mg: 358,
    zinc_mg: 0.15,
    copper_mg: 0.078,
    selenium_ug: 1,
    vitamin_a_ug: 3,
    vitamin_e_mg: 0.1,
    vitamin_c_mg: 8.7,
    thiamin_mg: 0.03,
    riboflavin_mg: 0.07,
    niacin_mg: 0.67,
    vitamin_b6_mg: 0.37,
    folate_ug: 20,
    choline_mg: 9.8,
  },
  'f-rice': {
    calcium_mg: 10,
    iron_mg: 0.2,
    magnesium_mg: 12,
    phosphorus_mg: 43,
    potassium_mg: 35,
    zinc_mg: 0.49,
    copper_mg: 0.07,
    selenium_ug: 7.5,
    thiamin_mg: 0.02,
    riboflavin_mg: 0.01,
    niacin_mg: 0.4,
    vitamin_b6_mg: 0.05,
    folate_ug: 3,
    choline_mg: 2,
  },
  'f-dal': {
    calcium_mg: 19,
    iron_mg: 3.3,
    magnesium_mg: 36,
    phosphorus_mg: 180,
    potassium_mg: 369,
    zinc_mg: 1.4,
    copper_mg: 0.25,
    selenium_ug: 2.8,
    vitamin_e_mg: 0.11,
    vitamin_c_mg: 1.5,
    thiamin_mg: 0.17,
    riboflavin_mg: 0.07,
    niacin_mg: 1.1,
    vitamin_b6_mg: 0.18,
    folate_ug: 181,
    choline_mg: 32,
    vitamin_k_ug: 1.7,
  },
  'f-chapati': {
    calcium_mg: 34,
    iron_mg: 2.8,
    magnesium_mg: 50,
    phosphorus_mg: 150,
    potassium_mg: 200,
    zinc_mg: 1.2,
    copper_mg: 0.2,
    selenium_ug: 20,
    vitamin_e_mg: 0.5,
    thiamin_mg: 0.25,
    riboflavin_mg: 0.08,
    niacin_mg: 2.5,
    vitamin_b6_mg: 0.1,
    folate_ug: 40,
    choline_mg: 20,
  },
  'f-chicken': {
    calcium_mg: 15,
    iron_mg: 1,
    magnesium_mg: 29,
    phosphorus_mg: 228,
    potassium_mg: 256,
    zinc_mg: 1,
    copper_mg: 0.05,
    selenium_ug: 26,
    vitamin_a_ug: 9,
    vitamin_e_mg: 0.27,
    vitamin_d_ug: 0.1,
    thiamin_mg: 0.07,
    riboflavin_mg: 0.12,
    niacin_mg: 13.7,
    vitamin_b6_mg: 0.6,
    vitamin_b12_ug: 0.3,
    folate_ug: 4,
    choline_mg: 85,
    vitamin_k_ug: 0.3,
    cholesterol_mg: 85,
  },
  'f-paneer': {
    calcium_mg: 208,
    iron_mg: 0.2,
    magnesium_mg: 20,
    phosphorus_mg: 330,
    potassium_mg: 100,
    zinc_mg: 2.4,
    copper_mg: 0.02,
    selenium_ug: 15,
    vitamin_a_ug: 180,
    vitamin_e_mg: 0.5,
    vitamin_d_ug: 0.5,
    thiamin_mg: 0.04,
    riboflavin_mg: 0.2,
    niacin_mg: 0.1,
    vitamin_b6_mg: 0.05,
    vitamin_b12_ug: 1.5,
    folate_ug: 20,
    choline_mg: 15,
    vitamin_k_ug: 1.5,
    cholesterol_mg: 60,
  },
  'f-veg': {
    calcium_mg: 30,
    iron_mg: 0.8,
    magnesium_mg: 18,
    phosphorus_mg: 55,
    potassium_mg: 220,
    zinc_mg: 0.4,
    copper_mg: 0.08,
    selenium_ug: 1.5,
    vitamin_a_ug: 380,
    vitamin_e_mg: 1.2,
    vitamin_k_ug: 60,
    vitamin_c_mg: 25,
    thiamin_mg: 0.06,
    riboflavin_mg: 0.09,
    niacin_mg: 0.7,
    vitamin_b6_mg: 0.15,
    folate_ug: 45,
    choline_mg: 20,
  },
  'f-almonds': {
    calcium_mg: 269,
    iron_mg: 3.7,
    magnesium_mg: 270,
    phosphorus_mg: 481,
    potassium_mg: 733,
    zinc_mg: 3.1,
    copper_mg: 1.03,
    selenium_ug: 4.1,
    vitamin_e_mg: 25.6,
    thiamin_mg: 0.2,
    riboflavin_mg: 1.14,
    niacin_mg: 3.6,
    vitamin_b6_mg: 0.14,
    folate_ug: 44,
    choline_mg: 52,
  },
  'f-apple': {
    calcium_mg: 6,
    iron_mg: 0.12,
    magnesium_mg: 5,
    phosphorus_mg: 11,
    potassium_mg: 107,
    zinc_mg: 0.04,
    copper_mg: 0.03,
    selenium_ug: 0.1,
    vitamin_a_ug: 3,
    vitamin_e_mg: 0.18,
    vitamin_c_mg: 4.6,
    thiamin_mg: 0.02,
    riboflavin_mg: 0.03,
    niacin_mg: 0.09,
    vitamin_b6_mg: 0.04,
    folate_ug: 3,
    choline_mg: 3.4,
    vitamin_k_ug: 2.2,
  },
}

/** The FNDDS-style food each seed food's meals are matched to. */
const FOOD_REFERENCES: Record<string, FoodRef> = {
  'f-oats': { fdcId: 173904, name: 'Oatmeal, cooked' },
  'f-egg': { fdcId: 173424, name: 'Egg, whole, boiled' },
  'f-yogurt': { fdcId: 170894, name: 'Yogurt, Greek, plain' },
  'f-banana': { fdcId: 173944, name: 'Banana, raw' },
  'f-rice': { fdcId: 168878, name: 'Rice, white, cooked' },
  'f-dal': { fdcId: 172423, name: 'Dal, cooked lentils' },
  'f-chapati': { fdcId: 174081, name: 'Chapati' },
  'f-chicken': { fdcId: 171534, name: 'Chicken, breast, grilled' },
  'f-paneer': { fdcId: 170858, name: 'Paneer' },
  'f-veg': { fdcId: 169242, name: 'Vegetables, mixed, steamed' },
  'f-almonds': { fdcId: 170567, name: 'Almonds' },
  'f-apple': { fdcId: 171688, name: 'Apple, raw' },
}

function buildFoods(): void {
  foods = [
    food(
      'f-oats',
      'Oatmeal, cooked',
      nutrients(71, 2.5, 12, 1.5, { fiberG: 1.7, sugarG: 0.3 }),
      [
        { name: '1 cup', grams: 234 },
        { name: '1 bowl', grams: 300 },
      ],
      true,
    ),
    food('f-egg', 'Egg, boiled', nutrients(155, 12.6, 1.1, 10.6, { sodiumMg: 124 }), [
      { name: '1 egg', grams: 50 },
    ]),
    food(
      'f-yogurt',
      'Greek yogurt, plain',
      nutrients(59, 10.2, 3.6, 0.4, { sugarG: 3.2 }),
      [
        { name: '1 cup', grams: 245 },
        { name: '1 pot', grams: 170 },
      ],
      true,
    ),
    food('f-banana', 'Banana', nutrients(89, 1.1, 22.8, 0.3, { fiberG: 2.6, sugarG: 12.2 }), [
      { name: '1 banana', grams: 118 },
    ]),
    food('f-rice', 'Basmati rice, cooked', nutrients(130, 2.7, 28.2, 0.3, { fiberG: 0.4 }), [
      { name: '1 cup', grams: 158 },
    ]),
    food(
      'f-dal',
      'Dal, cooked lentils',
      nutrients(116, 9, 20.1, 0.4, { fiberG: 7.9 }),
      [
        { name: '1 cup', grams: 198 },
        { name: '1 ladle', grams: 120 },
      ],
      true,
    ),
    food('f-chapati', 'Chapati', nutrients(297, 9.8, 46, 7.5, { fiberG: 4 }), [
      { name: '1 chapati', grams: 40 },
    ]),
    food('f-chicken', 'Chicken breast, grilled', nutrients(165, 31, 0, 3.6), [
      { name: '1 breast', grams: 120 },
    ]),
    food('f-paneer', 'Paneer', nutrients(265, 18.3, 1.2, 20.8), [
      { name: '1 serving', grams: 100 },
    ]),
    food('f-veg', 'Mixed vegetables, steamed', nutrients(45, 2.5, 8.5, 0.3, { fiberG: 3.5 }), [
      { name: '1 cup', grams: 150 },
    ]),
    food('f-almonds', 'Almonds', nutrients(579, 21, 21.6, 49.9, { fiberG: 12.5 }), [
      { name: '1 handful', grams: 28 },
    ]),
    food('f-apple', 'Apple', nutrients(52, 0.3, 13.8, 0.2, { fiberG: 2.4, sugarG: 10.4 }), [
      { name: '1 apple', grams: 182 },
    ]),
  ]
  for (const f of foods) {
    const extra = FOOD_MICROS[f.id]
    if (extra) f.per100g = { ...f.per100g, extra: { ...extra } }
  }
}

type Recipe = { name: string; parts: [string, number, string][] }

const BREAKFASTS: Recipe[] = [
  {
    name: 'Oatmeal and banana',
    parts: [
      ['f-oats', 1, '1 cup'],
      ['f-banana', 1, '1 banana'],
      ['f-almonds', 1, '1 handful'],
    ],
  },
  {
    name: 'Eggs and chapati',
    parts: [
      ['f-egg', 2, '1 egg'],
      ['f-chapati', 2, '1 chapati'],
    ],
  },
  {
    name: 'Yogurt, apple and almonds',
    parts: [
      ['f-yogurt', 1, '1 cup'],
      ['f-apple', 1, '1 apple'],
      ['f-almonds', 1, '1 handful'],
    ],
  },
]
const LUNCHES: Recipe[] = [
  {
    name: 'Dal, rice and vegetables',
    parts: [
      ['f-dal', 1, '1 cup'],
      ['f-rice', 1, '1 cup'],
      ['f-veg', 1, '1 cup'],
    ],
  },
  {
    name: 'Chicken, vegetables and chapati',
    parts: [
      ['f-chicken', 1, '1 breast'],
      ['f-veg', 1, '1 cup'],
      ['f-chapati', 2, '1 chapati'],
    ],
  },
  {
    name: 'Paneer, vegetables and chapati',
    parts: [
      ['f-paneer', 1, '1 serving'],
      ['f-veg', 1, '1 cup'],
      ['f-chapati', 2, '1 chapati'],
    ],
  },
]
const DINNERS: Recipe[] = [
  {
    name: 'Chicken, rice and vegetables',
    parts: [
      ['f-chicken', 1, '1 breast'],
      ['f-rice', 1.5, '1 cup'],
      ['f-veg', 1, '1 cup'],
    ],
  },
  {
    name: 'Dal, chapati and yogurt',
    parts: [
      ['f-dal', 1, '1 cup'],
      ['f-chapati', 3, '1 chapati'],
      ['f-yogurt', 1, '1 pot'],
    ],
  },
  {
    name: 'Paneer curry with rice',
    parts: [
      ['f-paneer', 1, '1 serving'],
      ['f-rice', 2, '1 cup'],
      ['f-veg', 1, '1 cup'],
    ],
  },
]
const SNACKS: Recipe[] = [
  { name: 'Apple', parts: [['f-apple', 1, '1 apple']] },
  { name: 'Almonds', parts: [['f-almonds', 1, '1 handful']] },
  { name: 'Banana', parts: [['f-banana', 1, '1 banana']] },
  { name: 'Yogurt', parts: [['f-yogurt', 1, '1 pot']] },
]

function makeMeal(
  day: string,
  slot: Meal['slot'],
  minuteOfDay: number,
  recipe: Recipe,
): Meal | null {
  const t = at(day, 0, minuteOfDay)
  if (t > NOW) return null
  const items: MealItem[] = []
  for (const [id, amount, unit] of recipe.parts) {
    const f = foods.find((x) => x.id === id)
    const item = f ? itemFor(f, amount, unit) : null
    const ref = FOOD_REFERENCES[id]
    if (item) items.push(ref ? { ...item, reference: { ...ref } } : item)
  }
  const stamp = iso(t)
  return {
    id: nextId('meal'),
    at: stamp,
    offsetMin: -new Date(t).getTimezoneOffset(),
    slot,
    name: recipe.name,
    items,
    photo: null,
    note: '',
    createdAt: stamp,
    updatedAt: stamp,
  }
}

function pick<T>(list: readonly T[], r: () => number): T {
  return list[Math.floor(r() * list.length)] as T
}

function buildMeals(): void {
  meals = []
  for (const day of seedDays()) {
    const r = prng(hash(`meals:${day}`))
    // Breakfast is never before eight, so levothyroxine at seven always has
    // its half hour of an empty stomach; dinner never before a quarter past
    // seven, when the evening metformin is due.
    const made = [
      makeMeal(day, 'breakfast', 8 * 60 + Math.floor(r() * 40), pick(BREAKFASTS, r)),
      makeMeal(day, 'lunch', 12 * 60 + 15 + Math.floor(r() * 60), pick(LUNCHES, r)),
      makeMeal(day, 'dinner', 19 * 60 + 15 + Math.floor(r() * 60), pick(DINNERS, r)),
      r() < 0.5
        ? makeMeal(
            day,
            'snack',
            (r() < 0.5 ? 10 * 60 + 30 : 16 * 60) + Math.floor(r() * 60),
            pick(SNACKS, r),
          )
        : null,
    ]
    for (const meal of made) if (meal) meals.push(meal)
  }
  meals.sort((a, b) => Date.parse(a.at) - Date.parse(b.at))
  // The latest lunch was photographed, so the meal editor has a photo to
  // show: a sealed file in Files, as the vault keeps one.
  const photographed = [...meals].reverse().find((m) => m.slot === 'lunch')
  if (photographed) {
    const photo = mockHealthFile('lunch-bowl.jpg', 1_620_000, photographed.at)
    photographed.photo = photo.id
    mockFileUsed(photo.id, {
      owner: { kind: 'meal', id: photographed.id },
      title: photographed.name,
      when: photographed.at,
    })
  }
  // What the person has eaten shows on the foods they eat most.
  for (const meal of meals) {
    for (const item of meal.items) {
      const f = foods.find((x) => x.id === item.foodId)
      if (!f) continue
      f.useCount += 1
      if (!f.lastUsed || f.lastUsed < meal.at) f.lastUsed = meal.at
    }
  }
}

function mealCarbs(meal: Meal): number {
  return meal.items.reduce((n, i) => n + i.nutrients.carbsG, 0)
}

// ── body check-ins ───────────────────────────────────────────────────────

function buildBodyCheckins(): void {
  bodyCheckins.length = 0
  const months = [
    {
      daysAgo: 84,
      bodyFatPct: 21,
      sizes: {
        chest: 0.04,
        back: 0,
        shoulders: 0,
        arms: 0,
        forearms: 0,
        waist: 0.06,
        glutes: 0,
        thighs: 0.02,
        calves: 0,
      },
      arm: 0.33,
      waist: 0.86,
      thigh: 0.56,
      summary: 'Starting point: a steady build with room to grow.',
    },
    {
      daysAgo: 52,
      bodyFatPct: 20,
      sizes: {
        chest: 0.06,
        back: 0.03,
        shoulders: 0.07,
        arms: 0.07,
        forearms: 0.02,
        waist: 0.03,
        glutes: 0.01,
        thighs: 0.04,
        calves: 0.01,
      },
      arm: 0.34,
      waist: 0.84,
      thigh: 0.57,
      summary: 'Arms and shoulders look a little fuller than last time. Waist is down slightly.',
    },
    {
      daysAgo: 20,
      bodyFatPct: 19,
      sizes: {
        chest: 0.08,
        back: 0.06,
        shoulders: 0.14,
        arms: 0.14,
        forearms: 0.04,
        waist: 0,
        glutes: 0.02,
        thighs: 0.06,
        calves: 0.02,
      },
      arm: 0.35,
      waist: 0.82,
      thigh: 0.58,
      summary: 'Shoulders and arms have grown a little more, and the waist is a touch leaner.',
    },
  ]
  for (const month of months) {
    const t = at(addDays(TODAY, -month.daysAgo), 8, 30)
    const stamp = iso(t)
    const id = nextId('bodyCheckin')
    const photo = mockHealthFile(`body-front-${month.daysAgo}.jpg`, 1_420_000, stamp)
    bodyCheckins.push({
      id,
      at: stamp,
      offsetMin: -new Date(t).getTimezoneOffset(),
      source: 'photos',
      photos: [{ file: photo.id, view: 'front' }],
      bodyFatPct: month.bodyFatPct,
      sizes: month.sizes,
      summary: month.summary,
      note: '',
      createdAt: stamp,
      updatedAt: stamp,
    })
    mockFileUsed(photo.id, {
      owner: { kind: 'bodyCheckin', id },
      title: month.summary,
      when: stamp,
    })
    put('upper_arm_circumference', t, 0, month.arm, TYPED)
    put('waist_circumference', t, 0, month.waist, TYPED)
    put('thigh_circumference', t, 0, month.thigh, TYPED)
  }
}

// ── sleep ────────────────────────────────────────────────────────────────

const nightByDate = new Map<string, Night>()

function makeNight(date: string): Night {
  const r = prng(hash(`sleep:${date}`))
  const bed = at(addDays(date, -1), 22, 35) + Math.floor(r() * 75) * MIN
  const wake = at(date, 6, 15) + Math.floor(r() * 55) * MIN
  const segs: Night['segs'] = []
  let t = bed
  const push = (stage: SleepStage, minutes: number) => {
    const end = Math.min(t + Math.round(minutes) * MIN, wake)
    if (end > t) {
      segs.push({ stage, start: t, end })
      t = end
    }
  }
  push('awake', 6 + r() * 14)
  for (let cycle = 0; t < wake - 20 * MIN; cycle++) {
    push('core', 22 + r() * 18)
    push('deep', cycle === 0 ? 40 + r() * 20 : cycle === 1 ? 25 + r() * 15 : 4 + r() * 10)
    push('core', 12 + r() * 18)
    push('rem', cycle < 2 ? 8 + r() * 10 : 18 + r() * 16)
    if (r() < 0.5) push('awake', 2 + r() * 6)
  }
  if (t < wake) push('awake', (wake - t) / MIN)
  return {
    date,
    bed,
    wake,
    segs,
    hrv: round(36 + r() * 22),
    resp: round(14 + r() * 2.5, 1),
  }
}

function buildNights(): void {
  nights = []
  nightByDate.clear()
  // One more day than the seed: the evening's bedtime shapes that day's heart rate.
  for (const day of [...seedDays(), addDays(TODAY, 1)]) nightByDate.set(day, makeNight(day))
  for (const day of seedDays()) {
    const night = nightByDate.get(day)
    // A night that has not ended yet is not a night yet.
    if (night && night.wake <= NOW) nights.push(night)
  }
}

function stageAt(t: number): SleepStage | null {
  const day = dayOf(t)
  for (const date of [day, addDays(day, 1)]) {
    const night = nightByDate.get(date)
    if (!night || t < night.bed || t >= night.wake) continue
    return night.segs.find((s) => t >= s.start && t < s.end)?.stage ?? 'awake'
  }
  return null
}

function nightRecord(night: Night): SleepNight {
  const minutes = (stage: SleepStage) =>
    night.segs.filter((s) => s.stage === stage).reduce((n, s) => n + (s.end - s.start) / MIN, 0)
  const core = minutes('core')
  const deep = minutes('deep')
  const rem = minutes('rem')
  const awake = minutes('awake')
  const asleep = core + deep + rem
  const inBed = (night.wake - night.bed) / MIN
  const sleeping = night.segs.filter((s) => s.stage !== 'awake')
  const sleepStart = sleeping[0]?.start ?? night.bed
  const sleepEnd = sleeping.at(-1)?.end ?? night.wake
  const hr = between('heart_rate', sleepStart, sleepEnd)
  const efficiency = inBed > 0 ? asleep / inBed : 0
  // The app's own heuristic, with every part kept so the screen can say why.
  const parts = {
    duration: round(clamp(asleep / 480, 0, 1) * 50, 1),
    efficiency: round(clamp((efficiency - 0.7) / 0.25, 0, 1) * 20, 1),
    deep: round(clamp(deep / asleep / 0.15, 0, 1) * 15, 1),
    rem: round(clamp(rem / asleep / 0.2, 0, 1) * 15, 1),
  }
  const score = Object.values(parts).reduce((n, v) => n + v, 0)
  return {
    date: night.date,
    inBedStart: iso(night.bed),
    sleepStart: iso(sleepStart),
    sleepEnd: iso(sleepEnd),
    asleepMin: round(asleep),
    inBedMin: round(inBed),
    awakeMin: round(awake),
    coreMin: round(core),
    deepMin: round(deep),
    remMin: round(rem),
    efficiency: round(efficiency, 3),
    hr: hr.length > 0 ? round(hr.reduce((n, s) => n + s.v, 0) / hr.length, 1) : null,
    hrvMs: night.hrv,
    respiratoryRate: night.resp,
    score: round(score),
    scoreParts: parts,
    segments: night.segs.map((s) => ({ stage: s.stage, start: iso(s.start), end: iso(s.end) })),
  }
}

// ── workouts ─────────────────────────────────────────────────────────────

function buildWorkouts(): void {
  workouts = []
  seedDays().forEach((day, i) => {
    const r = prng(hash(`workout:${day}`))
    const dow = startOfDay(day).getDay()
    const make = (
      activity: Activity,
      name: string,
      h: number,
      m: number,
      minutes: number,
      extra: Partial<Workout>,
    ) => {
      const start = at(day, h, m) + Math.floor(r() * 12) * MIN
      const end = start + minutes * MIN
      if (end > NOW) return
      const stamp = iso(end)
      workouts.push({
        id: nextId('wk'),
        activity,
        name,
        start: iso(start),
        end: stamp,
        offsetMin: -startOfDay(day).getTimezoneOffset(),
        indoor: false,
        source: WATCH,
        sourceId: 'src-hae',
        externalId: '',
        note: '',
        key: '',
        hidden: false,
        createdAt: stamp,
        updatedAt: stamp,
        ...extra,
      })
    }
    // Two runs a week, Tuesday and Saturday, skipped one time in seven.
    if ((dow === 2 || dow === 6) && r() > 0.14) {
      const minutes = 34 + Math.floor(r() * 16)
      const km = round(minutes / (5.9 + r() * 0.5), 2)
      make('running', 'Outdoor Run', 7, 5, minutes, {
        activeEnergyKcal: round(km * 62),
        totalEnergyKcal: round(km * 62 + minutes * 1.3),
        distanceM: round(km * 1000),
        elevationUpM: round(18 + r() * 60),
        avgHr: round(147 + r() * 10),
        maxHr: round(166 + r() * 10),
        effort: round(6 + r() * 2, 1),
        route: `route-${i}`,
      })
    }
    if (dow === 4 && r() < 0.45) {
      make('strength_training', 'Traditional Strength Training', 17, 40, 40, {
        activeEnergyKcal: round(210 + r() * 60),
        totalEnergyKcal: round(250 + r() * 60),
        avgHr: round(112 + r() * 10),
        maxHr: round(138 + r() * 12),
        indoor: true,
      })
    }
    if (dow === 0 && r() < 0.5) {
      make('walking', 'Outdoor Walk', 10, 0, 45, {
        activeEnergyKcal: round(150 + r() * 40),
        distanceM: round(3600 + r() * 900),
        avgHr: round(98 + r() * 8),
        maxHr: round(116 + r() * 10),
      })
    }
  })
  buildTrainingSessions()
  workouts.sort((a, b) => Date.parse(a.start) - Date.parse(b.start))
}

/** Two weeks of logged strength sessions -- Monday upper body, Wednesday
 *  lower body -- so the Training view, its records and the logger have
 *  something to draw in the browser. The more recent week lifts a little
 *  heavier, so a personal record or two comes out of the seed. */
function buildTrainingSessions(): void {
  const strengthSets = (
    weight: number,
    reps: number,
    count = 3,
    warmup = true,
  ): {
    reps?: number | null
    weightKg?: number | null
    seconds?: number | null
    kind: 'working' | 'warmup'
  }[] => {
    const sets: {
      reps?: number | null
      weightKg?: number | null
      seconds?: number | null
      kind: 'working' | 'warmup'
    }[] = []
    if (warmup) sets.push({ reps: 10, weightKg: round(weight * 0.6, 1), kind: 'warmup' })
    for (let i = 0; i < count; i++) sets.push({ reps, weightKg: weight, kind: 'working' })
    return sets
  }
  const upper = (older: boolean) => [
    {
      exercise: 'Barbell_Bench_Press_-_Medium_Grip',
      name: 'Barbell Bench Press - Medium Grip',
      sets: strengthSets(older ? 75 : 80, 8),
    },
    {
      exercise: 'Bent_Over_Barbell_Row',
      name: 'Bent Over Barbell Row',
      sets: strengthSets(older ? 60 : 65, 8),
    },
    {
      exercise: 'Barbell_Shoulder_Press',
      name: 'Barbell Shoulder Press',
      sets: strengthSets(older ? 42.5 : 45, 10),
    },
    {
      exercise: 'Triceps_Pushdown',
      name: 'Triceps Pushdown',
      sets: strengthSets(older ? 25 : 27.5, 12),
    },
    {
      exercise: 'Plank',
      name: 'Plank',
      sets: [
        { reps: null, weightKg: null, seconds: older ? 45 : 60, kind: 'working' as const },
        { reps: null, weightKg: null, seconds: older ? 45 : 60, kind: 'working' as const },
      ],
    },
  ]
  const lower = (older: boolean) => [
    {
      exercise: 'Barbell_Squat',
      name: 'Barbell Squat',
      sets: strengthSets(older ? 95 : 100, 5),
    },
    {
      exercise: 'Romanian_Deadlift',
      name: 'Romanian Deadlift',
      sets: strengthSets(older ? 80 : 85, 8),
    },
    {
      exercise: 'Leg_Press',
      name: 'Leg Press',
      sets: strengthSets(older ? 160 : 180, 10),
    },
    {
      exercise: 'Standing_Calf_Raises',
      name: 'Standing Calf Raises',
      sets: strengthSets(older ? 70 : 75, 12),
    },
    {
      exercise: 'Pushups',
      name: 'Pushups',
      sets: [
        { reps: older ? 14 : 16, weightKg: null, seconds: null, kind: 'working' as const },
        { reps: older ? 12 : 15, weightKg: null, seconds: null, kind: 'working' as const },
      ],
    },
  ]
  for (let back = 1; back <= 14; back++) {
    const day = addDays(TODAY, -back)
    const dow = startOfDay(day).getDay()
    if (dow !== 1 && dow !== 3) continue
    const r = prng(hash(`training:${day}`))
    const older = back > 7
    const start = at(day, 18, 0) + Math.floor(r() * 15) * MIN
    const lines = dow === 1 ? upper(older) : lower(older)
    let clock = start
    const exercises = lines.map((line) => {
      const sets: WorkSet[] = line.sets.map((set) => {
        clock += 2 * MIN
        return {
          reps: set.reps ?? null,
          weightKg: set.weightKg ?? null,
          seconds: set.seconds ?? null,
          metres: null,
          rpe: null,
          kind: set.kind,
          doneAt: iso(clock),
        }
      })
      return { exercise: line.exercise, name: line.name, sets, note: '' }
    })
    const end = clock
    if (end > NOW) continue
    const stamp = iso(end)
    workouts.push({
      id: nextId('wk'),
      activity: 'strength_training',
      name: dow === 1 ? 'Upper body' : 'Lower body',
      start: iso(start),
      end: stamp,
      offsetMin: -startOfDay(day).getTimezoneOffset(),
      activeEnergyKcal: round(180 + r() * 50),
      totalEnergyKcal: round(220 + r() * 50),
      avgHr: round(110 + r() * 15),
      maxHr: round(140 + r() * 15),
      effort: round(7 + r(), 1),
      indoor: true,
      source: TYPED,
      sourceId: null,
      externalId: '',
      note: '',
      exercises,
      key: '',
      hidden: false,
      createdAt: stamp,
      updatedAt: stamp,
    })
  }
}

// ── training and readiness ───────────────────────────────────────────────

const MUSCLES: Muscle[] = [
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

function mockExercise(
  id: string,
  name: string,
  equipment: string,
  category: string,
  primary: Muscle[],
  secondary: Muscle[],
  measure: ExerciseInfo['measure'],
): ExerciseInfo {
  return {
    id,
    name,
    category,
    equipment,
    level: 'intermediate',
    mechanic: 'compound',
    primary,
    secondary,
    measure,
    common: true,
    own: false,
    instructions: ['Do the movement with control and full range.'],
  }
}

/** The cues of the ones the mock has, from the core's `exercise-cues.json`. */
const CUES: Record<string, { cues: string[]; sides?: boolean }> = {
  'Barbell_Bench_Press_-_Medium_Grip': {
    cues: [
      'Lie with eyes under the bar, feet planted, and shoulder blades squeezed together',
      'Unrack the bar, lower it slowly to mid chest, then press it up as you breathe out',
      'Keep your wrists over your elbows and never bounce the bar off your chest',
    ],
  },
  Dumbbell_Bench_Press: {
    cues: [
      'Sit with dumbbells on your thighs, lie back, and hold them by your chest, palms forward',
      'Press both up over your chest as you breathe out, then lower them slowly',
      'Keep your wrists stacked over your elbows and your feet planted',
    ],
  },
  Pushups: {
    cues: [
      'Start in a plank with your hands a bit wider than your shoulders',
      'Lower until your chest nearly touches the floor, then push back up as you breathe out',
      'Keep your body in one straight line, with your elbows angled back, not straight out',
    ],
  },
  Barbell_Squat: {
    cues: [
      'Rest the bar on your upper back, step out, feet shoulder-width, toes slightly out',
      'Brace, then sit back and down until your thighs are at least level with the floor',
      'Drive through your mid-foot and heels to stand up',
      'Keep your back flat and your knees tracking over your toes',
    ],
  },
  Goblet_Squat: {
    cues: [
      'Hold the kettlebell by its horns against your chest',
      'Squat down between your knees as low as you can with a flat back',
      'Nudge your knees out with your elbows at the bottom, then stand',
      'Keep your chest tall and your heels on the floor',
    ],
  },
  Bodyweight_Squat: {
    cues: [
      'Stand with your feet shoulder-width apart and toes slightly out',
      'Sit your hips back and down as low as you can with a flat back',
      'Stand back up, pressing through your whole foot',
      'Push your knees out over your toes so they don’t cave in',
    ],
  },
  Barbell_Deadlift: {
    cues: [
      'Stand with the bar over mid foot, hinge and bend your knees, and grip it overhand',
      'Set your chest up, then push the floor away and stand tall with the bar close',
      'Keep your back flat from start to finish, both lifting and lowering',
    ],
  },
  Romanian_Deadlift: {
    cues: [
      'Lift the bar to standing with a flat back, hands outside your legs and knees soft',
      'Push your hips back and slide the bar down your legs until your hamstrings stretch',
      'Keep your back flat and the bar close, then drive your hips forward to stand',
    ],
  },
  Leg_Press: {
    cues: [
      'Sit back with your feet shoulder-width on the platform',
      'Press up, release the safeties and lower until your knees bend to about 90 degrees',
      'Press back up through your heels, and reset the safeties when you finish',
      'Stop short of locking your knees and keep your hips on the seat',
    ],
  },
  Leg_Extensions: {
    cues: [
      'Sit with your knees in line with the machine’s hinge and the pad above your ankles',
      'Straighten your legs and pause at the top',
      'Lower slowly until your knees are bent to about 90 degrees',
      'Lift without swinging and keep your hips on the seat',
    ],
  },
  Lying_Leg_Curls: {
    cues: [
      'Lie face down with the pad a little below your calves and hold the handles',
      'Curl your heels toward your backside, hold for a second, then lower slowly',
      'Keep your hips and thighs pressed into the bench',
    ],
  },
  Standing_Calf_Raises: {
    cues: [
      'Set your shoulders under the pads and the balls of your feet on the block, heels off',
      'Stand up with knees soft, then rise as high as you can on your toes and pause',
      'Lower your heels slowly for a full stretch without bending or bouncing your knees',
    ],
  },
  Bent_Over_Barbell_Row: {
    cues: [
      'Hold the bar overhand, bend your knees, and hinge until your torso is near level',
      'Pull the bar to your lower ribs with elbows close, squeeze, then lower slowly',
      'Keep your back flat and torso still instead of heaving the bar up',
    ],
  },
  'One-Arm_Dumbbell_Row': {
    cues: [
      'Put one knee and the same-side hand on a bench, with your back flat',
      'Hang the dumbbell from your free hand, then pull your elbow back toward your hip',
      'Lower it all the way until your arm is straight',
      'Keep your shoulders square to the floor instead of twisting to lift',
    ],
  },
  Pullups: {
    cues: [
      'Hang from the bar with straight arms, palms facing away, chest lifted',
      'Draw your shoulders down and pull your elbows toward your ribs to raise your chest',
      'Lower slowly to a full hang without swinging or kicking',
    ],
  },
  'Chin-Up': {
    cues: [
      'Hang with straight arms, palms facing you and hands a bit inside shoulder width',
      'Pull your chest up until your chin clears the bar, elbows close to your body',
      'Lower all the way with control instead of dropping or kicking your legs',
    ],
  },
  Barbell_Shoulder_Press: {
    cues: [
      'Sit against the backrest and grip the bar slightly wider than your shoulders',
      'Unrack and lower the bar in front of your face to your upper chest',
      'Press straight up until your arms are extended',
      'Brace and keep your lower back from arching off the pad',
    ],
  },
  Side_Lateral_Raise: {
    cues: [
      'Stand with a dumbbell at each side and elbows slightly bent',
      'Raise your arms out to the sides until level with your shoulders',
      'Lower slowly all the way down',
      'Lead with your elbows and don’t swing or shrug',
    ],
  },
  Face_Pull: {
    cues: [
      'Set the rope at face height or higher, hold both ends and step back, arms straight',
      'Pull toward your face, spreading the rope ends past your ears',
      'Keep your elbows high, pause, then return slowly',
      'Stay upright and use a weight you can move without leaning back',
    ],
  },
  Barbell_Curl: {
    cues: [
      'Stand tall holding the bar at shoulder width, palms forward, elbows by your sides',
      'Curl the bar to shoulder height, squeeze, then lower it slowly',
      'Keep your elbows pinned and don’t swing your hips or lean back',
    ],
  },
  Hammer_Curls: {
    cues: [
      'Stand tall with a dumbbell in each hand, palms facing your body',
      'Curl to shoulder height with your thumbs leading, then pause',
      'Lower slowly, keeping your elbows still at your sides and your wrists straight',
    ],
  },
  Triceps_Pushdown: {
    cues: [
      'Face a high pulley and grip the bar with your palms down',
      'Start with your elbows at your sides and forearms raised',
      'Push down until your arms are straight, then return slowly',
      'Keep your elbows pinned and don’t lean your weight onto the bar',
    ],
  },
  'Dips_-_Triceps_Version': {
    cues: [
      'Support yourself on parallel bars with your arms straight',
      'Lower with your torso upright until your elbows reach about 90 degrees',
      'Press back up until your arms are straight',
      'Keep your elbows close and your shoulders down, away from your ears',
    ],
  },
  Plank: {
    cues: [
      'Set your forearms on the floor with your elbows under your shoulders',
      'Step back onto your toes and hold your body in one straight line',
      'Squeeze your glutes, brace your belly and keep breathing',
      'End the hold when your hips start to sag or pike up',
    ],
  },
  Crunches: {
    cues: [
      'Lie on your back, knees bent, feet flat, fingertips lightly beside your head',
      'Press your lower back down and breathe out as you curl your shoulders up a few inches',
      'Hold for a second, then lower slowly as you breathe in',
      'Lift with your abs and never pull your head forward with your hands',
    ],
  },
  Hanging_Leg_Raise: {
    cues: [
      'Hang with straight arms, hands shoulder-width or wider, and tuck your hips under a little',
      'Breathe out and raise your legs to hip height or higher, curling your hips up',
      'Hold briefly, then lower slowly as you breathe in',
      'Don’t swing; bend your knees if you can’t lift straight legs with control',
    ],
  },
  'One-Arm_Kettlebell_Swings': {
    cues: [
      'Stand with feet wide, hinge at your hips, and grip the kettlebell in one hand',
      'Hike it back between your legs, then snap your hips forward to swing it to chest height',
      'Keep your back flat and shoulders square, and do the same with the other arm',
    ],
  },
  Running_Treadmill: {
    cues: [
      'Step on, clip on the safety key and warm up at a walk',
      'Raise the speed gradually to your running pace',
      'Stay tall and land with your feet under your hips',
      'Slow to a walk before you step off instead of jumping off a moving belt',
    ],
  },
  Bicycling_Stationary: {
    cues: [
      'Set the seat so your knee stays slightly bent at the bottom of a pedal',
      'Start pedaling and pick a program or set the resistance yourself',
      'Pedal smoothly at an effort you can hold',
      'Keep your hips still on the seat instead of rocking side to side',
    ],
  },
  Rowing_Stationary: {
    cues: [
      'Strap your feet in, hold the handle and slide forward until your shins are near upright',
      'Push with your legs, then lean back a little and pull to your lower ribs',
      'Return by straightening your arms, tipping forward at the hips, then bending your knees',
      'Drive with your legs, not your back, and don’t hunch',
    ],
  },
  Childs_Pose: {
    cues: [
      'Start on your hands and knees and walk your hands a little way forward',
      'Sit your hips back toward your heels and rest your forehead on the floor',
      'Leave your arms long or rest them by your feet and breathe into your back',
      'Skip this or stay higher if it bothers your knees',
    ],
  },
  Hamstring_Stretch: {
    sides: true,
    cues: [
      'Lie on your back with a strap over the ball of one foot and the other leg flat',
      'Raise the strapped leg straight up and draw it in until your hamstring stretches',
      'Keep your hips and other leg down, and breathe as you hold',
    ],
  },
  Cat_Stretch: {
    cues: [
      'Start on your hands and knees, hands under shoulders and knees under hips',
      'Breathe out, draw your belly in and round your whole back toward the ceiling',
      'Let your head hang loose and push the floor away to spread your shoulder blades',
    ],
  },
  Kneeling_Hip_Flexor: {
    sides: true,
    cues: [
      'Kneel on one knee with your other foot flat in front and your back shin on the mat',
      'Tuck your tailbone and shift your weight forward, keeping your chest tall',
      'Feel it in the front of your back hip without arching your lower back',
    ],
  },
  Ankle_On_The_Knee: {
    sides: true,
    cues: [
      'Lie on your back, knees bent, and rest one ankle on the other knee',
      'Hold behind the bottom thigh and draw both legs toward your chest',
      'Feel it in the crossed leg’s glute and keep your head and shoulders down',
    ],
  },
  Seated_Floor_Hamstring_Stretch: {
    sides: true,
    cues: [
      'Sit with one leg straight and the other foot against its inner thigh',
      'Lean from your hips toward your ankle until your hamstring stretches',
      'Keep your back long rather than rounding to reach farther',
    ],
  },
  On_Your_Side_Quad_Stretch: {
    sides: true,
    cues: [
      'Lie on your side with your bottom knee bent in front of you for balance',
      'Bend your top knee and hold that foot behind you with your top hand',
      'Press your hip forward and your foot back into your hand, without arching your back',
    ],
  },
  Calf_Stretch_Hands_Against_Wall: {
    sides: true,
    cues: [
      'Put your hands on a wall with one foot forward and the other well back',
      'Bend your front knee and lean in, back leg straight, until your back calf stretches',
      'Keep your back heel down and a straight line from heel to head',
    ],
  },
  Shoulder_Stretch: {
    sides: true,
    cues: [
      'Reach one arm straight across your chest',
      'Hook your other forearm around it and draw it gently closer',
      'Keep the stretching shoulder down, away from your ear',
    ],
  },
  Elbows_Back: {
    cues: [
      'Stand tall with your hands on your lower back, fingers pointing down',
      'Gently draw your elbows toward each other and feel your chest open',
      'Keep your ribs down and your chin level as you breathe',
    ],
  },
}

/** The stretches of the ready-made routine, as the library has them. */
const STEPS: Record<string, string[]> = {
  Cat_Stretch: [
    'Position yourself on the floor on your hands and knees.',
    'Pull your belly in and round your spine, lower back, shoulders, and neck, letting your head drop.',
    'Hold for 15 seconds.',
  ],
  Childs_Pose: [
    'Get on your hands and knees, walk your hands in front of you.',
    'Lower your buttocks down to sit on your heels. Let your arms drag along the floor as you sit back to stretch your entire spine.',
    'Once you settle onto your heels, bring your hands next to your feet and relax. "breathe" into your back. Rest your forehead on the floor. Avoid this position if you have knee problems.',
  ],
  Kneeling_Hip_Flexor: [
    'Kneel on a mat and bring your right knee up so the bottom of your foot is on the floor and extend your left leg out behind you so the top of your foot is on the floor.',
    'Shift your weight forward until you feel a stretch in your hip. Hold for 15 seconds, then repeat for your other side.',
  ],
  Ankle_On_The_Knee: [
    'From a lying position, bend your knees and keep your feet on the floor.',
    'Place your ankle of one foot on your opposite knee.',
    'Grasp the thigh or knee of the bottom leg and pull both of your legs into the chest. Relax your neck and shoulders. Hold for 10-20 seconds and then switch sides.',
  ],
  Seated_Floor_Hamstring_Stretch: [
    'Sit on a mat with your right leg extended in front of you and your left leg bent with your foot against your right inner thigh.',
    'Lean forward from your hips and reach for your ankle until you feel a stretch in your hamstring. Hold for 15 seconds, then repeat for your other side.',
  ],
  On_Your_Side_Quad_Stretch: [
    'Start off by lying on your right side, with your right knee bent at a 90-degree angle resting on the floor in front of you (this stabilizes the torso).',
    'Bend your left knee behind you and hold your left foot with your left hand. To stretch your hip flexor, press your left hip forward as you push your left foot back into your hand. Switch sides.',
  ],
  Calf_Stretch_Hands_Against_Wall: [
    'Stand facing a wall from several feet away. Stagger your stance, placing one foot forward.',
    'Lean forward and rest your hands on the wall, keeping your heel, hip and head in a straight line.',
    'Attempt to keep your heel on the ground. Hold for 10-20 seconds and then switch sides.',
  ],
  Shoulder_Stretch: ['Reach your left arm across your body and hold it straight.'],
  Elbows_Back: [
    'Stand up straight.',
    'Place both hands on your lower back, fingers pointing downward and elbows out.',
    'Then gently pull your elbows back aiming to touch them together.',
  ],
}

const LIBRARY_ROWS: ExerciseInfo[] = [
  mockExercise(
    'Barbell_Bench_Press_-_Medium_Grip',
    'Barbell Bench Press - Medium Grip',
    'barbell',
    'strength',
    ['chest'],
    ['triceps', 'shoulders'],
    'weightReps',
  ),
  mockExercise(
    'Dumbbell_Bench_Press',
    'Dumbbell Bench Press',
    'dumbbell',
    'strength',
    ['chest'],
    ['triceps', 'shoulders'],
    'weightReps',
  ),
  mockExercise(
    'Pushups',
    'Pushups',
    'body only',
    'strength',
    ['chest'],
    ['triceps', 'shoulders'],
    'reps',
  ),
  mockExercise(
    'Barbell_Squat',
    'Barbell Squat',
    'barbell',
    'strength',
    ['quadriceps'],
    ['glutes', 'hamstrings', 'lower_back'],
    'weightReps',
  ),
  mockExercise(
    'Goblet_Squat',
    'Goblet Squat',
    'kettlebells',
    'strength',
    ['quadriceps'],
    ['glutes', 'calves'],
    'weightReps',
  ),
  mockExercise(
    'Bodyweight_Squat',
    'Bodyweight Squat',
    'body only',
    'strength',
    ['quadriceps'],
    ['glutes'],
    'reps',
  ),
  mockExercise(
    'Barbell_Deadlift',
    'Barbell Deadlift',
    'barbell',
    'strength',
    ['lower_back'],
    ['glutes', 'hamstrings', 'traps'],
    'weightReps',
  ),
  mockExercise(
    'Romanian_Deadlift',
    'Romanian Deadlift',
    'barbell',
    'strength',
    ['hamstrings'],
    ['glutes', 'lower_back'],
    'weightReps',
  ),
  mockExercise(
    'Leg_Press',
    'Leg Press',
    'machine',
    'strength',
    ['quadriceps'],
    ['glutes', 'hamstrings'],
    'weightReps',
  ),
  mockExercise(
    'Leg_Extensions',
    'Leg Extensions',
    'machine',
    'strength',
    ['quadriceps'],
    [],
    'weightReps',
  ),
  mockExercise(
    'Lying_Leg_Curls',
    'Lying Leg Curls',
    'machine',
    'strength',
    ['hamstrings'],
    ['calves'],
    'weightReps',
  ),
  mockExercise(
    'Standing_Calf_Raises',
    'Standing Calf Raises',
    'machine',
    'strength',
    ['calves'],
    [],
    'weightReps',
  ),
  mockExercise(
    'Bent_Over_Barbell_Row',
    'Bent Over Barbell Row',
    'barbell',
    'strength',
    ['middle_back'],
    ['lats', 'biceps'],
    'weightReps',
  ),
  mockExercise(
    'One-Arm_Dumbbell_Row',
    'One-Arm Dumbbell Row',
    'dumbbell',
    'strength',
    ['middle_back'],
    ['lats', 'biceps'],
    'weightReps',
  ),
  mockExercise(
    'Pullups',
    'Pullups',
    'body only',
    'strength',
    ['lats'],
    ['middle_back', 'biceps'],
    'reps',
  ),
  mockExercise('Chin-Up', 'Chin-Up', 'body only', 'strength', ['lats'], ['biceps'], 'reps'),
  mockExercise(
    'Barbell_Shoulder_Press',
    'Barbell Shoulder Press',
    'barbell',
    'strength',
    ['shoulders'],
    ['triceps'],
    'weightReps',
  ),
  mockExercise(
    'Side_Lateral_Raise',
    'Side Lateral Raise',
    'dumbbell',
    'strength',
    ['shoulders'],
    ['traps'],
    'weightReps',
  ),
  mockExercise(
    'Face_Pull',
    'Face Pull',
    'cable',
    'strength',
    ['shoulders'],
    ['middle_back'],
    'weightReps',
  ),
  mockExercise(
    'Barbell_Curl',
    'Barbell Curl',
    'barbell',
    'strength',
    ['biceps'],
    ['forearms'],
    'weightReps',
  ),
  mockExercise(
    'Hammer_Curls',
    'Hammer Curls',
    'dumbbell',
    'strength',
    ['biceps'],
    ['forearms'],
    'weightReps',
  ),
  mockExercise(
    'Triceps_Pushdown',
    'Triceps Pushdown',
    'cable',
    'strength',
    ['triceps'],
    [],
    'weightReps',
  ),
  mockExercise(
    'Dips_-_Triceps_Version',
    'Dips - Triceps Version',
    'body only',
    'strength',
    ['triceps'],
    ['chest', 'shoulders'],
    'reps',
  ),
  mockExercise('Plank', 'Plank', 'body only', 'strength', ['abdominals'], ['shoulders'], 'time'),
  mockExercise('Crunches', 'Crunches', 'body only', 'strength', ['abdominals'], [], 'reps'),
  mockExercise(
    'Hanging_Leg_Raise',
    'Hanging Leg Raise',
    'body only',
    'strength',
    ['abdominals'],
    ['forearms'],
    'reps',
  ),
  mockExercise(
    'One-Arm_Kettlebell_Swings',
    'One-Arm Kettlebell Swings',
    'kettlebells',
    'strength',
    ['hamstrings'],
    ['glutes', 'lower_back'],
    'weightReps',
  ),
  mockExercise(
    'Running_Treadmill',
    'Running, Treadmill',
    'machine',
    'cardio',
    ['quadriceps'],
    ['calves', 'hamstrings'],
    'distanceTime',
  ),
  mockExercise(
    'Bicycling_Stationary',
    'Bicycling, Stationary',
    'machine',
    'cardio',
    ['quadriceps'],
    ['calves'],
    'distanceTime',
  ),
  mockExercise(
    'Rowing_Stationary',
    'Rowing, Stationary',
    'machine',
    'cardio',
    ['quadriceps'],
    ['middle_back', 'lats'],
    'distanceTime',
  ),
  mockExercise(
    'Childs_Pose',
    "Child's Pose",
    'body only',
    'stretching',
    ['lower_back'],
    ['lats'],
    'time',
  ),
  mockExercise(
    'Hamstring_Stretch',
    'Hamstring Stretch',
    'other',
    'stretching',
    ['hamstrings'],
    [],
    'time',
  ),
  mockExercise(
    'Cat_Stretch',
    'Cat Stretch',
    'body only',
    'stretching',
    ['lower_back'],
    ['middle_back', 'traps'],
    'time',
  ),
  mockExercise(
    'Kneeling_Hip_Flexor',
    'Kneeling Hip Flexor',
    'body only',
    'stretching',
    ['quadriceps'],
    ['quadriceps'],
    'time',
  ),
  mockExercise(
    'Ankle_On_The_Knee',
    'Ankle On The Knee',
    'body only',
    'stretching',
    ['glutes'],
    [],
    'time',
  ),
  mockExercise(
    'Seated_Floor_Hamstring_Stretch',
    'Seated Floor Hamstring Stretch',
    'body only',
    'stretching',
    ['hamstrings'],
    ['calves'],
    'time',
  ),
  mockExercise(
    'On_Your_Side_Quad_Stretch',
    'On Your Side Quad Stretch',
    'body only',
    'stretching',
    ['quadriceps'],
    [],
    'time',
  ),
  mockExercise(
    'Calf_Stretch_Hands_Against_Wall',
    'Calf Stretch Hands Against Wall',
    'body only',
    'stretching',
    ['calves'],
    [],
    'time',
  ),
  mockExercise(
    'Shoulder_Stretch',
    'Shoulder Stretch',
    'body only',
    'stretching',
    ['shoulders'],
    [],
    'time',
  ),
  mockExercise(
    'Elbows_Back',
    'Elbows Back',
    'body only',
    'stretching',
    ['chest'],
    ['shoulders'],
    'time',
  ),
]

const EXERCISE_LIBRARY: ExerciseInfo[] = LIBRARY_ROWS.map((row) => ({
  ...row,
  ...CUES[row.id],
  instructions: STEPS[row.id] ?? row.instructions,
}))

function ownExerciseInfo(exercise: OwnExercise): ExerciseInfo {
  return {
    id: exercise.id,
    name: exercise.name,
    category: 'custom',
    equipment: exercise.equipment,
    level: '',
    mechanic: '',
    primary: exercise.primary,
    secondary: exercise.secondary,
    measure: exercise.measure,
    common: false,
    own: true,
    instructions: [],
  }
}

function exerciseInfoFor(id: string): ExerciseInfo | undefined {
  const library = EXERCISE_LIBRARY.find((e) => e.id === id)
  if (library) return library
  const own = settings.exercises.find((e) => e.id === id)
  return own ? ownExerciseInfo(own) : undefined
}

function compactExercise(text: string): string {
  return text.toLowerCase().replace(/[^a-z0-9]/g, '')
}

function exerciseLibrary(
  query: string | null,
  muscle: Muscle | null,
  commonOnly: boolean,
  limit: number | null,
): ExerciseInfo[] {
  const q = (query ?? '').trim()
  const tokens = q
    .toLowerCase()
    .split(/[^a-z0-9]+/)
    .filter(Boolean)
  const qc = compactExercise(q)
  const all = [...EXERCISE_LIBRARY, ...settings.exercises.map(ownExerciseInfo)]
    .filter((e) => !commonOnly || e.common)
    .filter((e) => muscle === null || e.primary.includes(muscle) || e.secondary.includes(muscle))
    .map((e) => {
      const name = compactExercise(e.name)
      const cover =
        tokens.length === 0 ? 1 : tokens.filter((t) => name.includes(t)).length / tokens.length
      return { e, cover, exact: qc !== '' && name === qc, common: e.common }
    })
    .filter((r) => tokens.length === 0 || r.cover > 0)
  all.sort(
    (a, b) =>
      Number(b.exact) - Number(a.exact) ||
      b.cover - a.cover ||
      Number(b.common) - Number(a.common) ||
      a.e.name.length - b.e.name.length ||
      a.e.name.localeCompare(b.e.name),
  )
  const n = limit === null || !Number.isFinite(limit) ? 50 : Math.max(1, Math.min(200, limit))
  return all.slice(0, n).map((r) => r.e)
}

function oneRepMax(weightKg: number, reps: number): number | null {
  if (!(weightKg > 0) || reps < 1 || reps > 12) return null
  return weightKg * (1 + reps / 30)
}

function halfLifeHours(muscle: Muscle): number {
  return [
    'quadriceps',
    'hamstrings',
    'glutes',
    'lower_back',
    'chest',
    'lats',
    'middle_back',
  ].includes(muscle)
    ? 30
    : 20
}

function exerciseHistory(query: string, limit: number): ExerciseSession[] {
  const q = query.trim().toLowerCase()
  const best = exerciseLibrary(query, null, false, 1)[0]
  const key = EXERCISE_LIBRARY.some((e) => e.id === query)
    ? query
    : (settings.exercises.find((e) => e.id === query || e.name.toLowerCase() === q)?.id ??
      best?.id ??
      query)
  const sessions: ExerciseSession[] = []
  for (const w of workouts) {
    for (const log of w.exercises ?? []) {
      if (log.exercise !== key && log.name.toLowerCase() !== q) continue
      const working = log.sets.filter((s) => s.kind !== 'warmup')
      let bestE1rm: number | null = null
      let volume = 0
      for (const s of working) {
        if (s.weightKg != null && s.reps != null) {
          volume += s.weightKg * s.reps
          const e1 = oneRepMax(s.weightKg, s.reps)
          if (e1 !== null && (bestE1rm === null || e1 > bestE1rm)) bestE1rm = e1
        }
      }
      sessions.push({
        workoutId: w.id,
        at: w.start,
        sets: working.length,
        bestE1rm,
        volumeKg: round(volume, 1),
      })
    }
  }
  sessions.sort((a, b) => Date.parse(b.at) - Date.parse(a.at))
  return sessions.slice(0, Math.max(1, limit))
}

function sessionEffort(w: Workout): number {
  return clamp(w.effort ?? 5, 1, 10)
}

function trainingSummary(from: string, to: string): TrainingSummary {
  checkRange(from, to)
  const inRange = (when: string) => dayOf(Date.parse(when)) >= from && dayOf(Date.parse(when)) <= to
  const volumeMap = new Map<Muscle, { sets: number; last?: string }>(
    MUSCLES.map((m) => [m, { sets: 0 }]),
  )
  const sumMap = new Map<Muscle, number>(MUSCLES.map((m) => [m, 0]))
  for (const w of workouts) {
    for (const log of w.exercises ?? []) {
      const info = exerciseInfoFor(log.exercise)
      const primary = info?.primary ?? []
      const secondary = (info?.secondary ?? []).filter((m) => !primary.includes(m))
      for (const set of log.sets) {
        if (set.kind === 'warmup') continue
        const when = set.doneAt ?? w.end
        if (inRange(when)) {
          for (const m of primary) {
            const row = volumeMap.get(m)!
            row.sets += 1
            if (!row.last || when > row.last) row.last = when
          }
          for (const m of secondary) {
            const row = volumeMap.get(m)!
            row.sets += 0.5
            if (!row.last || when > row.last) row.last = when
          }
        }
        const hours = Math.max(0, (NOW - Date.parse(when)) / HOUR)
        const effort = set.rpe == null ? 1 : clamp(set.rpe / 8, 0.6, 1.25)
        for (const m of primary) {
          sumMap.set(m, (sumMap.get(m) ?? 0) + effort * 2 ** (-hours / halfLifeHours(m)))
        }
        for (const m of secondary) {
          sumMap.set(m, (sumMap.get(m) ?? 0) + 0.5 * effort * 2 ** (-hours / halfLifeHours(m)))
        }
      }
    }
  }
  const volume = MUSCLES.map((muscle) => {
    const row = volumeMap.get(muscle)!
    return {
      muscle,
      sets: round(row.sets, 1),
      ...(row.last ? { lastTrained: row.last } : {}),
    }
  })
  const freshness = MUSCLES.map((muscle) => {
    const energy = (sumMap.get(muscle) ?? 0) / 10
    const fatigue = clamp(energy, 0, 1)
    const state: Freshness = fatigue < 0.3 ? 'fresh' : fatigue < 0.7 ? 'recovering' : 'fatigued'
    let recoveredAt: string | undefined
    if (energy > 0.3) {
      const hours = halfLifeHours(muscle) * Math.log2(energy / 0.3)
      recoveredAt = iso(NOW + Math.max(0, hours) * HOUR)
    }
    return {
      muscle,
      fatigue: round(fatigue, 2),
      state,
      ...(recoveredAt ? { recoveredAt } : {}),
    }
  })
  const records: PersonalRecord[] = []
  const ordered = [...workouts].sort((a, b) => Date.parse(a.start) - Date.parse(b.start))
  const best = new Map<
    string,
    { name: string; weight?: PersonalRecord; e1rm?: PersonalRecord; reps?: PersonalRecord }
  >()
  for (const w of ordered) {
    for (const log of w.exercises ?? []) {
      let row = best.get(log.exercise)
      if (!row) {
        row = { name: log.name }
        best.set(log.exercise, row)
      }
      for (const set of log.sets) {
        if (set.kind === 'warmup') continue
        const atStamp = set.doneAt ?? w.end
        const consider = (
          slot: 'weight' | 'e1rm' | 'reps',
          kind: PersonalRecord['kind'],
          value: number,
        ) => {
          if (value <= 0) return
          const held = row[slot]
          if (!held || value > held.value) {
            row[slot] = {
              exercise: log.exercise,
              name: log.name,
              kind,
              value,
              at: atStamp,
              workoutId: w.id,
            }
          }
        }
        if (set.weightKg != null) consider('weight', 'heaviestWeight', set.weightKg)
        if (set.weightKg != null && set.reps != null) {
          const e1 = oneRepMax(set.weightKg, set.reps)
          if (e1 !== null) consider('e1rm', 'bestE1rm', e1)
        }
        if (set.reps != null) consider('reps', 'mostReps', set.reps)
      }
    }
  }
  for (const row of best.values()) {
    if (row.weight) records.push(row.weight)
    if (row.e1rm) records.push(row.e1rm)
    if (row.reps) records.push(row.reps)
  }
  records.sort((a, b) => Date.parse(b.at) - Date.parse(a.at))
  const byDayMap = new Map<string, number>()
  for (const w of workouts) {
    const day = dayOf(Date.parse(w.start))
    if (day < addDays(TODAY, -55) || day > TODAY) continue
    const minutes = Math.max(0, (Date.parse(w.end) - Date.parse(w.start)) / MIN)
    byDayMap.set(day, (byDayMap.get(day) ?? 0) + sessionEffort(w) * minutes)
  }
  const byDay: [string, number][] = Array.from({ length: 56 }, (_, i) => {
    const day = addDays(TODAY, i - 55)
    return [day, round(byDayMap.get(day) ?? 0, 1)]
  })
  const sumDays = (n: number) => byDay.slice(56 - n).reduce((sum, [, value]) => sum + value, 0)
  const acute = sumDays(7)
  const chronic = sumDays(28) / 4
  const ratio = chronic > 0 ? acute / chronic : null
  const band =
    ratio === null ? 'unknown' : ratio > 1.3 ? 'building' : ratio < 0.8 ? 'easing' : 'steady'
  const sessions = workouts
    .filter(
      (w) =>
        (w.exercises?.length ?? 0) > 0 &&
        dayOf(Date.parse(w.start)) >= from &&
        dayOf(Date.parse(w.start)) <= to,
    )
    .sort((a, b) => Date.parse(b.start) - Date.parse(a.start))
  return {
    volume,
    freshness,
    records: records.slice(0, 10),
    load: {
      acute: round(acute, 1),
      chronic: round(chronic, 1),
      ratio: ratio === null ? null : round(ratio, 2),
      band,
      byDay,
    },
    sessions,
  }
}

/** A body with a DEXA scan twelve days back, a scale since, and a profile:
 *  every figure filled, so the Composition lens shows everything. */
function composition(date: string): BodyComposition {
  const at = (daysBack: number) =>
    new Date(Date.parse(`${date}T09:00:00Z`) - daysBack * DAY).toISOString()
  const scanDay = at(12)
  return {
    on: date,
    bodyFat: {
      value: 24.6,
      at: scanDay,
      source: 'scan',
      device: '',
      previous: 26.1,
      bands: { min: 3, max: 40, low: 11, high: 21, veryHigh: 28, basis: 'Men 40–59' },
      standing: 'above',
    },
    leanMass: { value: 58.4, at: scanDay, source: 'scan', device: '', previous: 57.6 },
    leanMassIndex: {
      value: 18.6,
      at: scanDay,
      source: 'worked',
      device: '',
      bands: { min: 13, max: 27, low: 17, high: 22, basis: 'Men' },
      standing: 'within',
    },
    waistToHeight: {
      value: 0.53,
      at: at(3),
      source: 'worked',
      device: '',
      bands: { min: 0.35, max: 0.75, low: 0.4, high: 0.5, veryHigh: 0.6, basis: 'Adults' },
      standing: 'above',
    },
    visceralFat: { value: 1.18, at: scanDay, source: 'scan', device: '', previous: 1.31 },
    boneDensity: { value: 1.21, at: scanDay, source: 'scan', device: '' },
    restingEnergy: { value: 1631, at: scanDay, source: 'worked', device: '' },
    restingMethod: 'leanMass',
    activeEnergy: 540,
    suggested: { kcal: 2400, proteinG: 115 },
    lastScan: scanDay,
    gaps: [],
  }
}

function readiness(date: string): Readiness {
  const parts = [
    { key: 'hrv', label: 'HRV', value: 62, baseline: 58, unit: 'ms', score: 61 },
    {
      key: 'resting_hr',
      label: 'Resting heart rate',
      value: 55,
      baseline: 57,
      unit: 'bpm',
      score: 60,
    },
    { key: 'sleep', label: 'Sleep', value: 82, baseline: 78, unit: 'score', score: 82 },
  ]
  const score = round(
    0.35 * parts[0]!.score + 0.2 * parts[1]!.score + 0.3 * parts[2]!.score + 0.15 * 70,
  )
  return { date, score, parts }
}

function workoutZones(id: string): WorkoutZones {
  const w = workouts.find((item) => item.id === id)
  if (!w) throw notFound('workout')
  const minutes = Math.max(1, (Date.parse(w.end) - Date.parse(w.start)) / MIN)
  const parts = [0.08, 0.25, 0.35, 0.22, 0.1]
  return {
    maxHr: 190,
    minutes: parts.map((p) => round(minutes * p, 1)),
  }
}

function routeOf(w: Workout): RoutePoint[] {
  if (!w.route) return []
  const r = prng(hash(w.id))
  const start = Date.parse(w.start)
  const span = Date.parse(w.end) - start
  const n = 96
  const wobble = r() * 2
  return Array.from({ length: n + 1 }, (_, k) => {
    const a = (2 * Math.PI * k) / n
    return {
      at: iso(start + (span * k) / n),
      lat: round(37.7694 + 0.006 * Math.sin(a) * (1 + 0.2 * Math.sin(3 * a + wobble)), 6),
      lon: round(-122.4862 + 0.01 * Math.cos(a), 6),
      alt: round(24 + 18 * Math.sin(2 * a) + r() * 2, 1),
    }
  })
}

// ── the watch, the scale and the cuff ────────────────────────────────────

function buildSamples(): void {
  samples.clear()
  const days = seedDays()
  const runs = workouts.filter((w) => w.activity === 'running')

  days.forEach((day, di) => {
    const r = prng(hash(`watch:${day}`))
    const base = at(day)
    // Resting heart rate has been drifting down since he started running.
    const trend = 3.5 * (1 - di / (SEED_DAYS - 1))
    const dayRuns = runs.filter((w) => dayOf(Date.parse(w.start)) === day)

    // Heart rate every five minutes, every minute through a run.
    for (let slot = 0; slot < 288; slot++) {
      const t = base + slot * 5 * MIN
      if (t > NOW) break
      const stage = stageAt(t)
      const hour = (t - base) / HOUR
      let v: number
      if (stage) {
        const level = { deep: 49, core: 53, rem: 58, awake: 64, asleep: 54, inBed: 60 }[stage]
        v = level + trend * 0.6 + (r() - 0.5) * 5
      } else {
        v = 67 + trend + 5 * Math.sin(((hour - 9) / 24) * 2 * Math.PI) + (r() - 0.5) * 8
        if (r() < 0.12) v += 10 + r() * 25
        if (hour > 12 && hour < 13.5) v += 7
      }
      const run = dayRuns.find(
        (w) => t >= Date.parse(w.start) - 5 * MIN && t < Date.parse(w.end) + 10 * MIN,
      )
      if (run) {
        const into = (t - Date.parse(run.start)) / MIN
        const after = t - Date.parse(run.end)
        v = after > 0 ? 112 - (after / MIN) * 2 : Math.min(152 + r() * 12, 96 + into * 9)
      }
      put('heart_rate', t, 0, round(clamp(v, 42, 185)), WATCH)
    }
    for (const run of dayRuns) {
      const start = Date.parse(run.start)
      const end = Date.parse(run.end)
      for (let t = start; t < end; t += MIN) {
        if (t % (5 * MIN) === 0 || t > NOW) continue
        const into = (t - start) / MIN
        put('heart_rate', t, 0, round(Math.min(150 + r() * 14, 98 + into * 8)), WATCH)
      }
    }

    // One a day.
    const noon = at(day, 12)
    if (noon <= NOW) {
      put('resting_heart_rate', noon, 0, round(58 + trend + (r() - 0.5) * 3), WATCH)
      put('walking_heart_rate', at(day, 15), 0, round(96 + (r() - 0.5) * 8), WATCH)
    }
    const night = nightByDate.get(day)
    if (night && night.wake <= NOW) {
      const mid = night.bed + (night.wake - night.bed) / 2
      put('heart_rate_variability', mid, 0, night.hrv, WATCH)
      put('respiratory_rate', mid + 20 * MIN, 0, night.resp, WATCH)
      put('oxygen_saturation', mid + 30 * MIN, 0, round(96 + r() * 2.4), WATCH)
      put('wrist_temperature', mid + 40 * MIN, 0, round(-0.3 + r() * 0.7, 2), WATCH)
      for (const seg of night.segs)
        put('sleep_stage', seg.start, seg.end - seg.start, STAGE_CODE[seg.stage], WATCH)
      put('sleep_stage', night.bed, night.wake - night.bed, STAGE_CODE.inBed, PHONE)
    }

    // The day's steps, spread over the hours a person is up and about.
    const dow = startOfDay(day).getDay()
    const weekend = dow === 0 || dow === 6
    const target = (weekend ? 5200 + r() * 6000 : 6200 + r() * 3400) * (0.85 + r() * 0.3)
    const weights = [0.5, 1.4, 0.9, 0.6, 0.7, 1.3, 1, 0.6, 0.6, 0.7, 1.2, 1.4, 1, 0.6, 0.3]
    const total = weights.reduce((n, w) => n + w, 0)
    weights.forEach((w, k) => {
      const hourStart = at(day, 7 + k)
      if (hourStart > NOW) return
      const elapsed = Math.min(1, (NOW - hourStart) / HOUR)
      let steps = ((target * w) / total) * (0.7 + r() * 0.6) * elapsed
      const run = dayRuns.find(
        (x) =>
          dayOf(Date.parse(x.start)) === day && new Date(Date.parse(x.start)).getHours() === 7 + k,
      )
      if (run) steps += (run.distanceM ?? 0) / 0.95
      steps = Math.round(steps)
      const d = Math.round(HOUR * elapsed)
      put('steps', hourStart, d, steps, WATCH)
      put('walking_running_distance', hourStart, d, round(steps * 0.74), WATCH)
      put(
        'active_energy',
        hourStart,
        d,
        round(steps * 0.045 + (run ? (run.activeEnergyKcal ?? 0) * 0.8 : 0)),
        WATCH,
      )
    })
    // Exercise minutes: the run, and a brisk walk or two.
    for (const run of dayRuns) {
      put(
        'exercise_time',
        Date.parse(run.start),
        Date.parse(run.end) - Date.parse(run.start),
        round((Date.parse(run.end) - Date.parse(run.start)) / MIN),
        WATCH,
      )
    }
    for (const [h, m] of [
      [12, 30],
      [18, 5],
    ] as const) {
      const t = at(day, h, m)
      if (t + 20 * MIN <= NOW && r() < 0.75)
        put('exercise_time', t, 20 * MIN, round(8 + r() * 12), WATCH)
    }
    for (let h = 8; h <= 19; h++) {
      const t = at(day, h)
      if (t + HOUR <= NOW && r() < 0.93) put('stand_hour', t, HOUR, 1, WATCH)
    }
    for (let k = 0; k < 4; k++) {
      const t = at(day, 8 + Math.floor(r() * 11), Math.floor(r() * 50))
      if (t <= NOW) put('flights_climbed', t, 0, 1 + Math.floor(r() * 4), WATCH)
    }
    if (at(day, 13) <= NOW)
      put('time_in_daylight', at(day, 13), 40 * MIN, round(20 + r() * 50), WATCH)
    if (r() < 0.45 && at(day, 8, 20) + 10 * MIN <= NOW)
      put('mindful_minutes', at(day, 8, 20), 10 * MIN, 10, WATCH)
    // Cardio fitness is worked out about once a week.
    if (di % 7 === 3 && at(day, 9) <= NOW)
      put('vo2_max', at(day, 9), 0, round(36 + di * 0.03 + r() * 0.6, 1), WATCH)

    // The scale on Sunday mornings: weight, body fat, and the index.
    if (dow === 0 && at(day, 7, 30) <= NOW) {
      const weight = round(82.6 - (di / (SEED_DAYS - 1)) * 2.3 + (r() - 0.5) * 0.4, 1)
      put('weight', at(day, 7, 30), 0, weight, PHONE)
      put(
        'body_fat',
        at(day, 7, 30),
        0,
        round(24.6 - (di / (SEED_DAYS - 1)) * 1 + (r() - 0.5) * 0.4, 1),
        PHONE,
      )
      put('bmi', at(day, 7, 30), 0, round(weight / (1.78 * 1.78), 1), PHONE)
    }
  })
  put('height', at(days[0] as string, 7, 0), 0, 1.78, PHONE)

  // A few blood pressures, typed in.
  for (const offset of [-57, -49, -41, -33, -24, -15, -8, -2]) {
    const day = addDays(TODAY, offset)
    const r = prng(hash(`bp:${day}`))
    const t = at(day, 8, 30 + Math.floor(r() * 40))
    if (t > NOW) continue
    put('blood_pressure_systolic', t, 0, round(127 + r() * 12), TYPED)
    put('blood_pressure_diastolic', t, 0, round(78 + r() * 9), TYPED)
  }
}

const STAGE_CODE: Record<SleepStage, number> = {
  inBed: 0,
  awake: 1,
  asleep: 2,
  core: 3,
  deep: 4,
  rem: 5,
}

/** The CGM: a base that follows the clock, a rise after each meal, a higher
 *  day now and then, three nights that dipped low, and a few gaps. */
function buildGlucose(): void {
  const days = seedDays()
  const lowNights = new Set([-41, -27, -13].map((o) => addDays(TODAY, o)))
  days.forEach((day, di) => {
    const r = prng(hash(`cgm:${day}`))
    const shift = (r() - 0.5) * 14 + (r() < 0.12 ? 16 : 0) - di * 0.05
    // Yesterday's dinner is still on its way down at midnight.
    const near = meals.filter((m) => {
      const t = Date.parse(m.at)
      return t > at(day) - 4 * HOUR && t < at(addDays(day, 1))
    })
    let noise = 0
    let gap = 0
    for (let slot = 0; slot < 288; slot++) {
      const t = at(day) + slot * 5 * MIN
      if (t > NOW) break
      noise = noise * 0.85 + (r() - 0.5) * 6
      if (gap > 0) {
        gap--
        continue
      }
      if (r() < 0.0015) {
        gap = 3
        continue
      }
      const hour = slot / 12
      let v = 104 + shift + 7 * Math.sin(((hour - 6) / 24) * 2 * Math.PI) + noise
      for (const m of near) {
        const tau = (t - Date.parse(m.at)) / MIN
        if (tau < 0 || tau > 240) continue
        const peak = 50
        v += mealCarbs(m) * 0.9 * (tau / peak) * Math.exp(1 - tau / peak)
      }
      // A night that went low, between three and ten to four.
      if (lowNights.has(day) && hour >= 3 && hour < 3.85) v = Math.min(v, 58 + (r() - 0.5) * 8)
      put('blood_glucose', t, 0, round(clamp(v, 40, 340)), DEXCOM)
    }
  })
}

// ── medications and doses ────────────────────────────────────────────────

function buildMedications(): void {
  const started = addDays(TODAY, -400)
  const stamp = iso(NOW - 400 * DAY)
  const base = (over: Partial<Medication> & Pick<Medication, 'id' | 'name'>): Medication => ({
    kind: 'prescription',
    form: 'tablet',
    strength: '',
    dose: 1,
    doseUnit: 'tablet',
    schedule: { type: 'daily', times: ['08:00:00'] },
    rules: [],
    tags: [],
    status: 'active',
    started,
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
    sortOrder: 0,
    createdAt: stamp,
    updatedAt: stamp,
    ...over,
  })
  medications = [
    base({
      id: 'med-metformin',
      name: 'Metformin',
      strength: '500 mg',
      schedule: { type: 'daily', times: ['08:00:00', '20:00:00'] },
      rules: [{ type: 'withFood', minutes: 30 }],
      tags: ['diabetes'],
      conditionIds: ['cond-t2d'],
      prescriber: 'Dr. Rao',
      pharmacy: 'Corner Pharmacy',
      supply: { remaining: 52, refillDays: 7, lastRefill: addDays(TODAY, -34) },
      codes: [{ system: 'rxnorm', code: '861004', display: 'Metformin 500 MG Oral Tablet' }],
      history: [{ on: addDays(TODAY, -400), dose: 1, strength: '500 mg', note: 'Started' }],
      sortOrder: 0,
    }),
    base({
      id: 'med-levothyroxine',
      name: 'Levothyroxine',
      strength: '75 mcg',
      schedule: { type: 'daily', times: ['07:00:00'] },
      rules: [
        { type: 'emptyStomach', minutes: 30 },
        { type: 'apartFrom', tags: ['calcium', 'iron'], hours: 4 },
      ],
      tags: ['thyroid'],
      conditionIds: ['cond-hypo'],
      prescriber: 'Dr. Rao',
      pharmacy: 'Corner Pharmacy',
      supply: { remaining: 12, refillDays: 14, lastRefill: addDays(TODAY, -78) },
      codes: [{ system: 'rxnorm', code: '966224', display: 'Levothyroxine 75 MCG Oral Tablet' }],
      history: [
        { on: addDays(TODAY, -400), dose: 1, strength: '50 mcg', note: 'Started' },
        { on: addDays(TODAY, -35), dose: 1, strength: '75 mcg', note: 'Raised after a TSH of 6.8' },
      ],
      // A taper written ahead: two steps down, each applied on its day.
      doseSteps: [
        { on: addDays(TODAY, 14), dose: 1, strength: '62.5 mcg', note: 'First step down' },
        { on: addDays(TODAY, 28), dose: 1, strength: '50 mcg', note: 'Second step down' },
      ],
      notes: 'Take with water, an hour before anything else.',
      sortOrder: 1,
    }),
    base({
      id: 'med-calcium',
      name: 'Calcium',
      kind: 'supplement',
      strength: '600 mg',
      schedule: { type: 'daily', times: ['13:00:00'] },
      tags: ['calcium'],
      contents: {
        kcal: 0,
        proteinG: 0,
        carbsG: 0,
        fatG: 0,
        extra: { calcium_mg: 600, vitamin_d_ug: 10 },
      },
      supply: { remaining: 40, refillDays: 10, lastRefill: addDays(TODAY, -20) },
      sortOrder: 2,
    }),
  ]
}

/** Local `HH:MM:SS` times to instants on `date`. */
function timesOn(times: string[], date: string): number[] {
  return times.map((t) => {
    const [h, m] = t.split(':').map(Number)
    return at(date, h ?? 0, m ?? 0)
  })
}

/** When `med` is due on `date`, in order. Nothing for one not active, as
 *  needed, not started yet or stopped before `date`. */
function dueTimes(med: Medication, date: string): number[] {
  // The term in force that day says, where the medicine has any.
  const terms = med.terms ?? []
  const term = [...terms].reverse().find((t) => t.from <= date) ?? terms[0]
  if ((term?.status ?? med.status) !== 'active') return []
  if (med.started && date < med.started) return []
  if (med.stopped && date > med.stopped) return []
  const s = term?.schedule ?? med.schedule
  if (s.type === 'asNeeded') return []
  if (s.type === 'weekly') {
    const weekday = ((startOfDay(date).getDay() + 6) % 7) + 1
    if (!s.days.includes(weekday)) return []
  }
  if (s.type === 'everyNDays') {
    const k = daysApart(s.from, date)
    if (k < 0 || s.n < 1 || k % s.n !== 0) return []
  }
  return timesOn(s.times, date).sort((a, b) => a - b)
}

function buildDoses(): void {
  doses = []
  const tooClose = addDays(TODAY, -9)
  for (const day of seedDays()) {
    const r = prng(hash(`doses:${day}`))
    for (const med of medications) {
      for (const due of dueTimes(med, day)) {
        // Not yet taken, if it is not yet due.
        if (due > NOW - 10 * MIN) continue
        const roll = r()
        // The morning the calcium went down too close to the levothyroxine,
        // both were taken: that is what the alert is about.
        const story =
          day === tooClose && (med.id === 'med-calcium' || med.id === 'med-levothyroxine')
        const status = story || roll < 0.92 ? 'taken' : roll < 0.95 ? 'skipped' : 'missed'
        let when = due
        if (status === 'taken') {
          if (med.id === 'med-levothyroxine') when = due + (Math.floor(r() * 26) - 5) * MIN
          else if (med.id === 'med-calcium') when = due + (Math.floor(r() * 40) - 20) * MIN
          else {
            // Metformin goes down with the meal it is taken with.
            const meal = meals.find((m) => {
              const t = Date.parse(m.at)
              return (
                Math.abs(t - due) < 90 * MIN &&
                m.slot === (due < at(day, 14) ? 'breakfast' : 'dinner')
              )
            })
            when = (meal ? Date.parse(meal.at) : due) + (Math.floor(r() * 14) - 4) * MIN
          }
          // One morning the calcium went down with the levothyroxine's coffee.
          if (med.id === 'med-calcium' && day === tooClose) when = at(day, 9, 20)
        }
        if (when > NOW) continue
        const stamp = iso(when)
        doses.push({
          id: nextId('dose'),
          medicationId: med.id,
          scheduledAt: iso(due),
          at: stamp,
          status,
          amount: null,
          origin: status === 'missed' ? 'reminder' : 'manual',
          note: '',
          key: '',
          hidden: false,
          createdAt: stamp,
          updatedAt: stamp,
        })
      }
    }
  }
  doses.sort((a, b) => Date.parse(a.at) - Date.parse(b.at))
}

// ── conditions, labs, documents ──────────────────────────────────────────

const LOINC_A1C = '4548-4'
const LOINC_TSH = '3016-3'
const LOINC_FT4 = '3024-7'

function metricMeasure(metric: Metric, stat: Stat): Measure {
  return { type: 'metric', metric, stat }
}

function diabetesPlan(insulin: boolean): CarePlan {
  const inRange = (low: number, high: number): Stat => ({ type: 'inRange', low, high })
  const targets: CareTarget[] = [
    {
      label: 'Time in range, 70 to 180 mg/dL',
      measure: metricMeasure('blood_glucose', inRange(70, 180)),
      low: 0.7,
      useReferenceRange: false,
      windowDays: 14,
      note: 'More than 70% of the time (international consensus on time in range, 2019).',
    },
    {
      label: 'Time below 70 mg/dL',
      measure: metricMeasure('blood_glucose', inRange(0, 69)),
      high: 0.04,
      useReferenceRange: false,
      windowDays: 14,
      note: 'Less than 4% of the time (international consensus, 2019).',
    },
    {
      label: 'Time below 54 mg/dL',
      measure: metricMeasure('blood_glucose', inRange(0, 53)),
      high: 0.01,
      useReferenceRange: false,
      windowDays: 14,
      note: 'Less than 1% of the time (international consensus, 2019).',
    },
    {
      label: 'Hemoglobin A1c',
      measure: { type: 'lab', code: LOINC_A1C },
      high: 7,
      useReferenceRange: false,
      windowDays: 0,
      note: 'Below 7% for most adults (ADA Standards of Care); yours may differ.',
    },
    {
      label: 'Blood pressure, systolic',
      measure: metricMeasure('blood_pressure_systolic', MEAN),
      high: 130,
      useReferenceRange: false,
      windowDays: 30,
      note: 'Below 130/80 (ADA Standards of Care).',
    },
    {
      label: 'Blood pressure, diastolic',
      measure: metricMeasure('blood_pressure_diastolic', MEAN),
      high: 80,
      useReferenceRange: false,
      windowDays: 30,
      note: 'Below 130/80 (ADA Standards of Care).',
    },
  ]
  const yearly = (code: string, name: string): LabSchedule => ({
    code,
    name,
    everyDays: 365,
    afterChangeDays: null,
    afterChangeTag: '',
  })
  return {
    watch: [
      metricMeasure('blood_glucose', inRange(70, 180)),
      metricMeasure('blood_glucose', MEAN),
      { type: 'lab', code: LOINC_A1C },
      ...(insulin ? [metricMeasure('insulin_bolus', SUM)] : []),
      metricMeasure('weight', LAST),
      metricMeasure('blood_pressure_systolic', MEAN),
      metricMeasure('active_energy', SUM),
      metricMeasure('sleep_stage', SUM),
    ],
    targets,
    labs: [
      {
        code: LOINC_A1C,
        name: 'Hemoglobin A1c',
        everyDays: 90,
        afterChangeDays: null,
        afterChangeTag: '',
      },
      yearly('2093-3', 'Lipid panel'),
      yearly('33914-3', 'Kidney function (eGFR)'),
      yearly('9318-7', 'Urine albumin/creatinine'),
      yearly('eye-exam', 'Eye exam'),
      yearly('foot-exam', 'Foot exam'),
    ],
    medRules: insulin ? { insulin: [{ type: 'withFood', minutes: 15 }] } : {},
    trackerIds: [],
    templateVersion: 1,
  }
}

function thyroidPlan(): CarePlan {
  const lab = (code: string, label: string): CareTarget => ({
    label,
    measure: { type: 'lab', code },
    useReferenceRange: true,
    windowDays: 0,
    note: 'Inside the reference range printed on each report.',
  })
  const recheck = (code: string, name: string): LabSchedule => ({
    code,
    name,
    everyDays: 365,
    afterChangeDays: 42,
    afterChangeTag: 'thyroid',
  })
  return {
    watch: [
      { type: 'lab', code: LOINC_TSH },
      { type: 'lab', code: LOINC_FT4 },
      metricMeasure('resting_heart_rate', MEAN),
      metricMeasure('weight', LAST),
      metricMeasure('sleep_stage', SUM),
    ],
    targets: [lab(LOINC_TSH, 'TSH'), lab(LOINC_FT4, 'Free T4')],
    labs: [recheck(LOINC_TSH, 'TSH'), recheck(LOINC_FT4, 'Free T4')],
    medRules: {
      thyroid: [
        { type: 'emptyStomach', minutes: 30 },
        { type: 'apartFrom', tags: ['calcium', 'iron'], hours: 4 },
      ],
    },
    trackerIds: [],
    templateVersion: 1,
  }
}

const TEMPLATES: TemplateInfo[] = [
  {
    key: 'type1Diabetes',
    name: 'Type 1 diabetes',
    summary:
      'Glucose against meals, doses and workouts; time in range, insulin and carbohydrates; A1c every three months.',
    version: 1,
    plan: diabetesPlan(true),
    symptoms: ['Fatigue', 'Thirst', 'Blurred vision', 'Low-glucose symptoms'],
    codes: [{ system: 'icd10', code: 'E10', display: 'Type 1 diabetes mellitus' }],
  },
  {
    key: 'type2Diabetes',
    name: 'Type 2 diabetes',
    summary:
      'Glucose against meals and activity; time in range, weight and blood pressure; A1c every three months.',
    version: 1,
    plan: diabetesPlan(false),
    symptoms: ['Fatigue', 'Thirst', 'Blurred vision'],
    codes: [{ system: 'icd10', code: 'E11', display: 'Type 2 diabetes mellitus' }],
  },
  {
    key: 'hypothyroidism',
    name: 'Hypothyroidism',
    summary:
      'TSH and free T4 against each report’s own range, six weeks after any dose change; levothyroxine timing rules.',
    version: 1,
    plan: thyroidPlan(),
    symptoms: ['Fatigue', 'Feeling cold', 'Low mood', 'Constipation'],
    codes: [{ system: 'icd10', code: 'E03.9', display: 'Hypothyroidism, unspecified' }],
  },
]

function template(key: TemplateKey): TemplateInfo {
  const found = TEMPLATES.find((t) => t.key === key)
  if (!found) throw invalid('That is not a condition template.')
  return found
}

function lab(
  id: string,
  code: string,
  name: string,
  value: number | null,
  unit: string,
  refLow: number | null,
  refHigh: number | null,
  daysAgo: number,
  over: Partial<LabResult> = {},
): LabResult {
  const collected = addDays(TODAY, -daysAgo)
  const stamp = iso(at(collected, 12))
  let flag: LabResult['flag'] = 'normal'
  if (value !== null && refLow !== null && value < refLow) flag = 'low'
  if (value !== null && refHigh !== null && value > refHigh) flag = 'high'
  if (value === null) flag = 'none'
  return {
    id,
    code,
    name,
    value,
    text: '',
    unit,
    refLow,
    refHigh,
    refText: '',
    flag,
    collected,
    collectedAt: null,
    lab: 'Quest Diagnostics',
    panel: '',
    documentId: null,
    origin: 'manual',
    note: '',
    createdAt: stamp,
    updatedAt: stamp,
    ...over,
  }
}

function buildCare(): void {
  const stamp = iso(NOW - 120 * DAY)
  const code = (system: string, c: string, display: string): Code => ({ system, code: c, display })
  conditions = [
    {
      id: 'cond-t2d',
      name: 'Type 2 diabetes',
      template: 'type2Diabetes',
      status: 'active',
      diagnosed: addDays(TODAY, -1500),
      codes: [code('icd10', 'E11', 'Type 2 diabetes mellitus')],
      plan: wire(template('type2Diabetes').plan),
      notes: '',
      createdAt: stamp,
      updatedAt: stamp,
    },
    {
      id: 'cond-hypo',
      name: 'Hypothyroidism',
      template: 'hypothyroidism',
      status: 'active',
      diagnosed: addDays(TODAY, -900),
      codes: [code('icd10', 'E03.9', 'Hypothyroidism, unspecified')],
      plan: wire(template('hypothyroidism').plan),
      notes: '',
      createdAt: stamp,
      updatedAt: stamp,
    },
  ]
  allergies = [
    {
      id: 'allergy-penicillin',
      substance: 'Penicillin',
      kind: 'drug',
      reaction: 'Hives',
      severity: 'moderate',
      noted: addDays(TODAY, -3650),
      notes: 'As a child.',
      createdAt: stamp,
      updatedAt: stamp,
    },
  ]

  const a1c = (id: string, ago: number, v: number) =>
    lab(id, LOINC_A1C, 'Hemoglobin A1c', v, '%', 4, 5.6, ago, { panel: 'Diabetes' })
  const kidney = 'doc-lipids'
  labs = [
    a1c('lab-a1c-1', 450, 8.3),
    a1c('lab-a1c-2', 360, 8),
    a1c('lab-a1c-3', 270, 7.7),
    a1c('lab-a1c-4', 180, 7.4),
    a1c('lab-a1c-5', 90, 7.2),
    lab('lab-tsh-1', LOINC_TSH, 'TSH', 3.9, 'mIU/L', 0.4, 4, 400),
    lab('lab-tsh-2', LOINC_TSH, 'TSH', 4.4, 'mIU/L', 0.4, 4, 300),
    lab('lab-tsh-3', LOINC_TSH, 'TSH', 5.2, 'mIU/L', 0.4, 4, 200),
    lab('lab-tsh-4', LOINC_TSH, 'TSH', 5.9, 'mIU/L', 0.4, 4, 110),
    lab('lab-tsh-5', LOINC_TSH, 'TSH', 6.8, 'mIU/L', 0.4, 4, 38),
    lab('lab-ft4-1', LOINC_FT4, 'Free T4', 0.9, 'ng/dL', 0.8, 1.8, 110),
    lab('lab-ft4-2', LOINC_FT4, 'Free T4', 0.8, 'ng/dL', 0.8, 1.8, 38),
    lab('lab-chol', '2093-3', 'Total cholesterol', 192, 'mg/dL', null, 200, 120, {
      panel: 'Lipid panel',
      documentId: kidney,
      origin: 'extracted',
    }),
    lab('lab-ldl', '13457-7', 'LDL cholesterol', 118, 'mg/dL', null, 100, 120, {
      panel: 'Lipid panel',
      documentId: kidney,
      origin: 'extracted',
    }),
    lab('lab-hdl', '2085-9', 'HDL cholesterol', 46, 'mg/dL', 40, null, 120, {
      panel: 'Lipid panel',
      documentId: kidney,
      origin: 'extracted',
    }),
    lab('lab-trig', '2571-8', 'Triglycerides', 168, 'mg/dL', null, 150, 120, {
      panel: 'Lipid panel',
      documentId: kidney,
      origin: 'extracted',
    }),
    lab('lab-egfr', '33914-3', 'eGFR', 91, 'mL/min/1.73m2', 60, null, 120, {
      panel: 'Kidney function',
      documentId: kidney,
      origin: 'extracted',
    }),
    lab('lab-uacr', '9318-7', 'Urine albumin/creatinine', 14, 'mg/g', null, 30, 120, {
      panel: 'Kidney function',
      documentId: kidney,
      origin: 'extracted',
    }),
    lab('lab-vitd', '1989-3', '25-hydroxy vitamin D', 28, 'ng/mL', 30, 100, 120, {
      documentId: kidney,
      origin: 'extracted',
    }),
    lab('lab-eye', 'eye-exam', 'Eye exam', null, '', null, null, 150, {
      text: 'Dilated exam: no retinopathy.',
      lab: 'Bay Eye Care',
      origin: 'manual',
    }),
    lab('lab-foot', 'foot-exam', 'Foot exam', null, '', null, null, 150, {
      text: 'Sensation and pulses normal.',
      lab: 'Dr. Rao',
      origin: 'manual',
    }),
  ]

  // A page is a sealed file in Files, as the vault keeps one; the document
  // lists it by the id the catalog gave it.
  const file = (name: string, size: number, daysAgo: number): DocFile => {
    const entry = mockHealthFile(name, size, iso(at(addDays(TODAY, -daysAgo), 12)))
    return { file: entry.id, name: entry.name, mime: entry.mime, size: entry.size }
  }
  const doc = (
    id: string,
    title: string,
    kind: DocKind,
    daysAgo: number,
    provider: string,
    files: DocFile[],
    over: Partial<HealthDocument>,
  ): HealthDocument => {
    const date = addDays(TODAY, -daysAgo)
    const at12 = iso(at(date, 12))
    return {
      id,
      title,
      kind,
      date,
      provider,
      files,
      text: '',
      fhir: [],
      extraction: 'none',
      extractionError: '',
      pendingLabs: [],
      conditionIds: [],
      externalId: '',
      notes: '',
      createdAt: at12,
      updatedAt: at12,
      ...over,
    }
  }
  const pending = (
    id: string,
    c: string,
    name: string,
    v: number,
    unit: string,
    lo: number | null,
    hi: number | null,
  ) =>
    lab(id, c, name, v, unit, lo, hi, 8, {
      origin: 'extracted',
      documentId: 'doc-october',
      panel: 'Metabolic panel',
    })
  documents = [
    doc(
      'doc-october',
      'Lab report, October',
      'labReport',
      8,
      'Quest Diagnostics',
      [file('quest-labs-october.pdf', 214_880, 8)],
      {
        text: 'Hemoglobin A1c 6.9 %\nGlucose, fasting 112 mg/dL\nCreatinine 0.9 mg/dL\neGFR 91 mL/min/1.73m2',
        extraction: 'proposed',
        conditionIds: ['cond-t2d'],
        pendingLabs: [
          pending('pending-a1c', LOINC_A1C, 'Hemoglobin A1c', 6.9, '%', 4, 5.6),
          pending('pending-glucose', '1558-6', 'Glucose, fasting', 112, 'mg/dL', 70, 99),
          pending('pending-creatinine', '2160-0', 'Creatinine', 0.9, 'mg/dL', 0.6, 1.3),
          pending('pending-egfr', '33914-3', 'eGFR', 91, 'mL/min/1.73m2', 60, null),
        ],
      },
    ),
    doc(
      kidney,
      'Lipid and kidney panels',
      'labReport',
      120,
      'Quest Diagnostics',
      [file('lipid-kidney-panel.pdf', 188_204, 120)],
      {
        text: 'Total cholesterol 192 mg/dL\nLDL 118 mg/dL\nHDL 46 mg/dL\nTriglycerides 168 mg/dL\neGFR 91',
        extraction: 'done',
        conditionIds: ['cond-t2d'],
      },
    ),
  ]
  for (const d of documents) usePages(d)
}

/** Files says which document a page is used in. */
function usePages(doc: HealthDocument): void {
  for (const f of doc.files) {
    mockFileUsed(f.file, {
      owner: { kind: 'healthDocument', id: doc.id },
      title: doc.title,
      when: doc.createdAt,
    })
  }
}

// ── mind ─────────────────────────────────────────────────────────────────

function buildMind(): void {
  const stamp = (daysAgo: number, hour = 20): string => iso(at(addDays(TODAY, -daysAgo), hour))
  // Moods over the last thirty days, a few days with two entries.
  const valences: [number, number, string[], string[]][] = [
    [1, 2, ['calm', 'content'], ['work']],
    [3, 3, ['happy', 'grateful'], ['family']],
    [5, 1, ['relaxed', 'hopeful'], ['health']],
    [8, -1, ['tired', 'drained'], ['work']],
    [10, 2, ['proud', 'satisfied'], ['fitness']],
    [12, 0, ['indifferent'], ['tasks']],
    [15, -2, ['anxious', 'stressed'], ['work', 'money']],
    [17, 1, ['calm'], ['friends']],
    [20, 3, ['joyful', 'excited'], ['hobbies']],
    [22, 2, ['content', 'peaceful'], ['travel']],
    [25, 0, ['tired'], ['weather']],
    [27, -1, ['annoyed'], ['current events']],
    [29, 1, ['hopeful'], ['health']],
  ]
  for (const [daysAgo, valence, feelings, about] of valences) {
    const when = stamp(daysAgo, 19)
    mindEntries.push({
      id: nextId('entry'),
      at: when,
      offsetMin: -new Date().getTimezoneOffset(),
      kind: { type: 'mood', valence, feelings, about, momentary: false },
      note: '',
      createdAt: when,
      updatedAt: when,
    })
  }
  // Check-ins from a few weeks ago: one of each, not due until fourteen days on.
  const checkinAt = stamp(20, 9)
  mindEntries.push({
    id: nextId('entry'),
    at: checkinAt,
    offsetMin: -new Date().getTimezoneOffset(),
    kind: {
      type: 'checkin',
      instrument: 'phq9',
      answers: [1, 1, 0, 0, 0, 0, 1, 0, 0],
      score: 3,
      needsSupport: false,
    },
    note: '',
    createdAt: checkinAt,
    updatedAt: checkinAt,
  })
  const gadAt = stamp(20, 9)
  mindEntries.push({
    id: nextId('entry'),
    at: gadAt,
    offsetMin: -new Date().getTimezoneOffset(),
    kind: {
      type: 'checkin',
      instrument: 'gad7',
      answers: [1, 0, 1, 1, 0, 0, 0],
      score: 3,
      needsSupport: false,
    },
    note: '',
    createdAt: gadAt,
    updatedAt: gadAt,
  })
  // One ache and one old injury, for the list below the mind card.
  const painAt = stamp(6, 18)
  mindEntries.push({
    id: nextId('entry'),
    at: painAt,
    offsetMin: -new Date().getTimezoneOffset(),
    kind: { type: 'pain', region: 'knee', side: 'left', intensity: 4, quality: 'ache' },
    note: '',
    createdAt: painAt,
    updatedAt: painAt,
  })
  const injuryAt = stamp(40, 10)
  mindEntries.push({
    id: nextId('entry'),
    at: injuryAt,
    offsetMin: -new Date().getTimezoneOffset(),
    kind: {
      type: 'injury',
      region: 'ankle',
      side: 'right',
      name: 'twisted ankle',
      since: addDays(TODAY, -40),
      healed: addDays(TODAY, -25),
      avoidLoading: false,
    },
    note: '',
    createdAt: injuryAt,
    updatedAt: injuryAt,
  })
  // Meditation minutes: a short streak ending today, and a few earlier days.
  for (let daysAgo = 0; daysAgo < 30; daysAgo++) {
    if (daysAgo === 0 || daysAgo === 1 || daysAgo === 2) {
      put('mindful_minutes', Date.parse(stamp(daysAgo, 7)), 10 * MIN, 10, TYPED)
    } else if (daysAgo % 4 === 0) {
      put('mindful_minutes', Date.parse(stamp(daysAgo, 7)), 15 * MIN, 15, TYPED)
    }
  }
  mindEntries.sort((a, b) => a.at.localeCompare(b.at))
}

function mindSummary(from: string, to: string): MindSummary {
  checkRange(from, to)
  const byDay = new Map<string, { minutes: number; sessions: number }>()
  const mindful = samples.get('mindful_minutes') ?? []
  for (const s of mindful) {
    const day = dayOf(s.t)
    if (day < from || day > to) continue
    const slot = byDay.get(day) ?? { minutes: 0, sessions: 0 }
    slot.minutes += s.v
    slot.sessions += 1
    byDay.set(day, slot)
  }
  const mindfulByDay = [...byDay.entries()]
    .sort((a, b) => a[0].localeCompare(b[0]))
    .map(([date, v]) => ({ date, minutes: round(v.minutes, 1), sessions: v.sessions }))
  const sessions = [...byDay.values()].reduce((n, v) => n + v.sessions, 0)
  // The streak can reach before the requested range: look back a year.
  const recent = new Map<string, number>()
  for (const s of mindful) {
    const day = dayOf(s.t)
    if (day <= TODAY && day >= addDays(TODAY, -366)) {
      recent.set(day, (recent.get(day) ?? 0) + s.v)
    }
  }
  const has = (day: string) => (recent.get(day) ?? 0) > 0
  let cursor: string | null = has(TODAY)
    ? TODAY
    : has(addDays(TODAY, -1))
      ? addDays(TODAY, -1)
      : null
  let streak = 0
  while (cursor && has(cursor)) {
    streak++
    cursor = addDays(cursor, -1)
  }
  const moodSums = new Map<string, { sum: number; count: number }>()
  const latest = new Map<string, HealthEntry>()
  for (const entry of mindEntries) {
    if (entry.kind.type === 'mood') {
      const day = dayOf(Date.parse(entry.at))
      if (day >= from && day <= to) {
        const slot = moodSums.get(day) ?? { sum: 0, count: 0 }
        slot.sum += entry.kind.valence
        slot.count += 1
        moodSums.set(day, slot)
      }
    } else if (entry.kind.type === 'checkin') {
      const found = latest.get(entry.kind.instrument)
      if (!found || found.at <= entry.at) latest.set(entry.kind.instrument, entry)
    }
  }
  const moodByDay = [...moodSums.entries()]
    .sort((a, b) => a[0].localeCompare(b[0]))
    .map(([date, v]) => ({ date, mean: round(v.sum / v.count, 2), count: v.count }))
  const latestCheckins = (['phq9', 'gad7'] as const)
    .map((instrument) => {
      const entry = latest.get(instrument)
      if (!entry || entry.kind.type !== 'checkin') return null
      const score = checkinScoreOf(entry)
      return {
        id: entry.id,
        at: entry.at,
        instrument,
        score,
        band: checkinBand(instrument, score),
        needsSupport: instrument === 'phq9' && (entry.kind.answers[8] ?? 0) > 0,
      }
    })
    .filter((c): c is NonNullable<typeof c> => c !== null)
  const checkinsOn = settings.mind?.checkins ?? false
  const now = Date.now()
  const due = (['phq9', 'gad7'] as const).filter((instrument) => {
    if (!checkinsOn) return false
    const entry = latest.get(instrument)
    if (!entry) return true
    return now - Date.parse(entry.at) >= 14 * DAY
  })
  return { from, to, mindfulByDay, streak, sessions, moodByDay, latestCheckins, due }
}

function checkinScoreOf(entry: HealthEntry): number {
  return entry.kind.type === 'checkin' ? entry.kind.answers.reduce((a, b) => a + b, 0) : 0
}

function saveHealthEntry(input: HealthEntry): HealthEntry {
  const entry = wire(input)
  if (!entry.id) entry.id = nextId('entry')
  if (!Number.isFinite(Date.parse(entry.at))) throw invalid('An entry needs a time.')
  if ((entry.note ?? '').length > 5000) throw invalid('That note is too long.')
  const kind = entry.kind
  if (!kind || typeof kind !== 'object') throw invalid('An entry needs a kind.')
  if (kind.type === 'mood') {
    if (!Number.isInteger(kind.valence) || kind.valence < -3 || kind.valence > 3) {
      throw invalid('A mood runs from -3 to 3.')
    }
    kind.feelings = (kind.feelings ?? []).map((w) => w.trim().toLowerCase()).filter(Boolean)
    kind.about = (kind.about ?? []).map((w) => w.trim().toLowerCase()).filter(Boolean)
    kind.momentary = kind.momentary ?? false
  } else if (kind.type === 'checkin') {
    const want = kind.instrument === 'phq9' ? 9 : kind.instrument === 'gad7' ? 7 : 0
    if (!want) throw invalid('A check-in is PHQ-9 or GAD-7.')
    if (!Array.isArray(kind.answers) || kind.answers.length !== want) {
      throw invalid(`A ${kind.instrument === 'phq9' ? 'PHQ-9' : 'GAD-7'} needs ${want} answers.`)
    }
    if (kind.answers.some((a) => !Number.isInteger(a) || a < 0 || a > 3)) {
      throw invalid('Each check-in answer is 0 to 3.')
    }
    kind.score = kind.answers.reduce((a, b) => a + b, 0)
    kind.needsSupport = kind.instrument === 'phq9' && (kind.answers[8] ?? 0) > 0
  } else if (kind.type === 'pain') {
    if (!Number.isInteger(kind.intensity) || kind.intensity < 0 || kind.intensity > 10) {
      throw invalid('Pain intensity runs from 0 to 10.')
    }
    kind.side = kind.side ?? 'both'
    kind.quality = kind.quality ?? ''
  } else if (kind.type === 'injury') {
    kind.name = (kind.name ?? '').trim()
    if (!kind.name) throw invalid('An injury needs a name.')
    if (!isDay(kind.since)) throw invalid('An injury needs the day it began.')
    if (kind.healed && kind.healed < kind.since)
      throw invalid('An injury cannot heal before it began.')
    kind.side = kind.side ?? 'both'
    kind.avoidLoading = kind.avoidLoading ?? false
  } else {
    throw invalid('That is not a kind of health entry.')
  }
  const now = new Date().toISOString()
  const at = mindEntries.findIndex((e) => e.id === entry.id)
  if (at >= 0) {
    entry.createdAt = mindEntries[at]!.createdAt
    mindEntries[at] = entry
  } else {
    entry.createdAt = entry.createdAt || now
    mindEntries.push(entry)
  }
  entry.updatedAt = now
  mindEntries.sort((a, b) => a.at.localeCompare(b.at))
  return wire(entry)
}

function listHealthEntries(
  fromArg: string | null,
  toArg: string | null,
  kinds: string[] | null,
): HealthEntry[] {
  const to = toArg ? Date.parse(toArg) : Date.now()
  const from = fromArg ? Date.parse(fromArg) : to - (MAX_RANGE_DAYS - 1) * DAY
  if (!Number.isFinite(from) || !Number.isFinite(to) || to < from) {
    throw invalid('A range is two instants.')
  }
  if (to - from > MAX_RANGE_DAYS * DAY) throw invalid('At most 800 days at once.')
  return mindEntries.filter((entry) => {
    const at = Date.parse(entry.at)
    if (at < from || at >= to) return false
    return !kinds || kinds.length === 0 || kinds.includes(entry.kind.type)
  })
}

function logMeditation(minutes: number, atArg: string | null): void {
  if (!Number.isFinite(minutes) || minutes <= 0 || minutes > 1440) {
    throw invalid("A meditation session's length must be between 0 and 1440 minutes.")
  }
  const when = atArg ? Date.parse(atArg) : Date.now()
  if (!Number.isFinite(when)) throw invalid('A session needs a time.')
  put('mindful_minutes', when, Math.round(minutes * MIN), minutes, TYPED)
  ;(samples.get('mindful_minutes') ?? []).sort((a, b) => a.t - b.t)
}

// ── sources and settings ─────────────────────────────────────────────────

function buildSources(): void {
  settings = {
    units: {
      glucose: 'mg/dL',
      weight: 'kg',
      distance: 'km',
      energy: 'kcal',
      temperature: 'C',
      length: 'cm',
    },
    goals: { moveKcal: 500, exerciseMin: 30, standHours: 12, steps: 8000, sleepHours: 8 },
    profile: { look: { shapeFromWeight: false } },
    nutrition: {
      kcal: 2000,
      proteinG: 90,
      carbsG: 220,
      fatG: 70,
      fiberG: 30,
      sodiumMg: 2300,
      carbsPerMealG: 60,
    },
    exercises: [],
    routines: [],
    training: { weeklySetsLow: 10, weeklySetsHigh: 20, restSeconds: 90, warmup: true },
    mind: { checkins: false },
    bodyCheckinWeeks: 4,
    priority: [WATCH, PHONE, DEXCOM],
    priorityByMetric: {},
    glucoseLow: 70,
    glucoseHigh: 180,
    doseReminders: true,
    staleHours: 24,
  }
  const hourAgo = iso(NOW - HOUR)
  sources = [
    {
      id: 'src-iphone',
      connector: 'appleHealth',
      name: "Sam's iPhone",
      paused: false,
      status: {
        lastReceivedAt: hourAgo,
        newestSampleAt: iso(NOW - 70 * MIN),
        lastError: '',
        needsSignIn: false,
        samplesTotal: 41_380,
        automations: [],
        devices: [WATCH, PHONE, DEXCOM],
      },
      tokenId: 'mock-phone-pairing',
      createdAt: iso(NOW - 70 * DAY),
      updatedAt: hourAgo,
    },
    {
      id: 'src-apple',
      connector: 'appleExport',
      name: 'Apple Health export',
      paused: false,
      status: {
        lastReceivedAt: iso(NOW - 45 * DAY),
        newestSampleAt: iso(NOW - 46 * DAY),
        lastError: '',
        needsSignIn: false,
        samplesTotal: 1_204_530,
        automations: [],
        devices: [WATCH, PHONE],
      },
      tokenId: '',
      createdAt: iso(NOW - 45 * DAY),
      updatedAt: iso(NOW - 45 * DAY),
    },
  ]
  // Another phone's app sending, behind a flag: the card for a source the
  // phone app connected can be looked at -- on a desktop, or on a phone that
  // is not the one sending -- while every other check sees what it always did.
  if (typeof location !== 'undefined' && new URLSearchParams(location.search).has('phonehealth')) {
    sources.push({
      id: 'src-phone-app',
      connector: 'appleHealth',
      name: 'Work iPhone',
      paused: false,
      status: {
        lastReceivedAt: iso(NOW - 25 * MIN),
        newestSampleAt: iso(NOW - 31 * MIN),
        lastError: '',
        needsSignIn: false,
        samplesTotal: 22_614,
        automations: [],
        devices: ['Work iPhone'],
      },
      tokenId: 'mock-device-work-iphone',
      createdAt: iso(NOW - 12 * DAY),
      updatedAt: iso(NOW - 25 * MIN),
    })
  }
}

// ── the phone app's own source ───────────────────────────────────────────
//
// On a phone the shell connects a source for itself when Health is turned on
// (`phone_enable` → `connect_phone_health`) and feeds it on every sync
// (`record_phone_health`); the interface only reads the sources again
// afterwards. The mock's phone (`mock-phone.ts`) answers the shell's half and
// says which source it sends to; this side makes that source the first time
// it is asked anything after the phone started sending, with what the first
// sync's thirty days back would have brought, so the two agree on the id
// without either calling the other's commands. The phone mock reaches that
// source through `mockPhoneComputer`, below, as the shell reaches it through
// the vault: to find it paused before a sync, to pause it when Health is
// turned off on the phone and to resume it when Health is turned on again.

/** The id the mock's phone is paired under. The vault binds a phone's source
 *  to the caller's own pairing, so this is what its `tokenId` holds -- and
 *  why deleting one must never revoke it. */
const MOCK_PHONE_DEVICE = 'mock-device-this-phone'

/** Whether the mock's phone was sending health data when last looked at. */
let phoneSending = false

/** Pause or resume a source the vault holds, as a person's choice is saved. */
function setPaused(source: HealthSource, paused: boolean): void {
  if (source.paused === paused) return
  source.paused = paused
  source.updatedAt = new Date().toISOString()
}

mockPhoneComputer({
  paused: (id) => sources.find((s) => s.id === id)?.paused === true,
  setPaused: (id, paused) => {
    const source = sources.find((s) => s.id === id)
    if (source) setPaused(source, paused)
  },
})

/**
 * The source `connector` binds to the mock's phone: the one already bound,
 * as the vault finds it -- resumed, since a phone connecting again means to
 * send -- or a new one. `id` is the phone mock's when it said one;
 * otherwise the same ids it uses.
 */
function connectPhone(connector: Connector, name: string, id?: string): HealthSource {
  const found = sources.find((s) => s.connector === connector && s.tokenId === MOCK_PHONE_DEVICE)
  if (found) {
    setPaused(found, false)
    return found
  }
  const now = new Date().toISOString()
  const made: HealthSource = {
    id: id || (connector === 'appleHealth' ? 'hsrc-phone-ios' : 'hsrc-phone-android'),
    connector,
    name: name.trim().slice(0, 200) || connectorName(CONNECTOR_INFOS, connector),
    paused: false,
    status: { lastError: '', needsSignIn: false, samplesTotal: 0, automations: [], devices: [] },
    tokenId: MOCK_PHONE_DEVICE,
    createdAt: now,
    updatedAt: now,
  }
  sources.push(made)
  return made
}

/** Make the phone's source once it has started sending (again). */
function adoptPhone(): void {
  const phone = mockPhone('phone_status', {}) as PhoneStatus
  const id = phone.health.sourceId
  const sending = phone.health.enabled && !!id
  if (sending && !phoneSending) {
    const ios = phone.platform === 'ios'
    const source = connectPhone(ios ? 'appleHealth' : 'healthConnect', phone.device, id)
    // What connecting syncs: thirty days back the first time, from where it
    // left off after that. A paused source refuses it, as the vault does.
    if (!source.paused) {
      const now = Date.now()
      if (source.status.samplesTotal === 0) {
        source.status.samplesTotal = ios ? 38_906 : 9_412
        source.status.newestSampleAt = iso(now - 4 * MIN)
        source.status.devices = ios ? [phone.device, WATCH] : [phone.device]
      }
      source.status.lastReceivedAt = iso(now)
    }
  }
  phoneSending = sending
}

// ── adding samples up ────────────────────────────────────────────────────

function resolveStat(metric: Metric, stat: Stat | undefined): Stat {
  if (!stat || stat.type === 'auto') return ENTRY.get(metric)?.stat ?? MEAN
  return stat
}

/** `list` under `stat`; `null` for nothing to add up. */
function aggregate(list: S[], stat: Stat): number | null {
  if (list.length === 0) return null
  switch (stat.type) {
    case 'sum':
      return list.reduce((n, s) => n + s.v, 0)
    case 'mean':
    case 'auto':
      return list.reduce((n, s) => n + s.v, 0) / list.length
    case 'min':
      return Math.min(...list.map((s) => s.v))
    case 'max':
      return Math.max(...list.map((s) => s.v))
    case 'last':
      return (list.at(-1) as S).v
    case 'count':
      return list.length
    case 'inRange':
      return list.filter((s) => s.v >= stat.low && s.v <= stat.high).length / list.length
  }
}

function bucketStart(t: number, bucket: BucketSize): number {
  const d = new Date(t)
  switch (bucket) {
    case 'quarterHour':
      return Math.floor(t / (15 * MIN)) * 15 * MIN
    case 'hour':
      d.setMinutes(0, 0, 0)
      return d.getTime()
    case 'day':
      return at(isoDate(d))
    case 'week':
      return at(startOfWeek(isoDate(d), 1))
    case 'month':
      return at(`${isoDate(d).slice(0, 7)}-01`)
    case 'raw':
      return t
  }
}

function checkRange(from: string, to: string): void {
  if (!isDay(from) || !isDay(to)) throw invalid('A range is two dates, from and to.')
  const days = daysApart(from, to) + 1
  if (days < 1) throw invalid('A range cannot end before it starts.')
  if (days > MAX_RANGE_DAYS) throw invalid(`A range is at most ${MAX_RANGE_DAYS} days.`)
}

function series(query: SeriesQuery): SeriesResult {
  const metric = query.metric
  const info = ENTRY.get(metric)
  if (!info) throw invalid('That is not a metric.')
  checkRange(query.from, query.to)
  const stat = resolveStat(metric, query.stat)
  const from = at(query.from)
  const to = at(addDays(query.to, 1))
  const rows = between(metric, from, to)
  const bucket = query.bucket ?? 'day'
  let points: SeriesPoint[]
  if (bucket === 'raw') {
    if (daysApart(query.from, query.to) + 1 > 3)
      throw invalid('Raw samples are for at most three days.')
    points = rows.map((s) => ({ at: iso(s.t), value: s.v, count: 1 }))
  } else {
    const groups = new Map<number, S[]>()
    for (const s of rows) {
      const key = bucketStart(s.t, bucket)
      const list = groups.get(key)
      if (list) list.push(s)
      else groups.set(key, [s])
    }
    points = [...groups.entries()]
      .sort((a, b) => a[0] - b[0])
      .map(([key, list]): SeriesPoint => {
        const value = aggregate(list, stat) ?? 0
        const spread = stat.type === 'sum' || stat.type === 'count'
        return {
          at: iso(key),
          value: round(value, 3),
          ...(spread
            ? {}
            : { min: Math.min(...list.map((s) => s.v)), max: Math.max(...list.map((s) => s.v)) }),
          count: list.length,
        }
      })
  }
  const latest = lastAtOrBefore(metric, to - 1)
  return {
    metric,
    unit: info.unit,
    stat,
    points,
    ...(latest ? { latest: point(latest) } : {}),
  }
}

/** One value per local day under `stat`, only for days with something. */
function dailyValues(metric: Metric, stat: Stat, from: string, to: string): Map<string, number> {
  const groups = new Map<string, S[]>()
  for (const s of between(metric, at(from), at(addDays(to, 1)))) {
    const day = dayOf(s.t)
    const list = groups.get(day)
    if (list) list.push(s)
    else groups.set(day, [s])
  }
  const out = new Map<string, number>()
  for (const [day, list] of groups) {
    const value = aggregate(list, resolveStat(metric, stat))
    if (value !== null) out.set(day, value)
  }
  return out
}

/**
 * A health tracker's days, for `mock.ts`'s derived trackers: a metric's day
 * under `stat`, an `inRange` share as a percentage, as the vault's
 * `derived_days` does.
 */
export function mockHealthDaily(
  metric: Metric,
  stat: Stat | undefined,
  from?: string | null,
  to?: string | null,
): Map<string, number> {
  ensure()
  const resolved = resolveStat(metric, stat)
  const start = from && isDay(from) ? from : addDays(TODAY, -(SEED_DAYS - 1))
  const end = to && isDay(to) ? to : TODAY
  if (daysApart(start, end) < 0 || daysApart(start, end) + 1 > MAX_RANGE_DAYS) return new Map()
  const out = new Map<string, number>()
  for (const [day, value] of dailyValues(metric, resolved, start, end)) {
    out.set(day, round(resolved.type === 'inRange' ? value * 100 : value, 2))
  }
  return out
}

function latestOf(metrics: Metric[], on: string): Latest[] {
  const end = at(addDays(on, 1)) - 1
  const out: Latest[] = []
  for (const metric of metrics) {
    const s = lastAtOrBefore(metric, end)
    if (!s) continue
    const before = lastAtOrBefore(metric, s.t - 30 * DAY)
    out.push({
      metric,
      value: s.v,
      at: iso(s.t),
      source: s.src,
      ...(before ? { previous: before.v } : {}),
    })
  }
  return out
}

// ── readings typed in ────────────────────────────────────────────────────

/** `value` in `unit` as the metric's canonical unit, as `units::to_canonical`. */
function toCanonical(metric: Metric, value: number, unit: string): number {
  const u = unit.trim()
  if (u === '') return value
  const table: Record<string, number | ((v: number) => number)> = {
    lb: 1 / 2.2046226218,
    lbs: 1 / 2.2046226218,
    kg: 1,
    'mmol/L': 18.0156,
    'mg/dL': 1,
    F: (v: number) => (v - 32) / 1.8,
    '°F': (v: number) => (v - 32) / 1.8,
    C: 1,
    degC: 1,
    '°C': 1,
    cm: 0.01,
    in: 0.0254,
    m: 1,
    km: 1000,
    mi: 1609.344,
    kJ: 1 / 4.184,
    kcal: 1,
    bpm: 1,
    'count/min': 1,
    mmHg: 1,
    '%': 1,
  }
  const way = table[u]
  if (way === undefined)
    throw invalid(`“${u}” is not a unit ${metric.replace(/_/g, ' ')} can be in.`)
  return typeof way === 'function' ? way(value) : value * way
}

function addReading(reading: ManualReading): void {
  const when = Date.parse(reading.at)
  if (!Number.isFinite(when)) throw invalid('A reading needs a time.')
  const entries: [Metric, number][] = [[reading.metric, reading.value]]
  if (reading.metric === 'blood_pressure_systolic' && typeof reading.second === 'number') {
    entries.push(['blood_pressure_diastolic', reading.second])
  }
  for (const [metric, shown] of entries) {
    if (!ENTRY.has(metric)) throw invalid('That is not a metric.')
    if (!Number.isFinite(shown)) throw invalid('A reading needs a number.')
    const value = metric === reading.metric ? toCanonical(metric, shown, reading.unit ?? '') : shown
    const range = PLAUSIBLE[metric]
    if (range && (value < range[0] || value > range[1])) {
      throw invalid('That value is outside what this reading can be. Check its unit.')
    }
    put(metric, when, 0, value, TYPED)
  }
  for (const metric of entries.map((e) => e[0])) {
    ;(samples.get(metric) ?? []).sort((a, b) => a.t - b.t)
  }
}

function deleteSamples(metric: Metric, from: string, to: string, source: string | null): number {
  const list = samples.get(metric)
  if (!list) return 0
  const lo = Date.parse(from)
  const hi = Date.parse(to)
  if (!Number.isFinite(lo) || !Number.isFinite(hi) || hi < lo)
    throw invalid('A range is two instants.')
  const keep = list.filter((s) => !(s.t >= lo && s.t < hi && (source === null || s.src === source)))
  const gone = list.length - keep.length
  samples.set(metric, keep)
  return gone
}

// ── reports ──────────────────────────────────────────────────────────────

function activityDay(date: string): ActivityDay {
  const sum = (metric: Metric) => dailyValues(metric, SUM, date, date).get(date) ?? 0
  const mean = (metric: Metric) => dailyValues(metric, MEAN, date, date).get(date)
  const resting = mean('resting_heart_rate')
  const hrv = mean('heart_rate_variability') ?? nightHrv(date)
  return {
    date,
    activeKcal: round(sum('active_energy')),
    exerciseMin: round(sum('exercise_time')),
    standHours: round(sum('stand_hour')),
    steps: round(sum('steps')),
    distanceM: round(sum('walking_running_distance')),
    flights: round(sum('flights_climbed')),
    ...(resting === undefined ? {} : { restingHr: round(resting, 1) }),
    ...(hrv === undefined ? {} : { hrvMs: round(hrv, 1) }),
    workouts: workouts.filter((w) => dayOf(Date.parse(w.start)) === date).length,
  }
}

function nightHrv(date: string): number | undefined {
  const v = dailyValues('heart_rate_variability', MEAN, date, date).get(date)
  return v
}

function eachDay(from: string, to: string): string[] {
  checkRange(from, to)
  return Array.from({ length: daysApart(from, to) + 1 }, (_, i) => addDays(from, i))
}

function sleepNights(from: string, to: string): SleepNight[] {
  checkRange(from, to)
  return nights.filter((n) => n.date >= from && n.date <= to).map(nightRecord)
}

/** What the day's taken supplement doses held: a dose on the local day, not
 *  hidden, of a medication with contents, scaled by its amount as the vault
 *  does. */
function supplementDay(date: string): { nutrients: Nutrients; doses: number } {
  const taken: Nutrients[] = []
  let count = 0
  for (const dose of doses) {
    if (dose.status !== 'taken' || dose.hidden) continue
    if (dayOf(Date.parse(dose.at)) !== date) continue
    const med = medications.find((m) => m.id === dose.medicationId)
    const contents = med?.contents
    if (!med || !contents) continue
    const scale = dose.amount && dose.amount > 0 && med.dose > 0 ? dose.amount / med.dose : 1
    taken.push(scaleNutrients(contents, scale * 100))
    count += 1
  }
  return { nutrients: sumNutrients(taken), doses: count }
}

function nutritionDays(from: string, to: string): NutritionDay[] {
  return eachDay(from, to).map((date) => {
    const todays = meals.filter((m) => dayOf(Date.parse(m.at)) === date)
    const items = todays.flatMap((m) => m.items)
    const supplements = supplementDay(date)
    return {
      date,
      logged: sumNutrients(items.map((i) => i.nutrients)),
      imported: sumNutrients([]),
      meals: todays.length,
      unfilled: todays.filter((m) => m.items.length === 0).length,
      items: items.length,
      itemsWithMicros: items.filter((i) => Object.keys(i.nutrients.extra).length > 0).length,
      supplements: supplements.nutrients,
      supplementDoses: supplements.doses,
    }
  })
}

function percentile(sorted: number[], p: number): number {
  if (sorted.length === 0) return 0
  const k = (sorted.length - 1) * p
  const lo = Math.floor(k)
  const hi = Math.ceil(k)
  return (sorted[lo] as number) + ((sorted[hi] as number) - (sorted[lo] as number)) * (k - lo)
}

function glucoseReport(from: string, to: string): GlucoseReport {
  checkRange(from, to)
  const rows = between('blood_glucose', at(from), Math.min(at(addDays(to, 1)), NOW + 1))
  const empty: GlucoseReport = {
    from,
    to,
    readings: 0,
    coverage: 0,
    veryLow: 0,
    low: 0,
    inRange: 0,
    high: 0,
    veryHigh: 0,
    agp: [],
    events: [],
  }
  if (rows.length === 0) return empty
  // A reading stands for the time until the next, at most fifteen minutes.
  const weight = (i: number) => {
    const next = rows[i + 1]
    const row = rows[i] as S
    return Math.min(next ? next.t - row.t : 5 * MIN, 15 * MIN)
  }
  const bands = { veryLow: 0, low: 0, inRange: 0, high: 0, veryHigh: 0 }
  let covered = 0
  rows.forEach((s, i) => {
    const w = weight(i)
    covered += w
    const band =
      s.v < 54
        ? 'veryLow'
        : s.v < 70
          ? 'low'
          : s.v <= 180
            ? 'inRange'
            : s.v <= 250
              ? 'high'
              : 'veryHigh'
    bands[band] += w
  })
  const mean = rows.reduce((n, s) => n + s.v, 0) / rows.length
  const sd = Math.sqrt(rows.reduce((n, s) => n + (s.v - mean) ** 2, 0) / rows.length)
  const spanMs = Math.min(at(addDays(to, 1)), NOW) - at(from)
  // The 24 hours folded into five-minute slots, each from the readings within
  // twenty minutes of it on any day.
  const bySlot: number[][] = Array.from({ length: 288 }, () => [])
  for (const s of rows) {
    const d = new Date(s.t)
    const slot = Math.floor((d.getHours() * 60 + d.getMinutes()) / 5)
    for (let k = -4; k <= 4; k++) (bySlot[(slot + k + 288) % 288] as number[]).push(s.v)
  }
  const agp: AgpSlot[] = bySlot.map((values, slot) => {
    const sorted = [...values].sort((a, b) => a - b)
    return {
      minute: slot * 5,
      p5: round(percentile(sorted, 0.05)),
      p25: round(percentile(sorted, 0.25)),
      p50: round(percentile(sorted, 0.5)),
      p75: round(percentile(sorted, 0.75)),
      p95: round(percentile(sorted, 0.95)),
    }
  })
  return {
    from,
    to,
    readings: rows.length,
    coverage: round(clamp(covered / Math.max(spanMs, 1), 0, 1), 3),
    mean: round(mean, 1),
    gmi: round(3.31 + 0.02392 * mean, 1),
    cv: round((sd / mean) * 100, 1),
    veryLow: round(bands.veryLow / covered, 4),
    low: round(bands.low / covered, 4),
    inRange: round(bands.inRange / covered, 4),
    high: round(bands.high / covered, 4),
    veryHigh: round(bands.veryHigh / covered, 4),
    agp,
    events: glucoseEvents(rows),
  }
}

/** Runs below 70 or above 180 that lasted at least fifteen minutes. */
function glucoseEvents(rows: S[]): GlucoseEvent[] {
  const out: GlucoseEvent[] = []
  for (const side of ['low', 'high'] as const) {
    let run: S[] = []
    const flush = () => {
      const first = run[0]
      const last = run.at(-1)
      if (first && last && last.t - first.t + 5 * MIN >= 15 * MIN) {
        const values = run.map((s) => s.v)
        const extreme = side === 'low' ? Math.min(...values) : Math.max(...values)
        out.push({
          start: iso(first.t),
          end: iso(last.t + 5 * MIN),
          extreme,
          kind:
            side === 'low'
              ? extreme < 54
                ? 'veryLow'
                : 'low'
              : extreme > 250
                ? 'veryHigh'
                : 'high',
        })
      }
      run = []
    }
    for (const s of rows) {
      const inside = side === 'low' ? s.v < 70 : s.v > 180
      const last = run.at(-1)
      if (inside && (!last || s.t - last.t <= 15 * MIN)) run.push(s)
      else {
        flush()
        if (inside) run.push(s)
      }
    }
    flush()
  }
  return out.sort((a, b) => a.start.localeCompare(b.start))
}

function mealResponse(id: string): MealResponse {
  const meal = meals.find((m) => m.id === id)
  if (!meal) throw notFound('meal')
  const t = Date.parse(meal.at)
  const before = between('blood_glucose', t - 30 * MIN, t + 1).at(-1)
  const after = between('blood_glucose', t, t + 3 * HOUR)
  const baseline = before?.v
  const peak = after.length > 0 ? after.reduce((a, b) => (b.v > a.v ? b : a)) : undefined
  const recovered =
    peak && baseline !== undefined
      ? after.find((s) => s.t > peak.t && s.v <= baseline + 10)
      : undefined
  const iauc =
    baseline === undefined
      ? undefined
      : after.reduce((n, s) => n + Math.max(0, s.v - baseline) * 5, 0)
  return {
    mealId: id,
    ...(baseline === undefined ? {} : { baseline }),
    ...(peak ? { peak: peak.v, peakAfterMin: Math.round((peak.t - t) / MIN) } : {}),
    ...(peak && baseline !== undefined ? { rise: peak.v - baseline } : {}),
    ...(recovered ? { recoveredAfterMin: Math.round((recovered.t - t) / MIN) } : {}),
    ...(iauc === undefined ? {} : { iauc: round(iauc) }),
    points: after.map(point),
    carbsG: round(mealCarbs(meal), 1),
  }
}

function dayTimeline(date: string): DayTimeline {
  if (!isDay(date)) throw invalid('A day is a date.')
  const lo = at(date)
  const hi = at(addDays(date, 1))
  const heart = new Map<number, S[]>()
  for (const s of between('heart_rate', lo, hi)) {
    const key = bucketStart(s.t, 'quarterHour')
    const list = heart.get(key)
    if (list) list.push(s)
    else heart.set(key, [s])
  }
  return {
    date,
    glucose: between('blood_glucose', lo, hi).map(point),
    heartRate: [...heart.entries()]
      .sort((a, b) => a[0] - b[0])
      .map(([key, list]) => ({
        at: iso(key),
        value: round(aggregate(list, MEAN) as number, 1),
        min: Math.min(...list.map((s) => s.v)),
        max: Math.max(...list.map((s) => s.v)),
        count: list.length,
      })),
    meals: meals.filter((m) => Date.parse(m.at) >= lo && Date.parse(m.at) < hi),
    doses: doses.filter((d) => Date.parse(d.at) >= lo && Date.parse(d.at) < hi),
    insulin: [],
    workouts: workouts.filter((w) => Date.parse(w.start) >= lo && Date.parse(w.start) < hi),
    sleep: sleepSegments(lo, hi),
  }
}

function sleepSegments(lo: number, hi: number): SleepSegment[] {
  const out: SleepSegment[] = []
  for (const n of nightByDate.values()) {
    if (n.wake > NOW) continue
    for (const s of n.segs) {
      if (s.end > lo && s.start < hi) {
        out.push({
          stage: s.stage,
          start: iso(Math.max(s.start, lo)),
          end: iso(Math.min(s.end, hi)),
        })
      }
    }
  }
  return out.sort((a, b) => a.start.localeCompare(b.start))
}

// ── doses ────────────────────────────────────────────────────────────────

/** Every due time on `date` and the dose that answered it (by `scheduledAt`
 *  first, then the nearest unclaimed one in the window). */
function dayDoses(date: string, only?: string): DueDose[] {
  const out: DueDose[] = []
  const claimed = new Set<string>()
  const now = Date.now()
  for (const med of medications) {
    if (only && med.id !== only) continue
    for (const due of dueTimes(med, date)) {
      let found = doses.find(
        (d) => d.medicationId === med.id && d.scheduledAt && Date.parse(d.scheduledAt) === due,
      )
      if (!found) {
        found = doses
          .filter(
            (d) =>
              d.medicationId === med.id &&
              !d.scheduledAt &&
              !claimed.has(d.id) &&
              Math.abs(Date.parse(d.at) - due) <= WINDOW_MIN * MIN,
          )
          .sort((a, b) => Math.abs(Date.parse(a.at) - due) - Math.abs(Date.parse(b.at) - due))[0]
      }
      if (found) claimed.add(found.id)
      out.push({
        medicationId: med.id,
        name: med.name,
        dueAt: iso(due),
        ...(found ? { dose: found } : {}),
        overdue: !found && now > due + WINDOW_MIN * MIN,
      })
    }
  }
  return out.sort((a, b) => a.dueAt.localeCompare(b.dueAt))
}

function adherence(medicationId: string | null, from: string, to: string) {
  checkRange(from, to)
  const out = { due: 0, taken: 0, skipped: 0, missed: 0, onTime: 0 }
  for (const date of eachDay(from, to)) {
    for (const d of dayDoses(date, medicationId ?? undefined)) {
      if (d.dose) {
        if (d.dose.status === 'taken') {
          out.taken++
          if (Math.abs(Date.parse(d.dose.at) - Date.parse(d.dueAt)) <= ON_TIME_MIN * MIN)
            out.onTime++
        } else if (d.dose.status === 'skipped') out.skipped++
        else out.missed++
      } else if (d.overdue) out.missed++
      else continue
      out.due++
    }
  }
  return out
}

function mealWords(meal: Meal): string {
  return meal.name ? meal.name : slotName(meal.slot)
}

/** Every timing rule a dose and a meal broke between two local dates. */
function ruleAlerts(from: string, to: string): RuleAlert[] {
  checkRange(from, to)
  const lo = at(from)
  const hi = at(addDays(to, 1))
  const taken = doses.filter((d) => d.status === 'taken')
  const out: RuleAlert[] = []
  for (const med of medications) {
    const mine = taken.filter(
      (d) => d.medicationId === med.id && Date.parse(d.at) >= lo && Date.parse(d.at) < hi,
    )
    for (const rule of med.rules) {
      for (const dose of mine) {
        const when = Date.parse(dose.at)
        if (rule.type === 'emptyStomach') {
          const meal = meals.find((m) => {
            const t = Date.parse(m.at)
            return t >= when && t < when + rule.minutes * MIN
          })
          if (meal) {
            const gap = Math.round((Date.parse(meal.at) - when) / MIN)
            out.push({
              medicationId: med.id,
              at: meal.at,
              rule,
              message: `${mealWords(meal)} ${gap} minutes after ${med.name} (wait ${rule.minutes})`,
              mealId: meal.id,
            })
          }
        } else if (rule.type === 'withFood') {
          const near = meals.some((m) => Math.abs(Date.parse(m.at) - when) <= rule.minutes * MIN)
          if (!near) {
            out.push({
              medicationId: med.id,
              at: dose.at,
              rule,
              message: `${med.name} taken with no meal within ${rule.minutes} minutes`,
            })
          }
        } else {
          for (const other of medications) {
            if (other.id === med.id || !other.tags.some((t) => rule.tags.includes(t))) continue
            for (const o of taken.filter((d) => d.medicationId === other.id)) {
              const gap = Math.abs(Date.parse(o.at) - when)
              if (gap >= rule.hours * HOUR) continue
              out.push({
                medicationId: med.id,
                at: Date.parse(o.at) > when ? o.at : dose.at,
                rule,
                message: `${other.name} ${durationText(gap / MIN)} from ${med.name} (keep ${rule.hours} h apart)`,
                otherMedicationId: other.id,
              })
            }
          }
        }
      }
    }
  }
  return out.sort((a, b) => a.at.localeCompare(b.at))
}

// ── conditions ───────────────────────────────────────────────────────────

function latestLab(code: string): LabResult | undefined {
  return labs
    .filter((l) => l.code === code)
    .sort((a, b) => a.collected.localeCompare(b.collected))
    .at(-1)
}

function standing(target: CareTarget, date: string): TargetStanding {
  const judge = (
    value: number | null | undefined,
    low: number | null | undefined,
    high: number | null | undefined,
  ) => {
    if (value === null || value === undefined) return 'unknown'
    if (low !== null && low !== undefined && value < low) return 'notMet'
    if (high !== null && high !== undefined && value > high) return 'notMet'
    return 'met'
  }
  if (target.measure.type === 'lab') {
    const result = latestLab(target.measure.code)
    if (!result || result.value === null || result.value === undefined) {
      return { target, state: 'unknown' }
    }
    const state = target.useReferenceRange
      ? judge(result.value, result.refLow, result.refHigh)
      : judge(result.value, target.low, target.high)
    return { target, value: result.value, at: iso(at(result.collected, 9)), state }
  }
  const windowDays = Math.max(1, target.windowDays)
  const rows = between(
    target.measure.metric,
    at(addDays(date, -(windowDays - 1))),
    Math.min(at(addDays(date, 1)), NOW + 1),
  )
  const value = aggregate(rows, resolveStat(target.measure.metric, target.measure.stat))
  if (value === null) return { target, state: 'unknown' }
  return {
    target,
    value: round(value, 3),
    at: iso((rows.at(-1) as S).t),
    state: judge(value, target.low, target.high),
  }
}

function labDue(schedule: LabSchedule, date: string): LabDue {
  const last = labs
    .filter((l) => l.code === schedule.code)
    .map((l) => l.collected)
    .sort()
    .at(-1)
  let due: string | null =
    last && schedule.everyDays > 0 ? addDays(last, schedule.everyDays) : last ? null : date
  let reason = last ? `${schedule.everyDays} days after the last one` : 'No result yet'
  if (schedule.afterChangeDays && schedule.afterChangeTag) {
    const changes = medications
      .filter((m) => m.tags.includes(schedule.afterChangeTag))
      .flatMap((m) => m.history.map((h) => h.on))
      .sort()
    const change = changes.at(-1)
    if (change && (!last || change > last)) {
      due = addDays(change, schedule.afterChangeDays)
      const weeks = Math.round(schedule.afterChangeDays / 7)
      const shown = new Date(`${change}T12:00:00`).toLocaleDateString('en-GB', {
        day: 'numeric',
        month: 'short',
      })
      reason = `${weeks} weeks after the dose change on ${shown}`
    }
  }
  return {
    schedule,
    ...(last ? { last } : {}),
    ...(due ? { due } : {}),
    reason,
    overdue: due !== null && due < date,
  }
}

function conditionReport(id: string, date: string): ConditionReport {
  const condition = conditions.find((c) => c.id === id)
  if (!condition) throw notFound('condition')
  const mine = medications.filter((m) => m.conditionIds.includes(id))
  const from = addDays(date, -29)
  const total = { due: 0, taken: 0, skipped: 0, missed: 0, onTime: 0 }
  for (const m of mine) {
    const a = adherence(m.id, from, date)
    total.due += a.due
    total.taken += a.taken
    total.skipped += a.skipped
    total.missed += a.missed
    total.onTime += a.onTime
  }
  return {
    condition,
    targets: condition.plan.targets.map((t) => standing(t, date)),
    labsDue: condition.plan.labs.map((l) => labDue(l, date)),
    medications: mine,
    adherence: total,
    alerts: ruleAlerts(from, date).filter((a) => mine.some((m) => m.id === a.medicationId)),
  }
}

function trendFromDaily(
  daily: Map<string, number>,
  reference: 'smoothed' | 'baseline' | null,
  window = 7,
): TrendPoint[] {
  const days = [...daily.keys()].sort()
  return days.map((date) => {
    const value = daily.get(date) as number
    if (!reference) return { date, value: round(value, 2) }
    const start = addDays(date, -(window - 1))
    const recent = days.filter((d) => d >= start && d <= date).map((d) => daily.get(d) as number)
    const mean = recent.reduce((a, b) => a + b, 0) / recent.length
    return { date, value: round(value, 2), reference: round(mean, 2) }
  })
}

function dashboardInsights(
  from: string,
  to: string,
  sleepScores: Map<string, number>,
  hrv: Map<string, number>,
  mood: Map<string, number>,
): Insight[] {
  const mealsFrom = addDays(from, -1)
  const alcohol = new Map<string, number>()
  const lateCaffeine = new Set<string>()
  for (const meal of meals) {
    const day = dayOf(Date.parse(meal.at))
    if (day < mealsFrom || day > to) continue
    const total = (key: string) =>
      meal.items.reduce((sum, item) => sum + (item.nutrients.extra?.[key] ?? 0), 0)
    const alcoholG = total('alcohol_g')
    if (alcoholG > 0) alcohol.set(day, (alcohol.get(day) ?? 0) + alcoholG)
    if (new Date(meal.at).getHours() >= 14 && total('caffeine_mg') >= 50) lateCaffeine.add(day)
  }
  const workoutDays = new Set(
    workouts.map((w) => dayOf(Date.parse(w.start))).filter((day) => day >= from && day <= to),
  )
  const alcoholOn = (day: string) => (alcohol.get(day) ?? 0) >= 28
  const compare = (
    key: string,
    outcomes: Map<string, number>,
    first: (day: string) => boolean,
    second: (day: string) => boolean,
    words: (pct: number, direction: string, withDays: number, otherDays: number) => string,
  ): Insight | null => {
    const a: number[] = []
    const b: number[] = []
    for (const [date, value] of outcomes) {
      if (!Number.isFinite(value)) continue
      if (first(date)) a.push(value)
      else if (second(date)) b.push(value)
    }
    if (a.length < 7 || b.length < 7) return null
    const meanA = a.reduce((x, y) => x + y, 0) / a.length
    const meanB = b.reduce((x, y) => x + y, 0) / b.length
    if (Math.abs(meanB) < 1e-12) return null
    const diff = ((meanA - meanB) / Math.abs(meanB)) * 100
    if (Math.abs(diff) < 5 - 1e-9) return null
    const pct = Math.abs(Math.round(diff))
    const direction = diff >= 0 ? 'higher' : 'lower'
    return {
      key,
      text: words(pct, direction, a.length, b.length),
      withDays: a.length,
      otherDays: b.length,
      differencePercent: round(diff, 1),
    }
  }
  const previous = (night: string) => addDays(night, -1)
  const found: (Insight | null)[] = [
    compare(
      'alcohol_hrv',
      hrv,
      (night) => alcoholOn(previous(night)),
      () => true,
      (pct, dir, withN, other) =>
        `Your HRV tended to be ${pct}% ${dir} after the ${withN} nights you had 2+ drinks than after the other ${other}.`,
    ),
    compare(
      'alcohol_sleep',
      sleepScores,
      (night) => alcoholOn(previous(night)),
      () => true,
      (pct, dir, withN, other) =>
        `Your sleep score tended to be ${pct}% ${dir} after the ${withN} nights you had 2+ drinks than after the other ${other}.`,
    ),
    compare(
      'caffeine_sleep',
      sleepScores,
      (night) => lateCaffeine.has(previous(night)),
      () => true,
      (pct, dir, withN, other) =>
        `Your sleep score tended to be ${pct}% ${dir} after the ${withN} days you had caffeine after 2 pm than after the other ${other}.`,
    ),
    compare(
      'workout_sleep',
      sleepScores,
      (night) => workoutDays.has(previous(night)),
      () => true,
      (pct, dir, withN, other) =>
        `Your sleep score tended to be ${pct}% ${dir} after the ${withN} workout days than after the other ${other} rest days.`,
    ),
    compare(
      'sleep_mood',
      mood,
      (day) => (sleepScores.get(day) ?? -1) >= 70,
      (day) => sleepScores.has(day) && (sleepScores.get(day) as number) < 70,
      (pct, dir, withN, other) =>
        `Your mood tended to be ${pct}% ${dir} after the ${withN} nights you slept well (score 70 or more) than after the other ${other}.`,
    ),
  ]
  return found.filter((row): row is Insight => row !== null)
}

function healthDashboard(date: string, days: number, _tz?: string | null): HealthDashboard {
  if (!isDay(date)) throw invalid('A day is a date.')
  if (![7, 30, 90].includes(days)) throw invalid('days is 7, 30 or 90')
  const from = addDays(date, -(days - 1))
  const foodDays = nutritionDays(from, date)
  const nutrition = foodDays.find((d) => d.date === date) ?? nutritionDays(date, date)[0]!
  const served = sleepNights(from, date)
  const sleepScores = new Map(
    served.filter((n) => n.score != null).map((n) => [n.date, n.score as number]),
  )
  const hrv = new Map(served.filter((n) => n.hrvMs != null).map((n) => [n.date, n.hrvMs as number]))
  const mind = mindSummary(from, date)
  const mood = new Map(mind.moodByDay.map((d) => [d.date, d.mean]))
  const training = trainingSummary(from, date)

  const trends: TrendSeries[] = []
  const weight = dailyValues('weight', { type: 'auto' }, from, date)
  if (weight.size > 0) {
    trends.push({
      key: 'weight',
      label: 'Weight',
      metric: 'weight',
      unit: ENTRY.get('weight')?.unit ?? 'kg',
      reference: 'smoothed',
      points: trendFromDaily(weight, 'smoothed', 7),
    })
  }
  const resting = dailyValues('resting_heart_rate', { type: 'auto' }, from, date)
  if (resting.size > 0) {
    trends.push({
      key: 'resting_hr',
      label: 'Resting heart rate',
      metric: 'resting_heart_rate',
      unit: ENTRY.get('resting_heart_rate')?.unit ?? 'count/min',
      reference: 'baseline',
      points: trendFromDaily(resting, 'baseline', 30),
    })
  }
  const variability = dailyValues('heart_rate_variability', { type: 'auto' }, from, date)
  if (variability.size > 0) {
    trends.push({
      key: 'hrv',
      label: 'HRV',
      metric: 'heart_rate_variability',
      unit: ENTRY.get('heart_rate_variability')?.unit ?? 'ms',
      reference: 'baseline',
      points: trendFromDaily(variability, 'baseline', 30),
    })
  }
  const scores: TrendPoint[] = served
    .filter((n) => n.score != null)
    .map((n) => ({ date: n.date, value: round(n.score as number, 1) }))
  if (scores.length > 0) {
    trends.push({
      key: 'sleep_score',
      label: 'Sleep score',
      unit: 'score',
      points: scores,
    })
  }
  const load: TrendPoint[] = training.load.byDay
    .filter(([day]) => day >= from && day <= date)
    .map(([day, value]) => ({ date: day, value }))
  if (load.some((p) => p.value > 0)) {
    trends.push({
      key: 'training_load',
      label: 'Training load',
      unit: 'points',
      points: load,
    })
  }
  const vo2 = dailyValues('vo2_max', { type: 'auto' }, addDays(date, -364), date)
  if (vo2.size > 0) {
    trends.push({
      key: 'vo2_max',
      label: 'VO2 max',
      metric: 'vo2_max',
      unit: ENTRY.get('vo2_max')?.unit ?? 'mL/kg/min',
      points: trendFromDaily(vo2, null),
    })
  }
  const glucose = dailyValues('blood_glucose', { type: 'inRange', low: 70, high: 180 }, from, date)
  if (glucose.size > 0) {
    trends.push({
      key: 'glucose_in_range',
      label: 'Glucose time in range',
      unit: '%',
      points: [...glucose.entries()].map(([day, share]) => ({
        date: day,
        value: round(clamp(share * 100, 0, 100), 1),
      })),
    })
  }
  if (mind.moodByDay.length > 0) {
    trends.push({
      key: 'mood',
      label: 'Mood',
      unit: 'valence',
      points: mind.moodByDay.map((d) => ({ date: d.date, value: d.mean })),
    })
  }
  const mindful = dailyValues('mindful_minutes', SUM, from, date)
  if (mindful.size > 0) {
    trends.push({
      key: 'mindful_minutes',
      label: 'Mindful minutes',
      metric: 'mindful_minutes',
      unit: ENTRY.get('mindful_minutes')?.unit ?? 'min',
      points: trendFromDaily(mindful, null),
    })
  }
  return {
    date,
    days,
    readiness: readiness(date),
    training,
    mind,
    nutrition,
    nutritionCoverage: {
      daysWithMeals: foodDays.filter((d) => d.meals > 0).length,
      items: foodDays.reduce((n, d) => n + d.items, 0),
      itemsWithMicros: foodDays.reduce((n, d) => n + d.itemsWithMicros, 0),
    },
    dosesDue: dayDoses(date),
    trends,
    insights: dashboardInsights(from, date, sleepScores, hrv, mood),
  }
}

function healthToday(date: string): HealthDay {
  if (!isDay(date)) throw invalid('A day is a date.')
  const night = nights.find((n) => n.date === date)
  const glucose = glucoseReport(date, date)
  const soon = addDays(date, 30)
  const staleMs = settings.staleHours * HOUR
  return {
    date,
    activity: activityDay(date),
    goals: settings.goals,
    ...(night ? { sleep: nightRecord(night) } : {}),
    latest: latestOf(
      [
        'resting_heart_rate',
        'heart_rate_variability',
        'blood_pressure_systolic',
        'blood_pressure_diastolic',
        'weight',
        'oxygen_saturation',
        'respiratory_rate',
        'vo2_max',
      ],
      date,
    ),
    dosesDue: dayDoses(date),
    nutrition: nutritionDays(date, date)[0] as NutritionDay,
    workouts: workouts.filter((w) => dayOf(Date.parse(w.start)) === date),
    ...(glucose.readings > 0 ? { glucose } : {}),
    alerts: ruleAlerts(date, date),
    labsDue: conditions
      .filter((c) => c.status === 'active')
      .flatMap((c) => c.plan.labs.map((l) => labDue(l, date)))
      .filter((d) => d.due && d.due <= soon),
    staleSources: sources.filter((s) => {
      const at = heardAt(s)
      const heard = at ? Date.parse(at) : 0
      return sendsOnItsOwn(s) && !s.paused && staleMs > 0 && Date.now() - heard > staleMs
    }),
  }
}

// ── labs ─────────────────────────────────────────────────────────────────

function labTrends(): LabTrend[] {
  const groups = new Map<string, LabResult[]>()
  for (const l of labs) {
    const key = labKey(l)
    const list = groups.get(key)
    if (list) list.push(l)
    else groups.set(key, [l])
  }
  return [...groups.entries()]
    .map(([key, list]): LabTrend => {
      const results = [...list].sort((a, b) => a.collected.localeCompare(b.collected))
      const latest = results.at(-1) as LabResult
      return { key, name: latest.name, unit: latest.unit, results }
    })
    .sort((a, b) => a.name.localeCompare(b.name))
}

// ── saving ───────────────────────────────────────────────────────────────

function upsert<T extends { id: string }>(list: T[], record: T): T {
  const at = list.findIndex((r) => r.id === record.id)
  if (at >= 0) list[at] = record
  else list.push(record)
  return record
}

function remove<T extends { id: string }>(list: T[], id: string, what: string): T {
  const at = list.findIndex((r) => r.id === id)
  if (at < 0) throw notFound(what)
  return list.splice(at, 1)[0] as T
}

function needId(record: { id?: unknown } | undefined, what: string): void {
  if (!record || typeof record.id !== 'string' || !record.id)
    throw invalid(`A ${what} needs an id.`)
}

/** The terms of `before` once saved as `next` today, as the vault writes them. */
function termsAfter(before: Medication, next: Medication): Medication['terms'] {
  const same =
    before.status === next.status &&
    JSON.stringify(before.schedule) === JSON.stringify(next.schedule)
  if (same) return before.terms
  const held = before.terms?.length
    ? before.terms
    : [
        {
          from: before.started ?? isoDate(new Date(before.createdAt)),
          status: before.status,
          schedule: before.schedule,
        },
      ]
  const past = held.filter((t) => t.from < TODAY)
  // The first term stands for every day before it.
  const first = held[0]
  if (past.length === 0 && first) past.push({ ...first, from: addDays(TODAY, -1) })
  return [...past, { from: TODAY, status: next.status, schedule: next.schedule }]
}

function saveMedication(input: Medication): Medication {
  needId(input, 'medication')
  const med = wire(input)
  med.name = med.name.trim()
  if (!med.name) throw invalid('A medication needs a name.')
  const before = medications.find((m) => m.id === med.id)
  const now = new Date().toISOString()
  // A new dose or strength is a change worth remembering: what a recheck is
  // counted from.
  const last = med.history.at(-1)
  if (before && (before.dose !== med.dose || before.strength !== med.strength)) {
    if (!last || last.dose !== med.dose || last.strength !== med.strength) {
      med.history = [
        ...med.history,
        { on: TODAY, dose: med.dose, strength: med.strength, note: '' },
      ]
    }
  } else if (!before && med.history.length === 0) {
    med.history = [
      { on: med.started ?? TODAY, dose: med.dose, strength: med.strength, note: 'Started' },
    ]
  }
  // Steps still to come, soonest first; a step whose day has come is applied
  // by the vault's daily pass, so only the ones ahead are kept.
  med.doseSteps = [...(med.doseSteps ?? [])]
    .filter((step) => step.on > TODAY)
    .sort((a, b) => a.on.localeCompare(b.on))
  med.terms = before ? termsAfter(before, med) : []
  med.updatedAt = now
  if (!before) med.createdAt = now
  return upsert(medications, med)
}

function logDose(input: Dose): Dose {
  needId(input, 'dose')
  const dose = wire(input)
  const med = medications.find((m) => m.id === dose.medicationId)
  if (!med) throw notFound('medication')
  if (!Number.isFinite(Date.parse(dose.at))) throw invalid('A dose needs a time.')
  if (dose.status === 'missed')
    throw invalid('A missed dose is written by the reminders, not by hand.')
  const fresh = !doses.some((d) => d.id === dose.id)
  const now = new Date().toISOString()
  dose.offsetMin ??= -new Date(dose.scheduledAt ?? dose.at).getTimezoneOffset()
  dose.updatedAt = now
  if (fresh) dose.createdAt = now
  upsert(doses, dose)
  // A new taken dose comes off the supply.
  if (fresh && dose.status === 'taken' && med.supply) {
    med.supply.remaining = Math.max(0, med.supply.remaining - (dose.amount ?? med.dose))
  }
  return dose
}

function applyTemplate(key: TemplateKey, choice: TemplateChoice): Condition {
  const info = template(key)
  const now = new Date().toISOString()
  const condition: Condition = {
    id: nextId('cond'),
    name: info.name,
    template: key,
    status: 'active',
    diagnosed: choice.diagnosed ?? null,
    codes: wire(info.codes),
    plan: wire(choice.plan ?? info.plan),
    notes: '',
    createdAt: now,
    updatedAt: now,
  }
  conditions.push(condition)
  return condition
}

function extract(id: string, text: string | null): HealthDocument {
  const doc = documents.find((d) => d.id === id)
  if (!doc) throw notFound('document')
  if (doc.files.length === 0) throw invalid('That document has no files to read.')
  if (text) doc.text = text.slice(0, 120_000)
  const date = doc.date ?? TODAY
  doc.extraction = 'proposed'
  doc.extractionError = ''
  const found = (
    name: string,
    c: string,
    v: number,
    unit: string,
    lo: number | null,
    hi: number | null,
  ) =>
    lab(nextId('lab-x'), c, name, v, unit, lo, hi, daysApart(date, TODAY), {
      origin: 'extracted',
      documentId: doc.id,
    })
  doc.pendingLabs = [
    found('Sodium', '2951-2', 139, 'mmol/L', 135, 145),
    found('Potassium', '2823-3', 4.4, 'mmol/L', 3.5, 5.1),
    found('Creatinine', '2160-0', 0.9, 'mg/dL', 0.6, 1.3),
  ]
  // One the model was unsure of: its doubt rides in the result's note until
  // the person saves the result, as the real reading does it.
  doc.pendingLabs = doc.pendingLabs.map((l) =>
    l.name === 'Potassium' ? { ...l, note: 'a digit is hard to read' } : l,
  )
  doc.updatedAt = new Date().toISOString()
  return doc
}

function acceptLabs(id: string, input: LabResult[]): LabResult[] {
  const doc = documents.find((d) => d.id === id)
  if (!doc) throw notFound('document')
  const saved: LabResult[] = []
  const now = new Date().toISOString()
  for (const lab of wire(input)) {
    if (!lab.name.trim()) throw invalid('A result needs a name.')
    const made: LabResult = {
      ...lab,
      id: lab.id || nextId('lab'),
      documentId: id,
      origin: 'extracted',
      createdAt: now,
      updatedAt: now,
    }
    upsert(labs, made)
    saved.push(made)
  }
  const accepted = new Set(saved.map((l) => l.id))
  doc.pendingLabs = doc.pendingLabs.filter((l) => !accepted.has(l.id))
  if (doc.pendingLabs.length === 0) doc.extraction = 'done'
  doc.updatedAt = now
  return saved
}

// ── foods ────────────────────────────────────────────────────────────────

/** What a lookup service would find: a few USDA foods and two barcodes. */
const LOOKUP: {
  name: string
  per100g: Nutrients
  fdcId: number
  serving: string
  grams: number
}[] = [
  {
    name: 'Hummus, commercial',
    per100g: nutrients(166, 7.9, 14.3, 9.6, {
      fiberG: 6,
      extra: {
        calcium_mg: 38,
        iron_mg: 2.4,
        magnesium_mg: 71,
        phosphorus_mg: 110,
        potassium_mg: 228,
        zinc_mg: 1.8,
        copper_mg: 0.4,
        selenium_ug: 2.6,
        vitamin_e_mg: 0.6,
        thiamin_mg: 0.18,
        riboflavin_mg: 0.06,
        niacin_mg: 0.58,
        vitamin_b6_mg: 0.2,
        folate_ug: 83,
        choline_mg: 30,
        vitamin_k_ug: 49,
      },
    }),
    fdcId: 174,
    serving: '2 tbsp',
    grams: 30,
  },
  {
    name: 'Salmon, Atlantic, cooked',
    per100g: nutrients(206, 22, 0, 12.4, {
      extra: {
        calcium_mg: 12,
        iron_mg: 0.3,
        magnesium_mg: 30,
        phosphorus_mg: 240,
        potassium_mg: 380,
        zinc_mg: 0.4,
        selenium_ug: 40,
        vitamin_a_ug: 12,
        vitamin_d_ug: 13,
        riboflavin_mg: 0.14,
        niacin_mg: 8.6,
        vitamin_b6_mg: 0.65,
        vitamin_b12_ug: 3.2,
        folate_ug: 25,
        choline_mg: 80,
        cholesterol_mg: 55,
      },
    }),
    fdcId: 175,
    serving: '1 fillet',
    grams: 154,
  },
  {
    name: 'Quinoa, cooked',
    per100g: nutrients(120, 4.4, 21.3, 1.9, {
      fiberG: 2.8,
      extra: {
        calcium_mg: 17,
        iron_mg: 1.5,
        magnesium_mg: 64,
        phosphorus_mg: 152,
        potassium_mg: 172,
        zinc_mg: 1.1,
        copper_mg: 0.19,
        selenium_ug: 2.8,
        vitamin_e_mg: 0.63,
        thiamin_mg: 0.1,
        riboflavin_mg: 0.11,
        niacin_mg: 0.46,
        vitamin_b6_mg: 0.12,
        folate_ug: 42,
        choline_mg: 23,
      },
    }),
    fdcId: 176,
    serving: '1 cup',
    grams: 185,
  },
  {
    name: 'Avocado',
    per100g: nutrients(160, 2, 8.5, 14.7, {
      fiberG: 6.7,
      extra: {
        calcium_mg: 12,
        iron_mg: 0.55,
        magnesium_mg: 29,
        phosphorus_mg: 52,
        potassium_mg: 485,
        zinc_mg: 0.64,
        copper_mg: 0.19,
        selenium_ug: 0.4,
        vitamin_a_ug: 7,
        vitamin_e_mg: 2,
        vitamin_c_mg: 10,
        thiamin_mg: 0.07,
        riboflavin_mg: 0.13,
        niacin_mg: 1.74,
        vitamin_b6_mg: 0.26,
        folate_ug: 81,
        choline_mg: 14,
        vitamin_k_ug: 21,
      },
    }),
    fdcId: 177,
    serving: '1 avocado',
    grams: 201,
  },
  {
    name: 'Sweet potato, baked',
    per100g: nutrients(90, 2, 20.7, 0.2, {
      fiberG: 3.3,
      extra: {
        calcium_mg: 30,
        iron_mg: 0.7,
        magnesium_mg: 25,
        phosphorus_mg: 47,
        potassium_mg: 337,
        zinc_mg: 0.3,
        copper_mg: 0.15,
        selenium_ug: 0.8,
        vitamin_a_ug: 787,
        vitamin_e_mg: 0.71,
        vitamin_c_mg: 2.4,
        thiamin_mg: 0.08,
        riboflavin_mg: 0.06,
        niacin_mg: 0.56,
        vitamin_b6_mg: 0.21,
        folate_ug: 6,
        choline_mg: 13,
      },
    }),
    fdcId: 178,
    serving: '1 medium',
    grams: 114,
  },
  {
    name: 'Oatmeal, cooked',
    per100g: {
      ...nutrients(71, 2.5, 12, 1.5, { fiberG: 1.7 }),
      extra: { ...FOOD_MICROS['f-oats'] },
    },
    fdcId: 173904,
    serving: '1 cup',
    grams: 234,
  },
  {
    name: 'Dal, cooked lentils',
    per100g: {
      ...nutrients(116, 9, 20.1, 0.4, { fiberG: 7.9 }),
      extra: { ...FOOD_MICROS['f-dal'] },
    },
    fdcId: 172423,
    serving: '1 cup',
    grams: 198,
  },
]

function lookupFood(over: {
  name: string
  per100g: Nutrients
  source: Food['source']
  serving: string
  grams: number
  brand?: string
  barcode?: string
}): Food {
  const now = new Date().toISOString()
  return {
    id: nextId('food'),
    name: over.name,
    brand: over.brand ?? '',
    barcode: over.barcode ?? '',
    source: over.source,
    per100g: over.per100g,
    servings: [{ name: over.serving, grams: over.grams }],
    favorite: false,
    lastUsed: null,
    useCount: 0,
    createdAt: now,
    updatedAt: now,
  }
}

function listFoods(query: string): Food[] {
  const q = query.trim().toLowerCase()
  return foods
    .filter((f) => !q || `${f.name} ${f.brand} ${f.barcode}`.toLowerCase().includes(q))
    .sort(
      (a, b) =>
        Number(b.favorite) - Number(a.favorite) ||
        b.useCount - a.useCount ||
        a.name.localeCompare(b.name),
    )
}

const DV_KEYS = ['label', 'manUnder51', 'man51Plus', 'womanUnder51', 'woman51Plus'] as const

function micro(
  key: string,
  label: string,
  unit: string,
  group: MicroInfo['group'],
  kind: MicroInfo['kind'],
  columns: [number, number, number, number, number] | null,
  upper?: MicroInfo['upper'],
): MicroInfo {
  const daily: Record<string, number> = {}
  if (columns) DV_KEYS.forEach((name, i) => (daily[name] = columns[i] as number))
  return { key, label, unit, group, kind, daily, ...(upper ? { upper } : {}) }
}

/** The vitamins, minerals and other nutrients: the app's own catalogue,
 *  copied here so the mock draws the same rows as the vault. */
const NUTRIENT_CATALOG: MicroInfo[] = [
  micro('vitamin_a_ug', 'Vitamin A', 'µg', 'vitamin', 'aim', [900, 900, 900, 700, 700]),
  micro('vitamin_c_mg', 'Vitamin C', 'mg', 'vitamin', 'aim', [90, 90, 90, 75, 75], {
    under51: 2000,
    from51: 2000,
    scope: 'total',
  }),
  micro('vitamin_d_ug', 'Vitamin D', 'µg', 'vitamin', 'aim', [20, 15, 15, 15, 15], {
    under51: 100,
    from51: 100,
    scope: 'total',
  }),
  micro('vitamin_e_mg', 'Vitamin E', 'mg', 'vitamin', 'aim', [15, 15, 15, 15, 15], {
    under51: 1000,
    from51: 1000,
    scope: 'supplementsOnly',
  }),
  micro('vitamin_k_ug', 'Vitamin K', 'µg', 'vitamin', 'aim', [120, 120, 120, 90, 90]),
  micro('thiamin_mg', 'Thiamin (B1)', 'mg', 'vitamin', 'aim', [1.2, 1.2, 1.2, 1.1, 1.1]),
  micro('riboflavin_mg', 'Riboflavin (B2)', 'mg', 'vitamin', 'aim', [1.3, 1.3, 1.3, 1.1, 1.1]),
  micro('niacin_mg', 'Niacin (B3)', 'mg', 'vitamin', 'aim', [16, 16, 16, 14, 14], {
    under51: 35,
    from51: 35,
    scope: 'supplementsOnly',
  }),
  micro('vitamin_b6_mg', 'Vitamin B6', 'mg', 'vitamin', 'aim', [1.7, 1.3, 1.7, 1.3, 1.5], {
    under51: 100,
    from51: 100,
    scope: 'total',
  }),
  micro('folate_ug', 'Folate', 'µg', 'vitamin', 'aim', [400, 400, 400, 400, 400], {
    under51: 1000,
    from51: 1000,
    scope: 'supplementsOnly',
  }),
  micro('vitamin_b12_ug', 'Vitamin B12', 'µg', 'vitamin', 'aim', [2.4, 2.4, 2.4, 2.4, 2.4]),
  micro('choline_mg', 'Choline', 'mg', 'vitamin', 'aim', [550, 550, 550, 425, 425], {
    under51: 3500,
    from51: 3500,
    scope: 'total',
  }),
  micro('calcium_mg', 'Calcium', 'mg', 'mineral', 'aim', [1300, 1000, 1000, 1000, 1200], {
    under51: 2500,
    from51: 2000,
    scope: 'total',
  }),
  micro('iron_mg', 'Iron', 'mg', 'mineral', 'aim', [18, 8, 8, 18, 8], {
    under51: 45,
    from51: 45,
    scope: 'total',
  }),
  micro('magnesium_mg', 'Magnesium', 'mg', 'mineral', 'aim', [420, 420, 420, 320, 320], {
    under51: 350,
    from51: 350,
    scope: 'supplementsOnly',
  }),
  micro('phosphorus_mg', 'Phosphorus', 'mg', 'mineral', 'aim', [1250, 700, 700, 700, 700], {
    under51: 4000,
    from51: 4000,
    scope: 'total',
  }),
  micro('potassium_mg', 'Potassium', 'mg', 'mineral', 'aim', [4700, 3400, 3400, 2600, 2600]),
  micro('zinc_mg', 'Zinc', 'mg', 'mineral', 'aim', [11, 11, 11, 8, 8], {
    under51: 40,
    from51: 40,
    scope: 'total',
  }),
  micro('copper_mg', 'Copper', 'mg', 'mineral', 'aim', [0.9, 0.9, 0.9, 0.9, 0.9], {
    under51: 10,
    from51: 10,
    scope: 'total',
  }),
  micro('selenium_ug', 'Selenium', 'µg', 'mineral', 'aim', [55, 55, 55, 55, 55], {
    under51: 400,
    from51: 400,
    scope: 'total',
  }),
  micro('cholesterol_mg', 'Cholesterol', 'mg', 'other', 'limit', [300, 300, 300, 300, 300]),
  micro('caffeine_mg', 'Caffeine', 'mg', 'other', 'info', null),
  micro('alcohol_g', 'Alcohol', 'g', 'other', 'info', null),
]

function searchFoodReferences(query: string, limit?: number): FoodMatch[] {
  const q = query.trim().toLowerCase()
  const most = Math.max(1, Math.min(limit ?? 8, 20))
  return LOOKUP.filter((f) => !q || f.name.toLowerCase().includes(q))
    .slice(0, most)
    .map((f, i) => ({
      food: { fdcId: f.fdcId, name: f.name, per100g: f.per100g },
      score: 1 - i * 0.01,
      cover: 1,
    }))
}

function readSupplementLabel(photo: string): SupplementLabel {
  if (!mockCatalogFile(photo)) throw notFound('photo')
  return {
    name: 'Daily Multivitamin',
    brand: 'Acme',
    serving: '1 tablet',
    contents: {
      ...nutrients(0, 0, 0, 0),
      extra: { vitamin_c_mg: 90, vitamin_d_ug: 25, iron_mg: 18 },
    },
    other: [
      { name: 'Ferrous sulfate', amount: 325, unit: 'mg' },
      { name: 'Probiotic blend', amount: 10, unit: 'mg' },
    ],
  }
}

function searchFoods(query: string): FoodHit[] {
  const q = query.trim().toLowerCase()
  if (!q) return []
  const mine = listFoods(q).map((food): FoodHit => ({ food, origin: 'mine' }))
  const elsewhere = LOOKUP.filter((f) => f.name.toLowerCase().includes(q)).map((f): FoodHit => ({
    food: lookupFood({
      name: f.name,
      per100g: f.per100g,
      source: { type: 'usda', fdcId: f.fdcId },
      serving: f.serving,
      grams: f.grams,
    }),
    origin: 'usda',
  }))
  return [...mine, ...elsewhere]
}

function lookupBarcode(code: string): FoodHit | null {
  const codes: Record<
    string,
    { name: string; brand: string; per100g: Nutrients; serving: string; grams: number }
  > = {
    '5449000000996': {
      name: 'Cola',
      brand: 'Coca-Cola',
      per100g: nutrients(42, 0, 10.6, 0, { sugarG: 10.6 }),
      serving: '1 can',
      grams: 330,
    },
    '8901058000290': {
      name: 'Instant noodles',
      brand: 'Maggi',
      per100g: nutrients(436, 9.1, 60.2, 17.1, { sodiumMg: 1190 }),
      serving: '1 pack',
      grams: 70,
    },
  }
  const found = codes[code.trim()]
  if (!found) return null
  return {
    food: lookupFood({
      name: found.name,
      brand: found.brand,
      barcode: code.trim(),
      per100g: found.per100g,
      source: { type: 'openFoodFacts', code: code.trim() },
      serving: found.serving,
      grams: found.grams,
    }),
    origin: 'openFoodFacts',
  }
}

const SIZE_GROUPS: SizeGroup[] = [
  'chest',
  'back',
  'shoulders',
  'arms',
  'forearms',
  'waist',
  'glutes',
  'thighs',
  'calves',
]

function listBodyCheckins(fromArg: string | null, toArg: string | null): BodyCheckin[] {
  const from = fromArg ? Date.parse(fromArg) : null
  const to = toArg ? Date.parse(toArg) : null
  if (
    (from !== null && !Number.isFinite(from)) ||
    (to !== null && !Number.isFinite(to)) ||
    (from !== null && to !== null && to < from)
  ) {
    throw invalid('A range is two instants.')
  }
  return bodyCheckins
    .filter((c) => {
      const at = Date.parse(c.at)
      return (from === null || at >= from) && (to === null || at < to)
    })
    .sort((a, b) => Date.parse(a.at) - Date.parse(b.at))
}

/** A food as Jatayu guesses it: counted in `unit`, and weighed. */
function guessed(
  name: string,
  [amount, unit, grams]: [number, string, number],
  per100g: Nutrients,
  doubt?: string,
): MealItem {
  return {
    foodId: null,
    name,
    amount,
    unit,
    grams,
    nutrients: scaleNutrients(per100g, grams),
    estimated: true,
    ...(doubt ? { doubt } : {}),
  }
}

/**
 * A model standing in: a pizza it is unsure of, whatever else is said as one
 * food, and a plate for a photo. "laptop" is a picture with no food in it,
 * "fail" is a provider that can't be reached, and "unseen" beside a photo is a
 * setup where nothing chosen can see, so that each can be looked at.
 */
function estimateMeal(
  words: string,
  photo: string | null,
  change: string,
  items: MealItem[],
): MealEstimate {
  // The picture was added through Files first.
  if (photo && !mockCatalogFile(photo)) throw notFound('photo')
  const by = 'anthropic/claude-haiku-5.5'
  if (/\bfail\b/i.test(words))
    throw new VaultError(
      'network',
      'Couldn’t reach OpenRouter. Check your connection and try again.',
    )
  if (/\blaptop\b/i.test(words)) return { name: '', saw: 'a laptop on a desk', by, items: [] }
  const count = (text: string, or: number) => {
    const n = /\b(\d+(?:\.\d+)?|one|two|three|four|half)\b/i.exec(text)?.[1]?.toLowerCase()
    const named: Record<string, number> = { half: 0.5, one: 1, two: 2, three: 3, four: 4 }
    return n ? (named[n] ?? Number(n)) : or
  }
  const slices = (n: number): [number, string, number] => [n, 'slice', n * 125]
  const TOPPED = {
    chicken: ['Tandoori chicken pizza', nutrients(248, 12.4, 28.1, 9.4)],
    paneer: ['Tandoori paneer pizza', nutrients(262, 11, 28.4, 11.4)],
    vegetable: ['Tandoori vegetable pizza', nutrients(221, 8.6, 29.6, 7.4)],
  } as const
  const topped = (kind: keyof typeof TOPPED, n: number, doubt?: string) =>
    guessed(TOPPED[kind][0], slices(n), TOPPED[kind][1], doubt)

  if (change) {
    const kind = (['paneer', 'vegetable', 'chicken'] as const).find((k) =>
      change.toLowerCase().includes(k),
    )
    const found = items.map((item) => {
      if (!/pizza/i.test(item.name)) return { item, choices: [] }
      const was = (Object.keys(TOPPED) as (keyof typeof TOPPED)[]).find(
        (k) => TOPPED[k][0] === item.name,
      )
      return { item: topped(kind ?? was ?? 'chicken', count(change, item.amount)), choices: [] }
    })
    return { name: found[0]?.item.name ?? '', saw: '', by, items: found }
  }
  if (/pizza/i.test(words)) {
    const n = count(words, 2)
    const drink = /coke|cola/i.test(words)
      ? [{ item: guessed('Cola', [1, 'can', 355], nutrients(42, 0, 10.6, 0)), choices: [] }]
      : []
    return {
      name: 'Tandoori pizza',
      saw: '',
      by,
      items: [
        {
          item: topped('chicken', n, 'The topping isn’t said'),
          choices: [topped('paneer', n), topped('vegetable', n)],
        },
        ...drink,
      ],
    }
  }
  if (words.trim()) {
    const name = words.trim().replace(/^./, (c) => c.toUpperCase())
    return {
      name,
      saw: '',
      by,
      items: [{ item: guessed(name, [1, 'serving', 240], nutrients(160, 7, 19, 6)), choices: [] }],
    }
  }
  const rice = nutrients(130, 2.7, 28.2, 0.3)
  return {
    name: 'Chicken, rice and salad',
    saw: '',
    by,
    items: [
      {
        item: guessed('Grilled chicken', [150, 'g', 150], nutrients(165, 31, 0, 3.6)),
        choices: [],
      },
      {
        item: guessed('White rice', [1, 'bowl', 180], rice, '150-250 g; the bowl is deep'),
        choices: [guessed('Cauliflower rice', [1, 'bowl', 180], nutrients(25, 1.9, 5, 0.3))],
      },
      { item: guessed('Green salad', [1, 'bowl', 80], nutrients(20, 1.4, 3.6, 0.2)), choices: [] },
    ],
  }
}

function estimateBodyCheckin(photos: CheckinPhoto[]): BodyEstimate {
  if (!Array.isArray(photos) || photos.length === 0) throw invalid('Choose at least one photo.')
  if (photos.length > 3) throw invalid('At most three photos can be read at once.')
  for (const photo of photos) {
    if (!photo || !mockCatalogFile(photo.file)) throw notFound('photo')
  }
  const prior = [...bodyCheckins]
    .filter((c) => (c.photos?.length ?? 0) > 0 && Date.parse(c.at) <= Date.now())
    .sort((a, b) => Date.parse(b.at) - Date.parse(a.at))[0]
  const sizes: Partial<Record<SizeGroup, number>> = {}
  for (const group of SIZE_GROUPS) {
    const before = prior?.sizes?.[group] ?? 0
    const bump = group === 'arms' || group === 'shoulders' ? 0.07 : group === 'waist' ? -0.02 : 0
    sizes[group] = round(clamp(before + (prior ? bump : 0), -1, 1), 2)
  }
  const bodyFatPct = prior?.bodyFatPct != null ? round(Math.max(2, prior.bodyFatPct - 0.5), 1) : 20
  return {
    bodyFatPct,
    bodyFatFrom: { type: 'model', name: 'Sample model' },
    sizes,
    summary: prior
      ? 'Arms and shoulders look a little fuller than last time, and the waist a touch leaner.'
      : 'This sets a starting point to track from.',
    problems: [],
    comparedWith: prior?.id ?? null,
  }
}

function saveBodyCheckin(input: BodyCheckin): BodyCheckin {
  needId(input, 'check-in')
  const checkin = wire(input)
  if (!Number.isFinite(Date.parse(checkin.at))) throw invalid('A check-in needs a time.')
  if (!['photos', 'hand'].includes(checkin.source))
    throw invalid('A check-in was from photos or by hand.')
  const photos = (checkin.photos ?? []).slice(0, 6)
  const files = new Set<string>()
  for (const photo of photos) {
    if (files.has(photo.file)) throw invalid("A check-in's photos must be different files.")
    files.add(photo.file)
  }
  checkin.photos = photos
  const sizes: Partial<Record<SizeGroup, number>> = {}
  for (const group of SIZE_GROUPS) {
    const value = checkin.sizes?.[group]
    if (value !== undefined && Number.isFinite(value)) sizes[group] = clamp(value, -1, 1)
  }
  checkin.sizes = sizes
  if (checkin.bodyFatPct != null) {
    if (!Number.isFinite(checkin.bodyFatPct)) checkin.bodyFatPct = null
    else checkin.bodyFatPct = clamp(checkin.bodyFatPct, 2, 70)
  }
  checkin.summary = (checkin.summary ?? '').trim()
  checkin.note = (checkin.note ?? '').trim()
  const before = bodyCheckins.find((c) => c.id === checkin.id)
  // Where the number came from stays with it while it is unchanged.
  if (checkin.bodyFatPct == null) checkin.bodyFatFrom = null
  else if (!checkin.bodyFatFrom && before?.bodyFatPct === checkin.bodyFatPct)
    checkin.bodyFatFrom = before.bodyFatFrom
  const now = new Date().toISOString()
  if (before) {
    const kept = new Set(photos.map((p) => p.file))
    const dropped = (before.photos ?? []).map((p) => p.file).filter((f) => !kept.has(f))
    if (dropped.length > 0) {
      mockFilesReleased(dropped, { kind: 'bodyCheckin', id: checkin.id })
    }
    checkin.createdAt = before.createdAt
  } else {
    checkin.createdAt = checkin.createdAt || now
  }
  checkin.updatedAt = now
  for (const photo of photos) {
    mockFileUsed(photo.file, {
      owner: { kind: 'bodyCheckin', id: checkin.id },
      title: checkin.summary || 'Body check-in',
      when: checkin.at,
    })
  }
  upsert(bodyCheckins, checkin)
  bodyCheckins.sort((a, b) => Date.parse(a.at) - Date.parse(b.at))
  return checkin
}

function saveMeal(input: Meal): Meal {
  needId(input, 'meal')
  const meal = wire(input)
  if (!Number.isFinite(Date.parse(meal.at))) throw invalid('A meal needs a time.')
  const before = meals.find((m) => m.id === meal.id)
  const fresh = !before
  const now = new Date().toISOString()
  meal.updatedAt = now
  // A photo the saved meal no longer has goes to the Files trash; one it has
  // is used by it.
  if (before?.photo && before.photo !== meal.photo) {
    mockFilesReleased([before.photo], { kind: 'meal', id: meal.id })
  }
  if (meal.photo) {
    mockFileUsed(meal.photo, {
      owner: { kind: 'meal', id: meal.id },
      title: meal.name,
      when: meal.at,
    })
  }
  if (fresh) {
    meal.createdAt = now
    // What was eaten shows on the foods eaten.
    for (const item of meal.items) {
      const f = foods.find((x) => x.id === item.foodId)
      if (!f) continue
      f.useCount += 1
      f.lastUsed = meal.at
    }
  }
  upsert(meals, meal)
  meals.sort((a, b) => Date.parse(a.at) - Date.parse(b.at))
  return meal
}

function saveFood(input: Food): Food {
  needId(input, 'food')
  const f = wire(input)
  f.name = f.name.trim()
  if (!f.name) throw invalid('A food needs a name.')
  const now = new Date().toISOString()
  f.updatedAt = now
  if (!foods.some((x) => x.id === f.id)) f.createdAt = now
  return upsert(foods, f)
}

// ── the visit brief ──────────────────────────────────────────────────────

function visitBrief(conditionId: string | null, since: string): VisitBrief {
  if (!isDay(since)) throw invalid('A brief starts on a date.')
  const picked = conditions.filter((c) => !conditionId || c.id === conditionId)
  if (conditionId && picked.length === 0) throw notFound('condition')
  const lines: string[] = [`# Visit summary since ${since}`, '']
  for (const c of picked) {
    const report = conditionReport(c.id, TODAY)
    lines.push(`## ${c.name}`, '')
    for (const t of report.targets) {
      lines.push(
        `- ${t.target.label}: ${t.state === 'met' ? 'met' : t.state === 'notMet' ? 'not met' : 'no data'}`,
      )
    }
    for (const d of report.labsDue) {
      if (d.overdue || (d.due && d.due <= addDays(TODAY, 30)))
        lines.push(`- ${d.schedule.name} is due (${d.reason})`)
    }
    lines.push(
      `- Doses taken ${report.adherence.taken} of ${report.adherence.due} in the last 30 days`,
      '',
    )
  }
  const recent = labs
    .filter((l) => l.collected >= since)
    .sort((a, b) => a.collected.localeCompare(b.collected))
  if (recent.length > 0) {
    lines.push('## Results since then', '')
    for (const l of recent) lines.push(`- ${l.name}: ${l.value ?? l.text} ${l.unit}`.trim())
    lines.push('')
  }
  lines.push('## Medications', '')
  for (const m of medications.filter((x) => x.status === 'active'))
    lines.push(`- ${m.name} ${m.strength}`.trim())
  if (allergies.length > 0) {
    lines.push('', '## Allergies', '')
    for (const a of allergies) lines.push(`- ${a.substance}: ${a.reaction}`.trim())
  }
  return { markdown: lines.join('\n'), since, ...(conditionId ? { conditionId } : {}) }
}

// ── importing an Apple export ────────────────────────────────────────────

/** How long a pretend import "runs" before it is done. */
const IMPORT_MS = 800

function importStatus(): ImportStatus {
  if (!imported) {
    return (
      importDone ?? {
        state: 'idle',
        fileName: '',
        read: 0,
        total: 0,
        report: emptyReport(),
        error: '',
      }
    )
  }
  const elapsed = Date.now() - imported.startedAt
  if (imported.cancelled) {
    const status: ImportStatus = {
      state: 'cancelled',
      fileName: imported.fileName,
      read: Math.round(imported.total * clamp(elapsed / IMPORT_MS, 0, 1)),
      total: imported.total,
      report: emptyReport(),
      error: '',
      startedAt: iso(imported.startedAt),
      finishedAt: iso(Date.now()),
    }
    // However it ended: an upload made only to be imported is done with.
    if (imported.trashAfter) mockFilesReleased([imported.trashAfter])
    importDone = status
    imported = null
    return status
  }
  if (elapsed < IMPORT_MS) {
    return {
      state: 'running',
      fileName: imported.fileName,
      read: Math.round((imported.total * elapsed) / IMPORT_MS),
      total: imported.total,
      report: emptyReport(),
      error: '',
      startedAt: iso(imported.startedAt),
    }
  }
  const status: ImportStatus = {
    state: 'done',
    fileName: imported.fileName,
    read: imported.total,
    total: imported.total,
    report: {
      samplesAdded: 12_480,
      samplesDuplicate: 903_212,
      samplesRejected: 3,
      workoutsAdded: 4,
      workoutsUpdated: 0,
      dosesAdded: 0,
      dosesUnmatched: 0,
      documentsAdded: 0,
      skipped: { HKQuantityTypeIdentifierAppleWalkingSteadiness: 211 },
    },
    error: '',
    startedAt: iso(imported.startedAt),
    finishedAt: iso(imported.startedAt + IMPORT_MS),
  }
  const apple = sources.find((s) => s.connector === 'appleExport')
  if (apple) {
    apple.status.lastReceivedAt = status.finishedAt ?? null
    apple.status.samplesTotal += status.report.samplesAdded
  }
  // Read: an upload made only to be imported is done with.
  if (imported.trashAfter) mockFilesReleased([imported.trashAfter])
  importDone = status
  imported = null
  return status
}

function emptyReport() {
  return {
    samplesAdded: 0,
    samplesDuplicate: 0,
    samplesRejected: 0,
    workoutsAdded: 0,
    workoutsUpdated: 0,
    dosesAdded: 0,
    dosesUnmatched: 0,
    documentsAdded: 0,
    skipped: {},
  }
}

function startImport(fileName: string, trashAfter?: string): ImportStatus {
  if (imported) throw invalid('An import is already running.')
  imported = {
    startedAt: Date.now(),
    fileName,
    total: 482_000_000,
    cancelled: false,
    ...(trashAfter ? { trashAfter } : {}),
  }
  importDone = null
  return importStatus()
}

// ── the dispatcher ───────────────────────────────────────────────────────

/** What `health_connectors` answers: the service's five native connectors and
 *  the two that ship with it, in its words (`connectors/mod.rs`,
 *  `connectors/libre/mod.rs`, `connectors/libreview.rs`). */
const CONNECTOR_INFOS: ConnectorInfo[] = [
  ...(
    [
      ['appleExport', 'Apple Health export', 'Apple Health export', 'archive'],
      [
        'healthAutoExport',
        'Health Auto Export',
        'Retired — use the Jatayu iPhone app; delete this source and its automations',
        'globe',
      ],
      ['manual', 'Typed in here', 'Typed in here', 'pencil'],
      ['appleHealth', 'Apple Health', 'Apple Health (this app on an iPhone)', 'smartphone'],
      ['healthConnect', 'Health Connect', 'Health Connect (this app on Android)', 'smartphone'],
    ] as const
  ).map(([id, name, describe, icon]): ConnectorInfo => ({
    id,
    name,
    describe,
    icon,
    way: 'native',
    everyMinutes: 0,
    hosts: [],
    writes: { readings: [] },
    quietWords: '',
    quietHint: '',
    signIn: null,
    import: null,
  })),
  {
    id: 'libre',
    name: 'FreeStyle Libre',
    describe: 'FreeStyle Libre, through LibreLinkUp',
    icon: 'heart-pulse',
    way: 'fetched',
    everyMinutes: 5,
    hosts: ['api.libreview.io'],
    writes: { readings: ['blood_glucose'] },
    quietWords: 'glucose',
    quietHint:
      'LibreLinkUp has had no new readings to give. The sensor may have ended, the phone may be away from it, or sharing to LibreLinkUp may have been turned off in the Libre app.',
    signIn: {
      lead: 'Sign in with the LibreLinkUp account that follows your sensor. Jatayu then fetches your glucose every five minutes.',
      stepsTitle: 'How to set up LibreLinkUp',
      steps: [
        'In the Libre app on your phone, open **Connected Apps**, then **LibreLinkUp**, then **Add connection**, and invite an email address. Your own email works. Menu names vary with the app’s version.',
        'Install **LibreLinkUp** once, sign in with that email, and accept the invitation and Abbott’s terms.',
        'Come back here and enter the same email and password.',
      ],
      fields: [
        { key: 'email', label: 'LibreLinkUp email', kind: 'email', maxLen: 200 },
        { key: 'password', label: 'LibreLinkUp password', kind: 'password', maxLen: 200 },
      ],
      choose: 'This account follows more than one person. Whose glucose is this?',
      note: 'LibreLinkUp is Abbott’s service for followers; Jatayu signs in the way the LibreLinkUp app does. If Abbott changes it, fetching stops and this page says so.',
    },
    import: null,
  },
  {
    id: 'libreView',
    name: 'LibreView export',
    describe: 'LibreView export',
    icon: 'archive',
    way: 'imported',
    everyMinutes: 0,
    hosts: [],
    writes: { readings: ['blood_glucose'] },
    quietWords: '',
    quietHint: '',
    signIn: null,
    import: {
      title: 'Import a LibreView export',
      lead: 'This brings in the glucose history that LibreLinkUp’s twelve hours don’t reach. Importing the same file twice is safe: a reading already here is skipped.',
      stepsTitle: 'How to download it',
      steps: [
        'Go to **libreview.com** and sign in.',
        'Open **Glucose History**.',
        'Choose **Download glucose data**, pick a date range, and save the file. It is a .csv.',
        'Press the button below and choose it.',
      ],
      accept: ['.csv'],
      button: 'Choose a LibreView .csv…',
      maxBytes: 64 * 1024 * 1024,
    },
  },
]

/** Every vault command this file answers; each wants the vault open. */
export const MOCK_HEALTH_COMMANDS: ReadonlySet<string> = new Set([
  'health_catalog',
  'nutrient_catalog',
  'search_food_references',
  'health_settings',
  'save_health_settings',
  'exercise_library',
  'training_summary',
  'exercise_history',
  'health_readiness',
  'health_composition',
  'workout_zones',
  'save_own_exercise',
  'delete_own_exercise',
  'save_training_routine',
  'delete_training_routine',
  'list_health_sources',
  'save_health_source',
  'delete_health_source',
  'connect_phone_health',
  'record_phone_health',
  'import_apple_health',
  'import_apple_health_file',
  'apple_import_status',
  'cancel_apple_import',
  'health_connectors',
  'connect_health_source',
  'sync_health_source',
  'import_health_file',
  'health_keys',
  'save_health_keys',
  'clear_health_keys',
  'health_today',
  'health_dashboard',
  'health_series',
  'health_samples',
  'health_latest',
  'add_health_reading',
  'delete_health_samples',
  'health_activity',
  'health_sleep',
  'health_glucose',
  'health_nutrition',
  'health_day_timeline',
  'list_workouts',
  'get_workout',
  'save_workout',
  'delete_workout',
  'list_medications',
  'save_medication',
  'delete_medication',
  'list_doses',
  'log_dose',
  'delete_dose',
  'doses_due',
  'medication_alerts',
  'medication_adherence',
  'list_allergies',
  'save_allergy',
  'delete_allergy',
  'list_conditions',
  'save_condition',
  'delete_condition',
  'condition_templates',
  'apply_condition_template',
  'condition_report',
  'list_labs',
  'save_lab',
  'delete_lab',
  'lab_trends',
  'list_health_documents',
  'get_health_document',
  'add_health_document',
  'save_health_document',
  'delete_health_document',
  'extract_health_document',
  'accept_document_labs',
  'list_foods',
  'save_food',
  'delete_food',
  'search_foods',
  'lookup_barcode',
  'list_meals',
  'save_meal',
  'delete_meal',
  'estimate_meal',
  'estimate_meal_photo',
  'read_supplement_label',
  'meal_response',
  'list_body_checkins',
  'estimate_body_checkin',
  'save_body_checkin',
  'delete_body_checkin',
  'list_health_entries',
  'save_health_entry',
  'delete_health_entry',
  'mind_summary',
  'log_meditation',
  'health_visit_brief',
])

/** The shell's `health_*` commands: this computer's, answered locked or not. */
export const MOCK_HEALTH_SHELL_COMMANDS: ReadonlySet<string> = new Set(['health_import_apple'])

/**
 * Answer one Health command, or one of the shell's `health_*` calls. Throws
 * a `VaultError` for what the real vault would refuse.
 */
export function mockHealth(cmd: string, args: Record<string, unknown>): unknown {
  ensure()
  adoptPhone()
  switch (cmd) {
    case 'health_catalog':
      return wire(CATALOG)
    case 'nutrient_catalog':
      return wire(NUTRIENT_CATALOG)
    case 'search_food_references':
      return wire(
        searchFoodReferences(
          str(args.query),
          typeof args.limit === 'number' ? args.limit : undefined,
        ),
      )
    case 'health_settings':
      return wire(settings)
    case 'save_health_settings': {
      const next = wire(args.settings as HealthSettings)
      if (!['mg/dL', 'mmol/L'].includes(next.units.glucose))
        throw invalid('Glucose is mg/dL or mmol/L.')
      if (!['kg', 'lb'].includes(next.units.weight)) throw invalid('Weight is kg or lb.')
      if (next.units.lifting != null && !['kg', 'lb'].includes(next.units.lifting))
        throw invalid('Weights lifted are in kg or lb.')
      if (!['km', 'mi'].includes(next.units.distance)) throw invalid('Distance is km or mi.')
      if (!['kcal', 'kJ'].includes(next.units.energy)) throw invalid('Energy is kcal or kJ.')
      if (!['C', 'F'].includes(next.units.temperature)) throw invalid('Temperature is C or F.')
      if (!['cm', 'in'].includes(next.units.length)) throw invalid('Length is cm or in.')
      settings = {
        ...next,
        exercises: settings.exercises,
        routines: settings.routines,
        training: next.training ?? settings.training,
        mind: next.mind ?? settings.mind,
      }
      return undefined
    }
    case 'exercise_library': {
      return wire(
        exerciseLibrary(
          strOrNull(args.query),
          strOrNull(args.muscle) as Muscle | null,
          Boolean(args.commonOnly),
          typeof args.limit === 'number' ? args.limit : null,
        ),
      )
    }
    case 'training_summary':
      return wire(trainingSummary(str(args.from), str(args.to)))
    case 'exercise_history':
      return wire(
        exerciseHistory(str(args.exercise), typeof args.limit === 'number' ? args.limit : 10),
      )
    case 'health_readiness':
      return wire(readiness(str(args.date)))
    case 'health_composition':
      return wire(composition(str(args.date)))
    case 'workout_zones':
      return wire(workoutZones(str(args.id)))
    case 'save_own_exercise': {
      const input = wire(args.exercise as OwnExercise)
      const name = (input.name ?? '').trim()
      if (!name) throw invalid('An exercise needs a name.')
      const saved: OwnExercise = {
        id: input.id || `own:${nextId('own')}`,
        name,
        primary: input.primary ?? [],
        secondary: input.secondary ?? [],
        measure: input.measure ?? 'weightReps',
        equipment: input.equipment ?? '',
      }
      const at = settings.exercises.findIndex((e) => e.id === saved.id)
      if (at >= 0) settings.exercises[at] = saved
      else settings.exercises.push(saved)
      return wire(saved)
    }
    case 'delete_own_exercise': {
      const id = str(args.id)
      const at = settings.exercises.findIndex((e) => e.id === id)
      if (at < 0) throw invalid('No such exercise.')
      settings.exercises.splice(at, 1)
      return undefined
    }
    case 'save_training_routine': {
      const input = wire(args.routine as TrainingRoutine)
      const name = (input.name ?? '').trim()
      if (!name) throw invalid('A routine needs a name.')
      const saved: TrainingRoutine = {
        id: input.id || `routine:${nextId('routine')}`,
        name,
        items: (input.items ?? []).map((i) => ({ ...i })),
      }
      const at = settings.routines.findIndex((r) => r.id === saved.id)
      if (at >= 0) settings.routines[at] = saved
      else settings.routines.push(saved)
      return wire(saved)
    }
    case 'delete_training_routine': {
      const id = str(args.id)
      const at = settings.routines.findIndex((r) => r.id === id)
      if (at < 0) throw invalid('No such routine.')
      settings.routines.splice(at, 1)
      return undefined
    }
    case 'list_health_sources':
      return wire(sources)
    case 'save_health_source': {
      const input = wire(args.source as HealthSource)
      needId(input, 'source')
      const name = input.name.trim()
      if (!name) throw invalid('A source needs a name.')
      const found = sources.find((s) => s.id === input.id)
      const now = new Date().toISOString()
      // What a person chose is saved; what arrival learned is kept as stored.
      if (found) {
        found.name = name
        found.paused = input.paused
        found.updatedAt = now
        return wire(found)
      }
      const made: HealthSource = {
        ...input,
        name,
        status: {
          lastError: '',
          needsSignIn: false,
          samplesTotal: 0,
          automations: [],
          devices: [],
        },
        tokenId: '',
        createdAt: now,
        updatedAt: now,
      }
      sources.push(made)
      return wire(made)
    }
    case 'delete_health_source':
      remove(sources, str(args.id), 'source')
      return undefined
    case 'connect_phone_health': {
      const connector = str(args.connector)
      if (!isPhoneApp(connector)) {
        throw invalid('A phone connects Apple Health or Health Connect, nothing else.')
      }
      return wire(connectPhone(connector, str(args.name)))
    }
    case 'record_phone_health': {
      const source = sources.find((s) => s.id === str(args.sourceId))
      if (!source) throw notFound('source')
      if (!isPhoneApp(source.connector)) {
        throw invalid('That source is not one the phone app connected.')
      }
      // In words of its own, which the shell knows from any other refusal.
      if (source.paused) throw invalid("This phone's Health source is paused on the computer")
      const batch = args.batch
      if (typeof batch !== 'object' || batch === null) throw invalid('A batch is needed.')
      source.status.lastReceivedAt = new Date().toISOString()
      return emptyReport()
    }
    case 'import_apple_health':
      return wire(startImport(str(args.path).split(/[\\/]/).pop() || 'export.zip'))
    case 'import_apple_health_file': {
      // An export that is in Files already, brought by a sync tool or
      // uploaded from a window on another machine.
      const entry = mockCatalogFile(str(args.file))
      if (!entry) throw notFound('file')
      return wire(startImport(entry.name, args.trashAfter === true ? entry.id : undefined))
    }
    case 'health_connectors':
      return wire(CONNECTOR_INFOS)
    case 'connect_health_source': {
      const connector = str(args.connector)
      const info = CONNECTOR_INFOS.find((c) => c.id === connector)
      if (!info || info.way !== 'fetched') throw invalid(`${connector} is not fetched.`)
      const fields = (args.fields ?? {}) as Record<string, unknown>
      if (str(fields.password) === 'wrong')
        throw invalid('LibreLinkUp didn’t accept that email and password.')
      if (str(fields.email).includes('family') && !args.choice) {
        return {
          choices: [
            { id: 'p1', label: 'Sam Lee' },
            { id: 'p2', label: 'Alex Lee' },
          ],
        }
      }
      const now = new Date().toISOString()
      const again = args.sourceId ? sources.find((s) => s.id === str(args.sourceId)) : undefined
      if (args.sourceId && !again) throw notFound('source')
      const source: HealthSource = again ?? {
        id: `src-${connector}-${sources.length + 1}`,
        connector,
        // As the service does: the name given, else whose it is.
        name:
          typeof args.name === 'string' && args.name.trim()
            ? args.name.trim()
            : args.choice === 'p2'
              ? 'Alex Lee'
              : 'Sam Lee',
        paused: false,
        fetched: true,
        status: {
          lastError: '',
          needsSignIn: false,
          samplesTotal: 0,
          automations: [],
          devices: [],
        },
        tokenId: '',
        createdAt: now,
        updatedAt: now,
      }
      source.status.lastError = ''
      source.status.needsSignIn = false
      source.status.samplesTotal = Math.max(source.status.samplesTotal, 144)
      source.status.devices = [info.name]
      source.status.lastReceivedAt = now
      source.status.newestSampleAt = now
      source.updatedAt = now
      if (!again) sources.push(source)
      return wire({ source, choices: [] })
    }
    case 'sync_health_source': {
      const source = sources.find((s) => s.id === str(args.id))
      if (!source) throw notFound('source')
      if (!source.fetched) throw invalid('That source is not fetched.')
      const now = new Date().toISOString()
      source.status.lastReceivedAt = now
      source.status.newestSampleAt = now
      source.status.samplesTotal += 3
      return { ...emptyReport(), samplesAdded: 3, samplesDuplicate: 141 }
    }
    case 'import_health_file': {
      const connector = str(args.connector)
      const info = CONNECTOR_INFOS.find((c) => c.id === connector)
      if (!info || info.way !== 'imported') throw invalid(`${connector} does not import files.`)
      const lines = str(args.content)
        .split('\n')
        .filter((l) => l.trim() !== '').length
      let source = sources.find((s) => s.connector === connector)
      const now = new Date().toISOString()
      if (!source) {
        source = {
          id: `src-${connector}`,
          connector,
          name: info.name,
          paused: false,
          status: {
            lastError: '',
            needsSignIn: false,
            samplesTotal: 0,
            automations: [],
            devices: [],
          },
          tokenId: '',
          createdAt: now,
          updatedAt: now,
        }
        sources.push(source)
      }
      const added = Math.max(0, lines - 2)
      source.status.samplesTotal += added
      source.status.lastReceivedAt = now
      return { ...emptyReport(), samplesAdded: added, skipped: { insulin: 2 } }
    }
    case 'apple_import_status':
      return wire(importStatus())
    case 'cancel_apple_import': {
      if (!imported) return false
      imported.cancelled = true
      return true
    }
    case 'health_keys':
      return { fdcKeySet: fdcKey !== '', fdcKeyHint: fdcKey.slice(-4) }
    case 'save_health_keys': {
      const key = str(args.fdcKey).trim()
      if (!key) throw invalid('A key is not empty.')
      fdcKey = key
      return undefined
    }
    case 'clear_health_keys':
      fdcKey = ''
      return undefined

    case 'health_today':
      return wire(healthToday(str(args.date)))
    case 'health_dashboard':
      return wire(
        healthDashboard(
          str(args.date),
          typeof args.days === 'number' ? args.days : Number(args.days),
          strOrNull(args.tz ?? null),
        ),
      )
    case 'health_series':
      return wire(series(args.query as SeriesQuery))
    case 'health_samples': {
      const metric = args.metric as Metric
      const from = Date.parse(str(args.from))
      const to = Date.parse(str(args.to))
      if (!ENTRY.has(metric)) throw invalid('That is not a metric.')
      if (!Number.isFinite(from) || !Number.isFinite(to) || to < from)
        throw invalid('A range is two instants.')
      if (to - from > 3 * DAY) throw invalid('Samples are read for at most three days.')
      return wire(between(metric, from, to).map(point))
    }
    case 'health_latest': {
      const on = str(args.on)
      if (!isDay(on)) throw invalid('A day is a date.')
      const metrics = (Array.isArray(args.metrics) ? args.metrics : VITALS_METRICS) as Metric[]
      return wire(latestOf(metrics, on))
    }
    case 'add_health_reading':
      addReading(wire(args.reading as ManualReading))
      return undefined
    case 'delete_health_samples':
      return deleteSamples(
        args.metric as Metric,
        str(args.from),
        str(args.to),
        strOrNull(args.source),
      )
    case 'health_activity':
      return wire(eachDay(str(args.from), str(args.to)).map(activityDay))
    case 'health_sleep':
      return wire(sleepNights(str(args.from), str(args.to)))
    case 'health_glucose':
      return wire(glucoseReport(str(args.from), str(args.to)))
    case 'health_nutrition':
      return wire(nutritionDays(str(args.from), str(args.to)))
    case 'health_day_timeline':
      return wire(dayTimeline(str(args.date)))

    case 'list_workouts': {
      const from = Date.parse(str(args.from))
      const to = Date.parse(str(args.to))
      return wire(workouts.filter((w) => Date.parse(w.start) >= from && Date.parse(w.start) < to))
    }
    case 'get_workout': {
      const workout = workouts.find((w) => w.id === str(args.id))
      if (!workout) throw notFound('workout')
      const detail: WorkoutDetail = {
        workout,
        heartRate: between('heart_rate', Date.parse(workout.start), Date.parse(workout.end)).map(
          point,
        ),
        route: routeOf(workout),
      }
      return wire(detail)
    }
    case 'save_workout': {
      const workout = wire(args.workout as Workout)
      needId(workout, 'workout')
      if (Date.parse(workout.end) < Date.parse(workout.start))
        throw invalid('A workout cannot end before it starts.')
      const held = workouts.find((w) => w.id === workout.id)
      const own = held
        ? held.sourceId == null && held.externalId === ''
        : workout.sourceId == null && workout.externalId === ''
      const now = new Date().toISOString()
      if (own) {
        workout.source = TYPED
        workout.sourceId = null
        workout.externalId = ''
      } else if (held) {
        workout.source = held.source
      }
      if (held) {
        workout.createdAt = held.createdAt
        if (!workout.key) workout.key = held.key
      } else if (!workout.createdAt) {
        workout.createdAt = now
      }
      workout.updatedAt = now
      const saved = upsert(workouts, workout)
      workouts.sort((a, b) => Date.parse(a.start) - Date.parse(b.start))
      return wire(saved)
    }
    case 'delete_workout':
      remove(workouts, str(args.id), 'workout')
      return undefined

    case 'list_medications':
      return wire(
        [...medications].sort((a, b) => a.sortOrder - b.sortOrder || a.name.localeCompare(b.name)),
      )
    case 'save_medication':
      return wire(saveMedication(args.medication as Medication))
    case 'delete_medication': {
      const gone = remove(medications, str(args.id), 'medication')
      doses = doses.filter((d) => d.medicationId !== gone.id)
      return undefined
    }
    case 'list_doses': {
      const from = Date.parse(str(args.from))
      const to = Date.parse(str(args.to))
      const only = strOrNull(args.medicationId)
      return wire(
        doses.filter(
          (d) =>
            Date.parse(d.at) >= from &&
            Date.parse(d.at) < to &&
            (only === null || d.medicationId === only),
        ),
      )
    }
    case 'log_dose':
      return wire(logDose(args.dose as Dose))
    case 'delete_dose':
      remove(doses, str(args.id), 'dose')
      return undefined
    case 'doses_due':
      if (!isDay(str(args.date))) throw invalid('A day is a date.')
      return wire(dayDoses(str(args.date)))
    case 'medication_alerts':
      return wire(ruleAlerts(str(args.from), str(args.to)))
    case 'medication_adherence':
      return wire(adherence(strOrNull(args.medicationId), str(args.from), str(args.to)))
    case 'list_allergies':
      return wire(allergies)
    case 'save_allergy': {
      const allergy = wire(args.allergy as Allergy)
      needId(allergy, 'allergy')
      allergy.substance = allergy.substance.trim()
      if (!allergy.substance) throw invalid('An allergy needs a substance.')
      allergy.updatedAt = new Date().toISOString()
      return wire(upsert(allergies, allergy))
    }
    case 'delete_allergy':
      remove(allergies, str(args.id), 'allergy')
      return undefined

    case 'list_conditions':
      return wire(conditions)
    case 'save_condition': {
      const condition = wire(args.condition as Condition)
      needId(condition, 'condition')
      condition.name = condition.name.trim()
      if (!condition.name) throw invalid('A condition needs a name.')
      condition.updatedAt = new Date().toISOString()
      return wire(upsert(conditions, condition))
    }
    case 'delete_condition':
      remove(conditions, str(args.id), 'condition')
      for (const m of medications) m.conditionIds = m.conditionIds.filter((c) => c !== str(args.id))
      return undefined
    case 'condition_templates':
      return wire(TEMPLATES)
    case 'apply_condition_template':
      return wire(
        applyTemplate(args.template as TemplateKey, wire((args.choice ?? {}) as TemplateChoice)),
      )
    case 'condition_report':
      return wire(conditionReport(str(args.id), str(args.date)))

    case 'list_labs': {
      const key = strOrNull(args.key)
      return wire(
        labs
          .filter((l) => key === null || labKey(l) === key)
          .sort((a, b) => b.collected.localeCompare(a.collected) || a.name.localeCompare(b.name)),
      )
    }
    case 'save_lab': {
      const result = wire(args.lab as LabResult)
      needId(result, 'result')
      if (!result.name.trim()) throw invalid('A result needs a name.')
      if (!isDay(result.collected)) throw invalid('A result needs the date it was collected.')
      const now = new Date().toISOString()
      if (!labs.some((l) => l.id === result.id)) result.createdAt = now
      result.updatedAt = now
      return wire(upsert(labs, result))
    }
    case 'delete_lab':
      remove(labs, str(args.id), 'result')
      return undefined
    case 'lab_trends':
      return wire(labTrends())

    case 'list_health_documents':
      return wire([...documents].sort((a, b) => (b.date ?? '').localeCompare(a.date ?? '')))
    case 'get_health_document': {
      const doc = documents.find((d) => d.id === str(args.id))
      if (!doc) throw notFound('document')
      return wire(doc)
    }
    case 'add_health_document': {
      // The pages were added through Files first; what is made of them takes
      // their names, types and sizes from the catalog.
      const ids = (Array.isArray(args.files) ? args.files : []) as unknown[]
      const title = str(args.title).trim()
      if (!title) throw invalid('A document needs a title.')
      if (ids.length === 0) throw invalid('A document needs a file.')
      const files = ids.map((id): DocFile => {
        const entry = mockCatalogFile(str(id))
        if (!entry) throw notFound('file')
        return { file: entry.id, name: entry.name, mime: entry.mime, size: entry.size }
      })
      const date = strOrNull(args.date)
      const now = new Date().toISOString()
      const doc: HealthDocument = {
        id: nextId('doc'),
        title,
        kind: (args.kind as DocKind) ?? 'other',
        date,
        provider: '',
        files,
        text: '',
        fhir: [],
        extraction: 'none',
        extractionError: '',
        pendingLabs: [],
        conditionIds: [],
        externalId: '',
        notes: '',
        createdAt: now,
        updatedAt: now,
      }
      documents.push(doc)
      usePages(doc)
      return wire(doc)
    }
    case 'save_health_document': {
      const input = wire(args.document as HealthDocument)
      const doc = documents.find((d) => d.id === input.id)
      if (!doc) throw notFound('document')
      if (!input.title.trim()) throw invalid('A document needs a title.')
      // What a person may edit; files, text and extraction state are kept.
      doc.title = input.title.trim()
      doc.kind = input.kind
      doc.date = input.date ?? null
      doc.provider = input.provider
      doc.notes = input.notes
      doc.conditionIds = input.conditionIds
      doc.pendingLabs = input.pendingLabs
      doc.updatedAt = new Date().toISOString()
      return wire(doc)
    }
    case 'delete_health_document': {
      const gone = remove(documents, str(args.id), 'document')
      // Its pages go to the Files trash, where they can be restored.
      mockFilesReleased(
        gone.files.map((f) => f.file),
        { kind: 'healthDocument', id: gone.id },
      )
      if (args.deleteLabs === true) labs = labs.filter((l) => l.documentId !== gone.id)
      else for (const l of labs) if (l.documentId === gone.id) l.documentId = null
      return undefined
    }
    case 'extract_health_document':
      return wire(extract(str(args.id), strOrNull(args.text)))
    case 'accept_document_labs':
      return wire(
        acceptLabs(str(args.id), (Array.isArray(args.labs) ? args.labs : []) as LabResult[]),
      )

    case 'list_foods':
      return wire(listFoods(str(args.query)))
    case 'save_food':
      return wire(saveFood(args.food as Food))
    case 'delete_food':
      remove(foods, str(args.id), 'food')
      return undefined
    case 'search_foods':
      return wire(searchFoods(str(args.query)))
    case 'lookup_barcode':
      return wire(lookupBarcode(str(args.code)))
    case 'list_body_checkins':
      return wire(listBodyCheckins(strOrNull(args.from ?? null), strOrNull(args.to ?? null)))
    case 'estimate_body_checkin':
      return wire(estimateBodyCheckin((args.photos as CheckinPhoto[]) ?? []))
    case 'save_body_checkin':
      return wire(saveBodyCheckin(args.checkin as BodyCheckin))
    case 'delete_body_checkin': {
      const gone = remove(bodyCheckins, str(args.id), 'body check-in')
      const files = (gone.photos ?? []).map((p) => p.file)
      if (files.length > 0) mockFilesReleased(files, { kind: 'bodyCheckin', id: gone.id })
      return undefined
    }
    case 'list_meals': {
      const from = Date.parse(str(args.from))
      const to = Date.parse(str(args.to))
      return wire(meals.filter((m) => Date.parse(m.at) >= from && Date.parse(m.at) < to))
    }
    case 'save_meal':
      return wire(saveMeal(args.meal as Meal))
    case 'delete_meal': {
      const gone = remove(meals, str(args.id), 'meal')
      if (gone.photo) mockFilesReleased([gone.photo], { kind: 'meal', id: gone.id })
      return undefined
    }
    case 'estimate_meal': {
      const words = str(args.words)
      const photo = strOrNull(args.photo ?? null)
      const found = estimateMeal(
        words,
        photo,
        str(args.change ?? ''),
        (args.items as MealItem[] | undefined) ?? [],
      )
      return wire(photo && /\bunseen\b/i.test(words) ? { ...found, unseen: true } : found)
    }
    case 'estimate_meal_photo':
      return wire(estimateMeal('', str(args.photo), '', []).items.map((g) => g.item))
    case 'read_supplement_label':
      return wire(readSupplementLabel(str(args.photo)))
    case 'meal_response':
      return wire(mealResponse(str(args.id)))
    case 'list_health_entries':
      return wire(
        listHealthEntries(
          strOrNull(args.from ?? null),
          strOrNull(args.to ?? null),
          Array.isArray(args.kinds) ? (args.kinds as string[]) : null,
        ),
      )
    case 'save_health_entry':
      return wire(saveHealthEntry(args.entry as HealthEntry))
    case 'delete_health_entry':
      remove(mindEntries, str(args.id), 'entry')
      return undefined
    case 'mind_summary':
      return wire(mindSummary(str(args.from), str(args.to)))
    case 'log_meditation':
      logMeditation(
        typeof args.minutes === 'number' ? args.minutes : Number(args.minutes),
        strOrNull(args.at ?? null),
      )
      return undefined
    case 'health_visit_brief':
      return wire(visitBrief(strOrNull(args.conditionId), str(args.since)))

    // This machine's half: the shell's own.
    case 'health_import_apple':
      // The picker answers a file; the mock always picks the same one.
      return wire(startImport('export.zip'))
  }
  throw new VaultError('unknown', `no mock for command ${cmd}`)
}
