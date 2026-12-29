// ── What happened: `jatayu_core::activity` ───────────────────────────────

import type { ActivityId, ChangeId, ConversationId, JobId, RoutineRunId } from './ids'
import type { NoticeChannel } from './notices'

/**
 * What sort of thing a row is. `other` is a kind a later version writes.
 *
 * `work` is a routine's run or background work that is over, or one change
 * made outside a run; `chat` what one turn of a chat wrote or sent; `tool`
 * what another AI tool did; `use` a stretch of somebody using the app on one
 * device; `security` what decides who can get in and what leaves.
 */
export type ActivityKind =
  'notice' | 'work' | 'chat' | 'tool' | 'mailRule' | 'use' | 'security' | 'other'

export type ActivityOutcome = 'done' | 'failed' | 'stopped' | 'other'

/** Which record a part is about: a kind as change events spell it. */
export interface ActivityRecord {
  kind: string
  id: string
}

/** One thing done within a row. In a `use` row, one with no text is an app on
 *  screen from `at` until `until`. */
export interface ActivityPart {
  at: string
  until?: string
  text?: string
  /** A section of the interface: "mail". */
  app?: string
  record?: ActivityRecord
  /** The change it is: what Undo undoes, while that is kept. */
  change?: ChangeId
}

/** Where the person was told, and when. */
export interface ActivityTold {
  channel: NoticeChannel
  at: string
  ok: boolean
}

export interface ActivityRow {
  id: ActivityId
  at: string
  until?: string
  kind: ActivityKind
  by?: string
  /** The device's name then. */
  device?: string
  app?: string
  text: string
  detail?: string
  why?: string
  parts?: ActivityPart[]
  /** Parts past the hundred kept. */
  more?: number
  outcome: ActivityOutcome
  /** It sent, deleted or was urgent: never folded away. */
  weighty?: boolean
  /** The work a notice is about. */
  about?: ActivityId
  told?: ActivityTold[]
  /** Which domain a notice's words are about. */
  domain?: string
  asks?: boolean
  answer?: string
  source?: string
  run?: RoutineRunId
  job?: JobId
  conversation?: ConversationId
  opens?: string
}

/** Where a reading goes on from. */
export interface ActivityCursor {
  at: string
  id: ActivityId
}

/** Which rows, newest first. An empty list of kinds is every kind. */
export interface ActivityQuery {
  kinds?: ActivityKind[]
  failed?: boolean
  /** Leave out a notice drawn on the work it is about. */
  main?: boolean
  app?: string | null
  words?: string
  cursor?: ActivityCursor | null
  limit?: number
}

export interface ActivityPage {
  rows: ActivityRow[]
  /** Where to go on from, when there is more to look through: not the same as
   *  more to find. */
  next?: ActivityCursor | null
}

/** How long it is kept: days, or `null` for good. */
export interface ActivityKept {
  days: number | null
}
