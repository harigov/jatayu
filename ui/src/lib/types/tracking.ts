import type { Activity, Metric, Stat } from './health'
import type { EntryId, GoalId, JournalId, KindId, ReadingId, TrackerId } from './ids'
import type { Purpose } from './purpose'
import type { ScreenCategoryId } from './screentime'

// ── Tracking ─────────────────────────────────────────────────────────────
//
// Four kinds of thing, one stored shape: a reading is a tracker, an instant
// and a number. The kind decides how the interface *collects* that number
// and how a chart should *aggregate* it, and nothing else.

export const TRACKER_KINDS = [
  /** Done or not done. `value` is 1 or 0; no reading at all means unrecorded. */
  'check',
  /** Something taken, in a dose. One reading per dose, so a day is a sum. */
  'dose',
  /** Something felt, `0..=scaleMax`. Several a day is normal. */
  'scale',
  /** A quantity: minutes, pages, glasses. */
  'amount',
] as const
export type TrackerKind = (typeof TRACKER_KINDS)[number]

/** How several values become one. Fixed per kind, or by the measure. */
export type Aggregate = 'count' | 'sum' | 'mean' | 'median' | 'last' | 'min' | 'max'

export function aggregateOf(kind: TrackerKind): Aggregate {
  if (kind === 'check') return 'count'
  if (kind === 'scale') return 'mean'
  return 'sum'
}

/**
 * The calendar span a target is counted over.
 *
 * Calendar-aligned rather than rolling: "this week" starts on the week's
 * first day (`localeWeekStart`) and "this year" on the first of January.
 */
export const PERIODS = ['day', 'week', 'month', 'quarter', 'year'] as const
export type Period = (typeof PERIODS)[number]

/**
 * What a target counts within its period: the tracker's own aggregate
 * (minutes summed, severity averaged), or days with something recorded.
 * A check only ever counts days.
 */
export type Tally = 'value' | 'days'

/**
 * How much, over which period: "at least 3 days a week", "at most 60 min a
 * day", "between 60 and 120 min a week", "at least 12 a year".
 *
 * One shape for what used to be a daily `target` number and a `cadence` of
 * times per period. Both bounds are inclusive and at least one is present.
 */
export interface Target {
  min?: number | null
  max?: number | null
  per: Period
  tally: Tally
  /**
   * The tiny version: a value below `min` that still counts as keeping the
   * target, for streaks, consistency and Karma. Only with a `min`.
   */
  tiny?: number | null
}

/**
 * Where a tracker's readings come from.
 *
 * `manual` is somebody recording them. The others are worked out by the core
 * from records the vault already keeps, and cannot be logged to: `time` is
 * actual minutes of time blocks filed under the tracker's own purpose, and
 * `finished` is library items finished (or re-read), on one shelf or all.
 */
export type TrackerSource =
  | { type: 'manual' }
  | { type: 'time' }
  | { type: 'finished'; kindId?: KindId | null }
  /** Minutes of screen time a day: all of it, one category's, or one app's
   *  or site's by its item key (`site:youtube.com`). */
  | { type: 'screenTime'; category?: ScreenCategoryId | null; item?: string | null }
  /** One value a day from Health: a metric's day under `stat`, in its
   *  canonical unit (an `inRange` share as a percentage). */
  | { type: 'health'; metric: Metric; stat: Stat }
  /** Workouts from Health, on the day each started: sessions, minutes or
   *  kilometres, of one activity or (absent) every one. */
  | { type: 'workouts'; activity?: Activity | null; measure?: WorkoutMeasure }
  /** Tasks finished under the tracker's purpose, or every task when it has none. */
  | { type: 'tasksDone' }
  /** One of the catalogue's observed measures (`listMeasures`), a point an
   *  event: how fast you spoke in each meeting. `only` keeps the events all of
   *  it was true of. */
  | { type: 'measure'; measure: string; only?: Only[] }

/** Something that was true at the time and changes how a number is read. */
export type Circumstance =
  | { type: 'text'; value: string }
  | { type: 'flag'; value: boolean }
  /** It changed part way. */
  | { type: 'mixed' }

/** Follow only what this was true of. */
export interface Only {
  /** `mic`, `machine`, `group`, `series`, `place`, `call_app`, `language`,
   *  `recogniser`, `activity`. */
  key: string
  is: Circumstance
}

