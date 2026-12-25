import { sessions } from '../../lib/sessions/sessions.svelte'

export type PillAction = 'done' | 'skipRest' | 'finish' | 'stop'

export const PILL_LABELS: Record<PillAction, string> = {
  done: 'Done',
  skipRest: 'Skip',
  finish: 'Finish',
  stop: 'Stop',
}

/** The one button of the pill and the phone's strip. */
export function pillPress(action: PillAction) {
  if (action === 'stop') return void sessions.stopClock()
  const front = sessions.front
  // A question wants its answer, and finishing asks how it went.
  const asks = front?.steps.find((s) => s.id === front.current)?.kind === 'ask'
  if (action === 'finish' || (action === 'done' && asks)) return void sessions.show()
  sessions.done()
}
