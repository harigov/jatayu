// Seed sessions for the mock backend, and the one function `mock.ts` hands
// every session command to.
//
// Somebody who lifts twice a week and winds down at night: Workout A and B
// saved in Health with weights on the bar, today's Workout A at six and the
// wind-down at half past nine, rounds of focus, a weekly review and a list for
// leaving on a trip.
//
// What a press does is `lib/sessions/sitting.ts`, the same rules the page
// applies before it sends, so the mock behaves as the vault does. What a
// session is built from and what is logged when it ends are imitated simply:
// no weight goes up by itself here, and drafting and suggesting make up an
// answer from the words in front of them, as looking for a video does. A
// sentence with the word "fail" in it is turned away as an unreachable model
// would be.

import { mockHealth } from './mock-health'
import { mockRaiseChange } from './mock-jobs'
import { mockVideos } from './mock-links'
import { blocks, day, entries, iso, journals, para, takeId, tasks } from './mock-db'
import { isStretch, liftingUnit } from '../health/health'
import { act, pickUp, resize, settle, stamp } from '../sessions/sitting'
import type {
  Activity,
  Amount,
  ChangeKind,
  DraftedSession,
  Exercise,
  ExerciseInfo,
  ExerciseMeasure,
  HealthSettings,
  HowTo,
  LinkCard,
  Ramp,
  SavedSession,
  SavedStep,
  SessionLook,
  SessionsOverview,
  Sitting,
  SittingFrom,
  StampedAct,
  Startable,
  Step,
  SuggestedChange,
  TodayChange,
  TrainingRoutine,
  Workout,
} from '../types'
import { VaultError } from '../types'

export const MOCK_SESSION_COMMANDS: ReadonlySet<string> = new Set([
  'sessions_overview',
  'preview_sitting',
  'start_sitting',
  'sitting',
  'act_on_sitting',
  'saved_sessions',
  'new_saved_session',
  'save_saved_session',
  'delete_saved_session',
  'draft_session',
  'suggest_today',
  'how_to',
  'how_to_video',
])

interface Db {
  saved: SavedSession[]
  sittings: Sitting[]
}

let store: Db | null = null

function db(): Db {
  if (!store) store = seed()
  return store
}

/** A copy through JSON, as what crosses to the vault and back is. */
function wire<T>(value: T): T {
  return value === undefined ? value : (JSON.parse(JSON.stringify(value)) as T)
}

function announce(kind: ChangeKind, op: 'created' | 'updated' | 'deleted', id: string): void {
  mockRaiseChange({ kind, op, id, origin: 'mock-sessions' })
}

// ── The seed ────────────────────────────────────────────────────────────

const minutes = (what: string, how: string, n: number): SavedStep =>
  n > 0 ? { what, how, seconds: n * 60 } : { what, how }

const journal = (what: string, how: string): SavedStep => ({ what, how, ask: { to: 'journal' } })

function saved(
  kit: string,
  name: string,
  look: SessionLook,
  rounds: number,
  steps: SavedStep[],
  lastDone?: number,
): SavedSession {
  return {
    id: `saved-${kit}`,
    name,
    look,
    rounds,
    steps,
    kit,
    ...(lastDone === undefined ? {} : { lastDone: iso(lastDone) }),
    createdAt: iso(40),
    updatedAt: iso(lastDone ?? 40),
  }
}

function routine(
  id: string,
  name: string,
  items: [exercise: string, name: string, sets: number, weightKg: number][],
): TrainingRoutine {
  return {
    id,
    name,
    items: items.map(([exercise, title, sets, weightKg]) => ({
      exercise,
      name: title,
      sets,
      reps: 5,
      weightKg,
      restSeconds: 180,
    })),
  }
}

