// The browser mock's measured numbers: the catalogue, a meeting's worth of
// points at a time, and what a week or a month of them comes to. Answers what
// `domains/measures.rs` does.
//
// Over a year of meetings, worked out from the date alone so that two loads show
// the same ones: two microphones, a weekly one-to-one among larger meetings,
// days with none, and a change half way in how pace and pauses are measured,
// which a chart has to draw as a break.

import { isScore, meets, reduceValues } from '../trackers/measures'
import { mockMeetingSettings } from './mock-meetings'
import { isoDate } from '../time'
import type {
  Circumstance,
  Goal,
  MeasureBucket,
  MeasureEntry,
  MeasuredTarget,
  MeasureSummary,
  Only,
  Period,
  Point,
  PointQuery,
  Target,
  Tracker,
} from '../types'

export const MOCK_MEASURE_COMMANDS: ReadonlySet<string> = new Set([
  'list_measures',
  'measure_points',
  'measure_summary',
  'measured_targets',
])

interface MeasureStore {
  tracker(id: string): Tracker | undefined
  goals(): Goal[]
}

let store: MeasureStore = { tracker: () => undefined, goals: () => [] }

/** Called once by `mock.ts`, which owns the trackers and goals. */
export function mockMeasuresInit(s: MeasureStore) {
  store = s
}

// ── The catalogue ───────────────────────────────────────────────────

/** What a meeting is known by. */
const MEETING = ['mic', 'machine', 'group', 'series', 'place', 'call_app', 'language', 'recogniser']

function entry(
  key: string,
  name: string,
  unit: string,
  stat: MeasureEntry['stat'],
  app: string,
  range: [number, number] = [0, Number.MAX_VALUE],
  grain: MeasureEntry['grain'] = 'day',
): MeasureEntry {
  const observed = key.startsWith('meetings.')
  const workout = key.startsWith('workouts.')
  return {
    key,
    name,
    unit,
    stat,
    low: range[0],
    high: range[1],
    app,
    grain,
    observed,
    event: observed ? 'meeting' : workout ? 'workout' : 'day',
    knownBy: observed ? [...MEETING] : workout ? ['activity'] : [],
    within: key === 'meetings.loudness' ? 'mic' : null,
  }
}

const spoken = (
  key: string,
  name: string,
  unit: string,
  low: number,
  high: number,
  stat: MeasureEntry['stat'] = 'median',
) => entry(`meetings.${key}`, name, unit, stat, 'Meetings', [low, high], 'event')

/** The rows of `measure/catalogue.rs` that are not one a health metric. */
const CATALOGUE: MeasureEntry[] = [
  spoken('pace', 'Speaking pace', 'wpm', 40, 400),
  spoken('pauses', 'Pauses', '%', 0, 90),
  spoken('loudness', 'Loudness', 'dB', -60, 0),
  spoken('loudness_range', 'Loudness range', 'dB', 0, 60),
  spoken('pitch_range', 'Pitch range', 'semitones', 0, 36),
  spoken('minutes', 'Minutes speaking', 'min', 0, 1440, 'sum'),
  spoken('share', 'Share of the talking', '%', 0, 100),
  spoken('eloquence', 'Eloquence', '', 1, 10),
  spoken('clarity', 'Clarity', '', 1, 10),
  spoken('concision', 'Concision', '', 1, 10),
  spoken('structure', 'Structure', '', 1, 10),
  spoken('wording', 'Word choice', '', 1, 10),
  entry('time.minutes', 'Time spent', 'min', 'sum', 'Calendar'),
  entry('library.finished', 'Finished in the library', '', 'sum', 'Library'),
  entry('screentime.minutes', 'Screen time', 'min', 'sum', 'Screen time'),
  entry('tasks.done', 'Tasks finished', 'tasks', 'sum', 'Tasks'),
  entry('workouts.sessions', 'Workouts', 'sessions', 'sum', 'Health', undefined, 'event'),
  entry('workouts.minutes', 'Workout minutes', 'min', 'sum', 'Health', undefined, 'event'),
  entry('workouts.kilometres', 'Workout distance', 'km', 'sum', 'Health', undefined, 'event'),
]

