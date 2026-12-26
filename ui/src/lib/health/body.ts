// Pure helpers for the 3D body: the profile's shape against the mesh's
// morph targets, standing-height matching, weight and lean mass to shape
// sliders, the muscle-tint table, and how a region maps to training muscles.
// Nothing here touches three.js or the DOM, so `ui/scripts/body.test.mjs`
// checks it directly.

import { ageYears, SIZE_GROUPS } from './health'
import type {
  BodyCheckin,
  BodyRegion,
  Freshness,
  HealthProfile,
  Latest,
  Muscle,
  Sex,
  SizeGroup,
} from '../types'

export interface BodyShape {
  /** 0 feminine .. 1 masculine. */
  build: number
  /** Years; the old target is driven by (age - 25) / 65. */
  age: number
  /** Standing height in cm, or null for the mesh's own average. */
  heightCm: number | null
  /** -1 light .. 0 average .. 1 heavy. */
  weight: number
  /** -1 slight .. 0 average .. 1 muscular. */
  muscle: number
  /** Each size group's apparent size, -1..1; a group missing is unknown. */
  sizes: Partial<Record<SizeGroup, number>>
  /** Body fat in percent, when a check-in or reading knows it. */
  bodyFatPct: number | null
}

export interface SexHeights {
  min: number
  base: number
  max: number
}

export interface BodyHeights {
  female: SexHeights
  male: SexHeights
}

export interface BodyRegionPoint {
  region: BodyRegion
  name: string
  centre: [number, number, number]
  normal: [number, number, number]
}

export interface BodyMeta {
  targetNames: string[]
  heights: BodyHeights
  regions: BodyRegionPoint[]
  anchors: Record<string, [number, number, number]>
  leftAxis?: string
  /** Where the mesh's `_EDGE` distances are capped, in metres. */
  edgeCapM?: number
}

export interface BodyReadings {
  weightKg?: number | null
  heightCm?: number | null
  leanMassKg?: number | null
  bmi?: number | null
  bodyFatPct?: number | null
  /** When the body-fat reading was taken, for comparison with a check-in. */
  bodyFatAt?: string | null
  /** When the newest weight or BMI reading was taken. */
  weightAt?: string | null
}

/** How much older than the weight a body fat may be and still shape the
 *  body: an old one would hold the body at a weight long since left. */
const BODY_FAT_BEHIND_WEIGHT_MS = 14 * 86_400_000

/** Whether a body fat from `fatAt` keeps up with the weight from `weightAt`. */
function fatKeepsUp(
  fatAt: string | null | undefined,
  weightAt: string | null | undefined,
): boolean {
  if (!weightAt) return true
  const weight = Date.parse(weightAt)
  const fat = fatAt ? Date.parse(fatAt) : NaN
  if (!Number.isFinite(weight)) return true
  return Number.isFinite(fat) && fat >= weight - BODY_FAT_BEHIND_WEIGHT_MS
}

export interface RegionTint {
  color: string
  strength: number
}

export const NEUTRAL_SHAPE: BodyShape = {
  build: 0.5,
  age: 35,
  heightCm: null,
  weight: 0,
  muscle: 0,
  sizes: {},
  bodyFatPct: null,
}

function clamp(value: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, value))
}

/** BMI from kilograms and centimetres; null when either is not usable. */
export function bmiOf(weightKg: number, heightCm: number): number | null {
  if (!Number.isFinite(weightKg) || !Number.isFinite(heightCm) || weightKg <= 0 || heightCm <= 0) {
    return null
  }
  const metres = heightCm / 100
  return weightKg / (metres * metres)
}

/** BMI to the body's weight slider: 17 → -1, 22 → 0, 35 → +1, clamped. */
export function bmiToWeight(bmi: number): number {
  if (!Number.isFinite(bmi)) return 0
  if (bmi <= 17) return -1
  if (bmi <= 22) return clamp((bmi - 22) / 5, -1, 0)
  if (bmi <= 35) return clamp((bmi - 22) / 13, 0, 1)
  return 1
}

