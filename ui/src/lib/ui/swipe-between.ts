// Drag a page sideways to the one beside it: the next day, the next month, the
// next picture.
//
//   <div use:swipeBetween={{ next: () => calendar.step(1), prev: () => calendar.step(-1) }}>
//
// For anything with a ‹ and a › on a phone: this is another way to press them,
// never the only one. The page goes with the finger, and what is beside it
// comes in from the other side once the finger has let go far enough along.
// Where there is nothing that way (`null`) it gives a little and comes back.
//
// A drag is not the page's when something in it wants it: a row that swipes, a
// strip that scrolls sideways, a chart read by dragging along it
// (`data-sideways`). Nor is one from the screen's left edge, which goes back.

import { tick } from 'svelte'
import { phone, SWIPE_EDGE } from '../phone/phone.svelte'
import { reducedMotion } from './back-swipe'
import { claimsSideways, followFinger, glide, rubber, type Speed } from './finger'

export interface SwipeBetween {
  /** A drag to the left: the next one. Null where there is none. */
  next: (() => unknown) | null
  /** A drag to the right: the one before. */
  prev: (() => unknown) | null
  disabled?: boolean
  /** What moves, where it is not the box itself: the box may hold a heading
   *  that stays. Asked for as the drag starts. */
  moves?: () => HTMLElement | null | undefined
  /** Whether a drag that begins on this is the page's. For what cannot be
   *  told from the page: the part of it that is being written in. */
  from?: (target: EventTarget | null) => boolean
}

/** Let go past this share of the width, the page turns; */
const SHARE = 0.3
/** or sooner, thrown at this speed, having gone this far. */
const SPEED = 0.35
const FLICK = 28

/** What letting go does: 1 for the next, -1 for the one before, 0 to stay.
 *  `dx` is how far the page has gone, `speed` how fast, both signed. */
export function turned(
  dx: number,
  width: number,
  speed: number,
  can: { next: boolean; prev: boolean },
): -1 | 0 | 1 {
  const way = dx < 0 ? 1 : dx > 0 ? -1 : 0
  if (way === 0 || !(way === 1 ? can.next : can.prev)) return 0
  const along = -way * speed
  // Thrown back towards where it came from: a change of mind.
  if (along < -0.1) return 0
  const far = Math.abs(dx)
  return far >= width * SHARE || (far >= FLICK && along >= SPEED) ? way : 0
}

export function swipeBetween(node: HTMLElement, options: SwipeBetween) {
  let now = options
  /** The last page is still on its way. */
  let busy = false
  let box: HTMLElement = node
  let clipped: { el: HTMLElement; was: string } | null = null
  let dx = 0

  function draw(by: number) {
    dx = by
    box.style.transform = by === 0 ? '' : `translate3d(${by}px, 0, 0)`
  }

  /** Half off the screen it is wider than what holds it. */
  function hold() {
    box = now.moves?.() ?? node
    const around = box.parentElement
    if (!around) return
    clipped = { el: around, was: around.style.overflowX }
    around.style.overflowX = 'clip'
  }
  function release() {
    draw(0)
    if (clipped) clipped.el.style.overflowX = clipped.was
    clipped = null
  }

  async function settle(way: -1 | 0 | 1, speed: Speed) {
    const width = box.clientWidth || window.innerWidth
    busy = true
    try {
      if (way === 0) {
        await glide(box, { transform: 'translate3d(0, 0, 0)' }, dx === 0 ? 0 : 200)
        return
      }
      const still = reducedMotion()
      const off = -way * width
      const ms = Math.max(
        90,
        Math.min(190, (width - Math.abs(dx)) / Math.max(Math.abs(speed.x), 2)),
      )
      if (!still) await glide(box, { transform: `translate3d(${off}px, 0, 0)` }, ms)
      draw(still ? 0 : off)
      await (way === 1 ? now.next : now.prev)?.()
      await tick()
      if (still || !box.isConnected) return
      // What is here now, from the other side.
      draw(0)
      await glide(box, { transform: 'translate3d(0, 0, 0)', opacity: 1 }, 190, {
        transform: `translate3d(${-off * 0.4}px, 0, 0)`,
        opacity: 0.2,
      })
    } finally {
      release()
      busy = false
    }
  }

  const stop = followFinger(node, {
    begins: (e, touch) =>
      phone.on &&
      !now.disabled &&
      !busy &&
      (now.next !== null || now.prev !== null) &&
      touch.clientX > SWIPE_EDGE &&
      (now.from?.(e.target) ?? true) &&
      !claimsSideways(e.target, node),
    wants: (x, y) => Math.abs(x) > Math.abs(y) * 1.3,
    taken: hold,
    move: (x) => draw((x < 0 ? now.next : now.prev) ? x : rubber(x)),
    end: (x, _y, speed) =>
      void settle(
        turned(x, box.clientWidth || window.innerWidth, speed.x, {
          next: now.next !== null,
          prev: now.prev !== null,
        }),
        speed,
      ),
    cancel: () => void settle(0, { x: 0, y: 0 }),
  })
  // Up and down stay the browser's; see app.css.
  node.classList.add('turns')

  return {
    update(next: SwipeBetween) {
      now = next
    },
    destroy: stop,
  }
}
