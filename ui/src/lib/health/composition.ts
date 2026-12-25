// The body composition lens's pure parts: standing words, meter geometry,
// source lines, values in the person's units, trends, the line that says what
// is missing, the "Use these" patch, and the test for which reviewed lab rows
// are scan figures. Nothing here touches Svelte or the DOM, so
// `ui/scripts/composition.test.mjs` checks it directly.

import { dateFormat } from '../format'
import { digitsFor, formatNumber, toDisplay, energyUnit } from './health'
import { isoDate } from '../time'
import type {
  Bands,
  BodyComposition,
  CompositionGap,
  Figure,
  HealthUnits,
  Metric,
  NutritionTargets,
  RestingMethod,
  Standing,
  SuggestedTargets,
} from '../types'

/** Every figure the lens can show. */
export type FigureKey =
  | 'bodyFat'
  | 'leanMass'
  | 'leanMassIndex'
  | 'waistToHeight'
  | 'visceralFat'
  | 'boneDensity'
  | 'restingEnergy'

/** The three figures that have a standing and a meter. */
export type RangedKey = 'bodyFat' | 'leanMassIndex' | 'waistToHeight'

export type Tone = 'good' | 'caution' | 'warn'

// ── standing ───────────────────────────────────────────────────────────

/** The word for where a figure lies against its range; empty when it has no
 *  range to lie against. */
export function standingWord(key: RangedKey, standing: Standing | null | undefined): string {
  if (!standing) return ''
  if (key === 'leanMassIndex') {
    return standing === 'below' ? 'Low' : standing === 'within' ? 'Typical' : 'Above typical'
  }
  switch (standing) {
    case 'below':
      return 'Low'
    case 'within':
      return 'Healthy'
    case 'above':
      return 'Raised'
    case 'wellAbove':
      return 'High'
  }
}

/** How a standing is coloured. A lean build above the typical range is a
 *  strength, not a risk; a low one is worth a look. */
export function standingTone(key: RangedKey, standing: Standing | null | undefined): Tone {
  if (!standing) return 'good'
  if (key === 'leanMassIndex') return standing === 'below' ? 'caution' : 'good'
  switch (standing) {
    case 'below':
      // A narrow waist is no concern; low body fat can be.
      return key === 'waistToHeight' ? 'good' : 'caution'
    case 'within':
      return 'good'
    case 'above':
      return 'caution'
    case 'wellAbove':
      return 'warn'
  }
}

// ── the meter ──────────────────────────────────────────────────────────

/** Where things sit on a meter, each as a percentage of its width. */
export interface Meter {
  healthyLeft: number
  healthyWidth: number
  /** The stretch between the healthy band and "well above"; `null` when the
   *  figure has no such line. */
  raisedLeft: number | null
  raisedWidth: number
  markerLeft: number
}

function clampPercent(n: number): number {
  return Math.max(0, Math.min(100, n))
}

/** The meter for a value against its bands, or `null` when the bands cannot
 *  be drawn (no span, or a value that is not a number). */
export function meterOf(bands: Bands | null | undefined, value: number): Meter | null {
  if (!bands || !Number.isFinite(value)) return null
  const { min, max } = bands
  if (!Number.isFinite(min) || !Number.isFinite(max) || max <= min) return null
  const at = (n: number) => clampPercent(((n - min) / (max - min)) * 100)
  const low = at(bands.low)
  const high = at(bands.high)
  const line = bands.veryHigh
  const veryHigh = line != null && Number.isFinite(line) ? line : null
  return {
    healthyLeft: low,
    healthyWidth: Math.max(0, high - low),
    raisedLeft: veryHigh !== null ? high : null,
    raisedWidth: veryHigh !== null ? Math.max(0, at(veryHigh) - high) : 0,
    markerLeft: at(value),
  }
}

// ── dates and source lines ─────────────────────────────────────────────

const DAY_ONLY = /^\d{4}-\d{2}-\d{2}$/

/** "Dec 6" -- with the year when it is not this one's -- for a day or an
 *  instant, as check-in dates are written; empty when it is neither. */
export function dayLabel(at: string | null | undefined, today: string): string {
  if (!at) return ''
  const day = DAY_ONLY.test(at) ? at : isoDate(new Date(at))
  if (!DAY_ONLY.test(day)) return ''
  return dateFormat({
    day: 'numeric',
    month: 'short',
    year: day.slice(0, 4) === today.slice(0, 4) ? undefined : 'numeric',
  }).format(new Date(`${day}T12:00:00`))
}

/** Where a figure came from, in a line that says whether it is a
 *  measurement ("From your scan") or an estimate. */
