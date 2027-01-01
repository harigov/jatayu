// Read a chart with a finger, or a pointer.
//
//   <div class="plot" use:scrub={{ read: (x, y) => (active = nearest(x)), clear: () => (active = null) }}>
//
// Dragging along it reads what is under the finger, and so does a tap. A drag
// up or down is the page's, and leaves the chart as it was: the browser says
// so only once it has started to scroll, by which time a chart that answers
// the first touch has a reading stuck on it. What was read stays when the
// finger lifts, to be looked at, and goes with a press anywhere else.
//
// A pointer reads by being over it, as ever.

import { SWIPE_EDGE } from '../phone/phone.svelte'
import { takeTouch } from './finger'

export interface Scrub {
  /** Where on the screen it is being read. */
  read: (x: number, y: number, e: PointerEvent) => void
  clear: () => void
  disabled?: boolean
}

const SLOP = 7

export function scrub(node: HTMLElement, options: Scrub) {
  const me = {}
  let now = options
  let from: { id: number; x: number; y: number; reading: boolean } | null = null
  /** A finger has left a reading on it. */
  let stays = false

  function down(e: PointerEvent) {
    if (now.disabled) return
    if (e.pointerType !== 'touch') return now.read(e.clientX, e.clientY, e)
    if (!e.isPrimary) {
      from = null
      return
    }
    from = { id: e.pointerId, x: e.clientX, y: e.clientY, reading: false }
  }

  function move(e: PointerEvent) {
    if (now.disabled) return
    if (e.pointerType !== 'touch') return now.read(e.clientX, e.clientY, e)
    if (!from || e.pointerId !== from.id) return
    if (!from.reading) {
      const across = Math.abs(e.clientX - from.x)
      // In from the screen's edge is the way back.
      if (from.x <= SWIPE_EDGE) return
      if (across < SLOP || across < Math.abs(e.clientY - from.y)) return
      if (!takeTouch(me)) {
        from = null
        return
      }
      from.reading = true
    }
    say(e)
  }

  function say(e: PointerEvent) {
    now.read(e.clientX, e.clientY, e)
    if (stays) return
    stays = true
    window.addEventListener('pointerdown', elsewhere, true)
  }

  function up(e: PointerEvent) {
    if (!from || e.pointerId !== from.id) return
    const tapped = !from.reading && Math.hypot(e.clientX - from.x, e.clientY - from.y) < SLOP * 1.5
    from = null
    if (tapped) say(e)
  }

  function cancel(e: PointerEvent) {
    if (from?.id === e.pointerId) from = null
  }

  function leave(e: PointerEvent) {
    // A finger lifting is not a pointer leaving: what it read stays.
    if (e.pointerType !== 'touch') now.clear()
  }

  function elsewhere(e: PointerEvent) {
    if (e.target instanceof Node && node.contains(e.target)) return
    forget()
    now.clear()
  }
  function forget() {
    stays = false
    window.removeEventListener('pointerdown', elsewhere, true)
  }

  node.addEventListener('pointerdown', down)
  node.addEventListener('pointermove', move)
  node.addEventListener('pointerup', up)
  node.addEventListener('pointercancel', cancel)
  node.addEventListener('pointerleave', leave)
  node.classList.add('scrubs')
  // A page that turns by a sideways drag leaves this alone (`finger.ts`).
  node.dataset.sideways = ''

  return {
    update(next: Scrub) {
      now = next
    },
    destroy() {
      forget()
      node.removeEventListener('pointerdown', down)
      node.removeEventListener('pointermove', move)
      node.removeEventListener('pointerup', up)
      node.removeEventListener('pointercancel', cancel)
      node.removeEventListener('pointerleave', leave)
    },
  }
}
