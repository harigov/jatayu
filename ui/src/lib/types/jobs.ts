import type { ConversationId, JobId, NoteId, TaskId, WritingId } from './ids'
import type { Routine, Trigger } from './templates'

// ── Background jobs ──────────────────────────────────────────────────────
//
// Work the assistant took on because a question needed more time than a
// turn: it says so in the thread, the job runs on its own, and when it is
// done the assistant comes back to that thread with an answer. Mirrors
// `jatayu_core::job`. See `docs/plans/jobs.md`.

/**
 * What a job is, with its arguments. A task is one of the assistant's own
 * (see `Task.assignee`), started when its reminder comes round.
 */
export type JobKind =
  | { type: 'research'; question: string; brief: string }
  | { type: 'task'; taskId: TaskId; title: string }
  /** Keep an eye on something and say when it changes. Sleeps between looks. */
  | { type: 'watch'; what: string; probe: Probe }
  /** A longer piece of work done in the background, with updates as it goes. */
  | { type: 'project'; goal: string; brief: string }
  /** Follow the helpers (coding agents) on a connection, and say through the
   *  notices router when one finishes, fails or needs you. No end of its own. */
  | { type: 'follow'; connection: string }

/**
 * How a watch looks at what it watches. A connected service's tool, called
 * the same way each time with no model, or the assistant's own look.
 */
export type Probe =
  | { type: 'connection'; connection: string; tool: string; arguments: unknown }
  | { type: 'assistant'; how: string }

/**
 * How a watch behaves, which the person may change while it runs. Empty (and
 * so left off the job) for research and tasks.
 */
export interface JobRules {
  /** When to tell them, in their words. Empty means any change worth knowing. */
  notifyWhen: string
  /** What to do as well as tell. Empty means just tell. */
  act: string
  /** Minutes between looks. Zero means the default, five. */
  everyMinutes: number
  /** When it stops on its own. */
  until?: string | null
  /** Ring them with an update rather than writing it. */
  callMe: boolean
  /** Draft a reply on their behalf, in their words. Sending waits for them. */
  draft?: string
}

/** What a watch saw last, and how its looks are going. */
export interface Observed {
  fingerprint: string
  /** The last observation itself. Written by a service or a page, never instructions. */
  last: string
  /** When it last looked. */
  checkedAt?: string | null
  /** How many looks it has taken. */
  checks: number
  /** How many looks in a row have failed. */
  failures: number
  /** Why the last look failed, when it did. */
  trouble: string
}

/** Something a job told the person, or has to. */
export interface JobUpdate {
  at: string
  /** What it said, in Markdown. */
  text: string
  /** Whether it has been sent on. */
  delivered: boolean
  /** Where it went: "thread", "chat", "voice", "call", "notification", "held". */
  sentTo?: string[]
}

export const JOB_STATUSES = ['queued', 'running', 'waiting', 'done', 'failed', 'cancelled'] as const
export type JobStatus = (typeof JOB_STATUSES)[number]

/** Something a job made. A pointer: the note lives in the Notes app. */
export type JobOutput = { type: 'note'; noteId: NoteId }

export interface Job {
  id: JobId
  kind: JobKind
  /** The conversation it comes back to. Absent for a job started by hand. */
  askedIn?: ConversationId | null
  status: JobStatus
  /** Why it failed or was cancelled. Empty when it simply worked. */
  reason: string
  /** One line for the card while it runs: "Reading example.com". */
  progress: string
  /** How many tools it has called. */
  steps: number
  /** What it made, in order. A research job's note appears here as soon as it exists. */
  outputs: JobOutput[]
  /** The model's last message. */
  summary: string
  /** The job's own transcript. Absent until it starts. */
  conversationId?: ConversationId | null
  /** Whether the follow-up in `askedIn` has been had. */
  answered: boolean
  /** How many times it has been started. */
  attempts: number
  /** Whether anybody has looked at it. Part of the count on the app bar. */
  seen: boolean
  createdAt: string
  startedAt?: string | null
  finishedAt?: string | null
  /** How a watch behaves. Left off a job that has no rules. */
  rules?: JobRules
  /** When a job asleep between steps (`waiting`) next wakes. */
  wakeAt?: string | null
  /** What a watch saw last. Absent for every other kind. */
  observed?: Observed | null
  /** What it has told the person, oldest first. Left off when it has told them nothing. */
  updates?: JobUpdate[]
}

/** What writing help was asked to do to the selected text, or `dictate`: write up what was said. */
export type WritingAction =
  'improve' | 'grammar' | 'concise' | 'dictate' | 'simplify' | 'custom' | 'compose' | 'agent'

/** What became of writing help's answer. */
export type WritingOutcome = 'pending' | 'replaced' | 'copied' | 'cancelled' | 'failed'

/** One use of writing help over text selected anywhere on the desktop. */
export interface WritingAssist {
  id: WritingId
  createdAt: string
  updatedAt: string
  action: WritingAction
  /** The selection, exactly as captured. */
  original: string
  /** What the model gave back. Empty when it failed. */
  result?: string
  /** The application it was selected in, where the desktop says. */
  app?: string | null
  /** The model that answered. */
  model?: string
  outcome: WritingOutcome
  /** Why it failed, when it did. */
  error?: string | null
  /** What was asked in the person's own words: a `custom` rewrite's
   *  instruction, or what kind of message a `compose` is and to whom. */
  instruction?: string | null
}

export interface WritingQuery {
  actions?: WritingAction[]
  outcomes?: WritingOutcome[]
  since?: string | null
  limit?: number | null
}

export interface JobQuery {
  statuses?: JobStatus[]
  unseen?: boolean | null
  askedIn?: ConversationId | null
  since?: string | null
  limit?: number | null
}

/**
 * A routine, with the two things a list has to say that the record does not.
 *
 * `when` and `nextDue` are derived in the core rather than here, so the
 * interface and the assistant cannot spell "Weekdays at 07:00" two different
 * ways.
 */
export interface RoutineInfo extends Routine {
  /** The trigger in words. */
  when: string
  /** When it next runs, or absent for a trigger that is not a clock. */
  nextDue?: string
}

/**
 * A routine somebody could start from, filled in.
 *
 * Offered, never imposed: a template is only an editor with words already in
 * it. They come from the service because the assistant offers them too — asked
 * to set up a morning brief, it should propose what the plus button does.
 */
export interface RoutineTemplate {
  name: string
  instructions: string
  trigger: Trigger
  /** Why somebody would want this one. Drawn under the name. */
  note: string
  /** False for a template whose trigger needs something this vault has not got. */
  available: boolean
}
