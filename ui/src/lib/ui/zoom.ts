// Two fingers, and two taps: looking closer.
//
// `pinch` is for whatever has a size of its own to change -- a PDF's pages, a
// calendar's hours, a wall of photographs. It says by how much the fingers have
// spread and where, and what to do about it is the caller's.
//
// `pictureGestures` is the whole of what a photograph does over the whole
// screen: two fingers or two taps to look closer, a finger to move about in it,
// and, once it is all in view again, sideways to the next and down to put it
// away. Use it through `PictureView.svelte` unless the viewer is one of its own.
//
// Nothing here zooms the page itself. The app holds that still (`touch.ts`):
// its bars and buttons growing under a pinch is a web page's way.

import { tick } from 'svelte'
import { phone, SWIPE_EDGE } from '../phone/phone.svelte'
import { reducedMotion } from './back-swipe'
import { dropped } from './drag-close'
import { glide, rubber, SLOP, speedOf, takeTouch, touchTaken } from './finger'
import { turned } from './swipe-between'

/** How much larger than its place a picture is drawn, and how far it is from
 *  the middle of it. */
export interface View {
  scale: number
  x: number
  y: number
}

interface Size {
  width: number
  height: number
}

export const WHOLE: View = { scale: 1, x: 0, y: 0 }
/** What two taps go to. */
export const CLOSER = 2.5
const CLOSEST = 6
/** Under this, let go of, it is the whole of it again. */
const NEARLY = 1.06

/** `view` at another scale, with what is under (`px`, `py`) still under it.
 *  Measured from the middle of the box. */
export function zoomAt(view: View, scale: number, px: number, py: number): View {
  const by = scale / view.scale
  return { scale, x: px - (px - view.x) * by, y: py - (py - view.y) * by }
}

/** `view` with no more of the box empty than there has to be: the picture's
 *  edge is as far in as it goes. `content` is its size at scale 1. */
export function kept(view: View, content: Size, box: Size): View {
  const room = (of: number, within: number) => Math.max(0, (of * view.scale - within) / 2)
  const hold = (at: number, most: number) => Math.max(-most, Math.min(most, at)) || 0
  return {
    scale: view.scale,
    x: hold(view.x, room(content.width, box.width)),
    y: hold(view.y, room(content.height, box.height)),
  }
}

// ── Two fingers ──────────────────────────────────────────────────────────

export interface Pinch {
  /** Two fingers are down, with (`x`, `y`) between them on the screen. Return
   *  false to leave them alone. */
  start: (x: number, y: number) => void | false
  /** They have spread by `scale` since, and are at (`x`, `y`) now. */
  move: (scale: number, x: number, y: number) => void
  end: (scale: number) => void
  /** Two taps in one place, where that means something. */
  twice?: (x: number, y: number) => void
  disabled?: boolean
}

const between = (a: Touch, b: Touch) => ({
  x: (a.clientX + b.clientX) / 2,
  y: (a.clientY + b.clientY) / 2,
  apart: Math.max(1, Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY)),
})

/** Two taps this close together in time and place are one gesture. */
const TWICE_MS = 300
const TWICE_PX = 28

/**
 * `use:pinch`. One finger stays the browser's, to scroll by, so the box wants
 * `touch-action: pan-x pan-y` (the class `pinches`, which this gives it).
 */
