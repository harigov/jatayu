import type { TodayExercise } from '../../lib/types'

export type { Intent, TodayItem } from '../../lib/sessions/sessions'

/** An exercise chosen, with nothing said about how much of it. */
export type Picked = Pick<TodayExercise, 'name' | 'exercise' | 'measure' | 'stretch' | 'sides'>
