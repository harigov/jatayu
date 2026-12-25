import type { ExerciseMeasure } from './health'
import type { EntryId, GoalId, TaskId, TrackerId } from './ids'
import type { BlockSubject } from './tasks'

// ---- Sessions done step by step -------------------------------------------
//
// A saved session is a list worth doing again; a sitting is one doing of it.
// Mirrors `jatayu_core::sitting`. The rules of what a press does are there,
// and in `lib/sessions/sitting.ts`, which has to say the same.

export type SittingId = string
export type SavedSessionId = string

export type SessionLook =
  'workout' | 'windDown' | 'focus' | 'review' | 'checklist' | 'clock' | 'other'

/** A question a step puts, and where the answer goes. */
export type StepAsk = { to: 'journal' } | { to: 'tracker'; id: TrackerId }

/** One step of a saved session. */
export interface SavedStep {
  what: string
  /** How it is done, in a line. */
  how?: string
  /** How long it is for, when it is for a time. */
  seconds?: number
  /** A break: it starts and moves on by itself. Needs `seconds`. */
  rest?: boolean
  ask?: StepAsk
}

/** A list worth doing again. A workout is Health's `TrainingRoutine`. */
export interface SavedSession {
  id: SavedSessionId
  name: string
  look: SessionLook
  /** How many times the steps are gone through. */
  rounds: number
  steps: SavedStep[]
  /** The ready-made one it was. */
  kit?: string
  lastDone?: string
  createdAt: string
  updatedAt: string
}

/** What a sitting was started from. */
export type SittingFrom =
  | { type: 'task'; id: TaskId }
  | { type: 'saved'; id: SavedSessionId }
  | { type: 'workout'; id: string }
  | { type: 'kit'; id: string }
  | { type: 'clock'; subject: BlockSubject; title?: string; seconds?: number }
  | {
      type: 'steps'
      name: string
      look?: SessionLook
      rounds?: number
      steps: SavedStep[]
    }

/** What a set is: whichever of these the exercise is counted in. */
export interface Amount {
  reps?: number
  weightKg?: number
  seconds?: number
  metres?: number
}

/** What was done at a step, or what was answered. */
export interface Did {
  reps?: number
  weightKg?: number
  seconds?: number
  metres?: number
  text?: string
  value?: number
}

export type StepKind = 'do' | 'set' | 'rest' | 'ask'
export type StepState = 'waiting' | 'done' | 'skipped'

/** One step of a sitting. */
export interface Step {
  /** Its number in this sitting, never used again. */
  id: number
  kind: StepKind
  what: string
  how?: string
  /** The exercise a set, or the rest after one, belongs to. */
  exercise?: number
  /** Which one of how many: set 3 of 5, round 2 of 4. */
  n: number
  of: number
  /** How long it is for, on a clock of its own. */
  seconds?: number
  /** What a set asks for. */
  amount?: Amount
  ask?: StepAsk
  /** The subtask it stands for. */
  taskId?: TaskId
  state: StepState
  at?: string
  did?: Did
}

export interface PlannedSets {
  sets: number
  reps?: number
  weightKg?: number
  seconds?: number
  metres?: number
}

export type WhyKind = 'up' | 'again' | 'stuck' | 'lastTime'

/** Why today's weight is what it is. */
export interface Why {
  kind: WhyKind
  lastKg: number
  /** How many reps short last time was, over all its sets. */
  short: number
}

/** An exercise of a workout under way. */
export interface Exercise {
  id: number
  name: string
  /** A library id or an own exercise's; missing when it is neither. */
  exercise?: string
  measure: ExerciseMeasure
  /** What it was to be before any change today. */
  planned: PlannedSets
  restSeconds: number
  /** Lighter or fewer than planned, by choice. */
  eased?: boolean
  why?: Why
}

/** A clock running on the current step. */
export interface StepClock {
  startedAt: string
  endsAt: string
  seconds: number
}

export type SittingOutcome = 'finished' | 'closed' | 'dropped'

/** One doing of a session. */
export interface Sitting {
  id: SittingId
  name: string
  look: SessionLook
  from: SittingFrom
  goalId?: GoalId
  taskId?: TaskId
  steps: Step[]
  exercises?: Exercise[]
  /** The current step; missing once there is nothing left but to finish. */
  current?: number
  clock?: StepClock
  startedAt: string
  pausedAt?: string
  pausedSeconds: number
  lastAt: string
  endedAt?: string
  outcome?: SittingOutcome
  effort?: number
  felt?: string
  order?: number[]
  ops?: string[]
  /** Goes up with every act: the higher of two copies is the newer. */
  rev: number
  workoutId?: string
  blockId?: string
  entryId?: EntryId
  /** The steps whose answers are written down. */
  answered?: number[]
  updatedAt: string
}

/** One exercise of a change for today. */
export interface TodayExercise {
  /** The exercise it is; missing for one added today. */
  id?: number
  name: string
  exercise?: string
  measure: ExerciseMeasure
  /** How many sets in all, those done already among them. */
  sets: number
  reps?: number
  weightKg?: number
  seconds?: number
  metres?: number
}

/** One step of a change for today. */
export interface TodayStep {
  id?: number
  what: string
  how?: string
  seconds?: number
  rest?: boolean
  ask?: StepAsk
}

/** What is left, as it is to be: whole lists. `exercises` for a workout,
 *  `steps` for anything else. */
export interface TodayChange {
  exercises?: TodayExercise[]
  steps?: TodayStep[]
}

/** Something pressed. */
export type Act =
  | { type: 'done'; step: number; did?: Did }
  | { type: 'skip'; step: number }
  | { type: 'undo' }
  | { type: 'fix'; step: number; did: Did }
  | { type: 'clock'; step: number }
  | { type: 'jump'; step: number }
  | { type: 'more'; seconds: number; step?: number }
  | { type: 'pause' }
  | { type: 'resume' }
  | { type: 'change'; change: TodayChange }
  | { type: 'finish'; effort?: number; felt?: string }
  | { type: 'drop' }

export interface StampedAct {
  /** An id of its own, so that sending it twice does it once. */
  op: string
  at: string
  sitting?: SittingId
  act: Act
}

/** Something Start can be pressed on. */
export interface Startable {
  from: SittingFrom
  name: string
  look: SessionLook
  /** When it is due today, "18:00:00". */
  time?: string
  seconds?: number
  steps: number
  rounds: number
  eachSeconds?: number
  exercises?: string[]
  lastDone?: string
  taskId?: TaskId
  goal?: string
  done?: boolean
  sitting?: SittingId
}

export interface SessionsOverview {
  open: Sitting[]
  today: Startable[]
  saved: Startable[]
  ready: Startable[]
}

/** A list drawn up from a few words, not saved and not started. */
export interface DraftedSession {
  name: string
  look: SessionLook
  rounds: number
  steps: SavedStep[]
}

/** What some words about today came to: "slept badly, knees sore". */
export interface SuggestedChange {
  change: TodayChange
  /** What was changed and why, in a sentence. */
  words: string
}

/** What a task starts, besides itself. */
export type TaskStarts = { type: 'saved'; id: SavedSessionId } | { type: 'workout'; id: string }
