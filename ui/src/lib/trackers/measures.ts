// The rules for measured numbers, with no state and no backend in them.
//
// A measured tracker follows one of the catalogue's observed measures: how
// fast you spoke in each meeting, say. It is unlike every other tracker in
// ways that fail quietly. Its day is a median and not a sum, so two days of it
// are never added up; a value may be nought or below it and still be a value;
// and two values worked out in different ways (their `method`) are never put
// into one number or joined by one line. A week's or a month's number is the
// core's (`measureSummary`), never one worked out here from days.
//
// Also the one place that knows which sources this build can read at all: a
// vault shared with a newer version may hold a tracker counting something
// this one has no words for.

import { aggregateOf } from '../types'
import type {
  Aggregate,
  Circumstance,
  MeasureBucket,
  MeasureEntry,
  MeasureSummary,
  Only,
  Point,
  Tracker,
  TrackerSource,
} from '../types'

/** What is said of a tracker whose source this build cannot read. */
export const UNKNOWN_SOURCE_WORDS = 'Counts something a newer version knows about'

const KNOWN: ReadonlySet<string> = new Set<TrackerSource['type']>([
  'manual',
  'time',
  'finished',
  'screenTime',
  'health',
  'workouts',
  'tasksDone',
  'measure',
])

/** A source written by a later version: shown by name, and nothing else. */
export function isUnknownSource(tracker: Pick<Tracker, 'source'>): boolean {
  return !!tracker.source && !KNOWN.has(tracker.source.type)
}

/** Does this follow one of the observed measures, a point an event? */
export function isMeasured(tracker: Pick<Tracker, 'source'>): boolean {
  return tracker.source?.type === 'measure'
}

/**
 * Loudness means something only against the same microphone
 * (`MeasureEntry.within`): a tracker of it is for one, a goal cannot aim at
 * it, and a chart draws the difference from the usual level on that one.
 */
export const LOUDNESS = 'meetings.loudness'

export function isLoudness(tracker: Pick<Tracker, 'source'>): boolean {
  return tracker.source?.type === 'measure' && tracker.source.measure === LOUDNESS
}

/** Can a goal hold a target on this tracker? */
export function canAim(tracker: Pick<Tracker, 'source'>): boolean {
  return !isUnknownSource(tracker) && !isLoudness(tracker)
}

/** A score out of ten: listed in the catalogue only while scores are trusted. */
export function isScore(measure: string): boolean {
  return SCORES.has(measure)
}

const SCORES: ReadonlySet<string> = new Set(
  ['eloquence', 'clarity', 'concision', 'structure', 'wording'].map((k) => `meetings.${k}`),
)

/** Said of a tracker of a score that is not on offer. */
export const UNTRUSTED_SCORE_WORDS =
  'Scores are not shown until they have passed their check in Settings › Meetings'

// ── The catalogue ────────────────────────────────────────────────────────

/**
 * Where the catalogue is read from. `measures.svelte.ts` holds it and says so
 * here, which keeps this file free of a backend; reading through a function
 * means a view that asks while it is still loading asks again when it lands.
 */
let catalogue: (key: string) => MeasureEntry | undefined = () => undefined

export function readCatalogueFrom(read: (key: string) => MeasureEntry | undefined): void {
  catalogue = read
}

export function measureEntry(key: string): MeasureEntry | undefined {
  return catalogue(key)
}

/**
 * How several of this tracker's values become one: the measure's own way for
 * a measured tracker, and else what the kind says. A measure not in the
 * catalogue (yet) is a median, which is the one answer that never adds up.
 */
export function trackerAggregate(tracker: Pick<Tracker, 'kind' | 'source'>): Aggregate {
  if (tracker.source?.type === 'measure') {
    return catalogue(tracker.source.measure)?.stat ?? 'median'
  }
  return aggregateOf(tracker.kind)
}

