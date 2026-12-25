// Where clashing things stand in a week column, which is too narrow to share.
//
// A third of a week column is thirty pixels, room for no title at all. So only
// what starts at about the same time stands side by side, two at most, and
// what starts later is laid over the earlier thing, a little inset, with all
// the width that is left: the earlier one's title is above it, and its own has
// room to be read. A day's column is wide and uses `packLanes` instead.
//
// Arithmetic only, so `scripts/calendar.test.mjs` can check it.

import { MIN_BLOCK_MINUTES, overlaps } from '../time'

/** Starts no further apart than this, in minutes, stand side by side. */
export const NEAR = 30
/** Most that stand side by side; the rest are counted in a "+N". */
export const SIDE_BY_SIDE = 2
/** Most insets one on another: a week column keeps 70px for a title. */
export const DEEPEST = 2

export interface Cascaded<T> {
  item: T
  /** How many insets in from the column's edge. */
  depth: number
  /** Which of the `lanes` that share the width left of the inset. */
  lane: number
  lanes: number
}

export function cascade<T extends { start: number; end: number }>(
  items: T[],
): { placed: Cascaded<T>[]; hidden: T[] } {
  const end = (i: T) => Math.max(i.end, i.start + MIN_BLOCK_MINUTES)
  const clash = (a: T, b: T) => overlaps(a.start, end(a), b.start, end(b))
  const sorted = [...items].sort((a, b) => a.start - b.start || b.end - a.end)

  const placed: Cascaded<T>[] = []
  const hidden: T[] = []
  let group: { item: T; lane: number }[] = []

  const flush = () => {
    if (group.length === 0) return
    const under = placed.filter((p) => group.some((g) => clash(g.item, p.item)))
    const depth = under.length ? Math.min(DEEPEST, Math.max(...under.map((p) => p.depth)) + 1) : 0
    const lanes = Math.max(...group.map((g) => g.lane)) + 1
    for (const g of group) placed.push({ ...g, depth, lanes })
    group = []
  }

  for (const item of sorted) {
    const first = group[0]?.item
    if (first && (item.start - first.start > NEAR || !group.some((g) => clash(g.item, item)))) {
      flush()
    }
    const taken = new Set(group.filter((g) => clash(g.item, item)).map((g) => g.lane))
    let lane = 0
    while (taken.has(lane)) lane++
    if (lane < SIDE_BY_SIDE) group.push({ item, lane })
    else hidden.push(item)
  }
  flush()
  return { placed, hidden }
}