/**
 * Body fat to the weight slider: the neutral follows build, from 28 % for a
 * feminine build to 18 % for a masculine one, with ±12 points spanning
 * -1 to +1.
 */
export function bodyFatToWeight(bodyFatPct: number, build: number): number {
  if (!Number.isFinite(bodyFatPct)) return 0
  const neutral = 28 - 10 * clamp(build, 0, 1)
  return clamp((bodyFatPct - neutral) / 12, -1, 1)
}

/**
 * Lean mass to the muscle slider. Lean mass index (kg/m²) is compared with
 * a neutral that follows build: about 15 for a feminine build, 19 for a
 * masculine one, with ±5 kg/m² spanning -1 to +1.
 */
export function muscleFromLean(leanKg: number, heightCm: number, build: number): number {
  if (!Number.isFinite(leanKg) || !Number.isFinite(heightCm) || leanKg <= 0 || heightCm <= 0) {
    return 0
  }
  const metres = heightCm / 100
  const lmi = leanKg / (metres * metres)
  const neutral = 15 + 4 * clamp(build, 0, 1)
  return clamp((lmi - neutral) / 5, -1, 1)
}

export interface HeightMatch {
  tall: number
  short: number
  /** Uniform scale applied after the tall/short morph, for a height beyond its range. */
  scale: number
}

/**
 * Tall/short influence and any remaining uniform scale for a target height.
 * The tall and short targets are clamped to 0..1; a height outside the mesh's
 * range is reached by scaling uniformly after that.
 */
export function heightMatch(
  build: number,
  heightCm: number | null,
  heights: BodyHeights,
): HeightMatch {
  const b = clamp(build, 0, 1)
  const pick = (key: keyof SexHeights) =>
    heights.female[key] + (heights.male[key] - heights.female[key]) * b
  const min = pick('min')
  const base = pick('base')
  const max = pick('max')
  if (heightCm === null || !Number.isFinite(heightCm) || heightCm <= 0) {
    return { tall: 0, short: 0, scale: 1 }
  }
  if (heightCm >= base) {
    const span = max - base
    const tall = span > 0 ? clamp((heightCm - base) / span, 0, 1) : 0
    const reached = base + span * tall
    return {
      tall,
      short: 0,
      scale: reached > 0 && heightCm > reached + 0.05 ? heightCm / reached : 1,
    }
  }
  const span = base - min
  const short = span > 0 ? clamp((base - heightCm) / span, 0, 1) : 0
  const reached = base - span * short
  return {
    tall: 0,
    short,
    scale: reached > 0 && heightCm < reached - 0.05 ? heightCm / reached : 1,
  }
}

export interface MorphInfluences {
  influences: Record<string, number>
  scale: number
}

/** The body's shape on the mesh's morph targets, each in -1..1 or 0..1. */
export function morphInfluences(shape: BodyShape, heights: BodyHeights): MorphInfluences {
  const build = clamp(shape.build, 0, 1)
  const female = 1 - build
  const age = Number.isFinite(shape.age) ? shape.age : 25
  const old = clamp((age - 25) / 65, 0, 1)
  const height = heightMatch(build, shape.heightCm, heights)
  const weight = Number.isFinite(shape.weight) ? clamp(shape.weight, -1, 1) : 0
  const muscle = Number.isFinite(shape.muscle) ? clamp(shape.muscle, -1, 1) : 0
  const heavy = Math.max(0, weight)
  const light = Math.max(0, -weight)
  const muscular = Math.max(0, muscle)
  const slight = Math.max(0, -muscle)

  const influences: Record<string, number> = {
    male: build,
    f_old: female * old,
    m_old: build * old,
    f_heavy: female * heavy,
    m_heavy: build * heavy,
    f_light: female * light,
    m_light: build * light,
    f_muscular: female * muscular,
    m_muscular: build * muscular,
    f_slight: female * slight,
    m_slight: build * slight,
    f_tall: female * height.tall,
    m_tall: build * height.tall,
    f_short: female * height.short,
    m_short: build * height.short,
  }
  const sizes = shape.sizes ?? {}
  for (const { value: group } of SIZE_GROUPS) {
    const raw = sizes[group]
    const size = raw != null && Number.isFinite(raw) ? clamp(raw, -1, 1) : 0
    influences[`${group}_up`] = Math.max(0, size)
    influences[`${group}_down`] = Math.max(0, -size)
  }
  for (const name of Object.keys(influences)) {
    if (Math.abs(influences[name]!) < 1e-6) influences[name] = 0
  }
  return { influences, scale: height.scale }
}

