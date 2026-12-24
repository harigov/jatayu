import type { Push } from './assistant-day'
import type { MedicationId } from './health'
import type { AreaId, GoalId, NoteId, SkillId, TaskId, TrackerId } from './ids'
import type { Point, Target } from './tracking'

// ── Purpose: areas and goals ─────────────────────────────────────────────
//
// An area is a part of your life; a goal is an outcome under one. Every
// record that represents effort can point at one of the two, and that pointer
// is what makes "where did my week go, by area" answerable. Areas were called
// roles until November 2026; see `jatayu_core::purpose` for what kept the
// old word.

/** A part of your life. A handful of these, changing about once a year. */
export interface Area {
  id: AreaId
  name: string
  /** `#rrggbb`. The axis colour of every balance chart, so it is identity. */
  color: string
  /** A short emoji or glyph. */
  icon: string
  notes: string
  /** Retired: kept for its history, gone from the pickers. */
  archived: boolean
  sortOrder: number
  createdAt: string
  updatedAt: string
}

/** An area with the two counts the sidebar draws under its name. */
export interface AreaInfo extends Area {
  goals: number
  open: number
}

export const GOAL_STATUSES = ['active', 'paused', 'done', 'dropped'] as const
export type GoalStatus = (typeof GOAL_STATUSES)[number]

/** Paused counts as open: it is on the books, just not this month. */
export function goalIsOpen(status: GoalStatus): boolean {
  return status === 'active' || status === 'paused'
}

/** An outcome you want, under an area. */
export interface Goal {
  id: GoalId
  /** Every goal belongs to exactly one area. */
  areaId: AreaId
  title: string
  notes: string
  status: GoalStatus
  /**
   * When you would like this to be true by. Soft, deliberately: nothing is
   * ever overdue against it and no notification is raised. A goal that
   * nagged would be a task.
   */
  horizon?: string | null
  sortOrder: number
  createdAt: string
  updatedAt: string
  completedAt?: string | null
  /** Why it matters, in the owner's words. */
  why?: string
  /** How much the assistant does for it; absent is `quiet`. */
  attention?: Attention
  /** What counts as on track: targets on trackers (the goal's metrics). */
  targets?: GoalTarget[]
  /** Weekly reviews, oldest first. Kept by the core on a whole save. */
  reviews?: GoalReview[]
  /** The plan, when there is one. Kept by the core on a whole save: change
   *  it with `saveGoalPlan`. */
  plan?: Plan | null
  /** Experiments run toward this goal. Kept by the core on a whole save. */
  experiments?: Experiment[]
  /** Legacy: only an unmigrated vault carries it. */
  drive?: Drive | null
}

/** How much the assistant does for a goal. `quiet` counts only; `nudge`
 *  writes sessions from the agreed plan, reminds and proposes; `push` also
 *  moves missed sessions on its own and chases. */
export type Attention = 'quiet' | 'nudge' | 'push'

/** A target on one of the goal's metrics -- `jatayu_core::plan::GoalTarget`. */
export interface GoalTarget {
  metric: TrackerId
  target: Target
  /** Points a day toward Karma, ±50. */
  karma?: number | null
}

/** A goal's plan: prose, facts it keeps current, guardrails, versions. */
export interface Plan {
  /** Markdown. */
  prose: string
  facts?: PlanFact[]
  factLog?: FactChange[]
  /** What the assistant must not do: "never more than 3 runs a week". */
  guardrails?: string
  skillId?: SkillId | null
  /** `YYYY-MM-DD`: how far ahead sessions are written. */
  plannedThrough?: string | null
  /** Earlier versions, oldest first. */
  versions?: PlanVersion[]
}

export interface PlanFact {
  key: string
  value: string
  /** `YYYY-MM-DD`. */
  on: string
}

export interface FactChange {
  on: string
  key: string
  from?: string | null
  to?: string | null
  reason: string
}

export interface PlanVersion {
  on: string
  prose: string
  guardrails: string
  reason: string
}

