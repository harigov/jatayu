import type { TodayExercise, TodayStep } from '../../lib/types'

/** A step and the break after it, which goes where the step goes. */
export interface TodayItem {
  step: TodayStep
  rest?: TodayStep
}

/** An exercise chosen, with nothing said about how much of it. */
export type Picked = Pick<TodayExercise, 'name' | 'exercise' | 'measure'>

/** What somebody came to "Change today" to do; `null` for no one thing. */
export type Intent = { type: 'swap'; exercise: number } | { type: 'add' } | { type: 'short' } | null
