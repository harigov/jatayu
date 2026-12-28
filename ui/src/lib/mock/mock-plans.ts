// The mock backend's goal plans and experiments: `jatayu_core::vault::plans`
// and `vault::experiments`, standing in.
//
// The goals are in `mock.ts`; this holds nothing of its own, and changes a
// goal through the reader and writer `connectMockGoals` is given. It answers
// `goal_progress` from the tasks and blocks filed under the goal and from its
// plan, the owner's plan edits (which the core keeps as versions), the
// experiments and their numbers, and `mockMeasureDays` from the same tasks
// and from the mock's workouts.

import { reduceValues } from '../trackers/measures'
import { mockHealth } from './mock-health'
import { MOCK_LAPTOP_MIC, mockTrackerPoints } from './mock-measures'
import { addDays } from '../time'
import type {
  Activity,
  Adherence,
  EventComparison,
  EventSample,
  Experiment,
  ExperimentDraft,
  ExperimentNumbers,
  ExperimentRow,
  ExperimentUpdate,
  Goal,
  GoalId,
  GoalProgress,
  MeasureComparison,
  MeasureLine,
  Plan,
  Point,
  Sample,
  Task,
  TimeBlock,
  Tracker,
  TrackerDay,
  Workout,
} from '../types'
import { VaultError } from '../types'

export const MOCK_PLANS_COMMANDS: ReadonlySet<string> = new Set([
  'save_goal_plan',
  'start_experiment',
  'update_experiment',
  'experiment_numbers',
  'list_experiments',
  'goal_progress',
])

/** The limits the core holds a plan to: `plan::MAX_*`. */
const MAX_PLAN_CHARS = 8000
const MAX_GUARDRAILS_CHARS = 1000
const MAX_PLAN_VERSIONS = 30
const MAX_QUESTION_CHARS = 300
/** Fewer days than this on either side is too little to say anything. */
const MIN_DAYS = 7
/** The share of days the change must have been kept on. */
const MIN_EXPOSURE = 0.7

interface GoalStore {
  all(): Goal[]
  put(goal: Goal): void
  /** Tasks filed under a goal, or (with no id) every task. */
  tasks?(goalId: GoalId | null): Task[]
  /** The session tasks of a goal, whatever they are filed under. */
  sessions?(goalId: GoalId): Task[]
  /** Blocks filed under a goal: its sessions. */
  blocks?(goalId: GoalId): TimeBlock[]
  /** The trackers that measure a goal. */
  measures?(goalId: GoalId): Tracker[]
  /** One tracker, live or retired. */
  tracker?(id: string): Tracker | undefined
  /** A tracker's days between two dates, recorded and derived alike. */
  trackerDays?(trackerId: string, from: string, to: string): TrackerDay[]
}

let store: GoalStore = { all: () => [], put: () => {} }

/** Called once by `mock.ts`, which owns the goals. */
export function connectMockGoals(goals: GoalStore): void {
  store = goals
}

function goalOf(id: GoalId): Goal {
  const goal = store.all().find((g) => g.id === id)
  if (!goal) throw new VaultError('not_found', 'That goal is gone.')
  return goal
}