/** A change to a plan; what is absent stays. */
export interface PlanEdit {
  prose?: string
  guardrails?: string
  skillId?: SkillId
  reason: string
}

/** Does this change help? Kept on its goal. */
export interface Experiment {
  /** "x" and 8 hex characters, unique within the goal. */
  id: string
  question: string
  /** Outcome metrics; empty means the goal's target metrics. */
  measures?: TrackerId[]
  /** The one that decides, named when it starts; the rest are "also looked
   *  at". Absent on an experiment from before there was a choice. */
  deciding?: TrackerId | null
  exposure?: Exposure | null
  baseline: Baseline
  /** `YYYY-MM-DD`. */
  created: string
  /** The change began; absent while collecting a baseline. */
  started?: string | null
  checkBy: string
  changes?: ExperimentChange[]
  status: ExperimentStatus
  verdict?: Verdict | null
  /** The owner's call. */
  decision?: Decision | null
}

/** How it is known the change was kept up. */
export type Exposure =
  | { kind: 'tracker'; id: TrackerId }
  | { kind: 'medication'; id: MedicationId }
  | { kind: 'sessions' }

export type Baseline =
  { kind: 'window'; from: string; to: string } | { kind: 'collect'; days: number }

/** What the experiment changed, living in one place elsewhere. */
export type ExperimentChange =
  | { kind: 'planVersion'; on: string }
  | { kind: 'medication'; id: MedicationId }
  | { kind: 'task'; id: TaskId }

export type ExperimentStatus = 'collecting' | 'running' | 'concluded' | 'abandoned'

export interface Verdict {
  outcome: ExperimentOutcome
  text: string
  on: string
}

export type ExperimentOutcome = 'helped' | 'didNot' | 'inconclusive'
export type Decision = 'keep' | 'drop'

export interface ExperimentDraft {
  question: string
  measures?: TrackerId[]
  deciding?: TrackerId | null
  exposure?: Exposure | null
  baseline: Baseline
  checkBy: string
  changes?: ExperimentChange[]
}

export interface ExperimentUpdate {
  status?: ExperimentStatus | null
  verdict?: Verdict | null
  decision?: Decision | null
  checkBy?: string | null
  started?: string | null
}

export interface ExperimentRow {
  goalId: GoalId
  goalTitle: string
  experiment: Experiment
}

/** The numbers behind an experiment, worked out by the core. */
export interface ExperimentNumbers {
  experimentId: string
  before: DateSpan
  during: DateSpan
  measures: MeasureComparison[]
  exposure?: ExposureNumbers | null
  otherChanges: string[]
  /** Set when there is too little to say: fewer than 7 days, or the change
   *  kept on under 70% of days. */
  inconclusiveBecause?: string | null
}

export interface DateSpan {
  from: string
  to: string
}

export interface MeasureComparison {
  trackerId: TrackerId
  name: string
  unit: string
  before: Sample
  during: Sample
  change?: number | null
  /** The change over the pooled standard deviation. */
  effect?: number | null
  /** This is the measure the experiment is decided by. */
  decides?: boolean
  /** For a measure with a point per event: every meeting, one by one. */
  events?: EventComparison | null
}

/** A measure compared event by event: every meeting a point. */
export interface EventComparison {
  before: EventSample
  during: EventSample
  /** During's median less before's. */
  change?: number | null
  /** How much the same measure moved by itself, earlier on. */
  usual?: UsualChange | null
  /** The same change among events of one kind, seen on both sides. */
  alike: AlikeComparison[]
  /** What else was different about the events, in sentences. */
  elseChanged: string[]
  /** Too little to say either way, and why. */
  tooFew?: string | null
}

export interface EventSample {
  days: number
  median?: number | null
  /** The events, in order. */
  points: Point[]
}

/** The change set against the person's own past stretches of the same length. */
export interface UsualChange {
  /** Earlier pairs of neighbouring stretches there were to look at. */
  stretches: number
  /** How many of them moved as far as this change did, or further. */
  asBig: number
  /** How far they usually moved, without its direction. */
  typical: number
}