function seed(): Db {
  for (const workout of [
    routine('routine:workout-a', 'Workout A', [
      ['Barbell_Squat', 'Squat', 5, 80],
      ['Barbell_Bench_Press_-_Medium_Grip', 'Bench press', 5, 60],
      ['Bent_Over_Barbell_Row', 'Barbell row', 5, 50],
    ]),
    routine('routine:workout-b', 'Workout B', [
      ['Barbell_Squat', 'Squat', 5, 80],
      ['Standing_Military_Press', 'Overhead press', 5, 40],
      ['Barbell_Deadlift', 'Deadlift', 1, 100],
    ]),
  ]) {
    mockHealth('save_training_routine', { routine: workout })
  }
  return {
    sittings: [],
    saved: [
      saved('focus', 'Focus', 'focus', 4, [
        minutes('Focus', 'One thing only. Write anything else down for later.', 25),
        { ...minutes('Break', 'Stand up, and look far away.', 5), rest: true },
      ]),
      saved('wind-down', 'Wind down', 'windDown', 1, [
        minutes('Look at tomorrow', 'The first thing on the calendar, and when to get up.', 2),
        minutes('Dim the lights', 'Work and news are over for today.', 0),
        minutes('Get ready for bed', '', 0),
        minutes('Breathe slowly', 'In for 4, out for 6.', 5),
        journal('One line in the journal', 'What went well today?'),
        minutes('Read something quiet', 'On paper, if you can.', 10),
      ]),
      saved(
        'weekly-review',
        'Weekly review',
        'review',
        1,
        [
          minutes('Empty the inboxes', 'Mail, notes to yourself, loose tasks.', 0),
          minutes('Look back over the calendar', 'Anything promised and not written down?', 0),
          minutes('Go through your goals', 'Which moved, and which did not?', 0),
          minutes('Go through open tasks', 'Do it, date it, or let it go.', 0),
          minutes('Check what you are waiting for', 'Who needs a nudge?', 0),
          minutes('Pick three things for next week', 'Give each a time on the calendar.', 0),
          journal('Write a line about the week', 'What would you do differently?'),
        ],
        5,
      ),
      saved(
        'leave-for-a-trip',
        'Leave for a trip',
        'checklist',
        1,
        [
          'Passport, tickets and cards',
          'Phone, laptop and chargers',
          'Medicines and glasses',
          'Clothes for the weather there',
          'Wash bag',
          'Something to read on the way',
          'Food that will spoil',
          'Trash out',
          'Plants and pets',
          'Heating or cooling down',
          'Windows, stove and taps',
          'Lock up, keys in your pocket',
        ].map((what) => ({ what })),
      ),
    ],
  }
}

// ── Exercises ───────────────────────────────────────────────────────────

/** The ready-made stretches, as `sitting/kits.rs` has them: two sets are one
 *  for each side. */
const STRETCHES: [exercise: string, name: string, sets: number, seconds: number][] = [
  ['Cat_Stretch', 'Cat stretch', 1, 30],
  ['Childs_Pose', 'Child’s pose', 1, 40],
  ['Kneeling_Hip_Flexor', 'Kneeling hip flexor', 2, 30],
  ['Ankle_On_The_Knee', 'Figure four', 2, 30],
  ['Seated_Floor_Hamstring_Stretch', 'Seated hamstring', 2, 30],
  ['On_Your_Side_Quad_Stretch', 'Quad, lying on your side', 2, 30],
  ['Calf_Stretch_Hands_Against_Wall', 'Calf stretch', 2, 30],
  ['Shoulder_Stretch', 'Shoulder stretch', 2, 20],
  ['Elbows_Back', 'Elbows back', 1, 20],
]

/** What the library says of a few, for the ones the mock's own says little of. */
const SAID: Record<string, { cues: string[]; instructions: string[] }> = {
  Barbell_Squat: {
    cues: [
      'Rest the bar on your upper back, feet shoulder width apart',
      'Sit down and back, knees following your toes',
      'Stand up through the middle of your feet',
    ],
    instructions: [
      'Set the bar on a rack just below shoulder height and step under it.',
      'Lift it off, take a step back and brace your stomach.',
      'Go down until your hips are below your knees, then stand up.',
    ],
  },
  'Barbell_Bench_Press_-_Medium_Grip': {
    cues: [
      'Lie with your eyes under the bar and your feet flat',
      'Lower it to your chest with your elbows a little in',
      'Press it up and back over your shoulders',
    ],
    instructions: [
      'Grip the bar a little wider than your shoulders and unrack it.',
      'Lower it to the middle of your chest, then press until your arms are straight.',
    ],
  },
  Cat_Stretch: {
    cues: [
      'Start on your hands and knees',
      'Breathe out and round your back toward the ceiling',
      'Let your head hang and hold without forcing it',
    ],
    instructions: ['On all fours, pull your stomach in and arch your back upward. Hold.'],
  },
  Childs_Pose: {
    cues: [
      'Kneel and sit back on your heels',
      'Walk your hands forward and rest your forehead down',
      'Breathe into your lower back',
    ],
    instructions: ['From kneeling, fold forward with your arms long in front of you. Hold.'],
  },
  Calf_Stretch_Hands_Against_Wall: {
    cues: [
      'Put both hands on a wall, one foot well behind',
      'Keep the back leg straight and its heel down',
      'Lean in until the calf pulls gently',
    ],
    instructions: ['Lean into the wall with the back heel on the floor. Hold, then change legs.'],
  },
}

function library(query?: string, limit = 200): ExerciseInfo[] {
  return mockHealth('exercise_library', { query, limit }) as ExerciseInfo[]
}

/** The exercise some words or an id mean: by id, then by name, then, with no
 *  id, the closest there is. */