export function mockMeasureUnit(measure: string): string {
  return CATALOGUE.find((e) => e.key === measure)?.unit ?? ''
}

// ── The meetings ────────────────────────────────────────────────────

export const MOCK_DESK_MIC = 'Jabra Evolve2 65'
export const MOCK_LAPTOP_MIC = 'MacBook Pro Microphone'

/** How many days back the meetings go. */
const DAYS = 400
/** Days ago the way pace and pauses are measured changed. */
const METHOD_CHANGED = 40

/** A number from 0 to 1 that is the same for the same `n` every time. */
function noise(n: number): number {
  const x = Math.sin(n * 12.9898 + 4.1414) * 43758.5453
  return x - Math.floor(x)
}

const text = (value: string): Circumstance => ({ type: 'text', value })
const tenth = (v: number) => Math.round(v * 10) / 10

interface Meeting {
  at: Date
  series: string | null
  group: 'one-to-one' | 'small' | 'large'
  mic: string
  transcript: string
  /** Days before today. */
  ago: number
  seed: number
}

function pointsOf(meeting: Meeting): Point[] {
  const { at, series, group, mic, transcript, ago, seed } = meeting
  const context: Record<string, Circumstance> = {
    mic: text(mic),
    group: text(group),
    place: text('call'),
    ...(series ? { series: text(series) } : {}),
  }
  const early = ago > METHOD_CHANGED
  const settled = (DAYS - ago) / DAYS
  const n = (k: number) => noise(seed * 31 + k)
  const scores = [n(8), n(9), n(10), n(11)].map((v) => Math.round(5 + v * 3 + settled))
  const made: [string, number, string | null][] = [
    // Slower as the weeks go on, and slower one to one.
    [
      'pace',
      Math.round(174 - settled * 20 - (group === 'one-to-one' ? 8 : 0) + n(1) * 14),
      early ? 'lines.1' : 'voiced.1',
    ],
    ['pauses', tenth(9 + settled * 6 + n(2) * 5), early ? 'lines.1' : 'voiced.1'],
    ['loudness', tenth((mic === MOCK_DESK_MIC ? -24 : -33) + n(3) * 4), 'speech.1'],
    [
      'minutes',
      tenth(group === 'large' ? 2 + n(4) * 4 : 6 + n(4) * 14),
      early ? 'lines.1' : 'voiced.1',
    ],
    ['share', Math.round(group === 'one-to-one' ? 38 + n(5) * 20 : 14 + n(5) * 22), 'lines.1'],
  ]
  // Not every meeting is long enough to be scored.
  if (n(7) > 0.45) {
    made.push(
      ['eloquence', tenth(scores.reduce((a, b) => a + b, 0) / 4), 'rubric.1'],
      ['clarity', scores[0]!, 'rubric.1'],
      ['concision', scores[1]!, 'rubric.1'],
      ['structure', scores[2]!, 'rubric.1'],
      ['wording', scores[3]!, 'rubric.1'],
    )
  }
  return made.map(([key, value, method]) => ({
    measure: `meetings.${key}`,
    value,
    date: isoDate(at),
    at: at.toISOString(),
    method,
    context,
    origin: { kind: 'transcript', id: transcript },
  }))
}

let made: { day: string; points: Point[] } | null = null

