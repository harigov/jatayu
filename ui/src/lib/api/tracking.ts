import type {
  EntryId,
  JournalId,
  MeasureBucket,
  PointQuery,
  Reading,
  ReadingId,
  ReadingQuery,
  Tracker,
  TrackerId,
  TrackerKind,
} from '../types'
import { call } from './transport'
import type { Commands } from '../generated/commands'

export const trackingApi = {
  // ── The tracking domain ────────────────────────────────────────────
  //
  // Available only when `status.capabilities.trackers` is true. Both halves
  // are records: a definition is its own row, and which journals draw its
  // chip is a list of ids on each journal.

  /** Mints an unsaved tracker; fill it in and pass it to `saveTracker`. */
  newTracker: (name: string, kind: TrackerKind) => call('newTracker', { name, kind }),

  /**
   * Every tracker in the vault.
   *
   * Also where a vault written before trackers became records has its old
   * definitions moved out of its journals — once, on the first call.
   */
  trackers: () => call('listTrackers', {}),
  saveTracker: (tracker: Tracker) => call('saveTracker', { tracker }),

  /**
   * Fold one tracker into another, keeping both histories, and answer how
   * many readings moved. The tidy-up for a name typed two ways.
   */
  mergeTrackers: (from: TrackerId, into: TrackerId) => call('mergeTrackers', { from, into }),

  readings: (query: ReadingQuery) => call('listReadings', { query }),

  /** One row per tracker per day: the aggregate a chart is built from. */
  trackerDays: (query: ReadingQuery) => call('trackerDays', { query }),

  /** Everything that can be measured, that this connection may read. */
  measures: () => call('listMeasures', {}),
  /**
   * Every point there is for some trackers and measures, oldest first: one an
   * event where that is known (a meeting, a workout), one a day where not.
   */
  measurePoints: (query: PointQuery) => call('measurePoints', { query }),
  /** The same points as one number a day, week or month, worked out by the
   *  core: nothing here adds up or averages a measure itself. */
  measureSummary: (query: PointQuery, bucket: MeasureBucket) =>
    call('measureSummary', { query, bucket }),
  /** Where every goal's target on a measured tracker stands. */
  measuredTargets: () => call('measuredTargets', {}),

  /**
   * Karma: every day from `from` to `to` that came to anything, and the
   * total since Karma started. Worked out from the other records on each
   * call -- see `jatayu_core::karma`.
   */
  karma: (from: string, to: string) => call('karma', { from, to }),

  /**
   * The top bar's counts: only those named, only what the vault can answer.
   * `weekStart` is this week's first day as the interface draws weeks. See
   * `jatayu_service::glance`.
   */
  glance: (args: Commands['glance']['args']) => call('glance', args),

  /**
   * Which area a goal typed without one belongs under, asked of the decision
   * model before the goal is saved. See `jatayu_core::filing::AreaSuggestion`.
   */
  suggestGoalArea: (args: Commands['suggestGoalArea']['args']) => call('suggestGoalArea', args),

  /**
   * The person's answer to a task or project filing is waiting on: yes makes
   * the new goal or area and files it there; no leaves it.
   */
  answerFiling: (args: Commands['answerFiling']['args']) => call('answerFiling', args),

  /**
   * Record one value, and let the backend decide what "when" means.
   *
   * Pass `at` to state the time outright. Otherwise a reading on today's
   * date takes the current minute, and one on a past date takes no time at
   * all — writing up Tuesday on Thursday says nothing about 23:04, and a
   * defaulted timestamp would put a mark on the calendar at an hour nothing
   * happened.
   */
  logReading: (opts: {
    trackerId: TrackerId
    value: number
    date: string
    at?: string | null
    /** Where it was ticked. Both absent for a reading logged from anywhere else. */
    journalId?: JournalId | null
    entryId?: EntryId | null
  }) => call('logReading', opts),

  /** Update a reading that exists: a corrected dose, a note, a time. */
  saveReading: (reading: Reading) => call('saveReading', { reading }),
  deleteReading: (id: ReadingId) => call('deleteReading', { id }),

  /**
   * Delete a tracker *and* every reading it ever made, returning how many
   * went. Archiving — a flag on the definition — is the non-destructive
   * half of this pair, and the usual answer.
   */
  deleteTracker: (id: TrackerId) => call('deleteTracker', { id }),
}