/** The build a sex implies before the person chooses one: feminine or masculine. */
export function buildForSex(sex: Sex | null | undefined): number {
  if (sex === 'female') return 0
  if (sex === 'male') return 1
  return 0.5
}

function isNewer(a: string | null | undefined, b: string | null | undefined): boolean {
  if (!a || !b) return false
  const at = Date.parse(a)
  const bt = Date.parse(b)
  return Number.isFinite(at) && Number.isFinite(bt) && at > bt
}

/** When a check-in's body fat was given: the check-in's own time, or, for a
 *  number carried on from an earlier one, that day. */
export function checkinFatAt(checkin: BodyCheckin): string {
  const from = checkin.bodyFatFrom
  return from?.type === 'carried' ? `${from.from}T12:00:00` : checkin.at
}

function cleanSizes(
  sizes: Partial<Record<SizeGroup, number>> | null | undefined,
): Partial<Record<SizeGroup, number>> {
  const out: Partial<Record<SizeGroup, number>> = {}
  if (!sizes) return out
  for (const { value: group } of SIZE_GROUPS) {
    const raw = sizes[group]
    if (raw == null || !Number.isFinite(raw)) continue
    out[group] = clamp(raw, -1, 1)
  }
  return out
}

/**
 * The body drawn for a health profile. Without a profile it is neutral.
 * A check-in shapes it whether or not "Shape the body from my weight" is on
 * -- that setting governs only readings. Body fat sets the weight slider
 * when known; otherwise, with the setting on, weight comes from BMI. A body
 * fat more than two weeks behind the newest weighing, a check-in's or a
 * reading's, gives way to BMI.
 */
export function shapeFromProfile(
  profile: HealthProfile | null | undefined,
  readings?: BodyReadings | null,
  today?: string,
  checkin?: BodyCheckin | null,
): BodyShape {
  const build = clamp(profile?.look?.build ?? buildForSex(profile?.sex), 0, 1)
  const born = profile?.birthDate
  const age = born && today ? (ageYears(born, today) ?? 35) : 35
  const heightCm = profile?.heightCm ?? null
  const shapeFromWeight = profile?.look?.shapeFromWeight ?? false

  // With weights read, a check-in's body fat gives way to them as a
  // reading's does once they are well past it.
  const fatAt = checkin ? checkinFatAt(checkin) : null
  const checkinFat =
    checkin?.bodyFatPct != null &&
    Number.isFinite(checkin.bodyFatPct) &&
    (!shapeFromWeight || fatKeepsUp(fatAt, readings?.weightAt))
      ? checkin.bodyFatPct
      : null
  const readFat =
    shapeFromWeight &&
    readings?.bodyFatPct != null &&
    Number.isFinite(readings.bodyFatPct) &&
    fatKeepsUp(readings.bodyFatAt, readings.weightAt)
      ? readings.bodyFatPct
      : null
  let bodyFatPct: number | null = null
  if (checkinFat !== null) {
    bodyFatPct =
      readFat !== null && isNewer(readings?.bodyFatAt, fatAt) ? readFat : checkinFat
  } else if (readFat !== null) {
    bodyFatPct = readFat
  }

  const measuredWeight = shapeFromWeight ? (readings?.weightKg ?? null) : null
  const measuredHeight = heightCm ?? readings?.heightCm ?? null
  let weight = 0
  let muscle = 0
  if (bodyFatPct !== null) {
    weight = bodyFatToWeight(bodyFatPct, build)
  } else if (shapeFromWeight) {
    const bmi =
      readings?.bmi ??
      (measuredWeight !== null && measuredHeight !== null
        ? bmiOf(measuredWeight, measuredHeight)
        : null)
    if (bmi !== null) weight = bmiToWeight(bmi)
  }
  if (shapeFromWeight && measuredHeight !== null) {
    const lean =
      readings?.leanMassKg != null
        ? readings.leanMassKg
        : measuredWeight !== null && bodyFatPct !== null
          ? measuredWeight * (1 - bodyFatPct / 100)
          : null
    if (lean !== null) muscle = muscleFromLean(lean, measuredHeight, build)
  }

  return {
    build,
    age: clamp(age, 1, 120),
    heightCm,
    weight,
    muscle,
    sizes: cleanSizes(checkin?.sizes),
    bodyFatPct,
  }
}