export function sourceLine(
  key: FigureKey,
  figure: Figure,
  today: string,
  method?: RestingMethod | null,
): string {
  const day = dayLabel(figure.at, today)
  switch (figure.source) {
    case 'scan':
      return day ? `From your scan on ${day}` : 'From your scan'
    case 'checkin':
      return day ? `Estimated from photos on ${day}` : 'Estimated from photos'
    case 'reading': {
      const device = figure.device.trim()
      if (device) return `From ${device}`
      return day ? `From a reading on ${day}` : 'From a reading'
    }
    case 'worked':
      switch (key) {
        case 'waistToHeight':
          return 'Your waist divided by your height'
        case 'leanMassIndex':
          return 'Worked out from your lean mass and height'
        case 'restingEnergy':
          return method === 'leanMass'
            ? 'Worked out from your lean mass'
            : 'Worked out from your weight, height and age'
        default:
          return 'Worked out from your weight and body fat'
      }
  }
}

// ── values in the person's units ───────────────────────────────────────

const WEIGHT_METRIC: Partial<Record<FigureKey, Metric>> = {
  leanMass: 'lean_body_mass',
  visceralFat: 'visceral_fat',
}

/** The unit a figure is written in, empty for a bare ratio. */
export function figureUnit(key: FigureKey, units: HealthUnits): string {
  switch (key) {
    case 'bodyFat':
      return '%'
    case 'leanMass':
    case 'visceralFat':
      return units.weight
    case 'leanMassIndex':
      return 'kg/m²'
    case 'boneDensity':
      return 'g/cm²'
    case 'restingEnergy':
      return energyUnit(units)
    case 'waistToHeight':
      return ''
  }
}

/** Decimals a figure is written with. */
function figureDigits(key: FigureKey, units: HealthUnits): number {
  switch (key) {
    case 'bodyFat':
    case 'leanMassIndex':
      return 1
    case 'waistToHeight':
    case 'boneDensity':
      return 2
    case 'leanMass':
      return digitsFor('lean_body_mass', units)
    case 'visceralFat':
      return digitsFor('visceral_fat', units)
    case 'restingEnergy':
      return 0
  }
}

/** A canonical value as the number the person reads, before rounding. Mass
 *  follows the weight unit and energy the energy unit; the rest are as is. */
function shownValue(key: FigureKey, value: number, units: HealthUnits): number {
  const metric = WEIGHT_METRIC[key]
  if (metric) return toDisplay(metric, value, units)
  if (key === 'restingEnergy') return toDisplay('basal_energy', value, units)
  return value
}

/** A figure's value with its unit: "24.6 %", "58.4 kg", "1.21 g/cm²",
 *  "0.53", "1,631 kcal". */
export function formatFigure(key: FigureKey, value: number, units: HealthUnits): string {
  if (!Number.isFinite(value)) return ''
  const text = formatNumber(shownValue(key, value, units), figureDigits(key, units))
  const unit = figureUnit(key, units)
  return unit ? `${text} ${unit}` : text
}

/** Energy in the person's energy unit, whole numbers: "2,400 kcal". */
export function formatEnergy(kcal: number, units: HealthUnits): string {
  return formatFigure('restingEnergy', kcal, units)
}

/** Grams of protein, whole numbers: "115 g". */
export function formatGrams(grams: number): string {
  return Number.isFinite(grams) ? `${formatNumber(grams, 0)} g` : ''
}

// ── trends ─────────────────────────────────────────────────────────────

/** Figures where a lower number is the better one. */
const DOWN_IS_GOOD: ReadonlySet<FigureKey> = new Set(['bodyFat', 'visceralFat', 'waistToHeight'])

export interface Trend {
  /** "-1.5 points", "+0.8 kg", "No change". */
  text: string
  /** Whether it went the good way; `null` when it did not move. */
  good: boolean | null
}

/** The change from `previous` to `value`, or `null` when there is nothing to
 *  compare. A change that rounds to nothing at the digits shown is none. */
export function trendOf(
  key: FigureKey,
  value: number,
  previous: number | null | undefined,
  units: HealthUnits,
): Trend | null {
  if (previous == null || !Number.isFinite(value) || !Number.isFinite(previous)) return null
  const digits = figureDigits(key, units)
  const scale = 10 ** digits
  const gap = shownValue(key, value, units) - shownValue(key, previous, units)
  const delta = Math.round(gap * scale) / scale
  if (delta === 0) return { text: 'No change', good: null }
  const size = formatNumber(Math.abs(delta), digits)
  const sign = delta > 0 ? '+' : '-'
  // Body fat moves in points of a percent, not in percent.
  const points = Math.abs(delta) === 1 ? 'point' : 'points'
  const unit = key === 'bodyFat' ? points : figureUnit(key, units)
  return {
    text: unit ? `${sign}${size} ${unit}` : `${sign}${size}`,
    good: DOWN_IS_GOOD.has(key) ? delta < 0 : delta > 0,
  }
}

