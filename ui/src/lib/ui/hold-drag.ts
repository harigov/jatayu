// Pick something up with a finger and put it somewhere else.
//
// HTML's own drag and drop is for a mouse: on a phone it takes over the long
// press and then loses the finger, so everything that is dragged about is
// `draggable={!phone.on}`, and picked up through this instead. By its grip
// (`data-grip`), at once; or, with `hold`, by holding a finger still on it for
// a moment, which is how an iPhone's own lists and calendar do it.
//
// A hold is how a row's menu is asked for too, and both keep working: let go
// without having moved, it was the menu that was wanted, and this asks for it.
//
// `reorder.ts` is the list people put in order, made of this.

import { phone } from '../phone/phone.svelte'
import { leaveTouch, takeTouch } from './finger'

export interface HoldDrag {
  /** Something under the finger is being picked up. False when it is not
   *  something that can be: the touch stays whatever it was. */
  lift: (target: Element, x: number, y: number) => boolean
  /** Where the finger is, on the screen. Said again when the list scrolls
   *  under a finger that is still. */
  move: (x: number, y: number) => void
  /** Let go here, having been moved. */
  drop: (x: number, y: number) => void
  /** Put back where it was: not moved at all, or the touch was taken away. */
  cancel: () => void
  /** By holding still on it, not only by its grip. */
  hold?: boolean
  disabled?: boolean
  /** The box that scrolls when the finger nears its end; the nearest one that
   *  can, unless this says. Null for none. */
  scrolls?: () => HTMLElement | null
}

/** Shorter than the system's own long press (500 ms), to be there first. */
export const HOLD_MS = 380
/** A finger held still still moves by this much. */
const STILL = 8
/** How near the end of the list it starts to scroll, and how fast at most, in
 *  pixels a frame. */
const NEAR = 72
const FASTEST = 14

/** How far to scroll this frame for a finger at `at` in a box from `from` to
 *  `to`: faster the nearer the edge. */
export function nudge(at: number, from: number, to: number): number {
  if (to - from < NEAR * 2) return 0
  if (at < from + NEAR) return -FASTEST * Math.min(1, (from + NEAR - at) / NEAR)
  if (at > to - NEAR) return FASTEST * Math.min(1, (at - (to - NEAR)) / NEAR)
  return 0
}

export function scrollerOf(from: Element | null): HTMLElement | null {
  for (let at = from; at && at !== document.body; at = at.parentElement) {
    if (!(at instanceof HTMLElement) || at.scrollHeight <= at.clientHeight + 1) continue
    if (/(auto|scroll)/.test(getComputedStyle(at).overflowY)) return at
  }
  return null
}

/** The menus this has asked for itself, to let those through. */
const asked = new WeakSet<Event>()

export function holdDrag(node: HTMLElement, options: HoldDrag) {
  const me = {}
  let now = options
  let touch: { id: number; x: number; y: number; target: Element; grip: boolean } | null = null
  let lifted = false
  let moved = false
  let at = { x: 0, y: 0 }
  let timer: ReturnType<typeof setTimeout> | undefined
  let frame = 0
  let scroller: HTMLElement | null = null

  function lift() {
    if (!touch || lifted || !takeTouch(me)) return false
    if (!now.lift(touch.target, touch.x, touch.y)) {
      // Nothing to pick up there, so it may still be a swipe or a pinch.
      leaveTouch(me)
      touch = null
      return false
    }
    lifted = true
    moved = false
    scroller = now.scrolls ? now.scrolls() : scrollerOf(touch.target)
    navigator.vibrate?.(10)
    frame = requestAnimationFrame(scrollOn)
    return true
  }

  /** While a finger waits near an end, the list goes by under it. */
  function scrollOn() {
    if (!lifted) return
    frame = requestAnimationFrame(scrollOn)
    if (!scroller || !moved) return
    const box = scroller.getBoundingClientRect()
    const by = nudge(at.y, Math.max(0, box.top), Math.min(window.innerHeight, box.bottom))
    if (by === 0) return
    const was = scroller.scrollTop
    scroller.scrollTop += by
    if (scroller.scrollTop !== was) now.move(at.x, at.y)
  }

  function letGo() {
    clearTimeout(timer)
    cancelAnimationFrame(frame)
    touch = null
    lifted = false
    scroller = null
  }

  function start(e: TouchEvent) {
    if (touch) {
      // A second finger: put it back.
      const was = lifted
      letGo()
      if (was) now.cancel()
      leaveTouch(me)
      return
    }
    const t = e.touches[0]
    if (!phone.on || now.disabled || e.touches.length !== 1 || !t) return
    if (!(e.target instanceof Element)) return
    const grip = e.target.closest('[data-grip]') !== null
    if (!grip && (!now.hold || e.target.closest('input, textarea, [contenteditable="true"]')))
      return
    touch = { id: t.identifier, x: t.clientX, y: t.clientY, target: e.target, grip }
    at = { x: t.clientX, y: t.clientY }
    if (!grip) timer = setTimeout(lift, HOLD_MS)
  }

  function move(e: TouchEvent) {
    if (!touch) return
    const id = touch.id
    const t = [...e.touches].find((one) => one.identifier === id)
    if (!t) return
    const far = Math.hypot(t.clientX - touch.x, t.clientY - touch.y)
    if (!lifted) {
      if (touch.grip) {
        if (e.cancelable) e.preventDefault()
        if (far < 3 || !lift()) return
      } else {
        // A scroll, or a swipe of the row.
        if (far > STILL) letGo()
        return
      }
    }
    if (e.cancelable) e.preventDefault()
    if (far > STILL) moved = true
    at = { x: t.clientX, y: t.clientY }
    if (moved) now.move(at.x, at.y)
  }

  function end(e: TouchEvent) {
    if (!touch) return
    const { target, grip } = touch
    const was = lifted
    letGo()
    if (!was) return
    // What was dragged is not also pressed.
    if (e.cancelable) e.preventDefault()
    if (moved) return now.drop(at.x, at.y)
    now.cancel()
    if (grip || !target.isConnected) return
    const menu = new MouseEvent('contextmenu', {
      bubbles: true,
      cancelable: true,
      clientX: at.x,
      clientY: at.y,
      button: 2,
    })
    asked.add(menu)
    target.dispatchEvent(menu)
  }

  function cancel() {
    const was = lifted
    letGo()
    if (was) now.cancel()
  }

  /** The system's own long press, or `longpress.ts`'s, while something is in
   *  the hand: its menu waits until it is known that a menu was wanted. */
  function menu(e: Event) {
    if (!lifted || asked.has(e)) return
    e.preventDefault()
    e.stopPropagation()
  }

  node.addEventListener('touchstart', start, { passive: true })
  node.addEventListener('touchmove', move, { passive: false })
  node.addEventListener('touchend', end, { passive: false })
  node.addEventListener('touchcancel', cancel, { passive: true })
  node.addEventListener('contextmenu', menu, true)

  return {
    update(next: HoldDrag) {
      now = next
    },
    destroy() {
      cancel()
      node.removeEventListener('touchstart', start)
      node.removeEventListener('touchmove', move)
      node.removeEventListener('touchend', end)
      node.removeEventListener('touchcancel', cancel)
      node.removeEventListener('contextmenu', menu, true)
    },
  }
}
