// The words and numbers of a session, for every surface that shows one: the
// pane, the pill in the top bar, the strip on a phone. Pure, and checked by
// `scripts/sessions-words.test.mjs`.

import { dateFormat } from '../format'
import { toDisplay } from '../health/health'
import type { IconName } from '../icons'
import { daysApart, isoDate } from '../time'
import type {
  Amount,
  Exercise,
  HealthUnits,
  SessionLook,
  SessionsOverview,
  Sitting,
  SittingFrom,
  SittingId,
  Startable,
  Step,
  TimeBlock,
  TodayExercise,
  TodayStep,
} from '../types'
import { isWorkingSet, overAt, same, second } from './sitting'

/** The unit weights are read in: `health.liftingUnit`. */
export type WeightUnitWords = string

export function lookOf(look: SessionLook): { icon: IconName; color: string; label: string } {
  return LOOKS[look] ?? LOOKS.other
}

const LOOKS: Record<SessionLook, { icon: IconName; color: string; label: string }> = {
  workout: { icon: 'dumbbell', color: 'var(--app-health)', label: 'Workout' },
  stretch: { icon: 'heart-pulse', color: 'var(--app-health)', label: 'Stretch' },
  windDown: { icon: 'moon', color: 'var(--app-journal)', label: 'Wind down' },
  focus: { icon: 'target', color: 'var(--app-overview)', label: 'Focus' },
  review: { icon: 'compass', color: 'var(--app-assistant)', label: 'Review' },
  checklist: { icon: 'check', color: 'var(--app-todo)', label: 'Checklist' },
  clock: { icon: 'clock', color: 'var(--app-calendar)', label: 'Clock' },
  other: { icon: 'list', color: 'var(--app-library)', label: 'Session' },
}

// ── Clocks ──────────────────────────────────────────────────────────────

/** How long it has gone on, pauses left out. */
export function elapsedSeconds(s: Sitting, nowMs: number): number {
  const end = second(s.endedAt ?? s.pausedAt ?? overAt(s, nowMs))
  return Math.max(0, end - second(s.startedAt) - s.pausedSeconds)
}

/** Seconds left on the current step's clock, never below 0, and never more
 *  than the whole of it while it has yet to begin. */
export function clockLeft(s: Sitting, nowMs: number): number | null {
  if (!s.clock) return null
  const left = second(s.clock.endsAt) - second(s.pausedAt ?? nowMs)
  return Math.min(s.clock.seconds, Math.max(0, left))
}

/** Seconds until the clock of the step begins to count: the moment there is to
 *  get into a stretch. Null once it has, or with no clock. */
export function leadLeft(s: Sitting, nowMs: number): number | null {
  if (!s.clock) return null
  const lead = second(s.clock.startedAt) - second(s.pausedAt ?? nowMs)
  return lead > 0 ? lead : null
}

/** Seconds past its end, for a step that waits to be ended. */
export function overBy(s: Sitting, nowMs: number): number | null {
  if (!s.clock || currentStep(s)?.kind === 'rest') return null
  const past = second(s.pausedAt ?? nowMs) - second(s.clock.endsAt)
  return past > 0 ? past : null
}

/** "2:14", "1:02:14". */
export function clockWords(seconds: number): string {
  const whole = Math.max(0, Math.floor(seconds))
  const [h, m, s] = [Math.floor(whole / 3600), Math.floor(whole / 60) % 60, whole % 60]
  const two = (n: number) => String(n).padStart(2, '0')
  return h > 0 ? `${h}:${two(m)}:${two(s)}` : `${m}:${two(s)}`
}

// ── What a step is ──────────────────────────────────────────────────────

function currentStep(s: Sitting): Step | undefined {
  return s.steps.find((step) => step.id === s.current)
}

function weightWords(kg: number, unit: WeightUnitWords): string {
  const shown = toDisplay('weight', kg, { weight: unit } as HealthUnits)
  return `${Math.round(shown * 10) / 10} ${unit}`
}

function timeWords(seconds: number): string {
  return seconds < 120 ? `${seconds} s` : clockWords(seconds)
}

function distanceWords(metres: number): string {
  return metres < 1000 ? `${Math.round(metres)} m` : `${Math.round(metres / 10) / 100} km`
}

/** "60 kg × 5", "45 s", "5 km". */
export function amountWords(a: Amount, unit: WeightUnitWords): string {
  const time = a.seconds === undefined ? '' : timeWords(a.seconds)
  const distance = a.metres === undefined ? '' : distanceWords(a.metres)
  if (a.weightKg !== undefined) {
    const times = a.reps?.toString() ?? (time || distance)
    return [weightWords(a.weightKg, unit), times].filter(Boolean).join(' × ')
  }
  if (a.reps !== undefined) return `${a.reps} ${a.reps === 1 ? 'rep' : 'reps'}`
  return [distance, time].filter(Boolean).join(' · ')
}

