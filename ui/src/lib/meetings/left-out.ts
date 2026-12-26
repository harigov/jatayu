// The next steps from a meeting that were not suggested as tasks: what the
// folded line under a meeting's suggestions says.

import type { LeftOutStep } from '../types'

/** The ones still to show, in the order the notes have them. */
export function stillLeft(steps: readonly LeftOutStep[]): LeftOutStep[] {
  return steps.filter((s) => !s.made).sort((a, b) => a.id - b.id)
}

/** The folded line's words, or null when there is nothing to show. */
export function leftHeading(steps: readonly LeftOutStep[]): string | null {
  return steps.length === 0 ? null : `Left in the notes (${steps.length})`
}