/** The latest readings for the shape, in the units this file works in. */
export function readingsFromLatest(latest: readonly Latest[]): BodyReadings {
  const by = new Map(latest.map((item) => [item.metric, item] as const))
  const heightM = by.get('height')?.value
  const bodyFat = by.get('body_fat')
  const weighed = [by.get('weight')?.at, by.get('bmi')?.at]
    .filter((at): at is string => !!at && Number.isFinite(Date.parse(at)))
    .sort((a, b) => Date.parse(b) - Date.parse(a))[0]
  return {
    weightKg: by.get('weight')?.value ?? null,
    heightCm: heightM != null ? heightM * 100 : null,
    leanMassKg: by.get('lean_body_mass')?.value ?? null,
    bmi: by.get('bmi')?.value ?? null,
    bodyFatPct: bodyFat?.value ?? null,
    bodyFatAt: bodyFat?.at ?? null,
    weightAt: weighed ?? null,
  }
}

/**
 * The newest check-in on or before a local day, or null when none is. A
 * check-in's local day is its own wall-clock day, using its stored offset.
 */
export function checkinOn(
  checkins: readonly BodyCheckin[] | null | undefined,
  day: string,
): BodyCheckin | null {
  let best: BodyCheckin | null = null
  let bestAt = -Infinity
  for (const checkin of checkins ?? []) {
    const ms = Date.parse(checkin.at)
    if (!Number.isFinite(ms)) continue
    const offset = Number.isFinite(checkin.offsetMin) ? checkin.offsetMin : 0
    const localDay = new Date(ms + offset * 60_000).toISOString().slice(0, 10)
    if (localDay > day) continue
    if (!best || ms >= bestAt) {
      best = checkin
      bestAt = ms
    }
  }
  return best
}

// ── Growth ──────────────────────────────────────────────────────────────

/** The spans the Growth lens can compare across. */
export type GrowthPeriod = '4w' | '3m' | '1y' | 'all'

export const GROWTH_PERIODS: readonly { value: GrowthPeriod; label: string }[] = [
  { value: '4w', label: 'Month' },
  { value: '3m', label: '3 months' },
  { value: '1y', label: 'Year' },
  { value: 'all', label: 'All' },
]

export interface GrowthSpan {
  /** The check-in the comparison starts from, or null with only one check-in. */
  then: BodyCheckin | null
  /** The check-in drawn as the current body. */
  now: BodyCheckin | null
  /** How many check-ins run from `then` to `now`, both included; 1 with no then. */
  count: number
}

const GROWTH_DAY = 86_400_000

function checkinMs(checkin: BodyCheckin): number | null {
  const ms = Date.parse(checkin.at)
  return Number.isFinite(ms) ? ms : null
}

function subtractMonthsLocal(ms: number, offsetMin: number, months: number): number {
  const offset = Number.isFinite(offsetMin) ? offsetMin : 0
  const local = new Date(ms + offset * 60_000)
  const day = local.getUTCDate()
  local.setUTCDate(1)
  local.setUTCMonth(local.getUTCMonth() - months)
  const last = new Date(Date.UTC(local.getUTCFullYear(), local.getUTCMonth() + 1, 0)).getUTCDate()
  local.setUTCDate(Math.min(day, last))
  return local.getTime() - offset * 60_000
}

function growthStart(now: BodyCheckin, period: GrowthPeriod): number {
  if (period === 'all') return -Infinity
  const ms = Date.parse(now.at)
  if (period === '4w') return ms - 28 * GROWTH_DAY
  if (period === '3m') return subtractMonthsLocal(ms, now.offsetMin, 3)
  return subtractMonthsLocal(ms, now.offsetMin, 12)
}