export interface AlikeComparison {
  /** "one-to-one meetings", "Design sync". */
  kind: string
  beforeEvents: number
  duringEvents: number
  before: number
  during: number
  change: number
}

export interface Sample {
  days: number
  mean?: number | null
  sd?: number | null
}

export interface ExposureNumbers {
  expected: number
  done: number
  ratio: number
}

/**
 * The assistant driving a goal: it agrees a plan with the owner, puts the
 * sessions in the calendar, checks in, reviews every week with a forecast,
 * and replans when a week slips.
 */
export interface Drive {
  /** `YYYY-MM-DD`. */
  since: string
  stage: DriveStage
  /** Why it matters to them, in their words. */
  why: string
  /** The weekly rhythm agreed: "three runs, long one on Sunday". */
  rhythm: string
  /** The skill followed while coaching it, if any. */
  skillId?: SkillId | null
  /** The note holding the plan, rewritten as it changes. */
  planNoteId?: NoteId | null
  /** How hard to push on this goal; absent is the assistant's own setting. */
  push?: Push | null
  /** Weekly reviews, oldest first. */
  reviews?: GoalReview[]
}

/** `kickoff` waits for the conversation that agrees the plan. */
export type DriveStage = 'kickoff' | 'underWay' | 'paused' | 'finished'

export interface GoalReview {
  /** `YYYY-MM-DD`. */
  on: string
  forecast: Forecast
  summary: string
  /** What changes next week. */
  next: string
}

export type Forecast = 'onTrack' | 'atRisk' | 'offTrack'

/** Where a driven goal stands, worked out from the vault. */
export interface GoalProgress {
  goalId: GoalId
  /** The plan's prose, if there is a plan. */
  plan?: string | null
  measures: MeasureLine[]
  /** This week's sessions: time blocks filed under the goal. */
  sessionsPlanned: number
  sessionsDone: number
  minutesPlanned: number
  minutesDone: number
  openTasks: number
  tasksDoneThisWeek: number
  /** Until the horizon; absent when there is none. Negative once past. */
  weeksLeft?: number | null
  lastReview?: GoalReview | null
}

export interface MeasureLine {
  trackerId: TrackerId
  name: string
  /** "2 of 3 sessions this week". */
  line: string
  standing?: string | null
  /** The check-in question, when this is read by asking. */
  question?: string | null
}

/**
 * What a record is *for*.
 *
 * Pointing at an area directly is not a degraded case of pointing at a goal:
 * a great deal of family life serves no particular outcome and is still the
 * thing you most want counted.
 */
export type Purpose = { type: 'goal'; id: GoalId } | { type: 'area'; id: AreaId }

export interface GoalQuery {
  areaId?: AreaId | null
  statuses?: GoalStatus[]
  horizonTo?: string | null
  limit?: number | null
}

/**
 * Minutes recorded against one purpose over a window.
 *
 * `purpose` absent is the unattributed row, which is always present. Most of
 * a life is not booked against anything, and a chart that dropped that share
 * would be flattering rather than useful.
 */
export interface PurposeMinutes {
  purpose?: Purpose | null
  actualMinutes: number
  plannedMinutes: number
  blocks: number
}

/**
 * Minutes of somebody else's meetings, by the area their calendar serves.
 *
 * Reported apart from `PurposeMinutes` rather than summed into it: an event
 * is a claim on an hour and a block is your record of one, and adding them
 * would double-count every meeting you also logged.
 */
export interface AreaEventMinutes {
  areaId?: AreaId | null
  minutes: number
  events: number
}

/** Both halves of the balance report, fetched together so they cannot disagree. */
export interface BalanceReport {
  purposes: PurposeMinutes[]
  events: AreaEventMinutes[]
}

/** What has happened against one goal, over all time. */
export interface GoalActivity {
  openTasks: number
  doneTasks: number
  projects: number
  actualMinutes: number
  entries: number
  readings: number
  items: number
  /** The most recent of everything above. What the Overview sorts by. */
  lastTouched?: string | null
}