function exerciseFor(id: string, name: string): ExerciseInfo | undefined {
  const all = library()
  const found = all.find((e) => e.id === id)
  if (found) return found
  const stretch = STRETCHES.find(([exercise]) => exercise === id)
  if (stretch) {
    const [exercise, title, sets] = stretch
    return {
      id: exercise,
      name: title,
      category: 'stretching',
      equipment: 'body only',
      level: '',
      mechanic: '',
      primary: [],
      secondary: [],
      measure: 'time',
      sides: sets === 2,
      common: true,
      own: false,
      instructions: [],
    }
  }
  const named = all.find((e) => e.name.toLowerCase() === name.trim().toLowerCase())
  return named ?? (!id && name.trim() ? library(name, 1)[0] : undefined)
}

/** `Ramp::usual`: as many sets as the weight asks for with a bar in the hands,
 *  none for anything else. */
function usualRamp(
  id: string,
  name: string,
  info: ExerciseInfo | undefined,
  pounds: boolean,
): Ramp {
  const bar = info?.equipment === 'barbell'
  const words = `${id} ${name}`.toLowerCase().split(/[^a-z0-9]+/)
  const floor = bar && ['deadlift', 'row', 'clean', 'snatch'].some((w) => words.includes(w))
  return {
    ...(!bar || info?.mechanic === 'isolation' ? { sets: 0 } : {}),
    ...(bar ? { bar } : {}),
    ...(floor ? { floor } : {}),
    ...(pounds ? { pounds } : {}),
  }
}

// ── Building one ────────────────────────────────────────────────────────

interface PlannedSets {
  name: string
  exercise: string
  measure: ExerciseMeasure
  sets: number
  amount: Amount
  rest: number
  ramp?: Ramp
  stretch?: boolean
  sides?: boolean
}

type Planned = { step: Partial<Step> & { what: string } } | PlannedSets

/** An exercise's sets for today, as `vault/sittings/start.rs` makes them. */
function setsFor(
  name: string,
  id: string,
  sets: number,
  amount: Amount,
  restSeconds?: number | null,
  warmupSets?: number | null,
): PlannedSets {
  const { units, training } = mockHealth('health_settings', {}) as HealthSettings
  const info = exerciseFor(id, name)
  const exercise = info?.id ?? id
  const stretch = !!info && isStretch(info)
  const planned = stretch ? { seconds: amount.seconds ?? 30 } : amount
  const measure = info?.measure ?? measureOf(planned)
  let ramp: Ramp | undefined
  if (measure === 'weightReps') {
    ramp = usualRamp(exercise, name, info, liftingUnit(units) === 'lb')
    if (warmupSets !== undefined && warmupSets !== null) ramp.sets = warmupSets
    else if (training.warmup === false) ramp.sets = 0
  }
  return {
    name,
    exercise,
    measure,
    sets,
    amount: planned,
    // Nobody rests from a stretch.
    rest: restSeconds ?? (stretch ? 0 : training.restSeconds),
    ramp,
    stretch,
    sides: stretch && !!info?.sides,
  }
}

/** A workout when there is a set in it, and stretching when every one is a
 *  stretch. */
function lookOfPlan(plan: Planned[], otherwise: SessionLook): SessionLook {
  const sets = plan.flatMap((p) => ('sets' in p ? [!!p.stretch] : []))
  if (sets.length === 0) return otherwise
  return sets.every(Boolean) ? 'stretch' : 'workout'
}

/** What sort of exercise a plan is, when nobody said. */
function activityOf(plan: Planned[], look: SessionLook): Activity | undefined {
  if (look === 'stretch') return 'flexibility'
  if (look !== 'workout') return undefined
  const known = plan.flatMap((p) =>
    'sets' in p && !p.stretch ? [exerciseFor(p.exercise, p.name)] : [],
  )
  if (known.length > 0 && known.every((i) => i?.primary.join() === 'abdominals')) {
    return 'core_training'
  }
  const loose = ['body only', 'kettlebells', 'bands', 'medicine ball', 'exercise ball']
  const functional = known.filter((i) => i && loose.includes(i.equipment)).length
  return functional * 2 > known.length ? 'functional_training' : 'strength_training'
}

interface Blueprint {
  name: string
  look: SessionLook
  activity?: Activity
  plan: Planned[]
  goalId?: string
  taskId?: string
}

function routines(): TrainingRoutine[] {
  return (mockHealth('health_settings', {}) as HealthSettings).routines
}

function stepsOf(steps: SavedStep[], rounds: number): Planned[] {
  const out: Planned[] = []
  for (let n = 1; n <= rounds; n++) {
    for (const s of steps) {
      const kind = s.rest && s.seconds ? 'rest' : s.ask ? 'ask' : 'do'
      const { what, how, seconds, ask } = s
      out.push({
        step: { kind, what, how: how || undefined, seconds, ask, n, of: rounds },
      })
    }
  }
  return out
}

function setsOf(workout: TrainingRoutine): Planned[] {
  return workout.items.map((item) =>
    setsFor(
      item.name || item.exercise,
      item.exercise,
      item.sets,
      {
        reps: item.reps ?? undefined,
        weightKg: item.weightKg ?? undefined,
        seconds: item.seconds ?? undefined,
      },
      item.restSeconds,
      item.warmupSets,
    ),
  )
}

