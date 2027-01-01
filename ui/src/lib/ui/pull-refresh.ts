// Pull a list down past its top to fetch what is new, on a phone.
//
//   <div class="scroll" use:pullToRefresh={{ refresh: () => mail.syncNow(id) }}>
//
// The box that scrolls moves down with the finger, at half its pace, and a
// round arrow comes out above it, turning as it goes; let go past the
// threshold and it spins there until `refresh` settles. Whatever else says
// the app is refreshing -- a button in the top bar that turns -- goes on
// saying so: this is another way to press that button, never the only one.
//
// The listeners are passive. The browser's own answer to a pull -- iOS's
// rubber band, Chrome's reload -- is turned off on the box with
// `overscroll-behavior`, and where an older iOS stretches it anyway, what it
// has moved by is taken off what this moves it by.

import { phone } from '../phone/phone.svelte'
import { atTop, onSheetOver, takeTouch } from './finger'

export interface PullToRefresh {
  /** Fetch. The arrow spins until what it returns settles, or a while has
   *  gone by (`LONGEST_MS`): the work goes on, only the arrow goes. */
  refresh: () => unknown
  /** Nothing to pull for now: no account, or the list is a search's. */
  disabled?: boolean
}

/** How far down, as drawn, before letting go refreshes. */
export const PULL_AT = 64
const FURTHEST = 104
/** Where the list waits while it is fetching. */
const RESTS_AT = 56
/** Long enough to be seen, whatever was fetched and however fast. */
const SHORTEST_MS = 600
const LONGEST_MS = 12_000
const OWN = 'input, textarea, [contenteditable="true"], [role="slider"], [data-drags], [data-grip]'

/** How far the list is drawn down for a finger `dy` down: half as far, and
 *  less and less towards `FURTHEST`. */
export function pulledBy(dy: number): number {
  if (dy <= 0) return 0
  return FURTHEST * (1 - Math.exp((-dy * 0.5) / FURTHEST))
}

const ARROW =
  '<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" ' +
  'stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
  '<path d="M20 12a8 8 0 1 1-2.6-5.9"/><path d="M20.5 3.5v4.2h-4.2"/></svg>'

export function pullToRefresh(node: HTMLElement, options: PullToRefresh) {
  const me = {}
  let now = options
  let start: { x: number; y: number; pulling: boolean } | null = null
  let by = 0
  let fetching = false
  let gone = false
  let mark: HTMLElement | null = null

  /** The arrow, made the first time it is wanted. */
  function arrow(): HTMLElement {
    if (mark) return mark
    mark = document.createElement('div')
    mark.className = 'pull-mark'
    mark.setAttribute('role', 'status')
    mark.innerHTML = ARROW
    node.parentElement?.insertBefore(mark, node)
    return mark
  }

  let settled: ReturnType<typeof setTimeout> | undefined

  function draw(px: number, settle: boolean) {
    by = px
    const el = arrow()
    clearTimeout(settled)
    // Not left on it: what else moves this box would be late behind a finger.
    if (settle) settled = setTimeout(() => (node.style.transition = ''), 260)
    node.style.transition = settle ? 'transform 220ms cubic-bezier(0.22, 0.8, 0.3, 1)' : ''
    node.style.transform = px > 0 ? `translateY(${px}px)` : ''
    el.classList.toggle('settling', settle)
    el.classList.toggle('ready', px >= PULL_AT)
    el.style.setProperty('--pull', `${px}px`)
    el.style.setProperty('--turn', `${Math.round((px / PULL_AT) * 270)}deg`)
    el.style.setProperty('--shown', String(Math.min(1, px / (PULL_AT * 0.7))))
    // Beside the box it belongs to, wherever that is in its parent.
    el.style.top = `${node.offsetTop}px`
    el.style.left = `${node.offsetLeft + node.offsetWidth / 2}px`
  }

  async function fetchNow() {
    fetching = true
    draw(RESTS_AT, true)
    const el = arrow()
    el.classList.add('fetching')
    el.setAttribute('aria-label', 'Refreshing')
    const wait = (ms: number) => new Promise((done) => setTimeout(done, ms))
    try {
      await Promise.all([
        Promise.race([Promise.resolve(now.refresh()).catch(() => {}), wait(LONGEST_MS)]),
        wait(SHORTEST_MS),
      ])
    } finally {
      fetching = false
      el.classList.remove('fetching')
      el.removeAttribute('aria-label')
      if (!gone) draw(0, true)
    }
  }

  function touchstart(e: TouchEvent) {
    const touch = e.touches[0]
    start =
      phone.on &&
      !now.disabled &&
      !fetching &&
      e.touches.length === 1 &&
      touch &&
      // A box inside this one that has scrolled of its own is scrolled first,
      // and so is one around it: on its side a phone scrolls the whole page.
      atTop(e.target) &&
      !onSheetOver(e.target, node) &&
      // What a drag down means something to: a body that is turned, a field.
      !(e.target as Element).closest?.(OWN)
        ? { x: touch.clientX, y: touch.clientY, pulling: false }
        : null
  }

  function touchmove(e: TouchEvent) {
    const touch = e.touches[0]
    if (!start || !touch) return
    const dy = touch.clientY - start.y
    if (!start.pulling) {
      const across = Math.abs(touch.clientX - start.x)
      if (Math.max(Math.abs(dy), across) < 8) return
      if (dy <= 0 || across > dy || node.scrollTop > 0 || now.disabled || !takeTouch(me)) {
        start = null
        return
      }
      // From here, so the list starts from its place.
      start = { ...start, y: touch.clientY, pulling: true }
      return
    }
    // What the system's own stretch has moved it by already.
    draw(Math.max(0, pulledBy(dy) + Math.min(0, node.scrollTop)), false)
  }

  function touchend() {
    const pulling = start?.pulling === true
    start = null
    if (!pulling) return
    if (by >= PULL_AT) void fetchNow()
    else draw(0, true)
  }

  function touchcancel() {
    const pulling = start?.pulling === true
    start = null
    if (pulling) draw(0, true)
  }

  const passive = { passive: true }
  node.addEventListener('touchstart', touchstart, passive)
  node.addEventListener('touchmove', touchmove, passive)
  node.addEventListener('touchend', touchend, passive)
  node.addEventListener('touchcancel', touchcancel, passive)
  node.classList.add('pulls')

  return {
    update(next: PullToRefresh) {
      now = next
    },
    destroy() {
      gone = true
      node.removeEventListener('touchstart', touchstart)
      node.removeEventListener('touchmove', touchmove)
      node.removeEventListener('touchend', touchend)
      node.removeEventListener('touchcancel', touchcancel)
      mark?.remove()
    },
  }
}
