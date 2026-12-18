// Pure helpers for the 3D body: the profile's shape against the mesh's
// morph targets, standing-height matching, weight and lean mass to shape
// sliders, the muscle-tint table, and how a region maps to training muscles.
// Nothing here touches three.js or the DOM, so `ui/scripts/body.test.mjs`
// checks it directly.

import { SKIN_TONES, ageYears } from './health'
import type { BodyRegion, Freshness, HealthProfile, Latest, Muscle, Sex } from './types'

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
  /** CSS colour for the skin. */
  skin: string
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
}

export interface BodyReadings {
  weightKg?: number | null
  heightCm?: number | null
  leanMassKg?: number | null
  bmi?: number | null
}

export interface RegionTint {
  color: string
  strength: number
}

export const NEUTRAL_SKIN = SKIN_TONES[2]?.color ?? '#d08b5b'

export const NEUTRAL_SHAPE: BodyShape = {
  build: 0.5,
  age: 35,
  heightCm: null,
  weight: 0,
  muscle: 0,
  skin: NEUTRAL_SKIN,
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

/**
 * The body drawn for a health profile. Without a profile it is neutral.
 * With "Shape the body from my weight" on, weight comes from BMI and muscle
 * from lean mass when a reading is known.
 */
export function shapeFromProfile(
  profile: HealthProfile | null | undefined,
  readings?: BodyReadings | null,
  today?: string,
): BodyShape {
  const build = clamp(profile?.look?.build ?? buildForSex(profile?.sex), 0, 1)
  const born = profile?.birthDate
  const age = born && today ? (ageYears(born, today) ?? 35) : 35
  const heightCm = profile?.heightCm ?? null
  const tone = SKIN_TONES.find((item) => item.tone === profile?.skinTone) ?? SKIN_TONES[2]
  const shapeFromWeight = profile?.look?.shapeFromWeight ?? false
  let weight = 0
  let muscle = 0
  if (shapeFromWeight) {
    const measuredWeight = readings?.weightKg ?? null
    const measuredHeight = heightCm ?? readings?.heightCm ?? null
    const bmi =
      readings?.bmi ??
      (measuredWeight !== null && measuredHeight !== null
        ? bmiOf(measuredWeight, measuredHeight)
        : null)
    if (bmi !== null) weight = bmiToWeight(bmi)
    if (readings?.leanMassKg != null && measuredHeight !== null) {
      muscle = muscleFromLean(readings.leanMassKg, measuredHeight, build)
    }
  }
  return {
    build,
    age: clamp(age, 1, 120),
    heightCm,
    weight,
    muscle,
    skin: tone?.color ?? NEUTRAL_SKIN,
  }
}

/** The latest readings for the shape, in the units this file works in. */
export function readingsFromLatest(latest: readonly Latest[]): BodyReadings {
  const by = new Map(latest.map((item) => [item.metric, item.value] as const))
  const heightM = by.get('height')
  return {
    weightKg: by.get('weight') ?? null,
    heightCm: heightM != null ? heightM * 100 : null,
    leanMassKg: by.get('lean_body_mass') ?? null,
    bmi: by.get('bmi') ?? null,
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