export function pinch(node: HTMLElement, options: Pinch) {
  const me = {}
  let now = options
  let from = 0
  let scale = 1
  let tap: { x: number; y: number; at: number } | null = null
  let down: { x: number; y: number } | null = null

  function start(e: TouchEvent) {
    const [a, b] = e.touches
    if (!phone.on || now.disabled) return
    if (a && !b) {
      down = { x: a.clientX, y: a.clientY }
      return
    }
    down = null
    tap = null
    if (!a || !b || e.touches.length !== 2 || !takeTouch(me)) return
    const at = between(a, b)
    if (now.start(at.x, at.y) === false) return
    from = at.apart
    scale = 1
  }

  function move(e: TouchEvent) {
    const [a, b] = e.touches
    if (!a || !b || from === 0) return
    if (e.cancelable) e.preventDefault()
    const at = between(a, b)
    scale = at.apart / from
    now.move(scale, at.x, at.y)
  }

  function end(e: TouchEvent) {
    if (from > 0) {
      if (e.touches.length >= 2) return
      from = 0
      now.end(scale)
      return
    }
    const touch = e.changedTouches[0]
    if (!now.twice || !touch || !down || touchTaken(me)) return
    const moved = Math.hypot(touch.clientX - down.x, touch.clientY - down.y)
    down = null
    if (moved > SLOP) {
      tap = null
      return
    }
    const last = tap
    tap = { x: touch.clientX, y: touch.clientY, at: e.timeStamp }
    if (!last || tap.at - last.at > TWICE_MS) return
    if (Math.hypot(tap.x - last.x, tap.y - last.y) > TWICE_PX) return
    tap = null
    // Or the browser answers the second tap as well.
    if (e.cancelable) e.preventDefault()
    now.twice(touch.clientX, touch.clientY)
  }

  function cancel() {
    down = null
    if (from === 0) return
    from = 0
    now.end(scale)
  }

  node.addEventListener('touchstart', start, { passive: true })
  node.addEventListener('touchmove', move, { passive: false })
  node.addEventListener('touchend', end, { passive: false })
  node.addEventListener('touchcancel', cancel, { passive: true })
  node.classList.add('pinches')

  return {
    update(next: Pinch) {
      now = next
    },
    destroy() {
      node.removeEventListener('touchstart', start)
      node.removeEventListener('touchmove', move)
      node.removeEventListener('touchend', end)
      node.removeEventListener('touchcancel', cancel)
    },
  }
}

// ── A picture over the whole screen ──────────────────────────────────────

export interface PictureGestures {
  /** The picture in the box: what is moved. Asked for at each touch, since
   *  another takes its place. */
  picture: () => HTMLElement | null | undefined
  /** Which picture it is. A change puts it back to the whole of it. */
  key: unknown
  next?: (() => unknown) | null
  prev?: (() => unknown) | null
  /** Dragged down. */
  close?: () => unknown
  /** One tap, once it is clear that it is not two: the bars, out of the way. */
  tap?: () => void
  /** What is behind it, to lighten as it is dragged down. */
  behind?: () => HTMLElement | null | undefined
  /** Zoomed, or back to the whole of it. */
  onzoom?: (closer: boolean) => void
  disabled?: boolean
}

