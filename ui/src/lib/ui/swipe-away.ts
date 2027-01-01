// Swipe a passing thing off the screen: a toast, a banner. Either way sideways,
// or down. Its own button does the same.
//
//   <div class="toast" use:swipeAway={{ away: () => notify.dismiss(id) }}>

import { phone } from '../phone/phone.svelte'
import { reducedMotion } from './back-swipe'
import { followFinger, glide } from './finger'

export interface SwipeAway {
  away: () => unknown
  disabled?: boolean
}

/** Whether letting go here, this fast, sends it off. */
export function sentAway(by: number, size: number, speed: number): boolean {
  const along = Math.sign(by) * speed
  if (by === 0 || along < -0.1) return false
  return Math.abs(by) >= size * 0.35 || (Math.abs(by) >= 24 && along >= 0.4)
}

export function swipeAway(node: HTMLElement, options: SwipeAway) {
  let now = options
  let down = false
  let by = 0

  const at = (n: number) => (down ? `translate3d(0, ${n}px, 0)` : `translate3d(${n}px, 0, 0)`)

  function draw(n: number) {
    by = n
    node.style.transform = n === 0 ? '' : at(n)
    node.style.opacity = n === 0 ? '' : String(1 - Math.min(0.7, Math.abs(n) / 400))
  }

  async function settle(go: boolean) {
    if (go) {
      const off = down ? node.offsetHeight + 80 : Math.sign(by) * window.innerWidth
      if (!reducedMotion()) await glide(node, { transform: at(off), opacity: 0 }, 160)
      draw(off)
      now.away()
      return
    }
    const from = { transform: at(by), opacity: node.style.opacity || '1' }
    draw(0)
    await glide(node, { transform: at(0), opacity: 1 }, 180, from)
  }

  const stop = followFinger(node, {
    begins: () => phone.on && !now.disabled,
    wants: (x, y) => Math.abs(x) > Math.abs(y) || y > 0,
    move: (x, y) => {
      // Which way is settled by the first of it.
      if (by === 0) down = y > Math.abs(x)
      draw(down ? Math.max(0, y) : x)
    },
    end: (_x, _y, speed) =>
      void settle(
        sentAway(by, down ? node.offsetHeight : node.offsetWidth, down ? speed.y : speed.x),
      ),
    cancel: () => void settle(false),
  })
  node.classList.add('goes-away')

  return {
    update(next: SwipeAway) {
      now = next
    },
    destroy: stop,
  }
}
