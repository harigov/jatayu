// Walking a chart that has a square a day with the arrow keys: a week to a
// column, so left and right are seven days and up and down are one.

import { addDays } from '../time'

const STEPS: Record<string, number> = {
  ArrowLeft: -7,
  ArrowRight: 7,
  ArrowUp: -1,
  ArrowDown: 1,
}

/** The day `key` moves to from `shown`, kept within `from`..`to`; null for a
 *  key that does not move. */
export function stepDay(shown: string, key: string, from: string, to: string): string | null {
  const step = STEPS[key]
  if (step === undefined) return null
  const next = addDays(shown, step)
  return next < from ? from : next > to ? to : next
}