/** `use:pictureGestures`, on the box a picture stands in the middle of. */
export function pictureGestures(node: HTMLElement, options: PictureGestures) {
  const me = {}
  let now = options
  let view: View = WHOLE
  let busy = false

  /** One finger moving it, or two; `way` once one finger's drag is known for
   *  what it is at scale 1. */
  let held: {
    fingers: 1 | 2
    x: number
    y: number
    apart: number
    from: View
    way: 'about' | 'across' | 'down' | null
  } | null = null
  let trail: { x: number; y: number; at: number }[] = []
  let began: { x: number; y: number } | null = null
  let tap: { x: number; y: number; at: number } | null = null
  let waiting: ReturnType<typeof setTimeout> | undefined

  const what = () => now.picture() ?? null

  function sizes(el: HTMLElement) {
    return {
      content: { width: el.offsetWidth, height: el.offsetHeight },
      box: { width: node.clientWidth, height: node.clientHeight },
    }
  }
  /** From the middle of the box. */
  function spot(x: number, y: number) {
    const r = node.getBoundingClientRect()
    return { x: x - (r.left + r.width / 2), y: y - (r.top + r.height / 2) }
  }
  const css = (v: View) => `translate3d(${v.x}px, ${v.y}px, 0) scale(${v.scale})`

  function draw(el: HTMLElement, v: View) {
    view = v
    el.style.transform = v.scale === 1 && v.x === 0 && v.y === 0 ? '' : css(v)
  }
  function fade(share: number) {
    const el = now.behind?.()
    if (el) el.style.opacity = share >= 1 ? '' : String(Math.max(0, share))
  }

  async function to(el: HTMLElement, v: View, ms = 220) {
    const from = css(view)
    draw(el, v)
    now.onzoom?.(v.scale > 1)
    await glide(el, { transform: css(v) }, reducedMotion() ? 0 : ms, { transform: from })
  }

  function start(e: TouchEvent) {
    if (!phone.on || now.disabled || busy) return
    const el = what()
    if (!el) return
    const [a, b] = e.touches
    if (a && b && e.touches.length === 2) {
      // The second finger of a drag already going somewhere: put it back first.
      if (held?.way === 'across' || held?.way === 'down') {
        fade(1)
        draw(el, WHOLE)
      }
      if (!takeTouch(me)) return
      const at = between(a, b)
      const p = spot(at.x, at.y)
      held = { fingers: 2, x: p.x, y: p.y, apart: at.apart, from: view, way: 'about' }
      began = null
      tap = null
      clearTimeout(waiting)
    } else if (a && e.touches.length === 1) {
      // In from the edge is the way back, unless it is being moved about in.
      if (a.clientX <= SWIPE_EDGE && view.scale === 1) return
      began = { x: a.clientX, y: a.clientY }
      held = { fingers: 1, x: a.clientX, y: a.clientY, apart: 0, from: view, way: null }
      trail = []
    }
  }

  function move(e: TouchEvent) {
    const el = what()
    if (!held || !el || busy) return
    const [a, b] = e.touches
    if (held.fingers === 2 && a && b) {
      if (e.cancelable) e.preventDefault()
      const at = between(a, b)
      const p = spot(at.x, at.y)
      // A little past either end, and back from there when they lift.
      const asked = held.from.scale * (at.apart / held.apart)
      const scale =
        asked < 1
          ? 1 - rubber(1 - asked, 0.3)
          : asked > CLOSEST
            ? CLOSEST + rubber(asked - CLOSEST, 1)
            : asked
      const v = zoomAt(held.from, scale, held.x, held.y)
      draw(el, { scale, x: v.x + (p.x - held.x), y: v.y + (p.y - held.y) })
      return
    }
    if (held.fingers !== 1 || !a) return
    const dx = a.clientX - held.x
    const dy = a.clientY - held.y
    if (held.way === null) {
      if (Math.max(Math.abs(dx), Math.abs(dy)) < SLOP) return
      // Gone this far it is no tap, whether or not it is for anything else.
      began = null
      const closer = view.scale > 1
      const across = Math.abs(dx) > Math.abs(dy)
      if (!closer && !across && (dy < 0 || !now.close)) return
      if (!closer && across && !now.next && !now.prev) return
      if (!takeTouch(me)) {
        held = null
        return
      }
      held = {
        ...held,
        x: a.clientX,
        y: a.clientY,
        from: view,
        way: closer ? 'about' : across ? 'across' : 'down',
      }
      return
    }
    if (e.cancelable) e.preventDefault()
    trail.push({ x: a.clientX, y: a.clientY, at: e.timeStamp })
    if (trail.length > 5) trail.shift()
    if (held.way === 'about') {
      const { content, box } = sizes(el)
      const asked = { scale: view.scale, x: held.from.x + dx, y: held.from.y + dy }
      const most = kept(asked, content, box)
      draw(el, {
        scale: view.scale,
        x: most.x + rubber(asked.x - most.x),
        y: most.y + rubber(asked.y - most.y),
      })
    } else if (held.way === 'across') {
      draw(el, { scale: 1, x: (dx < 0 ? now.next : now.prev) ? dx : rubber(dx), y: 0 })
    } else {
      const down = Math.max(0, dy)
      const share = Math.min(1, down / (node.clientHeight || 1))
      draw(el, { scale: 1 - share * 0.35, x: dx * 0.6, y: down })
      fade(1 - share * 1.4)
    }
  }

  async function turn(el: HTMLElement, way: -1 | 1, speed: number) {
    const off = -way * node.clientWidth
    const from = css(view)
    const ms = Math.max(
      90,
      Math.min(190, (node.clientWidth - Math.abs(view.x)) / Math.max(Math.abs(speed), 2)),
    )
    busy = true
    try {
      if (!reducedMotion()) {
        await glide(el, { transform: `translate3d(${off}px, 0, 0)` }, ms, { transform: from })
      }
      draw(el, { scale: 1, x: off, y: 0 })
      await (way === 1 ? now.next : now.prev)?.()
      await tick()
      // The same picture, when there turned out to be no other.
      draw(el, WHOLE)
      const come = what()
      if (!come) return
      draw(come, WHOLE)
      if (reducedMotion()) return
      await glide(come, { transform: 'none', opacity: 1 }, 180, {
        transform: `translate3d(${-off * 0.35}px, 0, 0)`,
        opacity: 0,
      })
    } finally {
      busy = false
    }
  }

  async function goDown(el: HTMLElement) {
    busy = true
    try {
      if (!reducedMotion()) {
        await glide(
          el,
          {
            transform: `translate3d(${view.x}px, ${node.clientHeight}px, 0) scale(0.6)`,
            opacity: 0,
          },
          170,
        )
      }
      await now.close?.()
      await tick()
      if (el.isConnected) {
        fade(1)
        draw(el, WHOLE)
      }
    } finally {
      busy = false
    }
  }

  function end(e: TouchEvent) {
    const el = what()
    const was = held
    if (!was || !el) return
    if (was.fingers === 2) {
      if (e.touches.length >= 2) return
      const { content, box } = sizes(el)
      if (view.scale < NEARLY) void to(el, WHOLE)
      else {
        const scale = Math.min(view.scale, CLOSEST)
        const p = { x: was.x, y: was.y }
        void to(el, kept(scale === view.scale ? view : zoomAt(view, scale, p.x, p.y), content, box))
      }
      // The finger still down goes on moving it about.
      const left = e.touches[0]
      held = left
        ? { fingers: 1, x: left.clientX, y: left.clientY, apart: 0, from: view, way: null }
        : null
      trail = []
      return
    }
    held = null
    const touch = e.changedTouches[0]
    if (!touch) return
    const speed = speedOf(trail, e.timeStamp)
    if (was.way === 'about') {
      // On a little, at the speed it was going, and no further than its edge.
      const { content, box } = sizes(el)
      const on = { scale: view.scale, x: view.x + speed.x * 160, y: view.y + speed.y * 160 }
      void to(el, kept(on, content, box), 320)
    } else if (was.way === 'across') {
      const way = turned(view.x, node.clientWidth, speed.x, { next: !!now.next, prev: !!now.prev })
      if (way === 0) void to(el, WHOLE)
      else void turn(el, way, speed.x)
    } else if (was.way === 'down') {
      if (dropped(view.y, node.clientHeight, speed.y)) void goDown(el)
      else {
        fade(1)
        void to(el, WHOLE)
      }
    } else if (began) {
      began = null
      tapped(el, touch, e)
    }
  }

  function tapped(el: HTMLElement, touch: Touch, e: TouchEvent) {
    const button = e.target instanceof Element && e.target.closest('button, a, input')
    if (button) return
    const last = tap
    tap = { x: touch.clientX, y: touch.clientY, at: e.timeStamp }
    clearTimeout(waiting)
    if (
      last &&
      tap.at - last.at <= TWICE_MS &&
      Math.hypot(tap.x - last.x, tap.y - last.y) <= TWICE_PX
    ) {
      tap = null
      if (e.cancelable) e.preventDefault()
      if (view.scale > 1) void to(el, WHOLE)
      else {
        const p = spot(touch.clientX, touch.clientY)
        const { content, box } = sizes(el)
        void to(el, kept(zoomAt(WHOLE, CLOSER, p.x, p.y), content, box))
      }
      return
    }
    if (now.tap) waiting = setTimeout(() => now.tap?.(), TWICE_MS)
  }

  function cancel() {
    const el = what()
    const was = held
    held = null
    began = null
    if (!was || !el || busy) return
    fade(1)
    if (view.scale <= NEARLY) void to(el, WHOLE)
    else {
      const { content, box } = sizes(el)
      void to(el, kept(view, content, box))
    }
  }

  node.addEventListener('touchstart', start, { passive: true })
  node.addEventListener('touchmove', move, { passive: false })
  node.addEventListener('touchend', end, { passive: false })
  node.addEventListener('touchcancel', cancel, { passive: true })
  node.classList.add('looked-at')

  return {
    update(next: PictureGestures) {
      const other = next.key !== now.key
      now = next
      if (!other) return
      if (view !== WHOLE && view.scale > 1) now.onzoom?.(false)
      held = null
      view = WHOLE
      const el = what()
      if (el && !busy) el.style.transform = ''
    },
    destroy() {
      clearTimeout(waiting)
      node.removeEventListener('touchstart', start)
      node.removeEventListener('touchmove', move)
      node.removeEventListener('touchend', end)
      node.removeEventListener('touchcancel', cancel)
    },
  }
}
