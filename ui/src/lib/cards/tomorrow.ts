// ── Plan for tomorrow ────────────────────────────────────────────────
//
// Tomorrow's pending task and block proposals, in the order the day would
// run -- so answering them here is answering them in the order you would
// hit them tomorrow, not the order a dream happened to write them in.

import { proposals, recordAs } from '../assistant/proposals.svelte'
import { byTimeOrLast } from '../boards/dashboard'
import { overview } from '../overview/overview.svelte'
import type { Proposal } from '../types'

/** A clock string sortable against a block's, or `null` for "no time". */
function timeOf(p: Proposal): string | null {
  if (p.kind === 'block') return recordAs(p, 'block')?.start.slice(11, 19) ?? null
  if (p.kind === 'task') return recordAs(p, 'task')?.dueTime ?? null
  return null
}

export function proposedTomorrow(): Proposal[] {
  return byTimeOrLast(
    proposals.forDate(overview.tomorrow).filter((p) => p.kind === 'task' || p.kind === 'block'),
    timeOf,
  )
}
