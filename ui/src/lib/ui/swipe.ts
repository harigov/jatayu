// What a swipe across a row does, and how far it has to go: the rules
// `SwipeRow.svelte` draws. Here rather than there so they can be tested
// without a screen.

import type { IconName } from '../icons'

/** One thing a swipe can do to a row. Whatever is offered here is in the
 *  row's menu as well: a swipe is the quick way, never the only one. */
export interface SwipeAction {
  /** What it does, in a word or two: "Archive". Drawn beside the icon. */
  label: string
  icon: IconName
  /** The colour behind the row as it moves: a theme token, `var(--success)`. */
  color: string
  /** The row leaves the list for it -- archived, finished -- so it goes the
   *  way it was swiped; without this it comes back to its place. */
  goes?: boolean
  run: () => unknown
}

/** How far a row goes before letting go does something. */
export const SWIPE_ARMED = 72
/** How far before it is the second thing, as a share of the row's width. */
export const SWIPE_FAR = 0.55
/** A flick counts from here, at this speed in pixels a millisecond. */
const FLICK = 36
const FLICK_SPEED = 0.6

/**
 * Which of `actions` letting go now would do: the first past `SWIPE_ARMED`,
 * the second -- where there is one -- past `SWIPE_FAR` of the width, or
 * none. `dx` is how far the row has gone, whichever way.
 */
export function armed(dx: number, width: number, actions: number): number | null {
  const far = Math.abs(dx)
  if (actions === 0) return null
  if (actions > 1 && far >= Math.max(width * SWIPE_FAR, SWIPE_ARMED * 2)) return 1
  return far >= SWIPE_ARMED ? 0 : null
}

/** `armed`, as the finger lifts: a quick flick does the first thing without
 *  having gone all the way. `speed` is signed, as `dx` is. */
export function released(dx: number, width: number, actions: number, speed: number): number | null {
  const at = armed(dx, width, actions)
  if (at !== null) {
    // Thrown back towards where it came from: a change of mind.
    return Math.sign(speed) === -Math.sign(dx) && Math.abs(speed) > FLICK_SPEED ? null : at
  }
  if (actions === 0) return null
  return Math.abs(dx) >= FLICK &&
    Math.sign(speed) === Math.sign(dx) &&
    Math.abs(speed) >= FLICK_SPEED
    ? 0
    : null
}

/**
 * Where the row is drawn for a finger `dx` from where it started: with it,
 * towards a side that has something to do; barely, towards one that has not,
 * so the swipe is answered rather than ignored.
 */
export function give(dx: number, toRight: number, toLeft: number): number {
  const actions = dx > 0 ? toRight : toLeft
  return actions > 0 ? dx : dx * 0.12
}
