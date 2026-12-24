// How a row goes once it has been answered: it says so, holds for a moment --
// long enough to see what was done, and to press it again -- and folds away.
//
// For `out:slide={leaving(...)}` on the row itself. `null` for a row that is
// going for any other reason: a list that is filtered, or another day's, must
// change at once and not fold up row by row.

import { reducedMotion } from './back-swipe'

export interface Leaving {
  delay: number
  /** 0 is no transition at all: Svelte takes the row out there and then. */
  duration: number
}

/** `hold` is how long the row stays as it is before it folds, in ms. */
export function leaving(hold: number | null): Leaving {
  if (hold === null || reducedMotion()) return { delay: 0, duration: 0 }
  return { delay: hold, duration: 200 }
}
