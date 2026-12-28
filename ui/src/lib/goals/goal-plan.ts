// What a goal's plan looks like in words, and the small rules the plan
// screens share: the attention dial, which shelf a goal is on, whether the
// plan needs more sessions written, and how an experiment's numbers read.
// Pure, so each rule has a test beside it.

import { activityName } from '../health/health'
import { describeRecurrence } from '../calendar/recurrence'
import { isOpen } from '../types'
import type {
  Activity,
  Attention,
  ExperimentStatus,
  Forecast,
  Goal,
  GoalId,
  ExperimentOutcome,
  Plan,
  Repeat,
  Task,
  WorkoutMeasure,
} from '../types'

export const FORECAST_LABELS: Record<Forecast, string> = {
  onTrack: 'On track',
  atRisk: 'At risk',
  offTrack: 'Off track',
}

/** The latest forecast a goal has been given, if it has had a review. */
export function latestForecast(goal: Goal): Forecast | null {
  const reviews = goal.reviews ?? []
  return reviews.length ? reviews[reviews.length - 1]!.forecast : null
}

// ── The attention dial ───────────────────────────────────────────────────

export const ATTENTIONS: readonly Attention[] = ['quiet', 'nudge', 'push']

/** The dial's name for a level; a goal that says nothing is Quiet. */
export function attentionLabel(a: Attention | undefined): string {
  if (a === 'push') return 'Push'
  if (a === 'nudge') return 'Nudge'
  return 'Quiet'
}

/** What a level means, in one plain sentence. */
export function attentionHelp(a: Attention | undefined): string {
  if (a === 'push') return 'Does what Nudge does, and follows up when sessions slip.'
  if (a === 'nudge') {
    return 'Jatayu schedules sessions from your plan, moves one you miss, and tells you.'
  }
  return 'Jatayu only counts. No sessions, no reminders.'
}

// ── Shelves and the plan's clock ─────────────────────────────────────────

/** A goal with a date is one being reached for; one without is kept up. */
export function shelfOf(goal: Goal): 'reaching' | 'keeping' {
  return goal.horizon ? 'reaching' : 'keeping'
}

/**
 * Whether the sessions the plan has written have run out: nothing planned
 * yet, or planned only up to a day already gone. No plan at all has nothing
 * to refresh.
 */
export function planNeedsRefresh(plan: Plan | null | undefined, today: string): boolean {
  if (!plan) return false
  return !plan.plannedThrough || plan.plannedThrough < today
}

/** The open sessions of one goal, due today or later, soonest first. */
export function upcomingSessions(tasks: Task[], goalId: GoalId, today: string): Task[] {
  return tasks
    .filter(
      (t) => t.session?.goalId === goalId && isOpen(t.status) && !!t.dueDate && t.dueDate >= today,
    )
    .sort(
      (a, b) =>
        a.dueDate!.localeCompare(b.dueDate!) ||
        // A session with no time of day comes after the ones that have one.
        (a.dueTime ?? '99').localeCompare(b.dueTime ?? '99') ||
        a.sortOrder - b.sortOrder,
    )
}

/** "Squat 5×5 @ 140 kg · Bench 5×5 @ 90 kg": a session's items on one line. */
export function sessionSummary(task: Task): string {
  return (task.session?.items ?? [])
    .map((i) => `${i.what} ${i.target}`.trim())
    .filter(Boolean)
    .join(' \u00b7 ')
}

// ── Experiments ──────────────────────────────────────────────────────────

const EXPERIMENT_STATUS_LABELS: Record<ExperimentStatus, string> = {
  collecting: 'Collecting days before',
  running: 'Running',
  concluded: 'Finished',
  abandoned: 'Stopped',
}

export function experimentStatusLabel(s: ExperimentStatus): string {
  return EXPERIMENT_STATUS_LABELS[s]
}

const OUTCOME_LABELS: Record<ExperimentOutcome, string> = {
  helped: 'It helped',
  didNot: 'It did not help',
  inconclusive: 'Inconclusive',
}

export function outcomeLabel(o: ExperimentOutcome): string {
  return OUTCOME_LABELS[o]
}

/**
 * How big a change was against the day-to-day spread, in words: "large effect
 * (0.9)". A small, medium and large effect start at 0.2, 0.5 and 0.8; under
 * 0.2 there is nothing to call an effect. Nothing at all when there is no
 * number.
 */
export function formatEffect(effect: number | null | undefined): string {
  if (effect == null || !Number.isFinite(effect)) return ''
  const size = Math.abs(effect)
  const word = size >= 0.8 ? 'large' : size >= 0.5 ? 'medium' : size >= 0.2 ? 'small' : 'no clear'
  // Rounded on the size, so a fall and a rise of the same amount read alike.
  const shown = (Math.round(size * 10) / 10).toFixed(1)
  return `${word} effect (${effect < 0 && shown !== '0.0' ? '\u2212' : ''}${shown})`
}

// ── Repeats ──────────────────────────────────────────────────────────────

/** How a to-do comes back: "Every Monday", "3 days after done". */
export function repeatLabel(r: Repeat | null | undefined): string {
  if (!r) return ''
  if (r.every.kind === 'sinceLastDone') {
    const n = r.every.days
    return `${n} ${n === 1 ? 'day' : 'days'} after done`
  }
  // "Every week on Monday" reads better as "Every Monday".
  return describeRecurrence(r.every.rule).replace(/^Every week on /, 'Every ')
}

// ── Messages that start a conversation about a goal ──────────────────────

// Both say "goal" on purpose: the word is what brings the assistant's goal
// tools into the conversation from its first step.
export function kickoffMessage(goal: Goal): string {
  return `Let’s make a plan for my goal \u201c${goal.title}\u201d.`
}

export function talkMessage(goal: Goal): string {
  return `Let’s talk about my goal \u201c${goal.title}\u201d: how it is going, and whether the plan still fits.`
}

// ── Measuring by workouts ────────────────────────────────────────────────

/** The activities a workouts measure can be narrowed to, running first. */
export const WORKOUT_ACTIVITIES: Activity[] = [
  'running',
  'walking',
  'hiking',
  'cycling',
  'swimming',
  'rowing',
  'strength_training',
  'yoga',
  'pilates',
  'flexibility',
  'hiit',
  'dance',
  'martial_arts',
  'tennis',
  'soccer',
  'basketball',
  'golf',
]

export const WORKOUT_MEASURES: { id: WorkoutMeasure; label: string; unit: string }[] = [
  { id: 'sessions', label: 'Sessions', unit: '' },
  { id: 'minutes', label: 'Minutes', unit: 'min' },
  { id: 'kilometres', label: 'Kilometres', unit: 'km' },
]

/** "Running from Health", "Workouts from Health": a name for what is counted. */
export function workoutsName(activity: Activity | null | undefined): string {
  return activity ? `${activityName(activity)} from Health` : 'Workouts from Health'
}

/**
 * How many days to collect before a change, as offered and at the fewest. A
 * measure compared meeting by meeting has to have meetings on 10 days on each
 * side before anything is said.
 */
export function baselineDays(byTheMeeting: boolean): { usual: number; least: number } {
  return byTheMeeting ? { usual: 21, least: 10 } : { usual: 7, least: 3 }
}
