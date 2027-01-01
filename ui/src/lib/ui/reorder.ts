// A list people put in order, by hand, with a finger.
//
//   <ol use:reorder={{ move: (id, before) => upnext.move(id, before) }}>
//     {#each items as item (item.id)}
//       <li data-order={item.id}> ... <button data-grip aria-label="Reorder"> ... </li>
//
// The row comes up under the finger, the others make room for it, and the list
// scrolls when it is taken near an end. Picked up by its grip, or with `hold`
// by holding still on any of it (`hold-drag.ts`).
//
// The menu's Move up and Move down stay: this is not for everybody's hands.
// On a desktop the list has its own drag, and this does nothing.

import { tick } from 'svelte'
import { reducedMotion } from './back-swipe'
import { glide } from './finger'
import { holdDrag } from './hold-drag'

export interface Reorder {
  /** Put `id` before `before`, or last when that is null. Called only when it
   *  is somewhere new. */
  move: (id: string, before: string | null) => unknown
  hold?: boolean
  disabled?: boolean
  /** Which way the list runs. */
  axis?: 'y' | 'x'
}

/** One thing in the list as it stood when the row was picked up: where it
 *  starts, and how far it is from there to the start of the next. */
export interface Place {
  id: string
  at: number
  size: number
}

/**
 * Where a row picked up from `from` belongs, its own start now at `at`: its
 * place among the others, counted without it. The nearest of the gaps there
 * would be with it taken out.
 */
export function placeFor(places: readonly Place[], from: number, at: number): number {
  const mine = places[from]
  if (!mine) return from
  let best = from
  let least = Infinity
  let gap = places[0]?.at ?? 0
  for (let i = 0, k = 0; k < places.length; i++) {
    if (i === from) continue
    const off = Math.abs(gap - at)
    if (off < least) {
      least = off
      best = k
    }
    const other = places[i]
    if (!other) break
    gap += other.size
    k++
  }
  return best
}

/** How far each of the others stands from where it was, to leave room at `to`. */
export function shifts(places: readonly Place[], from: number, to: number): number[] {
  const size = places[from]?.size ?? 0
  return places.map((_, i) => {
    if (i === from) return 0
    // Its place among the others, without the one in the hand.
    const k = i > from ? i - 1 : i
    return (i > from ? -size : 0) + (k >= to ? size : 0)
  })
}

export function reorder(node: HTMLElement, options: Reorder) {
  let now = options
  let rows: HTMLElement[] = []
  let places: Place[] = []
  let from = -1
  let to = -1
  let start = { x: 0, y: 0, scroll: 0 }
  let by = 0
  let settling = false

  const across = () => now.axis === 'x'
  const css = (px: number) =>
    across() ? `translate3d(${px}px, 0, 0)` : `translate3d(0, ${px}px, 0)`

  /** Ours, and not those of a list inside one of them. */
  function mine(): HTMLElement[] {
    return [...node.querySelectorAll<HTMLElement>('[data-order]')].filter(
      (el) => el.parentElement?.closest('[data-orders]') === node,
    )
  }

  /** Where the list stands on the screen: it moves as what holds it scrolls. */
  function origin(): number {
    const box = node.getBoundingClientRect()
    return across() ? box.left : box.top
  }

  function lift(target: Element, x: number, y: number): boolean {
    if (settling) return false
    rows = mine()
    from = rows.findIndex((el) => el.contains(target))
    if (from < 0 || rows.length < 2) return false
    const base = origin()
    const edges = rows.map((el) => {
      const r = el.getBoundingClientRect()
      return across()
        ? { at: r.left - base, end: r.right - base }
        : { at: r.top - base, end: r.bottom - base }
    })
    places = rows.map((el, i) => {
      const { at, end } = edges[i]!
      return { id: el.dataset.order ?? '', at, size: (edges[i + 1]?.at ?? end) - at }
    })
    to = from
    by = 0
    start = { x, y, scroll: base }
    node.classList.add('reordering')
    rows[from]?.classList.add('lifted')
    return true
  }

  function move(x: number, y: number) {
    const place = places[from]
    const row = rows[from]
    if (!place || !row) return
    // The finger, and how far the list has gone by under it.
    by = (across() ? x - start.x : y - start.y) + (start.scroll - origin())
    row.style.transform = css(by)
    const next = placeFor(places, from, place.at + by)
    if (next === to) return
    to = next
    navigator.vibrate?.(4)
    for (const [i, off] of shifts(places, from, to).entries()) {
      if (i !== from) rows[i]!.style.transform = off === 0 ? '' : css(off)
    }
  }

  function clear() {
    node.classList.remove('reordering')
    for (const el of rows) {
      el.classList.remove('lifted')
      el.style.transform = ''
    }
    rows = []
    places = []
    from = to = -1
  }

  async function drop() {
    const row = rows[from]
    const place = places[from]
    if (!row || !place) return clear()
    const others = places.filter((_, i) => i !== from)
    const before = others[to]?.id ?? null
    const gap = others.slice(0, to).reduce((sum, o) => sum + o.size, places[0]?.at ?? 0)
    settling = true
    try {
      const rest = gap - place.at
      if (!reducedMotion()) {
        await glide(row, { transform: css(rest) }, 160, { transform: css(by) })
      }
      row.style.transform = css(rest)
      if (to !== from) {
        const wait = new Promise((done) => setTimeout(done, 600))
        await Promise.race([Promise.resolve(now.move(place.id, before)).catch(() => {}), wait])
        await tick()
      }
    } finally {
      clear()
      settling = false
    }
  }

  const held = () => ({
    lift,
    move,
    drop: () => void drop(),
    cancel: clear,
    hold: now.hold,
    disabled: now.disabled,
    scrolls: across() ? () => null : undefined,
  })
  node.dataset.orders = ''
  const drag = holdDrag(node, held())

  return {
    update(next: Reorder) {
      now = next
      drag.update(held())
    },
    destroy: () => drag.destroy(),
  }
}