/** Every meeting's points, oldest first. */
function allPoints(): Point[] {
  const today = isoDate(new Date())
  if (made?.day === today) return made.points
  const meetings: Meeting[] = []
  for (let ago = DAYS; ago >= 1; ago--) {
    const date = new Date()
    date.setDate(date.getDate() - ago)
    const weekday = date.getDay()
    if (weekday === 0 || weekday === 6) continue
    const at = (hour: number, minute: number) => {
      const d = new Date(date)
      d.setHours(hour, minute, 0, 0)
      return d
    }
    const add = (when: Date, series: string | null, group: Meeting['group'], seed: number) =>
      meetings.push({
        at: when,
        series,
        group,
        // Lately more on the laptop's own, which an experiment has to say.
        mic: noise(seed + 0.5) < (ago > 14 ? 0.8 : 0.35) ? MOCK_DESK_MIC : MOCK_LAPTOP_MIC,
        transcript: `tr-mock-${ago}-${when.getHours()}`,
        ago,
        seed,
      })
    // Some days have none at all.
    if (noise(ago) < 0.2) continue
    add(at(9, 30), 'evt-standup', 'small', ago * 3)
    if (weekday === 2 || weekday === 4) add(at(14, 0), 'evt-1-1', 'one-to-one', ago * 3 + 1)
    if (weekday === 3) add(at(16, 0), 'evt-design-sync', 'large', ago * 3 + 2)
  }
  // And the one whose note is in the vault: see `mock-meetings.ts`.
  meetings.push({
    at: new Date(Date.now() - 45 * 60_000),
    series: 'evt-design-sync',
    group: 'small',
    mic: MOCK_DESK_MIC,
    transcript: 'tr-done',
    ago: 0,
    seed: 5,
  })
  made = { day: today, points: meetings.flatMap(pointsOf) }
  return made.points
}

// ── Reading them ────────────────────────────────────────────────────

/** One measure's points between two days, where all of `only` was true. */
export function mockPoints(
  measure: string,
  only: readonly Only[],
  from: string,
  to: string,
): Point[] {
  return allPoints().filter(
    (p) => p.measure === measure && p.date >= from && p.date <= to && meets(p, only),
  )
}

/** A measured tracker's points; none for any other. */
export function mockTrackerPoints(tracker: Tracker, from: string, to: string): Point[] {
  if (tracker.source?.type !== 'measure') return []
  return mockPoints(tracker.source.measure, tracker.source.only ?? [], from, to).map((p) => ({
    ...p,
    trackerId: tracker.id,
  }))
}

const statOf = (measure: string) => CATALOGUE.find((e) => e.key === measure)?.stat ?? 'median'

/** The points that go into one number: all of them for an amount, else those of
 *  the method most were measured by. */
function oneMethod(points: Point[]): Point[] {
  if (points[0] && statOf(points[0].measure) === 'sum') return points
  const counts = new Map<string, number>()
  for (const p of points) counts.set(p.method ?? '', (counts.get(p.method ?? '') ?? 0) + 1)
  const main = [...counts].sort((a, b) => b[1] - a[1])[0]?.[0]
  return points.filter((p) => (p.method ?? '') === main)
}

/** A measured tracker's number for each day that has a meeting. */
export function mockMeasuredDays(tracker: Tracker, from: string, to: string): Map<string, number> {
  const byDay = new Map<string, Point[]>()
  for (const p of mockTrackerPoints(tracker, from, to)) {
    const held = byDay.get(p.date)
    if (held) held.push(p)
    else byDay.set(p.date, [p])
  }
  const out = new Map<string, number>()
  for (const [date, points] of byDay) {
    const value = reduceValues(
      oneMethod(points).map((p) => p.value),
      statOf(points[0]!.measure),
    )
    if (value != null) out.set(date, value)
  }
  return out
}

function points(query: PointQuery): Point[] {
  const trackers = (query.trackers ?? []).flatMap((id) => {
    const tracker = store.tracker(id)
    return tracker ? mockTrackerPoints(tracker, query.from, query.to) : []
  })
  const followed = (query.measures ?? []).flatMap((f) =>
    mockPoints(f.measure, f.only ?? [], query.from, query.to),
  )
  return [...trackers, ...followed].sort((a, b) => (a.at ?? a.date).localeCompare(b.at ?? b.date))
}