function stretchRoutine(): TrainingRoutine {
  return {
    id: '',
    name: 'Stretch',
    items: STRETCHES.map(([exercise, name, sets, seconds]) => ({
      exercise,
      name,
      sets,
      seconds,
    })),
  }
}

/** The ready-made stretch kept among the saved workouts, when it is. */
function keptStretch(): TrainingRoutine | undefined {
  return routines().find((r) => r.name === 'Stretch' && r.items[0]?.exercise === STRETCHES[0]![0])
}

/** "5×5 @ 80 kg" is five sets; anything else is a step that says it. */
function sessionItem(what: string, target: string): Planned {
  const sets = /(\d+)\s*[×x]\s*(\d+)(?:\s*@\s*([\d.]+)\s*kg)?/.exec(target)
  if (!sets) return { step: { what, how: target || undefined } }
  const amount = { reps: Number(sets[2]), weightKg: sets[3] ? Number(sets[3]) : undefined }
  return setsFor(what, '', Number(sets[1]), amount, 180)
}

function savedNamed(id: string): SavedSession {
  const found = db().saved.find((s) => s.id === id)
  if (!found) throw new VaultError('not_found', 'That session is no longer there.')
  return found
}

function workoutNamed(id: string): TrainingRoutine {
  const found = routines().find((r) => r.id === id)
  if (!found) throw new VaultError('not_found', 'That workout is no longer there.')
  return found
}

function blueprintOfTask(id: string): Blueprint {
  const task = tasks.find((t) => t.id === id)
  if (!task) throw new VaultError('not_found', 'That task is no longer there.')
  const goal = task.session?.goalId ?? (task.purpose?.type === 'goal' ? task.purpose.id : undefined)
  const of = (look: SessionLook, plan: Planned[]): Blueprint => ({
    name: task.title,
    look,
    activity: task.session?.activity ?? activityOf(plan, look),
    plan,
    goalId: goal,
    taskId: id,
  })
  const items = task.session?.items ?? []
  if (items.length > 0) {
    const plan = items.map((i) => sessionItem(i.what, i.target))
    return of(lookOfPlan(plan, 'other'), plan)
  }
  if (task.starts?.type === 'saved') {
    const list = savedNamed(task.starts.id)
    return of(list.look, stepsOf(list.steps, list.rounds))
  }
  if (task.starts?.type === 'workout') {
    const plan = setsOf(workoutNamed(task.starts.id))
    return of(lookOfPlan(plan, 'workout'), plan)
  }
  const subtasks = tasks.filter(
    (t) => t.parentId === id && t.status !== 'done' && t.status !== 'cancelled',
  )
  if (subtasks.length > 0) {
    const plan = subtasks.map((t) => ({ step: { what: t.title, taskId: t.id } }))
    return of('checklist', plan)
  }
  const seconds = task.estimateMinutes ? task.estimateMinutes * 60 : undefined
  return of('clock', [{ step: { what: task.title, seconds } }])
}

function ofWorkout(workout: TrainingRoutine): Blueprint {
  const plan = setsOf(workout)
  const look = lookOfPlan(plan, 'workout')
  return { name: workout.name, look, activity: activityOf(plan, look), plan }
}

function blueprint(from: SittingFrom): Blueprint {
  switch (from.type) {
    case 'task':
      return blueprintOfTask(from.id)
    case 'saved':
    case 'kit': {
      if (from.type === 'kit' && from.id === 'stretch') return ofWorkout(stretchRoutine())
      const list = from.type === 'saved' ? savedNamed(from.id) : savedNamed(`saved-${from.id}`)
      return { name: list.name, look: list.look, plan: stepsOf(list.steps, list.rounds) }
    }
    case 'workout':
      return ofWorkout(workoutNamed(from.id))
    case 'clock': {
      const { subject } = from
      const of = subject.type === 'task' ? tasks.find((t) => t.id === subject.id) : undefined
      const name = from.title || of?.title || 'Clock'
      return {
        name,
        look: 'clock',
        plan: [{ step: { what: name, seconds: from.seconds } }],
        taskId: of?.id,
      }
    }
    case 'steps':
      return {
        name: from.name || from.steps[0]!.what,
        look: from.look ?? 'other',
        plan: stepsOf(from.steps, from.rounds ?? 1),
      }
  }
}

function measureOf(amount: Amount): ExerciseMeasure {
  if (amount.weightKg !== undefined) return 'weightReps'
  return amount.seconds !== undefined && amount.reps === undefined ? 'time' : 'reps'
}

