// Drag a layer down and it goes: a sheet, the player, a picture looked at over
// the whole screen. Another way to press its close button, never the only one.
//
//   <div class="sheet" use:dragToClose={{ close: () => (open = false) }}>
//
// It is taken hold of anywhere in it that has nothing of its own to do with a
// drag down: a middle that has been scrolled is scrolled back first. What is
// behind it -- a scrim -- lightens as it goes, if it is given.

import { tick } from 'svelte'
import { phone } from '../phone/phone.svelte'
import { reducedMotion } from './back-swipe'
import { atTop, followFinger, glide } from './finger'

export interface DragToClose {
  close: () => unknown
  disabled?: boolean
  /** What it stands over, to lighten as it goes. */
  behind?: () => HTMLElement | null | undefined
  /** Only from here: a selector for the part that is taken hold of, where a
   *  drag down elsewhere in it means something else. */
  from?: string
}

/** Let go past this share of its height, it goes; */
const SHARE = 0.25
const MOST = 180
/** or sooner, thrown at this speed, having gone this far. */
const SPEED = 0.5
const FLICK = 24

/** Whether letting go `dy` down, at `speed`, closes a layer `height` tall. */
export function dropped(dy: number, height: number, speed: number): boolean {
  if (dy <= 0 || speed < -0.1) return false
  return dy >= Math.min(MOST, height * SHARE) || (dy >= FLICK && speed >= SPEED)
}

/** A drag down on one of these is its own: a field's caret, a slider, the
 *  map-like things that say so. */
const OWN =
  'input[type="range"], [role="slider"], textarea:focus, [contenteditable="true"]:focus, [data-drags], [data-grip]'

export function dragToClose(node: HTMLElement, options: DragToClose) {
  let now = options
  let busy = false
  let dy = 0
  let behind: HTMLElement | null = null

  function draw(by: number) {
    dy = by
    node.style.transform = by > 0 ? `translate3d(0, ${by}px, 0)` : ''
    if (behind) {
      behind.style.opacity = by > 0 ? String(Math.max(0, 1 - by / (node.offsetHeight || 1))) : ''
    }
  }

  async function settle(go: boolean, speed: number) {
    busy = true
    const height = node.offsetHeight
    // All the way off, wherever on the screen it stands.
    const off = Math.max(height, window.innerHeight - node.getBoundingClientRect().top + dy)
    try {
      if (go) {
        const ms = Math.max(110, Math.min(240, (off - dy) / Math.max(speed, 1.6)))
        if (!reducedMotion()) {
          void behind?.animate([{ opacity: 0 }], { duration: ms, fill: 'forwards' })
          await glide(node, { transform: `translate3d(0, ${off}px, 0)` }, ms)
        }
        draw(off)
        await now.close()
        await tick()
        // Still here: it asked something first, or would not go.
        if (!node.isConnected) return
      }
      for (const run of behind?.getAnimations() ?? []) run.cancel()
      const from = { transform: `translate3d(0, ${dy}px, 0)` }
      draw(0)
      await glide(node, { transform: 'translate3d(0, 0, 0)' }, 200, from)
    } finally {
      busy = false
    }
  }

  const stop = followFinger(node, {
    begins: (e) =>
      phone.on &&
      !now.disabled &&
      !busy &&
      e.target instanceof Element &&
      (!now.from || e.target.closest(now.from) !== null) &&
      !e.target.closest(OWN) &&
      window.getSelection()?.isCollapsed !== false &&
      atTop(e.target, node),
    wants: (x, y) => y > 0 && y > Math.abs(x) * 1.2,
    taken: () => (behind = now.behind?.() ?? null),
    move: (_x, y) => draw(Math.max(0, y)),
    end: (_x, y, speed) => void settle(dropped(y, node.offsetHeight, speed.y), speed.y),
    cancel: () => void settle(false, 0),
    early: true,
  })

  return {
    update(next: DragToClose) {
      now = next
    },
    destroy: stop,
  }
}