/**
 * The check-ins either side of a growth period: `now` is the chosen check-in
 * (or the newest), and `then` is the newest check-in on or before the period's
 * start, or else the first check-in inside it.
 */
export function growthSpan(
  checkins: readonly BodyCheckin[] | null | undefined,
  period: GrowthPeriod,
  nowId?: string | null,
): GrowthSpan {
  const valid = (checkins ?? [])
    .map((checkin) => ({ checkin, ms: checkinMs(checkin) }))
    .filter((row): row is { checkin: BodyCheckin; ms: number } => row.ms !== null)
    .sort((a, b) => a.ms - b.ms)
  if (valid.length === 0) return { then: null, now: null, count: 0 }
  const picked = nowId ? valid.find((row) => row.checkin.id === nowId) : undefined
  const nowRow = picked ?? valid[valid.length - 1]!
  const before = valid.filter((row) => row.checkin.id !== nowRow.checkin.id && row.ms <= nowRow.ms)
  const start = growthStart(nowRow.checkin, period)
  const onOrBefore = before.filter((row) => row.ms <= start)
  const inside = before.filter((row) => row.ms >= start)
  const thenRow = onOrBefore.length > 0 ? onOrBefore[onOrBefore.length - 1]! : (inside[0] ?? null)
  const then = thenRow?.checkin ?? null
  const count = thenRow
    ? valid.filter((row) => row.ms >= thenRow.ms && row.ms <= nowRow.ms).length
    : 1
  return { then, now: nowRow.checkin, count }
}

export type GrowthWord = 'fuller' | 'leaner' | 'same' | 'unknown'

export interface GroupChange {
  /** Now minus then, in size points; null when either side is unknown. */
  delta: number | null
  word: GrowthWord
  /** Whether the change went the good way (for the waist, smaller is good). */
  good: boolean | null
  /** |delta| against the ±0.3 full-width bar, clamped to 0..1. */
  intensity: number
  tint: RegionTint | null
}

/** Changes smaller than half a slider step are the same size: a reading of
 *  photos wobbles that much from one check-in to the next. */
const GROWTH_SAME = 0.025
/** The change that glows faintly, and the one that glows in full. */
const GROWTH_FAINT_DELTA = 0.05
export const GROWTH_FULL_DELTA = 0.3
export const GROWTH_TINT_FAINT = 0.24
export const GROWTH_TINT_FULL = 0.6
const GROWTH_BAD_TINT = 0.16

function sizeOf(
  sizes: Partial<Record<SizeGroup, number>> | null | undefined,
  group: SizeGroup,
): number | null {
  const raw = sizes?.[group]
  return raw != null && Number.isFinite(raw) ? raw : null
}

/** The strength of a growth glow: 0.05 faint, 0.3 full, clamped. */
export function growthTintStrength(delta: number | null | undefined): number {
  if (delta == null || !Number.isFinite(delta)) return 0
  const magnitude = Math.abs(delta)
  if (magnitude < GROWTH_SAME) return 0
  const along = clamp(
    (magnitude - GROWTH_FAINT_DELTA) / (GROWTH_FULL_DELTA - GROWTH_FAINT_DELTA),
    0,
    1,
  )
  return GROWTH_TINT_FAINT + (GROWTH_TINT_FULL - GROWTH_TINT_FAINT) * along
}

/** The body glow for a group's change: success the good way, faint warning the other. */
export function growthTint(group: SizeGroup, delta: number | null | undefined): RegionTint | null {
  if (delta == null || !Number.isFinite(delta) || Math.abs(delta) < GROWTH_SAME) return null
  const good = group === 'waist' ? delta < 0 : delta > 0
  if (good) return { color: 'var(--success)', strength: growthTintStrength(delta) }
  return { color: 'var(--warning)', strength: GROWTH_BAD_TINT }
}