/** The sitting `from` would be, on its first step. */
function build(from: SittingFrom): Sitting {
  const { plan, ...about } = blueprint(from)
  const ids = { step: 1 }
  const steps: Step[] = []
  const exercises: Exercise[] = []
  for (const planned of plan) {
    if ('step' in planned) {
      steps.push({
        kind: 'do',
        n: 1,
        of: 1,
        state: 'waiting',
        ...planned.step,
        id: ids.step++,
      })
      continue
    }
    const { name, exercise, measure, sets, amount, rest, ramp, stretch, sides } = planned
    // Five heavy and then three light: warm by then.
    const again = exercises.some(
      (e) => (!!exercise && e.exercise === exercise) || e.name.toLowerCase() === name.toLowerCase(),
    )
    const made: Exercise = {
      id: exercises.length + 1,
      name,
      ...(exercise ? { exercise } : {}),
      measure,
      planned: { sets, ...amount },
      restSeconds: rest,
      ...(ramp ? { ramp: again && ramp.sets === undefined ? { ...ramp, sets: 0 } : ramp } : {}),
      ...(stretch ? { stretch } : {}),
      ...(sides ? { sides } : {}),
    }
    exercises.push(made)
    steps.push(...resize(made, [], sets, amount, ids))
  }
  while (steps.at(-1)?.kind === 'rest') steps.pop()
  const now = stamp(Date.now())
  const sitting: Sitting = {
    ...about,
    id: `sitting-${takeId()}`,
    from,
    steps,
    ...(exercises.length > 0 ? { exercises } : {}),
    startedAt: now,
    pausedSeconds: 0,
    lastAt: now,
    rev: 0,
    updatedAt: now,
  }
  pickUp(sitting, now)
  return wire(sitting)
}

// ── What the list says ──────────────────────────────────────────────────

function row(sitting: Sitting, more: Partial<Startable> = {}): Startable {
  const work = sitting.steps.filter((s) => s.kind !== 'rest' && !s.warmup)
  const workout = !!sitting.exercises
  const rounds = workout ? 1 : Math.max(1, ...work.map((s) => s.of))
  const each = work[0]?.seconds
  const known = sitting.steps.reduce((sum, s) => sum + (s.seconds ?? 0), 0)
  const sets = work.filter((s) => s.kind === 'set' && s.seconds === undefined).length
  const seconds = workout ? known + sets * 45 : known
  return {
    from: sitting.from,
    name: sitting.name,
    look: sitting.look,
    seconds: seconds || undefined,
    steps: Math.floor(work.length / rounds),
    rounds,
    eachSeconds: !workout && work.every((s) => s.seconds === each) ? each : undefined,
    exercises: sitting.exercises?.map((e) => e.name),
    taskId: sitting.taskId,
    ...more,
  }
}

function underWay(): Sitting[] {
  return db()
    .sittings.filter((s) => !s.outcome)
    .sort((a, b) => b.startedAt.localeCompare(a.startedAt))
}

function overview(): SessionsOverview {
  const open = underWay()
  const today = day(0)
  const lastOf = (from: SittingFrom) =>
    db()
      .sittings.filter(
        (s) =>
          s.outcome !== 'dropped' &&
          s.steps.some((x) => x.kind !== 'rest' && x.state === 'done') &&
          JSON.stringify(s.from) === JSON.stringify(from),
      )
      .map((s) => s.endedAt!)
      .sort()
      .at(-1)
  const startable = (from: SittingFrom, more: Partial<Startable> = {}) =>
    row(build(from), {
      lastDone: lastOf(from),
      sitting: open.find((s) => JSON.stringify(s.from) === JSON.stringify(from))?.id,
      ...more,
    })
  return {
    open,
    today: tasks
      .filter((t) => t.dueDate === today && (t.session || t.starts) && t.status !== 'cancelled')
      .sort((a, b) => (a.dueTime ?? '~').localeCompare(b.dueTime ?? '~'))
      .map((t) =>
        startable(
          { type: 'task', id: t.id },
          {
            time: t.dueTime ?? undefined,
            done: t.status === 'done',
            sitting: open.find((s) => s.taskId === t.id)?.id,
          },
        ),
      ),
    saved: [
      ...db().saved.map((s) => {
        const from: SittingFrom = { type: 'saved', id: s.id }
        return startable(from, { lastDone: s.lastDone })
      }),
      ...routines().map((r) => startable({ type: 'workout', id: r.id })),
    ].sort((a, b) => (b.lastDone ?? '').localeCompare(a.lastDone ?? '')),
    ready: keptStretch() ? [] : [startable({ type: 'kit', id: 'stretch' })],
  }
}

// ── Starting, pressing and logging ──────────────────────────────────────

