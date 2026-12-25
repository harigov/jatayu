// The one button of the pill in the top bar, of the strip on a phone, and of the
// keyboard shortcut: what ends the current step from anywhere in the app.

import { sessions } from './sessions.svelte'

export type PillAction = 'done' | 'skipRest' | 'finish' | 'stop'

export const PILL_LABELS: Record<PillAction, string> = {
  done: 'Done',
  skipRest: 'Skip',
  finish: 'Finish',
  stop: 'Stop',
}

export function pillPress(action: PillAction) {
  if (action === 'stop') return void sessions.stopClock()
  // A question wants its answer, and finishing asks how it went.
  const inSight = sessions.expanded && sessions.place === 'now'
  if (action === 'finish' || (sessions.unanswered && !inSight)) return void sessions.show()
  sessions.done()
}