/** The first day of the span `date` falls in. Weeks start on Monday. */
function startOf(date: string, per: Period | MeasureBucket): string {
  const d = new Date(`${date}T12:00:00`)
  if (per === 'week') d.setDate(d.getDate() - ((d.getDay() + 6) % 7))
  else if (per === 'month') d.setDate(1)
  else if (per === 'quarter') d.setMonth(d.getMonth() - (d.getMonth() % 3), 1)
  else if (per === 'year') d.setMonth(0, 1)
  return isoDate(d)
}

/** The last day of the span starting on `from`. */
function endOf(from: string, per: Period): string {
  const d = new Date(`${from}T12:00:00`)
  if (per === 'week') d.setDate(d.getDate() + 6)
  else if (per !== 'day') {
    d.setMonth(d.getMonth() + (per === 'month' ? 1 : per === 'quarter' ? 3 : 12))
    d.setDate(0)
  }
  return isoDate(d)
}

function summaries(query: PointQuery, bucket: MeasureBucket): MeasureSummary[] {
  const groups = new Map<string, { head: Omit<MeasureSummary, 'value' | 'count'>; v: number[] }>()
  for (const p of points(query)) {
    // A loudness through an unknown microphone is like no other.
    const mic = p.context?.mic
    const kept = p.measure === 'meetings.loudness'
    if (kept && mic?.type !== 'text') continue
    const head = {
      measure: p.measure,
      trackerId: p.trackerId ?? null,
      from: startOf(p.date, bucket),
      method: statOf(p.measure) === 'sum' ? null : (p.method ?? null),
      within: kept && mic?.type === 'text' ? mic.value : null,
    }
    const key = JSON.stringify(head)
    const held = groups.get(key)
    if (held) held.v.push(p.value)
    else groups.set(key, { head, v: [p.value] })
  }
  return [...groups.values()]
    .map(({ head, v }) => ({
      ...head,
      value: reduceValues(v, statOf(head.measure))!,
      count: v.length,
    }))
    .sort((a, b) => a.from.localeCompare(b.from))
}

function progressOn(goal: Goal, tracker: Tracker, target: Target): MeasuredTarget {
  const from = startOf(isoDate(new Date()), target.per)
  const to = endOf(from, target.per)
  const found = oneMethod(mockTrackerPoints(tracker, from, to))
  const measure = tracker.source?.type === 'measure' ? tracker.source.measure : ''
  const value =
    reduceValues(
      found.map((p) => p.value),
      statOf(measure),
    ) ?? 0
  const short = target.min != null && value < target.min
  const over = target.max != null && value > target.max
  const standing = found.length === 0 ? 'short' : short ? 'short' : over ? 'over' : 'within'
  return {
    goalId: goal.id,
    trackerId: tracker.id,
    target,
    points: found.length,
    progress: { from, to, value, standing, kept: standing === 'within', onPace: null },
  }
}

function measuredTargets(): MeasuredTarget[] {
  return store.goals().flatMap((goal) =>
    (goal.targets ?? []).flatMap((t) => {
      const tracker = store.tracker(t.metric)
      return tracker?.source?.type === 'measure' ? [progressOn(goal, tracker, t.target)] : []
    }),
  )
}

export function mockMeasures(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'list_measures': {
      // A score is not on offer until its way of being given has passed.
      const scores = !!mockMeetingSettings().settings.eloquence.trusted
      return structuredClone(CATALOGUE.filter((e) => scores || !isScore(e.key)))
    }
    case 'measure_points':
      return structuredClone(points(args.query as PointQuery))
    case 'measure_summary':
      return summaries(args.query as PointQuery, args.bucket as MeasureBucket)
    case 'measured_targets':
      return measuredTargets()
    default:
      throw new Error(`mock-measures does not answer ${cmd}`)
  }
}