/** "Squat", "Rest", "Focus". */
export function stepTitle(_s: Sitting, step: Step): string {
  return step.what
}

/** The first set that counts still to come, while warming up for it or resting
 *  from doing so. */
export function workingAhead(s: Sitting): Step | undefined {
  const now = currentStep(s)
  if (!now?.warmup) return undefined
  return s.steps.find(
    (step) => step.exercise === now.exercise && isWorkingSet(step) && step.state === 'waiting',
  )
}

/** "Set 3 of 5", "Warm-up 2 of 3", "Left side", "Round 2 of 4", "4 of 6", or
 *  nothing for a lone step. As `count_words` in the vault's `cards.rs`. */
export function stepPlace(s: Sitting, step: Step): string {
  if (step.warmup && step.kind === 'set') {
    return step.of > 1 ? `Warm-up ${step.n} of ${step.of}` : 'Warm-up'
  }
  const work = s.steps.filter((other) => other.kind !== 'rest' && !other.warmup)
  const at = work.findIndex((other) => other.id === step.id)
  const listed = work.length > 1 && at >= 0 ? `${at + 1} of ${work.length}` : ''
  if (step.kind === 'rest') return step.of > 1 ? `Round ${step.n} of ${step.of}` : ''
  // One with no other to be counted against is counted by its place.
  if (step.of <= 1 && !listed) return ''
  if (step.kind === 'set') {
    // "Left side" says which of two it is.
    if (step.how) return step.of === 2 ? step.how : `${step.how}, set ${step.n} of ${step.of}`
    return step.of > 1 ? `Set ${step.n} of ${step.of}` : listed
  }
  return step.of > 1 ? `Round ${step.n} of ${step.of}` : listed
}

/** "2 of 15 sets done", "4 of 6 steps done". */
export function progressWords(s: Sitting): string {
  const work = s.steps.filter((step) => step.kind !== 'rest' && !step.warmup)
  const done = work.filter((step) => step.state === 'done').length
  const noun = work.every((step) => step.kind === 'set') ? 'set' : 'step'
  return `${done} of ${work.length} ${noun}${work.length === 1 ? '' : 's'} done`
}

export function pillWords(
  s: Sitting,
  nowMs: number,
  unit: WeightUnitWords,
): { title: string; note: string; action: 'done' | 'skipRest' | 'finish' | 'stop' } {
  const step = currentStep(s)
  const left = clockLeft(s, nowMs)
  const paused = s.pausedAt ? 'paused' : ''
  const join = (...words: string[]) => words.filter(Boolean).join(' · ')
  if (s.look === 'clock') {
    const over = overBy(s, nowMs)
    const time =
      over !== null ? `+${clockWords(over)}` : clockWords(left ?? elapsedSeconds(s, nowMs))
    return { title: s.name, note: join(time, paused), action: 'stop' }
  }
  if (!step) return { title: s.name, note: 'All done', action: 'finish' }
  if (step.kind === 'rest') {
    return { title: step.what, note: join(clockWords(left ?? 0), paused), action: 'skipRest' }
  }
  const over = overBy(s, nowMs)
  const lead = leadLeft(s, nowMs)
  const time =
    lead !== null
      ? `get into place ${clockWords(lead)}`
      : over !== null
        ? `+${clockWords(over)}`
        : left !== null
          ? clockWords(left)
          : ''
  const place = stepPlace(s, step).toLowerCase()
  const amount = step.kind === 'set' && step.amount ? amountWords(step.amount, unit) : ''
  return { title: step.what, note: join(time, place, amount, paused), action: 'done' }
}

// ── What a row in the list says ─────────────────────────────────────────

/** "6 PM", "9:30 PM". */
function timeOfDayWords(hms: string): string {
  const [h = 0, m = 0] = hms.split(':').map(Number)
  const at = new Date()
  at.setHours(h, m, 0, 0)
  return dateFormat({ hour: 'numeric', minute: m ? '2-digit' : undefined }).format(at)
}

/** To the next five minutes once it is past ten: nothing takes 47 of them. */
function aboutWords(seconds: number): string {
  const exact = Math.max(1, Math.round(seconds / 60))
  const minutes = exact < 10 ? exact : Math.ceil(exact / 5) * 5
  if (minutes < 60) return `about ${minutes} min`
  const rest = minutes % 60
  return `about ${Math.floor(minutes / 60)} h${rest ? ` ${rest} min` : ''}`
}

function lastDoneWords(lastDone: string, todayIso: string): string {
  const day = isoDate(new Date(lastDone))
  const ago = daysApart(day, todayIso)
  if (ago <= 0) return 'last done today'
  if (ago === 1) return 'last done yesterday'
  const format: Intl.DateTimeFormatOptions =
    ago < 7 ? { weekday: 'long' } : { month: 'short', day: 'numeric' }
  return `last done ${dateFormat(format).format(new Date(lastDone))}`
}

