// How many rows a card lists, by its width.

import type { WidgetSize } from '../boards/dashboard'

// ── The home cards ───────────────────────────────────────────────────
//
// Today's tasks and events, the mail waiting on you, and what is on three
// of the shelves: lists rather than counts, each row a way into the app
// that owns it, because the point of opening the page is to go and do
// the thing. The ordering rules are `dashboard.ts`'s, tested there.

/** Rows a list card draws: a few when narrow, a page's worth across. */
export function rowsInList(size: WidgetSize): number {
  return size === 'small' ? 5 : size === 'large' ? 12 : 8
}

/** Rows a ranked card draws: a short list half-width, a longer one across. */
export function rowsInRank(size: WidgetSize): number {
  return size === 'large' ? 10 : 6
}