/** The middle value, or halfway between the middle two; `null` for none. */
export function median(values: readonly number[]): number | null {
  if (values.length === 0) return null
  const sorted = [...values].sort((a, b) => a - b)
  const mid = (sorted.length - 1) / 2
  return (sorted[Math.floor(mid)]! + sorted[Math.ceil(mid)]!) / 2
}

/** Several values as one, in the order they happened; `null` for none. */
export function reduceValues(values: readonly number[], stat: Aggregate): number | null {
  if (values.length === 0) return null
  const sum = () => values.reduce((n, v) => n + v, 0)
  switch (stat) {
    case 'count':
      return values.length
    case 'sum':
      return sum()
    case 'mean':
      return sum() / values.length
    case 'median':
      return median(values)
    case 'min':
      return Math.min(...values)
    case 'max':
      return Math.max(...values)
    case 'last':
      return values[values.length - 1]!
  }
}

// ── Words ────────────────────────────────────────────────────────────────

/** `142 wpm`, `18%`, `7.5`; a real minus sign, and one decimal at most. */
export function formatMeasure(value: number, unit: string): string {
  const rounded = Math.round(value * 10) / 10
  const n = `${rounded < 0 ? '−' : ''}${Math.abs(rounded)}`
  if (unit === '%') return `${n}%`
  return unit ? `${n} ${unit}` : n
}

/** The same, for a difference: always with its sign, except nought. */
export function formatChange(value: number, unit: string): string {
  const words = formatMeasure(value, unit)
  return Math.round(value * 10) > 0 ? `+${words}` : words
}

const GROUPS: Record<string, string> = {
  'one-to-one': 'One-to-one',
  small: 'Small meeting',
  large: 'Large meeting',
}

/**
 * One condition in words. `names` gives a recurring meeting its title, which
 * the point itself does not carry.
 */
export function circumstanceWords(
  key: string,
  is: Circumstance,
  names: ReadonlyMap<string, string> = new Map(),
): string {
  const what =
    key === 'mic'
      ? 'Microphone'
      : key === 'machine'
        ? 'Computer'
        : key === 'call_app'
          ? 'Call app'
          : key.charAt(0).toUpperCase() + key.slice(1)
  if (is.type === 'mixed') return `${what} changed part way`
  if (is.type === 'flag') return is.value ? what : `Not ${what.toLowerCase()}`
  if (key === 'group') return GROUPS[is.value] ?? is.value
  if (key === 'series') return names.get(is.value) ?? 'A repeating meeting'
  if (key === 'place') return is.value === 'room' ? 'In a room' : 'On a call'
  return is.value
}

/** The conditions a person narrows by, in the order they are offered. */
const NARROWING = ['mic', 'group', 'series'] as const

export interface Condition {
  only: Only
  label: string
  /** How many of the points it was true of. */
  count: number
}

const sameCircumstance = (a: Circumstance, b: Circumstance) =>
  a.type === b.type && (a.type === 'mixed' || b.type === 'mixed' || a.value === b.value)

export function sameOnly(a: Only, b: Only): boolean {
  return a.key === b.key && sameCircumstance(a.is, b.is)
}

/**
 * What these points can be narrowed to: each microphone, one-to-ones, each
 * recurring meeting. Only what was really there is offered; a group that is
 * not a one-to-one is not something anybody asks for on its own.
 */
export function conditionsOf(
  points: readonly Point[],
  names: ReadonlyMap<string, string> = new Map(),
): Condition[] {
  const out: Condition[] = []
  for (const key of NARROWING) {
    const found: Condition[] = []
    for (const point of points) {
      const is = point.context?.[key]
      if (!is || is.type === 'mixed') continue
      if (key === 'group' && !(is.type === 'text' && is.value === 'one-to-one')) continue
      const only = { key, is }
      const held = found.find((c) => sameOnly(c.only, only))
      if (held) held.count++
      else found.push({ only, label: circumstanceWords(key, is, names), count: 1 })
    }
    out.push(...found.sort((a, b) => b.count - a.count || a.label.localeCompare(b.label)))
  }
  return out
}