function start(wanted: SittingFrom, change: TodayChange | null): Sitting {
  let from = wanted
  if (wanted.type === 'kit' && wanted.id === 'stretch') {
    // Kept in Health as it is started, to be changed and found again.
    const kept =
      keptStretch() ??
      (mockHealth('save_training_routine', { routine: stretchRoutine() }) as TrainingRoutine)
    from = { type: 'workout', id: kept.id }
  } else if (wanted.type === 'kit') {
    from =
      wanted.id === 'five-by-five'
        ? { type: 'workout', id: 'routine:workout-a' }
        : { type: 'saved', id: `saved-${wanted.id}` }
  }
  const sitting = build(from)
  const isClock = sitting.look === 'clock'
  const going = underWay().find(
    (s) =>
      JSON.stringify(s.from) === JSON.stringify(sitting.from) ||
      (sitting.taskId !== undefined &&
        s.taskId === sitting.taskId &&
        (s.look === 'clock') === isClock),
  )
  if (going) return going
  // Time is spent on one thing: another clock stops this one.
  for (const s of isClock ? underWay().filter((s) => s.look === 'clock') : []) {
    press(s.id, [{ op: `stop-${s.id}`, at: sitting.startedAt, act: { type: 'finish' } }])
  }
  if (change) {
    act(sitting, { op: 'start', at: sitting.startedAt, act: { type: 'change', change } })
    delete sitting.ops
    sitting.rev = 0
  }
  db().sittings.push(sitting)
  lookUp(sitting)
  announce('sitting', 'updated', sitting.id)
  return sitting
}

function find(id: unknown): Sitting {
  const found = db().sittings.find((s) => s.id === id)
  if (!found) throw new VaultError('not_found', 'That session is no longer there.')
  return found
}

function press(id: unknown, acts: StampedAct[]): Sitting {
  const sitting = find(id)
  const before = wire(sitting)
  for (const stamped of acts) act(sitting, stamped)
  settle(sitting, Date.now())
  if (JSON.stringify(sitting) === JSON.stringify(before)) return sitting
  for (const step of sitting.steps) {
    const task = step.taskId ? tasks.find((t) => t.id === step.taskId) : undefined
    const was = before.steps.find((s) => s.id === step.id)?.state === 'done'
    if (!task || was === (step.state === 'done')) continue
    task.status = step.state === 'done' ? 'done' : 'todo'
    task.completedAt = step.state === 'done' ? step.at : null
    announce('task', 'updated', task.id)
  }
  if (!before.outcome && sitting.outcome) finish(sitting)
  announce('sitting', 'updated', sitting.id)
  return sitting
}

/** The workout, the time, the answers and the task, put where they go. */
function finish(sitting: Sitting): void {
  const done = sitting.steps.filter((s) => s.kind !== 'rest' && s.state === 'done')
  if (sitting.outcome === 'dropped' || (done.length === 0 && sitting.look !== 'clock')) return
  const ended = sitting.endedAt!
  logWorkout(sitting, ended)
  const task = tasks.find((t) => t.id === sitting.taskId)
  // A clock on a task is time spent on it, which finishes nothing. On a run, it
  // is the run.
  if (task && (sitting.look !== 'clock' || sitting.activity)) {
    task.status = 'done'
    task.completedAt = ended
    if (task.session) {
      task.session.effort = sitting.effort ?? null
      task.session.felt = sitting.felt ?? ''
    }
    announce('task', 'updated', task.id)
  }
  const from = sitting.from
  const list = from.type === 'saved' ? db().saved.find((s) => s.id === from.id) : undefined
  if (list) {
    list.lastDone = ended
    announce('savedSession', 'updated', list.id)
  }
  if (['focus', 'review', 'clock', 'other'].includes(sitting.look)) logTime(sitting, ended)
  writeAnswers(sitting, ended)
}

function logWorkout(sitting: Sitting, ended: string): void {
  const exercises = (sitting.exercises ?? []).flatMap((e) => {
    const sets = sitting.steps
      .filter((s) => s.exercise === e.id && s.kind === 'set' && s.state === 'done')
      .map((s) => ({
        ...s.did,
        kind: s.warmup ? ('warmup' as const) : ('working' as const),
        doneAt: s.at,
      }))
    if (sets.length === 0) return []
    const { sets: planned, reps, weightKg } = e.planned
    // Warmed up for and then left is no try at it.
    const tried = sets.some((s) => s.kind !== 'warmup')
    return [
      {
        exercise: e.exercise ?? '',
        name: e.name,
        sets,
        note: '',
        plan: tried ? { sets: planned, reps, weightKg, eased: e.eased } : undefined,
      },
    ]
  })
  // A run or a yoga session has no sets, and was exercise all the same.
  const lasted = Date.parse(ended) - Date.parse(sitting.startedAt) >= 60_000
  if (exercises.length === 0 && !(sitting.activity && lasted)) return
  const workout: Workout = {
    id: `wk-${sitting.id}`,
    activity: sitting.activity ?? 'strength_training',
    name: sitting.name,
    start: sitting.startedAt,
    end: ended,
    offsetMin: -new Date().getTimezoneOffset(),
    effort: sitting.effort ?? null,
    source: '',
    externalId: '',
    note: sitting.felt ?? '',
    exercises,
    key: '',
    hidden: false,
    createdAt: sitting.startedAt,
    updatedAt: ended,
  }
  mockHealth('save_workout', { workout })
  sitting.workoutId = workout.id
  announce('workout', 'created', workout.id)
}