/** One thing that can be measured: a row of the catalogue. */
export interface MeasureEntry {
  /** `meetings.pace`. */
  key: string
  name: string
  unit: string
  stat: Aggregate
  low: number
  high: number
  /** The app it comes from: "Meetings". */
  app: string
  grain: MeasureGrain
  /** What one point is of, in a sentence: "meeting", "workout", "day". */
  event: string
  /** What an event is known by: what a tracker of it may be narrowed by. */
  knownBy: string[]
  /** The one of `knownBy` its values only mean something within: a loudness's
   *  microphone. Values from two of them are never one number or one line. */
  within?: string | null
  /** Kept as observations, so a tracker can follow it (`source: measure`). */
  observed: boolean
}

export type MeasureGrain = 'event' | 'day'

/** The record a number came from. `kind` is a word: `transcript`, `workout`. */
export interface Origin {
  kind: string
  id: string
}

/** One number, when it was, and what it came from. Never stored. */
export interface Point {
  /** Empty for a tracker filled in by hand, which is its own measure. */
  measure: string
  trackerId?: TrackerId | null
  value: number
  date: string
  at?: string | null
  until?: string | null
  /** Points with different methods are never put into one number. */
  method?: string | null
  context?: Record<string, Circumstance>
  origin?: Origin | null
}

/** A measure to read without a tracker for it, and what must have been true. */
export interface Follow {
  measure: string
  only?: Only[]
}

/** What to read: some trackers, some measures, or both. Days are inclusive. */
export interface PointQuery {
  from: string
  to: string
  trackers?: TrackerId[]
  measures?: Follow[]
}

/** The span one number of a summary covers. Weeks start on Monday. */
export type MeasureBucket = 'day' | 'week' | 'month' | 'quarter' | 'year'

/** What a day's, a week's or a month's points come to. */
export interface MeasureSummary {
  measure: string
  trackerId?: TrackerId | null
  /** The span's first day. */
  from: string
  method?: string | null
  /** The one circumstance its points share, for a measure kept within one:
   *  the microphone of a loudness. Points it is not known for are in none. */
  within?: string | null
  value: number
  count: number
}

/** One goal target on a measured tracker, for the current period. The others
 *  the interface works out from their days (`habits.ts`). */
export interface MeasuredTarget {
  goalId: GoalId
  trackerId: TrackerId
  target: Target
  /** How many points the period has so far; with none, the value means nothing. */
  points: number
  progress: MeasuredProgress
}

export interface MeasuredProgress {
  from: string
  to: string
  value: number
  standing: 'short' | 'within' | 'over'
  kept: boolean
  onPace?: number | null
}

/** One event's numbers, and what was true while they were taken. */
export interface Observation {
  origin: Origin
  at: string
  until?: string | null
  tz: string
  localDate: string
  /** By measure key. */
  values: Record<string, ObservedValue>
  context?: Record<string, Circumstance>
  projector: number
  originUpdatedAt: string
}

export interface ObservedValue {
  value: number
  method: string
}

export type WorkoutMeasure = 'sessions' | 'minutes' | 'kilometres'

/**
 * A thing you have decided to record.
 *
 * A record of its own in the vault, like a library `Kind`. It was a field
 * inside one journal until goals arrived, and the change is what lets a
 * habit be the *measure* of a goal.
 */
export interface Tracker {
  id: TrackerId
  name: string
  kind: TrackerKind
  /** A name from `tracker-icons.ts`; unknown names fall back to a dot. */
  icon: string
  /** `#rrggbb`. A tracker's own identity in a row of chips. */
  color: string
  /** Shown after the value: `mg`, `min`, `pages`. Empty for a check. */
  unit: string
  /** What the input prefills and the step its buttons take. */
  defaultValue: number
  /** Top of a scale's range; the bottom is always 0. */
  scaleMax: number
  /** Draw this tracker's readings on the calendar. */
  onCalendar: boolean
  /**
   * What this measures, if it measures a goal.
   *
   * A run tracker under "run 10k without stopping" is evidence the goal is
   * alive in a way no task can be: the goal has no work under it and never
   * will, and the only thing saying it is being pursued is that the number
   * keeps arriving.
   */
  purpose?: Purpose | null
  /** Absent is `manual`. See `TrackerSource`. */
  source?: TrackerSource | null
  /**
   * Legacy: targets now live on goals (`Goal.targets`). Only a vault not yet
   * migrated carries them; the interface never reads or writes this.
   */
  targets?: Target[]
  /**
   * Legacy: Karma now rides on the goal's target (`GoalTarget.karma`). The
   * interface never reads or writes this.
   */
  karma?: number | null
  /**
   * A question the assistant asks to take a reading nothing else measures:
   * "How was the evening with the kids, 0 to 5?". Manual trackers only.
   */
  question?: string | null
  /** Retired: keeps its history, leaves the day's chips. */
  archived: boolean
  sortOrder: number
  createdAt: string
  updatedAt: string
}