/** Whether every one of `only` was true of the point. */
export function meets(point: Pick<Point, 'context'>, only: readonly Only[]): boolean {
  return only.every((o) => {
    const is = point.context?.[o.key]
    return !!is && sameCircumstance(is, o.is)
  })
}

/** The microphones these points name, most used first. */
export function microphonesOf(points: readonly Point[]): string[] {
  return conditionsOf(points)
    .filter((c) => c.only.key === 'mic' && c.only.is.type === 'text')
    .map((c) => (c.only.is as { value: string }).value)
}

// ── Lines ────────────────────────────────────────────────────────────────

/** A day's median while there is room to see days, a week's beyond that. */
export function bucketFor(days: number): MeasureBucket {
  return days > 60 ? 'week' : 'day'
}

/** What two numbers share when a line may join them: how they were measured,
 *  and the microphone of a loudness (`MeasureEntry.within`). */
export const wayOf = (s: Pick<MeasureSummary, 'method' | 'within'> | undefined) =>
  s && `${s.method ?? ''}\u0000${s.within ?? ''}`

/** The same for a point; `null` for a loudness whose microphone is not known,
 *  which there is nothing to set against. */
export function wayOfPoint(p: Pick<Point, 'measure' | 'method' | 'context'>): string | null {
  const key = measureEntry(p.measure)?.within
  if (!key) return wayOf({ method: p.method })!
  const is = p.context?.[key]
  return is?.type === 'text' ? wayOf({ method: p.method, within: is.value })! : null
}

/** The middle of each way of measuring among `points`: what is usual on each. */
export function usualOf(points: readonly Point[]): Map<string, number> {
  const held = new Map<string, number[]>()
  for (const p of points) {
    const way = wayOfPoint(p)
    if (way !== null) held.set(way, [...(held.get(way) ?? []), p.value])
  }
  return new Map([...held].map(([way, values]) => [way, median(values)!]))
}

/**
 * The summaries as the runs a line is drawn in, each one way of measuring.
 * A change of method, or of microphone for a loudness, always starts a new run, and so does a long stretch with
 * nothing in it, which a line across would claim to know about.
 */
export function lineRuns(
  summaries: readonly MeasureSummary[],
  bucket: MeasureBucket,
): MeasureSummary[][] {
  const gap = bucket === 'day' ? 14 : bucket === 'week' ? 35 : 100
  const day = (iso: string) => Date.parse(`${iso}T00:00:00Z`) / 86_400_000
  const sorted = [...summaries].sort((a, b) => a.from.localeCompare(b.from))
  const runs: MeasureSummary[][] = []
  let run: MeasureSummary[] = []
  for (let i = 0; i < sorted.length;) {
    let end = i
    while (end < sorted.length && sorted[end]!.from === sorted[i]!.from) end++
    // Where one span holds two ways, the one already being drawn goes first,
    // so that the break falls once.
    const span = sorted.slice(i, end)
    const held = wayOf(run[run.length - 1])
    span.sort((a, b) => Number(wayOf(b) === held) - Number(wayOf(a) === held))
    for (const next of span) {
      const last = run[run.length - 1]
      if (last && (wayOf(last) !== wayOf(next) || day(next.from) - day(last.from) > gap)) {
        runs.push(run)
        run = []
      }
      run.push(next)
    }
    i = end
  }
  if (run.length > 0) runs.push(run)
  return runs
}

/**
 * Of a span's summaries, the one most of its points are behind. Two methods
 * are never put into one median, so a period holding both is judged on one. An
 * amount comes as one total however its meetings were timed.
 */
export function mainSummaries(summaries: readonly MeasureSummary[]): Map<string, number> {
  const best = new Map<string, MeasureSummary>()
  for (const s of summaries) {
    const held = best.get(s.from)
    if (!held || s.count > held.count) best.set(s.from, s)
  }
  return new Map([...best].map(([from, s]) => [from, s.value]))
}