function logTime(sitting: Sitting, ended: string): void {
  const start = new Date(sitting.startedAt)
  const from = sitting.from
  const id = `b-${takeId()}`
  blocks.push({
    id,
    subject:
      from.type === 'clock'
        ? from.subject
        : sitting.taskId
          ? { type: 'task', id: sitting.taskId }
          : { type: 'adhoc' },
    title: sitting.name,
    start: sitting.startedAt,
    end: ended,
    localDate: day(0),
    tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
    allDay: false,
    kind: 'actual',
    notes: '',
    tags: [],
    createdAt: start.toISOString(),
    updatedAt: ended,
  })
  sitting.blockId = id
  announce('block', 'created', id)
}

function writeAnswers(sitting: Sitting, ended: string): void {
  const lines = sitting.steps.flatMap((s) =>
    s.ask?.to === 'journal' && s.did?.text ? [s.did.text] : [],
  )
  const journalId = journals[0]?.id
  if (lines.length === 0 || !journalId) return
  const id = `e-${takeId()}`
  entries.unshift({
    id,
    journalId,
    title: sitting.name,
    body: { type: 'doc', content: para(...lines) },
    localDate: day(0),
    tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
    createdAt: ended,
    updatedAt: ended,
    tags: [],
    starred: false,
    attachments: [],
  })
  sitting.entryId = id
  announce('entry', 'created', id)
}

// ── What a small model would say ────────────────────────────────────────

function reach(text: string): void {
  if (/\bfail\b/i.test(text)) {
    throw new VaultError(
      'unreachable',
      'The model could not be reached. Nothing you wrote has been lost; try again.',
    )
  }
}

function draft(text: string): DraftedSession {
  reach(text)
  const about = text.trim().replace(/^walk me through\s+/i, '') || 'A new session'
  const steps = /descal/i.test(about)
    ? [
        { what: 'Empty the machine and fill the tank with descaler and water' },
        { what: 'Run half of it through, then switch off' },
        { what: 'Let it soak', seconds: 900 },
        { what: 'Run the rest through' },
        { what: 'Rinse with two tanks of clean water' },
      ]
    : [{ what: 'Get out what you need' }, { what: about }, { what: 'Put everything away' }]
  const name = about.charAt(0).toUpperCase() + about.slice(1)
  return { name: name.slice(0, 80), look: 'checklist', rounds: 1, steps }
}

/** A quarter off the bar, or for a list the last thing left out. */
function suggest(text: string, sitting: Sitting): SuggestedChange {
  reach(text)
  if (sitting.exercises) {
    const exercises = sitting.exercises.map((e) => {
      const sets = sitting.steps.filter((s) => s.exercise === e.id && s.kind === 'set' && !s.warmup)
      const amount = sets.find((s) => s.state === 'waiting')?.amount ?? sets[0]?.amount ?? {}
      return {
        id: e.id,
        name: e.name,
        exercise: e.exercise,
        measure: e.measure,
        sets: sets.length,
        ...amount,
        weightKg:
          amount.weightKg === undefined ? undefined : Math.round(amount.weightKg * 0.3) * 2.5,
      }
    })
    return { change: { exercises }, words: 'A quarter lighter on everything, to take it easy.' }
  }
  const left = sitting.steps.filter((s) => s.state === 'waiting')
  const kept = left.length > 1 ? left.slice(0, -1) : left
  const steps = kept.map(({ id, what, how, seconds, ask, kind }) => ({
    id,
    what,
    how,
    seconds,
    ask,
    rest: kind === 'rest',
  }))
  return { change: { steps }, words: `Shorter today: left out “${left.at(-1)?.what ?? ''}”.` }
}

// ── How a step is done ──────────────────────────────────────────────────

/** The video kept for each, and which of those there are it is. */
const videos = new Map<string, { card: LinkCard; n: number }>()

/** What the Fast model wrote of the steps that are no exercise, and what a
 *  video of each is looked for by. */
const HELP: Record<string, { lines: string[]; search: string }> = {
  'let it soak': {
    lines: ['Leave the machine off, with the spout over a bowl', 'Keep the lid shut'],
    search: '',
  },
  'run half of it through, then switch off': {
    lines: [
      'Put a large bowl under the spout and the steam wand',
      'Run hot water until half the tank is gone',
      'Switch off at the button, not at the wall',
    ],
    search: 'descale an espresso machine',
  },
}
/** When each step looked up by itself is known, by its key. */
const known = new Map<string, number>()

