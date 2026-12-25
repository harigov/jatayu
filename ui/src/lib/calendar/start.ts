// What Start does on the calendar: a block is its task, a saved session with
// its title, or a clock on its subject; an event is a saved session or workout
// only when it has exactly that name.

import { fromForBlock, sameFrom, sessionForTitle } from '../sessions/sessions'
import { sessions } from '../sessions/sessions.svelte'
import { startButton, type StartButton } from '../todo/start'
import type { SessionsOverview, SittingFrom, TimeBlock } from '../types'

/** Before the list has been read: nothing saved, so nothing matches a title. */
const NOTHING: SessionsOverview = { open: [], today: [], saved: [], ready: [] }

const underWay = (from: SittingFrom) =>
  from.type === 'task'
    ? sessions.forTask(from.id)
    : (sessions.open.find((s) => sameFrom(s.from, from)) ?? null)

export function blockStart(block: TimeBlock): StartButton {
  const from = fromForBlock(block, sessions.overview ?? NOTHING)
  return startButton(from, underWay(from))
}

export function eventStart(title: string): StartButton | null {
  const from = sessionForTitle(title, sessions.overview ?? NOTHING)
  return from && startButton(from, underWay(from))
}
