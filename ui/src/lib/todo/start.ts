// The Start button, wherever something can be started: a task's row and panel,
// a block or an event on the calendar, a goal's plan, a card on Home. Written
// once, so that all of them say "Go on" with the same place once it is under
// way.

import { stepPlace } from '../sessions/sessions'
import { sessions } from '../sessions/sessions.svelte'
import type { Sitting, SittingFrom, Task } from '../types'

export interface StartButton {
  label: string
  run: () => void
}

/** Whether a task has something to go through, and so earns a button of its
 *  own. Anything else is only a clock, which its menu starts. */
export function hasSteps(task: Task, openSubtasks: boolean): boolean {
  return !!task.session?.items?.length || !!task.starts || openSubtasks
}

/** Start `from`, or go on with `under`, the one already under way. */
export function startButton(from: SittingFrom, under: Sitting | null): StartButton {
  if (!under) return { label: 'Start', run: () => void sessions.start(from) }
  const step = under.steps.find((s) => s.id === under.current)
  const place = step ? stepPlace(under, step) : ''
  return {
    label: place ? `Go on · ${place}` : 'Go on',
    run: () => {
      sessions.bring(under.id)
      void sessions.refresh()
    },
  }
}

/** What Start does for a task. A clock on it is not its workout or its list,
 *  which is still to be started. */
export function taskStart(task: Task, openSubtasks = false): StartButton {
  const under = sessions.forTask(task.id)
  const onlyClock = under?.look === 'clock' && hasSteps(task, openSubtasks)
  return startButton({ type: 'task', id: task.id }, onlyClock ? null : under)
}
