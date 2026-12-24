import type { BriefSpec } from './briefs'
import type { AccountId, AreaId, RoutineId, TemplateId } from './ids'
import type { RichDoc } from './journal'
import type { ModelTier, ReasoningEffort } from './models'

// ── Templates ────────────────────────────────────────────────────────────
//
// One record for the journal, notes and meeting notes — `jatayu_core::
// template`. The body is Markdown: `{{date}}`, `{{weekday}}` and the rest are
// filled in for the day; headings are kept, and the text under one is
// guidance for whoever writes that section — the person in an entry or a
// note, the model in a meeting note.

/** Where a template is offered. */
export type TemplateUse = 'journal' | 'notes' | 'meetings'

export interface Template {
  id: TemplateId
  name: string
  /** Where it is offered. Empty: kept, offered nowhere. */
  uses: TemplateUse[]
  /** A title for the entry or note, placeholders allowed. Empty: untitled. */
  title: string
  body: string
  tags: string[]
  createdAt: string
  updatedAt: string
}

/** A template filled in for a day: what a new entry or note starts with. */
export interface RenderedTemplate {
  title: string
  body: RichDoc
  tags: string[]
}

/**
 * When a journal rule applies. Weekdays are ISO-numbered: 1 is Monday, 7 is
 * Sunday. `everyWeeks` counts from the week `from` falls in; empty `days`
 * there means every day of that week. `monthDay` and `nthWeekday` take -1 for
 * the last.
 */
export type When =
  | { kind: 'weekdays'; days: number[] }
  | { kind: 'everyWeeks'; every: number; from: string; days: number[] }
  | { kind: 'monthDay'; day: number }
  | { kind: 'nthWeekday'; nth: number; day: number }
  | { kind: 'yearDay'; month: number; day: number }

export interface TemplateRule {
  when: When
  template: TemplateId
}

/** Rules tried in order, first match wins; then the default; then blank. */
export interface JournalTemplates {
  default?: TemplateId | null
  rules?: TemplateRule[]
}

/**
 * Who the vault belongs to.
 *
 * The handful of things that do not change. Facts that do -- a move, a new
 * job -- are what the assistant's memory is for, and it writes those itself.
 * Nothing writes this: it is typed here, by hand, once. Read into every
 * prompt, which is why the field beneath it says so.
 */
export interface Profile {
  firstName: string
  lastName: string
  /** `YYYY-MM-DD`. The age in the prompt is computed from it. */
  born?: string | null
  /** Free text, not a closed set. Nothing branches on the value. */
  gender: string
  /** Roughly where they live. A city is the useful grain. */
  location: string
  /** Anything else worth knowing, in their own words. */
  about: string
  updatedAt?: string | null
}

/** A day of the week, in the spelling the wire uses. */
export type Weekday = 'mon' | 'tue' | 'wed' | 'thu' | 'fri' | 'sat' | 'sun'

/**
 * What sets a routine going.
 *
 * A tagged union rather than a bag of optional fields, because a clock time
 * with weekdays and a lead time before a meeting have nothing in common but
 * the word "when", and a routine has exactly one of them.
 */
export type Trigger =
  /** A time of day, on the given days. An empty list means every day. */
  | { type: 'schedule'; at: string; days: Weekday[]; dayOfMonth?: number | null }
  /** Before a calendar event starts. Answered by a query on each tick. */
  | { type: 'beforeEvent'; leadMinutes: number; areaId?: AreaId | null }
  /** Before a task falls due. Also a query. */
  | { type: 'taskDue'; leadDays: number }
  /** Never on its own. Run now, and nothing else. */
  | { type: 'manual' }

/**
 * Standing work: what the assistant does without being asked.
 *
 * A trigger, an instruction in the person's own words, and a switch. The
 * instructions are the prompt: nothing else about the conversation that set it
 * up survives.
 */
export interface Routine {
  id: RoutineId
  name: string
  instructions: string
  trigger: Trigger
  /**
   * Minutes past its moment that it will still run.
   *
   * A morning brief missed by six hours is not a morning brief; a weekly
   * review missed by a day still is. Past this the run is recorded as skipped
   * with a reason, rather than running late or saying nothing.
   */
  graceMinutes: number
  enabled: boolean
  /**
   * A person's routine, or one the application owns. A dream cannot be
   * deleted by hand, and its `instructions` are the person's paragraph added
   * to an app-owned prompt. Absent on a routine saved before dreaming existed.
   */
  kind?: RoutineKind
  /**
   * Where the result goes besides the app, and whether a run may ask while it
   * works. Absent on a routine saved before delivery existed, which stays in
   * the app.
   */
  delivery?: Delivery
  /**
   * Which of the three models a run is asked on (Settings → Models). Absent
   * is the medium one, the assistant's own.
   */
  model?: ModelTier | null
  /**
   * The most steps a run may take, 1 to 100. Absent is the assistant's own
   * ceiling, `AgentSettings.maxSteps`.
   */
  maxSteps?: number | null
  /** How hard the model thinks on a run, over its tier's setting. */
  effort?: ReasoningEffort | null
  lastRunAt?: string | null
  createdAt: string
  updatedAt: string
}

/**
 * Where a routine's result goes besides the app. Every run is kept in the app
 * whatever this says; this adds places.
 */
export interface Delivery {
  /** Ask on the phone while the run works -- approvals for what deletes or
   *  sends, and a question only they can answer. Read only with `phone`. */
  ask: boolean
  /** Ring the phone app with the result: the assistant says it and stays on
   *  the line for questions. Not answered, it is the missed call on the
   *  phone; no phone to ring, it goes as a notification, or by email.
   *  Read only with `phone`. */
  call?: boolean
  /** Email the result from this account to its own address. */
  email?: AccountId | null
  /** Send the result to the person's phone: the app's notification, which
   *  opens the run. Takes `ask` and `call` too. */
  phone?: boolean
}

/** One of the places a routine's result can go. */
export type DeliveredTo = 'email' | 'phone'

/** Where a run's result was sent, or why it could not be. */
export interface Delivered {
  to: DeliveredTo
  ok: boolean
  /** Where it went ("your phone", "me@example.com"), or why it did not. */
  detail: string
}

export const DREAM_SCOPES = ['day', 'week', 'month'] as const
/** How far back a dream reads: yesterday, the week, the month. */
export type DreamScope = (typeof DREAM_SCOPES)[number]

export type RoutineKind =
  | { type: 'custom' }
  | { type: 'dream'; scope: DreamScope }
  /** A daily brief the application owns -- see `docs/plans/briefs.md`. */
  | ({ type: 'brief' } & BriefSpec)