/** One recorded value. */
export interface Reading {
  id: ReadingId
  /**
   * The journal whose page this was ticked on, if it was ticked on one.
   *
   * Absent for a reading logged from the Overview or the tray. Provenance
   * rather than ownership — exactly what `entryId` already is.
   */
  journalId?: JournalId | null
  trackerId: TrackerId
  /** The entry it was recorded beside, if there was one. */
  entryId?: EntryId | null
  /** `YYYY-MM-DD`. Always known. */
  localDate: string
  /**
   * When it happened, RFC 3339 — or absent, meaning "that day, time
   * unknown". Ticking something on a past page records the day and no
   * minute, because there was no minute to record.
   */
  at?: string | null
  tz: string
  value: number
  note: string
  createdAt: string
  updatedAt: string
}

/** One tracker's day, rolled up. What a chart is built from. */
export interface TrackerDay {
  trackerId: TrackerId
  date: string
  count: number
  sum: number
  max: number
  firstAt?: string | null
  lastAt?: string | null
}

/** Where a deed came from -- `jatayu_core::karma::DeedKind`. */
export const DEED_KINDS = ['task', 'habit', 'journal', 'time', 'finished', 'return'] as const
export type DeedKind = (typeof DEED_KINDS)[number]

/** One thing done, or slipped into, and what it was worth before any cap. */
export interface Deed {
  kind: DeedKind
  /** A task's title, a tracker's name, "Wrote in the journal". */
  label: string
  /** Signed: a habit being broken is negative. */
  points: number
}

/** One day's Karma -- `jatayu_core::karma::KarmaDay`. */
export interface KarmaDay {
  date: string
  /** The good deeds, after every cap. Never negative. */
  earned: number
  /** What the day's slips cost. Never positive, never capped. */
  lost: number
  /** `earned + lost`. */
  net: number
  /** Gains first, at their own worth before the caps. */
  deeds: Deed[]
}

/** `karma`: Karma over a window, and in all. */
export interface KarmaReport {
  /** The day Karma started. Nothing before it counts. */
  since: string
  /** Every day's net since `since`. Can be below zero. */
  total: number
  /** Today's net so far. */
  today: number
  /** The days asked for that have anything, oldest first. */
  days: KarmaDay[]
  /** Which version of the rules scored it. */
  rules: number
  /** The rank, never lower than the highest reached. */
  standing?: RankStanding | null
  /** Every Siddhi earned, oldest first. */
  siddhis?: SiddhiEarned[]
}

/** The seven ranks, in order -- `jatayu_core::karma::Rank`. */
export const RANKS = ['shishya', 'abhyasi', 'sadhaka', 'tapasvi', 'yogi', 'muni', 'siddha'] as const
export type Rank = (typeof RANKS)[number]

/** Where the person stands -- `jatayu_core::karma::RankStanding`. */
export interface RankStanding {
  rank: Rank
  /** The day the rank was reached; absent for the first. */
  since?: string | null
  next?: Rank | null
  /** Lifetime Karma still to go to the next rank. */
  toNext?: number | null
}

/** The Siddhis -- `jatayu_core::karma::Siddhi`. */
export const SIDDHIS = [
  'firstGoodDay',
  'threeReturns',
  'fourWeeks',
  'thirtyEntries',
  'fiftyGoodDays',
  'goalDone',
  'fullWeek',
  'hundredTasks',
] as const
export type Siddhi = (typeof SIDDHIS)[number]

/** A Siddhi, the day it was earned, and what earned it. */
export interface SiddhiEarned {
  siddhi: Siddhi
  on: string
  evidence: string
}

export interface ReadingQuery {
  journalId?: JournalId | null
  trackerIds?: TrackerId[]
  entryId?: EntryId | null
  from?: string | null
  to?: string | null
  /** Only readings that know their time of day. */
  timedOnly?: boolean
  /** Only readings somebody recorded: no derived tracker's worked-out days. */
  recordedOnly?: boolean
  limit?: number | null
}