/** One size group's change across two check-ins, with its word, bar and tint. */
export function groupChange(
  group: SizeGroup,
  thenSizes: Partial<Record<SizeGroup, number>> | null | undefined,
  nowSizes: Partial<Record<SizeGroup, number>> | null | undefined,
): GroupChange {
  const before = sizeOf(thenSizes, group)
  const after = sizeOf(nowSizes, group)
  if (before === null || after === null) {
    return { delta: null, word: 'unknown', good: null, intensity: 0, tint: null }
  }
  const delta = after - before
  if (Math.abs(delta) < GROWTH_SAME) {
    return { delta, word: 'same', good: null, intensity: 0, tint: null }
  }
  const good = group === 'waist' ? delta < 0 : delta > 0
  return {
    delta,
    word: delta > 0 ? 'fuller' : 'leaner',
    good,
    intensity: clamp(Math.abs(delta) / GROWTH_FULL_DELTA, 0, 1),
    tint: growthTint(group, delta),
  }
}

/**
 * The muscle lens's tint table: fatigued in the danger token, recovering in
 * warning, fresh in success, and nothing for a muscle untrained for 14 days.
 */
export type MuscleTintState = Freshness | 'untrained'

export const MUSCLE_TINT_TABLE: Record<MuscleTintState, RegionTint | null> = {
  fatigued: { color: 'var(--danger)', strength: 0.58 },
  recovering: { color: 'var(--warning)', strength: 0.46 },
  // Fresh is the resting state: a hint, so recovering and fatigued stand out
  // and a body trained all week does not turn green.
  fresh: { color: 'var(--success)', strength: 0.08 },
  untrained: null,
}

/** The training region for each muscle: the same names with underscores. */
export function regionForMuscle(muscle: Muscle): BodyRegion {
  if (muscle === 'lower_back') return 'lowerBack'
  if (muscle === 'middle_back') return 'middleBack'
  return muscle
}

/**
 * Training muscles a joint's pain or injury meets, as the plan lists them.
 * A region that is itself a training muscle maps to itself.
 */
const JOINT_MUSCLES: Partial<Record<BodyRegion, readonly Muscle[]>> = {
  knee: ['quadriceps', 'hamstrings', 'calves'],
  elbow: ['biceps', 'triceps', 'forearms'],
  wrist: ['forearms'],
  shoulders: ['shoulders', 'chest', 'traps'],
  lowerBack: ['lower_back'],
  hip: ['glutes', 'adductors', 'abductors', 'hamstrings'],
  ankle: ['calves'],
}

export function musclesForRegion(region: BodyRegion): readonly Muscle[] {
  const joint = JOINT_MUSCLES[region]
  if (joint) return joint
  if (region === 'lowerBack') return ['lower_back']
  if (region === 'middleBack') return ['middle_back']
  if (region === 'forearms') return ['forearms']
  if (region === 'calves') return ['calves']
  if (region === 'glutes') return ['glutes']
  if (region === 'hamstrings') return ['hamstrings']
  if (region === 'quadriceps') return ['quadriceps']
  if (region === 'chest') return ['chest']
  if (region === 'lats') return ['lats']
  if (region === 'traps') return ['traps']
  if (region === 'biceps') return ['biceps']
  if (region === 'triceps') return ['triceps']
  if (region === 'shoulders') return ['shoulders']
  if (region === 'abdominals') return ['abdominals']
  if (region === 'abductors') return ['abductors']
  if (region === 'adductors') return ['adductors']
  if (region === 'neck') return ['neck']
  if (region === 'hand') return ['forearms']
  if (region === 'foot') return ['calves']
  return []
}

export interface LoadingInjury {
  region: BodyRegion
  name: string
}

/**
 * Active "avoid loading" injuries whose muscles an exercise works. Primary
 * and secondary muscles both count -- a triceps stretch still loads an
 * injured elbow's region.
 */
export function injuriesMetBy(
  exercise: { primary: readonly Muscle[]; secondary: readonly Muscle[] },
  injuries: readonly LoadingInjury[],
): LoadingInjury[] {
  if (injuries.length === 0) return []
  const worked = new Set([...exercise.primary, ...exercise.secondary])
  return injuries.filter((injury) =>
    musclesForRegion(injury.region).some((muscle) => worked.has(muscle)),
  )
}