// ── what is missing ────────────────────────────────────────────────────

function joinWords(parts: string[]): string {
  if (parts.length <= 1) return parts.join('')
  return `${parts.slice(0, -1).join(', ')} and ${parts[parts.length - 1]}`
}

/** One plain sentence for each blank that keeps a figure the screen would
 *  show from appearing, joined; `null` when nothing is in the way. */
export function gapsLine(composition: BodyComposition): string | null {
  const gaps = new Set<CompositionGap>(composition.gaps)
  const { bodyFat, leanMass, leanMassIndex, waistToHeight, restingEnergy } = composition
  const lines: string[] = []

  const noSex = gaps.has('sex')
  const noBirth = gaps.has('birthDate')
  const rangesBlocked =
    (bodyFat != null && !bodyFat.bands && (noSex || noBirth)) ||
    (leanMassIndex != null && !leanMassIndex.bands && noSex)
  if (rangesBlocked) {
    const missing = [noSex ? 'sex' : '', noBirth ? 'birth date' : ''].filter(Boolean)
    lines.push(`Add your ${joinWords(missing)} in Settings to see ranges.`)
  }

  if (gaps.has('height')) {
    const blocked: string[] = []
    if (leanMass != null && leanMassIndex == null) blocked.push('lean mass index')
    if (!gaps.has('waist') && waistToHeight == null) blocked.push('waist-to-height')
    if (blocked.length > 0) {
      lines.push(`Add your height in Settings to see ${joinWords(blocked)}.`)
    }
  }

  if (gaps.has('waist')) lines.push('Log a waist measurement to see waist-to-height.')

  if (gaps.has('weight') && restingEnergy == null) {
    lines.push('Log your weight to see resting energy.')
  }

  if (gaps.has('bodyFat') && bodyFat == null) {
    lines.push('Add a scan report or a check-in to see body fat.')
  }

  return lines.length > 0 ? lines.join(' ') : null
}

// ── "Use these" ────────────────────────────────────────────────────────

export interface TargetsPatch {
  /** The targets with energy and protein replaced; the rest as they were. */
  targets: NutritionTargets
  /** Whether taking them would change anything. */
  changes: boolean
}

function usable(n: number | null | undefined): n is number {
  return typeof n === 'number' && Number.isFinite(n) && n > 0
}

/** The person's targets with the suggested energy and protein in place of
 *  theirs. A figure the suggestion lacks leaves theirs alone. */
export function targetsPatch(current: NutritionTargets, suggested: SuggestedTargets): TargetsPatch {
  const kcal = usable(suggested.kcal) ? suggested.kcal : (current.kcal ?? null)
  const proteinG = usable(suggested.proteinG) ? suggested.proteinG : (current.proteinG ?? null)
  const changes = kcal !== (current.kcal ?? null) || proteinG !== (current.proteinG ?? null)
  return { targets: { ...current, kcal, proteinG }, changes }
}

// ── scan figures among reviewed lab rows ───────────────────────────────

/** Words that make a result a regional or derived figure, not a whole-body
 *  total. Mirrors the core's `scan_reading`. */
const NOT_TOTAL =
  /\b(arms?|legs?|trunk|android|gynoid|left|right|head|ribs?|pelvis|spine|hips?|femur|femoral|neck|l[1-4]|appendicular|limbs?|index|ratio|percentile|rank|area|volume|change|bmc)\b|z-score|t-score|\+/

const MASS_UNIT = /^(kg|kgs|kilograms?|g|grams?|lb|lbs|pounds?)$/
const DENSITY_UNIT = /g\s*\/\s*cm/

/** Whether a reviewed result reads as a whole-body scan figure: total body
 *  fat percent, lean mass, visceral fat or bone mineral density. */
export function isScanFigure(lab: { name: string; unit: string; value?: number | null }): boolean {
  if (typeof lab.value !== 'number' || !Number.isFinite(lab.value)) return false
  const name = lab.name.toLowerCase()
  const unit = lab.unit.toLowerCase().replace(/\s+/g, '')
  if (NOT_TOTAL.test(name)) return false
  const visceral = /visceral|\bvat\b/.test(name)
  if (visceral) return MASS_UNIT.test(unit)
  if (/\bbmd\b|bone mineral density|bone density/.test(name)) return DENSITY_UNIT.test(unit)
  if (/lean|fat[- ]free|\bffm\b/.test(name)) return MASS_UNIT.test(unit)
  if (name.includes('fat')) {
    return unit === '%' || unit === 'percent' || name.includes('%') || name.includes('percent')
  }
  return false
}