function localDay(d: Date): string {
  const p = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`
}

/** Monday of this week, local. */
function weekStart(): Date {
  const d = new Date()
  d.setHours(0, 0, 0, 0)
  d.setDate(d.getDate() - ((d.getDay() + 6) % 7))
  return d
}

const minutesOf = (b: TimeBlock) =>
  Math.max(0, Math.round((Date.parse(b.end) - Date.parse(b.start)) / 60_000))

function measureLine(
  tracker: Tracker,
  days: Map<string, number>,
  weekFrom: string,
  weeklyMin: number | null | undefined,
): MeasureLine {
  let sum = 0
  for (const [date, value] of days) if (date >= weekFrom) sum += value
  const unit = tracker.unit ? ` ${tracker.unit}` : ''
  const min = weeklyMin
  const line = min != null ? `${sum} of ${min}${unit} this week` : `${sum}${unit} this week`
  return {
    trackerId: tracker.id,
    name: tracker.name,
    line,
    standing: min != null ? (sum >= min ? 'Done for the week' : 'Still to come') : null,
    question: tracker.question ?? null,
  }
}

/** A session task of this goal still to do, or done and not yet gone. */
const isOpenTask = (t: Task) => t.status !== 'done' && t.status !== 'cancelled'

function progressOf(goal: Goal): GoalProgress {
  const from = localDay(weekStart())
  const now = Date.now()
  const blocks = store.blocks?.(goal.id) ?? []
  const week = blocks.filter(
    (b) => b.localDate >= from && b.localDate <= localDay(new Date(now + 6 * 864e5)),
  )
  const sessions = (store.sessions?.(goal.id) ?? []).filter(
    (t) => t.dueDate && t.dueDate >= from && t.dueDate <= localDay(new Date(now + 6 * 864e5)),
  )
  const doneSessions = sessions.filter((t) => t.status === 'done')
  const planned = [...week]
  const done = week.filter((b) => b.kind === 'actual' || Date.parse(b.end) < now)
  // The goal's sessions are tasks, and their blocks are among the week's
  // blocks already, so a session counts once: by its block when it has one.
  const blocked = new Set(week.map((b) => (b.subject.type === 'task' ? b.subject.id : '')))
  const unplaced = sessions.filter((t) => !blocked.has(t.id))
  const unplacedDone = doneSessions.filter((t) => !blocked.has(t.id))
  const tasks = (store.tasks?.(goal.id) ?? []).filter((t) => !t.session)
  const open = tasks.filter(isOpenTask).length
  const finished = tasks.filter((t) => t.completedAt && t.completedAt.slice(0, 10) >= from).length
  const horizon = goal.horizon ? Date.parse(goal.horizon) : null
  const reviews = goal.reviews ?? []
  const minutesOfSession = (t: Task) => t.estimateMinutes ?? 0
  const weeklyMin = (id: string) =>
    (goal.targets ?? []).find((t) => t.metric === id && t.target.per === 'week')?.target.min
  const measured = (store.measures?.(goal.id) ?? []).filter(
    (t) => !!t.question || (goal.targets ?? []).some((g) => g.metric === t.id),
  )
  const targeted = (goal.targets ?? [])
    .map((g) => store.tracker?.(g.metric))
    .filter((t): t is Tracker => !!t && !measured.some((m) => m.id === t.id))
  return {
    goalId: goal.id,
    plan: goal.plan?.prose || null,
    measures: [...measured, ...targeted].map((t) =>
      measureLine(t, mockMeasureDays(t), from, weeklyMin(t.id)),
    ),
    sessionsPlanned: planned.length + unplaced.length,
    sessionsDone: done.length + unplacedDone.length,
    minutesPlanned:
      planned.reduce((n, b) => n + minutesOf(b), 0) +
      unplaced.reduce((n, t) => n + minutesOfSession(t), 0),
    minutesDone:
      done.reduce((n, b) => n + minutesOf(b), 0) +
      unplacedDone.reduce((n, t) => n + minutesOfSession(t), 0),
    openTasks: open,
    tasksDoneThisWeek: finished,
    weeksLeft: horizon == null ? null : Math.round((horizon - now) / (7 * 864e5)),
    lastReview: reviews.length ? reviews[reviews.length - 1] : null,
  }
}

// ── The owner's plan edit ────────────────────────────────────────────────

function savePlan(goal: Goal, args: Record<string, unknown>): Goal {
  const today = localDay(new Date())
  const reason = typeof args.reason === 'string' ? args.reason.trim() : ''
  if (!reason) throw new VaultError('invalid', 'Say why the plan changes.')
  const prose = typeof args.prose === 'string' ? args.prose : undefined
  const guardrails = typeof args.guardrails === 'string' ? args.guardrails : undefined
  if (prose !== undefined && prose.length > MAX_PLAN_CHARS) {
    throw new VaultError('invalid', `A plan is at most ${MAX_PLAN_CHARS} characters.`)
  }
  if (guardrails !== undefined && guardrails.length > MAX_GUARDRAILS_CHARS) {
    throw new VaultError('invalid', `Guardrails are at most ${MAX_GUARDRAILS_CHARS} characters.`)
  }
  const old: Plan = goal.plan ?? { prose: '', facts: [], factLog: [], guardrails: '', versions: [] }
  const nextProse = prose ?? old.prose
  const nextGuardrails = guardrails ?? old.guardrails ?? ''
  if (nextProse === old.prose && nextGuardrails === (old.guardrails ?? '')) return goal
  // A version is what the plan was before this edit; a plan with nothing in it
  // yet has no past to keep.
  const keep = old.prose || old.guardrails
  const versions = [
    ...(old.versions ?? []),
    ...(keep ? [{ on: today, prose: old.prose, guardrails: old.guardrails ?? '', reason }] : []),
  ].slice(-MAX_PLAN_VERSIONS)
  const next: Goal = {
    ...goal,
    plan: { ...old, prose: nextProse, guardrails: nextGuardrails, versions },
    updatedAt: new Date().toISOString(),
  }
  store.put(next)
  return next
}

// ── Experiments ──────────────────────────────────────────────────────────

let experimentSeq = 0

function experimentId(goal: Goal): string {
  for (;;) {
    experimentSeq += 1
    const id = `x${experimentSeq.toString(16).padStart(8, '0')}`
    if (!(goal.experiments ?? []).some((e) => e.id === id)) return id
  }
}

function startExperiment(goal: Goal, draft: ExperimentDraft): Experiment {
  const today = localDay(new Date())
  const question = draft.question.trim()
  if (!question) throw new VaultError('invalid', 'An experiment needs a question.')
  if (question.length > MAX_QUESTION_CHARS) {
    throw new VaultError('invalid', `A question is at most ${MAX_QUESTION_CHARS} characters.`)
  }
  if (draft.checkBy < today) throw new VaultError('invalid', 'Check by a day that has not gone.')
  const baseline = draft.baseline
  if (baseline.kind === 'window' && baseline.from > baseline.to) {
    throw new VaultError('invalid', 'The baseline window ends before it starts.')
  }
  if (baseline.kind === 'collect' && baseline.days < 1) {
    throw new VaultError('invalid', 'Collect the baseline for at least a day.')
  }
  for (const id of draft.measures ?? []) {
    if (!store.tracker?.(id)) throw new VaultError('not_found', 'That measure is gone.')
  }
  const deciding = draft.deciding ?? draft.measures?.[0] ?? null
  if (deciding && store.tracker?.(deciding)?.source?.type === 'measure') {
    const span =
      baseline.kind === 'collect' ? baseline.days : daysBetween(baseline.from, baseline.to) + 1
    if (span < MIN_EVENT_DAYS) {
      throw new VaultError(
        'invalid',
        `the measure that decides needs events on ${MIN_EVENT_DAYS} different days before the ` +
          'change: collect for about three weeks, or take a window that long already recorded',
      )
    }
  }
  const experiment: Experiment = {
    id: experimentId(goal),
    question,
    measures: draft.measures ?? [],
    deciding,
    exposure: draft.exposure ?? null,
    baseline,
    created: today,
    // A window of earlier days is the baseline already: the change begins now.
    started: baseline.kind === 'window' ? today : null,
    checkBy: draft.checkBy,
    changes: draft.changes ?? [],
    status: baseline.kind === 'window' ? 'running' : 'collecting',
    verdict: null,
    decision: null,
  }
  store.put({ ...goal, experiments: [...(goal.experiments ?? []), experiment] })
  return experiment
}

function updateExperiment(goal: Goal, id: string, change: ExperimentUpdate): Experiment {
  const old = (goal.experiments ?? []).find((e) => e.id === id)
  if (!old) throw new VaultError('not_found', 'That experiment is gone.')
  const next: Experiment = { ...old }
  if (change.started != null) next.started = change.started
  if (change.checkBy != null) next.checkBy = change.checkBy
  if (change.verdict) {
    next.verdict = change.verdict
    if (!change.status) next.status = 'concluded'
  }
  if (change.status) {
    // A concluded or abandoned experiment is over; only the person's keep or
    // drop may follow it.
    if (old.status === 'concluded' || old.status === 'abandoned') {
      if (change.status !== old.status) {
        throw new VaultError('invalid', 'That experiment is over.')
      }
    }
    next.status = change.status
    if (change.status === 'running' && !next.started) next.started = localDay(new Date())
  }
  if (change.decision) {
    if (next.status !== 'concluded') {
      throw new VaultError('invalid', 'Decide once the experiment has a verdict.')
    }
    next.decision = change.decision
  }
  store.put({
    ...goal,
    experiments: (goal.experiments ?? []).map((e) => (e.id === id ? next : e)),
  })
  return next
}

function mean(values: number[]): number | null {
  return values.length ? values.reduce((a, b) => a + b, 0) / values.length : null
}

/** Mean and sample standard deviation over the days that have a value. */
function sample(values: number[]): Sample {
  const m = mean(values)
  if (m == null) return { days: 0, mean: null, sd: null }
  const sd =
    values.length < 2
      ? null
      : Math.sqrt(values.reduce((n, v) => n + (v - m) ** 2, 0) / (values.length - 1))
  return { days: values.length, mean: m, sd }
}

/** The effect: the change over the pooled sd, left out when it means nothing. */
function effectOf(before: Sample, during: Sample): number | null {
  if (before.days < 2 || during.days < 2 || before.mean == null || during.mean == null) return null
  const a = before.sd ?? 0
  const b = during.sd ?? 0
  const pooled = Math.sqrt(
    ((before.days - 1) * a * a + (during.days - 1) * b * b) / (before.days + during.days - 2),
  )
  return pooled > 0 ? (during.mean - before.mean) / pooled : null
}

function daysIn(tracker: Tracker, from: string, to: string): number[] {
  if (to < from) return []
  const rows = store.trackerDays?.(tracker.id, from, to) ?? []
  return rows
    .filter((d) => d.date >= from && d.date <= to && d.count > 0)
    .map((d) => (tracker.kind === 'scale' ? d.sum / d.count : d.sum))
}

/** Too few meetings on a side, or days of them, to say anything either way. */
const MIN_EVENTS = 10
const MIN_EVENT_DAYS = 10
/** Earlier pairs of stretches needed to say what is usual. */
const MIN_PAIRS = 6

function median(points: Point[]): number | null {
  return reduceValues(
    points.map((p) => p.value),
    'median',
  )
}

function eventSample(points: Point[]): EventSample {
  return { days: new Set(points.map((p) => p.date)).size, median: median(points), points }
}

/** The difference of two medians, where both are there. */
function moved(before: Point[], during: Point[]): number | null {
  const a = median(before)
  const b = median(during)
  return a == null || b == null ? null : b - a
}

/** `jatayu_core::measure::compare`, much simplified. */
function eventsOf(
  tracker: Tracker,
  before: { from: string; to: string },
  during: { from: string; to: string },
): EventComparison {
  const read = (from: string, to: string) => (to < from ? [] : mockTrackerPoints(tracker, from, to))
  const a = read(before.from, before.to)
  const b = read(during.from, during.to)
  const change = moved(a, b)

  // Earlier pairs of neighbouring stretches, each as long as the one since.
  const length = Math.max(1, daysBetween(during.from, during.to) + 1)
  const moves: number[] = []
  for (let k = 1; k <= 14; k++) {
    const end = addDays(before.to, -(k - 1) * length)
    const middle = addDays(end, -length)
    const by = moved(read(addDays(middle, 1 - length), middle), read(addDays(middle, 1), end))
    if (by != null) moves.push(Math.abs(by))
  }
  const usual =
    change == null || moves.length < MIN_PAIRS
      ? null
      : {
          stretches: moves.length,
          asBig: moves.filter((m) => m >= Math.abs(change)).length,
          typical: moves.reduce((n, m) => n + m, 0) / moves.length,
        }

  const oneToOne = (p: Point) =>
    p.context?.group?.type === 'text' && p.context.group.value === 'one-to-one'
  const ones = [a.filter(oneToOne), b.filter(oneToOne)] as const
  const by = moved(ones[0], ones[1])
  const share = (points: Point[], of: (p: Point) => boolean) =>
    points.length ? Math.round((points.filter(of).length / points.length) * 100) : 0
  const onLaptop = (p: Point) =>
    p.context?.mic?.type === 'text' && p.context.mic.value === MOCK_LAPTOP_MIC
  const elseChanged = (
    [
      [onLaptop, `on the microphone “${MOCK_LAPTOP_MIC}”`],
      [oneToOne, 'one-to-ones'],
    ] as const
  ).flatMap(([of, what]) => {
    const was = share(a, of)
    const is = share(b, of)
    if (!a.length || !b.length || Math.abs(is - was) < 20) return []
    return [`${is > was ? 'More' : 'Fewer'} of them were ${what}: ${is}%, from ${was}%.`]
  })
  const short = (points: Point[], side: string) =>
    points.length < MIN_EVENTS
      ? `fewer than ${MIN_EVENTS} meetings ${side}`
      : new Set(points.map((p) => p.date)).size < MIN_EVENT_DAYS
        ? `meetings on fewer than ${MIN_EVENT_DAYS} days ${side}`
        : null

  return {
    before: eventSample(a),
    during: eventSample(b),
    change,
    usual,
    alike:
      by == null
        ? []
        : [
            {
              kind: 'one-to-one meetings',
              beforeEvents: ones[0].length,
              duringEvents: ones[1].length,
              before: median(ones[0])!,
              during: median(ones[1])!,
              change: by,
            },
          ],
    elseChanged,
    tooFew:
      short(a, 'before') ??
      short(b, 'during') ??
      (usual ? null : 'not enough earlier meetings to say what is usual'),
  }
}

function numbersOf(goal: Goal, experiment: Experiment): ExperimentNumbers {
  const today = localDay(new Date())
  const started = experiment.started ?? null
  const duringFrom = started ?? today
  const duringTo = !started
    ? addDays(today, -1)
    : experiment.checkBy < today
      ? experiment.checkBy
      : today
  const during = { from: duringFrom, to: duringTo < duringFrom ? duringFrom : duringTo }
  let before: { from: string; to: string }
  if (experiment.baseline.kind === 'window') {
    before = { from: experiment.baseline.from, to: experiment.baseline.to }
  } else {
    before = { from: experiment.created, to: addDays(started ?? today, -1) }
    if (started && before.to < before.from) {
      // Started the day it was made: as many days before as during.
      const length = Math.max(1, daysBetween(during.from, during.to) + 1)
      before = { from: addDays(started, -length), to: addDays(started, -1) }
    }
  }
  const ids = experiment.measures?.length
    ? experiment.measures
    : [...new Set((goal.targets ?? []).map((t) => t.metric))]
  const measures: MeasureComparison[] = ids.flatMap((id) => {
    const tracker = store.tracker?.(id)
    if (!tracker) return []
    const b = sample(daysIn(tracker, before.from, before.to))
    const d = started ? sample(daysIn(tracker, during.from, during.to)) : sample([])
    return [
      {
        trackerId: tracker.id,
        name: tracker.name,
        unit: tracker.unit,
        before: b,
        during: d,
        change: b.mean != null && d.mean != null ? d.mean - b.mean : null,
        effect: effectOf(b, d),
        decides: tracker.id === experiment.deciding,
        events:
          tracker.source?.type === 'measure'
            ? eventsOf(
                tracker,
                before,
                started ? during : { from: during.from, to: addDays(during.from, -1) },
              )
            : null,
      },
    ]
  })

  let exposure: ExperimentNumbers['exposure'] = null
  const spanDays = started ? daysBetween(during.from, during.to) + 1 : 0
  const e = experiment.exposure
  if (e && started) {
    if (e.kind === 'tracker') {
      const tracker = store.tracker?.(e.id)
      const done = tracker ? daysIn(tracker, during.from, during.to).length : 0
      exposure = { expected: spanDays, done, ratio: spanDays ? done / spanDays : 0 }
    } else if (e.kind === 'medication') {
      const a = mockHealth('medication_adherence', {
        medicationId: e.id,
        from: during.from,
        to: during.to,
      }) as Adherence
      exposure = { expected: a.due, done: a.taken, ratio: a.due ? a.taken / a.due : 0 }
    } else {
      const mine = (store.sessions?.(goal.id) ?? []).filter(
        (t) => t.dueDate && t.dueDate >= during.from && t.dueDate <= during.to,
      )
      const done = mine.filter((t) => t.status === 'done').length
      exposure = { expected: mine.length, done, ratio: mine.length ? done / mine.length : 0 }
    }
  }

  const others = (goal.experiments ?? []).filter(
    (x) => x.id !== experiment.id && x.status === 'running' && x.started && x.started <= during.to,
  )
  const otherChanges = [
    ...(goal.plan?.versions ?? [])
      .filter(
        (v) =>
          v.on >= during.from &&
          v.on <= during.to &&
          !(experiment.changes ?? []).some((c) => c.kind === 'planVersion' && c.on === v.on),
      )
      .map((v) => `The plan changed on ${v.on}: ${v.reason}`),
    ...others.map((x) => `Another experiment was running: ${x.question}`),
  ]

  let inconclusiveBecause: string | null = null
  const beforeDays = Math.max(0, daysBetween(before.from, before.to) + 1)
  const decider = measures.find((m) => m.decides)?.events
  const poorlyKept = exposure != null && exposure.ratio < MIN_EXPOSURE
  if (decider?.tooFew) inconclusiveBecause = decider.tooFew
  else if (!decider && beforeDays < MIN_DAYS) inconclusiveBecause = 'fewer than 7 days before'
  else if (!decider && spanDays < MIN_DAYS) inconclusiveBecause = 'fewer than 7 days during'
  else if (poorlyKept) inconclusiveBecause = 'the change was kept on fewer than 70% of days'
  return {
    experimentId: experiment.id,
    before,
    during,
    measures,
    exposure,
    otherChanges,
    inconclusiveBecause,
  }
}

function daysBetween(a: string, b: string): number {
  return Math.round((Date.parse(`${b}T00:00:00`) - Date.parse(`${a}T00:00:00`)) / 864e5)
}

function experimentOf(goal: Goal, id: string): Experiment {
  const found = (goal.experiments ?? []).find((e) => e.id === id)
  if (!found) throw new VaultError('not_found', 'That experiment is gone.')
  return found
}

export function mockPlanCommands(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'list_experiments': {
      const rows: ExperimentRow[] = store.all().flatMap((g) =>
        (g.experiments ?? []).map((experiment) => ({
          goalId: g.id,
          goalTitle: g.title,
          experiment,
        })),
      )
      return rows.sort((a, b) => b.experiment.created.localeCompare(a.experiment.created))
    }
    case 'save_goal_plan':
      return savePlan(goalOf(args.id as GoalId), args)
    case 'start_experiment':
      return startExperiment(goalOf(args.goal as GoalId), args.draft as ExperimentDraft)
    case 'update_experiment':
      return updateExperiment(
        goalOf(args.goal as GoalId),
        args.experiment as string,
        args.change as ExperimentUpdate,
      )
    case 'experiment_numbers': {
      const goal = goalOf(args.goal as GoalId)
      return numbersOf(goal, experimentOf(goal, args.experiment as string))
    }
    case 'goal_progress':
      return progressOf(goalOf(args.id as GoalId))
    default:
      throw new Error(`mock-plans cannot answer ${cmd}`)
  }
}

/** The days of the last year, for the workouts the mock's Health holds. */
function workoutsOf(): Workout[] {
  const from = new Date()
  from.setFullYear(from.getFullYear() - 1)
  const to = new Date(Date.now() + 864e5)
  const list = mockHealth('list_workouts', { from: from.toISOString(), to: to.toISOString() })
  return Array.isArray(list) ? (list as Workout[]) : []
}

/** `Activity::counts_as`: strength training is all three kinds of it. */
function countsAs(activity: Activity, wanted: Activity): boolean {
  const kinds: Activity[] = ['strength_training', 'functional_training', 'core_training']
  return activity === wanted || (wanted === 'strength_training' && kinds.includes(activity))
}

/** What a `workouts` or `tasksDone` tracker counts on each day. */
export function mockMeasureDays(tracker: Tracker): Map<string, number> {
  const out = new Map<string, number>()
  const add = (date: string, n: number) => out.set(date, (out.get(date) ?? 0) + n)
  const source = tracker.source
  if (source?.type === 'tasksDone') {
    const goalId = tracker.purpose?.type === 'goal' ? tracker.purpose.id : null
    for (const t of tracker.purpose ? (store.tasks?.(goalId) ?? []) : (store.tasks?.(null) ?? [])) {
      // Sessions are not to-dos: the core's done-counts leave them out.
      if (t.session) continue
      if (t.status === 'done' && t.completedAt) add(localDay(new Date(t.completedAt)), 1)
    }
  } else if (source?.type === 'workouts') {
    const measure = source.measure ?? 'sessions'
    for (const w of workoutsOf()) {
      if (w.hidden || (source.activity && !countsAs(w.activity, source.activity))) continue
      const minutes = Math.round((Date.parse(w.end) - Date.parse(w.start)) / 60_000)
      add(
        localDay(new Date(w.start)),
        measure === 'sessions'
          ? 1
          : measure === 'minutes'
            ? minutes
            : Math.round((w.distanceM ?? 0) / 100) / 10,
      )
    }
  }
  return out
}