/** A name in the middle of a list, without its capital unless it is one. */
function inList(name: string, index: number): string {
  const next = name.charAt(1)
  return index > 0 && next !== next.toUpperCase()
    ? name.charAt(0).toLowerCase() + name.slice(1)
    : name
}

/** "6 PM · about 50 min", "4 × 25 min, with breaks", "7 steps · last done Sunday". */
export function rowWords(row: Startable, todayIso: string): string {
  const exercises = row.exercises ?? []
  const about = row.seconds ? aboutWords(row.seconds) : ''
  const steps =
    row.rounds > 1
      ? `${row.rounds} rounds of ${row.steps} ${row.steps === 1 ? 'step' : 'steps'}`
      : row.steps > 1
        ? `${row.steps} steps`
        : ''
  if (row.time) {
    const count = exercises.length > 0 ? '' : steps
    return [timeOfDayWords(row.time), count, about].filter(Boolean).join(' · ')
  }
  if (exercises.length > 0) return exercises.map(inList).join(', ')
  if (row.rounds > 1 && row.eachSeconds) {
    const worked = row.rounds * row.steps * row.eachSeconds
    const breaks = (row.seconds ?? 0) > worked ? ', with breaks' : ''
    return `${row.rounds} × ${Math.round(row.eachSeconds / 60)} min${breaks}`
  }
  const last = row.lastDone ? lastDoneWords(row.lastDone, todayIso) : ''
  return [steps, last || about].filter(Boolean).join(' · ')
}

// ── Weights ─────────────────────────────────────────────────────────────

/** "Up from 80 kg: every rep was made last time". */
export function whyWords(e: Exercise, unit: WeightUnitWords): string {
  const why = e.why
  if (!why) return ''
  const last = weightWords(why.lastKg, unit)
  switch (why.kind) {
    case 'up':
      return `Up from ${last}: every rep was made last time`
    case 'again':
      return `${last} again: ${why.short} ${why.short === 1 ? 'rep' : 'reps'} short last time`
    case 'stuck':
      return `${last} again: it has been missed three times in a row`
    case 'lastTime':
      return `${last} is what you lifted last time`
  }
}

/** "Lighter today. Next time starts from 80 kg again." Nothing on a day as
 *  planned. */
export function easedWords(s: Sitting, unit: WeightUnitWords): string {
  const eased = (s.exercises ?? []).filter((e) => e.eased)
  const here = currentStep(s)?.exercise
  const one = eased.find((e) => e.id === here) ?? eased[0]
  if (!one) return ''
  const planned = one.planned.weightKg
  return planned === undefined
    ? 'Lighter today. Next time is as planned.'
    : `Lighter today. Next time starts from ${weightWords(planned, unit)} again.`
}

// ── Changing today ──────────────────────────────────────────────────────

/** What somebody came to "Change today" to do; `null` for no one thing. */
export type Intent = { type: 'swap'; exercise: number } | { type: 'add' } | { type: 'short' } | null

/** A step and the break after it, which goes where the step goes. */
export interface TodayItem {
  step: TodayStep
  rest?: TodayStep
}

export type TodayPreset = 'planned' | 'lighter' | 'fewer' | 'short'

/** What is on the change screen for one sitting, not used yet. */
export interface TodayDraft {
  sitting: SittingId
  preset: TodayPreset | null
  exercises: TodayExercise[]
  items: TodayItem[]
  /** A step being typed, to be added. */
  adding: string
  /** How somebody says they feel, and what came back. */
  feel: string
  said: string
}

/** The exercises as they are, with what their sets still to come ask: what a
 *  change for today starts from. Their warm-ups are left to follow. */
export function todayExercises(s: Sitting): TodayExercise[] {
  return (s.exercises ?? []).map((e) => {
    const sets = s.steps.filter((step) => isWorkingSet(step) && step.exercise === e.id)
    const amount = (sets.find((step) => step.state === 'waiting') ?? sets.at(-1))?.amount
    const { id, name, exercise, measure } = e
    return { id, name, exercise, measure, sets: sets.length, ...amount }
  })
}

// ── What is started from where ──────────────────────────────────────────

export function sameFrom(a: SittingFrom, b: SittingFrom): boolean {
  return same(a, b)
}

/** A saved session or workout with exactly this name, ignoring case. */
export function sessionForTitle(title: string, overview: SessionsOverview): SittingFrom | null {
  const wanted = title.trim().toLowerCase()
  if (!wanted) return null
  const row = overview.saved.find((r) => r.name.trim().toLowerCase() === wanted)
  return row?.from ?? null
}

/** What a block of time starts: its task, else a saved one with its title,
 *  else a clock on what it is for. */
export function fromForBlock(block: TimeBlock, overview: SessionsOverview): SittingFrom {
  if (block.subject.type === 'task') return { type: 'task', id: block.subject.id }
  return (
    sessionForTitle(block.title, overview) ?? {
      type: 'clock',
      subject: block.subject,
      ...(block.title ? { title: block.title } : {}),
    }
  )
}
