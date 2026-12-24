// The week as a picker draws it. Two spellings of a day cross the wire: a
// number, Monday first (a template's rule, a medicine, a limit), and three
// letters (a routine's schedule).

import type { Weekday } from '../types'

export interface WeekDay<D extends string | number> {
  value: D
  name: string
}

const NAMES = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday']

/** Monday is 1, as ISO and the core count them. */
export const NUMBERED_WEEK: readonly WeekDay<number>[] = NAMES.map((name, i) => ({
  value: i + 1,
  name,
}))

export const LETTERED_WEEK: readonly WeekDay<Weekday>[] = NAMES.map((name) => ({
  value: name.slice(0, 3).toLowerCase() as Weekday,
  name,
}))