/** The vault looks up a session's steps as it is started. */
function lookUp(sitting: Sitting) {
  const keys = [
    ...(sitting.exercises ?? []).map((e) => howKey(e.name, e.exercise ?? '')),
    ...sitting.steps.map((s) => howKey(s.what, null)).filter((key) => HELP[key]),
  ]
  for (const key of keys) if (!known.has(key)) known.set(key, Date.now() + 1500)
}

const howKey = (what: string, exercise: string | null) =>
  exercise || what.trim().split(/\s+/).join(' ').toLowerCase()

function howTo(what: string, exercise: string | null): HowTo {
  const info = exercise === null ? undefined : exerciseFor(exercise, what)
  const said = info && SAID[info.id]
  const key = howKey(what, exercise)
  const at = known.get(key)
  const help = at !== undefined && at <= Date.now() ? HELP[key] : undefined
  const shown = at !== undefined && at <= Date.now() && (!!info || !!help?.search)
  if (shown && !videos.has(key)) videos.set(key, { card: videoOf(what, 0), n: 0 })
  return {
    exercise: info
      ? {
          ...info,
          cues: info.cues?.length ? info.cues : said?.cues,
          instructions: said?.instructions ?? info.instructions,
        }
      : null,
    lines: help?.lines ?? [],
    video: videos.get(key)?.card ?? null,
    search: info?.name ?? (help?.search || what.trim()),
    looking: at !== undefined && at > Date.now(),
  }
}

const videoOf = (what: string, n: number): LinkCard => ({
  ...mockVideos[n]!,
  title: `How to do it: ${what.trim()}`,
})

async function howToVideo(
  what: string,
  exercise: string | null,
  another: boolean,
): Promise<LinkCard> {
  if (!what.trim()) throw new VaultError('invalid', 'say what to look for')
  const key = howKey(what, exercise)
  const kept = videos.get(key)
  if (kept && !another) return kept.card
  await new Promise((done) => setTimeout(done, 300))
  if (/\bfail\b/i.test(what)) {
    throw new VaultError('network', 'YouTube could not be reached. Try again.')
  }
  const n = kept ? kept.n + 1 : 0
  if (!mockVideos[n]) throw new VaultError('not_found', 'YouTube has no other video of this.')
  const card = videoOf(what, n)
  videos.set(key, { card, n })
  return card
}

export function mockSessions(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'sessions_overview':
      return wire(overview())
    case 'preview_sitting':
      return build(args.from as SittingFrom)
    case 'start_sitting':
      return wire(start(args.from as SittingFrom, (args.change as TodayChange | null) ?? null))
    case 'sitting':
      return wire(find(args.id))
    case 'act_on_sitting':
      return wire(press(args.id, args.acts as StampedAct[]))
    case 'saved_sessions':
      return wire(db().saved)
    case 'new_saved_session': {
      const now = new Date().toISOString()
      return {
        id: `saved-${takeId()}`,
        name: args.name as string,
        look: args.look as SessionLook,
        rounds: 1,
        steps: [],
        createdAt: now,
        updatedAt: now,
      } satisfies SavedSession
    }
    case 'save_saved_session': {
      const next = wire(args.session as SavedSession)
      next.name = next.name.trim()
      if (!next.name) throw new VaultError('invalid', 'a saved session needs a name')
      // Trimmed as the vault trims (`check_steps`), so that a screen that takes
      // its own save back is seen here too.
      next.steps = next.steps
        .map((s) => {
          const rest = !!s.rest && !!s.seconds
          return {
            ...s,
            what: s.what.trim() || (rest ? 'Rest' : ''),
            how: s.how?.trim() || undefined,
            rest: rest || undefined,
            ask: rest ? undefined : s.ask,
          }
        })
        .filter((s) => s.what)
      if (!next.steps.some((s) => !s.rest)) {
        throw new VaultError('invalid', 'a session needs a step')
      }
      next.updatedAt = new Date().toISOString()
      const at = db().saved.findIndex((s) => s.id === next.id)
      if (at >= 0) db().saved[at] = next
      else db().saved.push(next)
      announce('savedSession', 'updated', next.id)
      return wire(next)
    }
    case 'delete_saved_session': {
      const id = savedNamed(args.id as string).id
      db().saved = db().saved.filter((s) => s.id !== id)
      announce('savedSession', 'deleted', id)
      return undefined
    }
    case 'draft_session':
      return draft(args.text as string)
    case 'suggest_today': {
      const from = args.from as SittingFrom | null
      return wire(suggest(args.text as string, from ? build(from) : find(args.id)))
    }
    case 'how_to':
      return wire(howTo(args.what as string, (args.exercise as string | null) ?? null))
    case 'how_to_video':
      return howToVideo(
        args.what as string,
        (args.exercise as string | null) ?? null,
        !!args.another,
      )
  }
  throw new VaultError('invalid', `no mock for ${cmd}`)
}
