// A phone's sidebar, under a finger.
//
// The drawer comes out with a drag from the screen's left edge, where there is
// nothing to go back to and the top bar has its button; with something open,
// that same drag goes back (`phone.svelte.ts`). Out, it is pushed back in from
// anywhere on it or beside it. Both are the button and the scrim by another
// way: `sidebar` says whether it is out, and this only carries it there.

import { tick } from 'svelte'
import { back, phone, SWIPE_EDGE } from '../phone/phone.svelte'
import { reducedMotion } from '../ui/back-swipe'
import { claimsSideways, followFinger, glide } from '../ui/finger'
import { sidebar } from './sidebar.svelte'

/** Let go with this much of its width out of place, it goes the rest of the
 *  way; or sooner, at this speed. */
const SHARE = 0.35
const SPEED = 0.35
const FLICK = 24

/** Whether letting go `dx` along the way, `speed` in the same direction, of a
 *  drawer `width` wide takes it the rest of the way. */
export function carried(dx: number, width: number, speed: number): boolean {
  if (dx <= 0 || speed < -0.1) return false
  return dx >= width * SHARE || (dx >= FLICK && speed >= SPEED)
}

const aside = () => document.querySelector<HTMLElement>('.sidebar.folded')
const scrim = () => document.querySelector<HTMLElement>('.scrim.drawer')

/** `use:drawer`, on the box the sidebar and the app are in. */
export function drawer(node: HTMLElement) {
  /** Which way this drag is taking it; what it started from. */
  let opening = false
  let busy = false
  let width = 0
  /** How far out it is, from none of it (0) to all of it (`width`). */
  let out = 0

  function draw(to: number) {
    out = Math.max(0, Math.min(width, to))
    const el = aside()
    if (el) {
      el.style.transition = 'none'
      el.style.translate = `${out - width}px 0`
    }
    const behind = scrim()
    if (behind) {
      behind.style.animation = 'none'
      behind.style.opacity = String(width > 0 ? out / width : 1)
    }
  }

  /** What the stylesheet says again. */
  function clear() {
    const el = aside()
    el?.style.removeProperty('translate')
    // Its own way there is a transition: not from here, where it already is.
    requestAnimationFrame(() => el?.style.removeProperty('transition'))
    for (const property of ['animation', 'opacity']) scrim()?.style.removeProperty(property)
  }

  async function settle(show: boolean, speed: number) {
    const el = aside()
    busy = true
    try {
      if (el && !reducedMotion()) {
        const to = show ? width : 0
        const ms = Math.max(90, Math.min(220, Math.abs(to - out) / Math.max(Math.abs(speed), 1.4)))
        const from = { translate: `${out - width}px 0` }
        void scrim()?.animate([{ opacity: show ? 1 : 0 }], { duration: ms, fill: 'forwards' })
        await glide(el, { translate: `${to - width}px 0` }, ms, from)
      }
      draw(show ? width : 0)
      if (!show) sidebar.hide()
      await tick()
    } finally {
      clear()
      busy = false
    }
  }

  const begins = (e: TouchEvent, touch: Touch): boolean => {
    if (!phone.on || busy || !(e.target instanceof Element)) return false
    opening = !sidebar.peeking
    if (!opening) {
      return (
        e.target.closest('.sidebar.peeking, .scrim.drawer') !== null &&
        !claimsSideways(e.target, aside())
      )
    }
    return (
      touch.clientX <= SWIPE_EDGE &&
      back.depth === 0 &&
      // The button that does the same: a page that has none has no drawer.
      document.querySelector('header.strip .fold') !== null &&
      !claimsSideways(e.target, node, true)
    )
  }

  const stop = followFinger(node, {
    begins,
    wants: (x, y) => (opening ? x > 0 : x < 0) && Math.abs(x) > Math.abs(y) * 1.2,
    taken: () => {
      width = aside()?.offsetWidth ?? 0
      // Its keyboard goes with it, as it does for its button.
      if (opening && document.activeElement instanceof HTMLElement) document.activeElement.blur()
      if (opening) sidebar.open()
      draw(opening ? 0 : width)
    },
    move: (x) => draw(opening ? x : width + x),
    end: (x, _y, speed) => {
      const went = carried(opening ? x : -x, width, opening ? speed.x : -speed.x)
      void settle(opening ? went : !went, speed.x)
    },
    cancel: () => void settle(!opening, 0),
  })

  return { destroy: stop }
}
