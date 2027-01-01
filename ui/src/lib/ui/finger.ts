// One finger, one meaning.
//
// A phone's screen is full of things that want the same drag: a row that is
// swiped, the page it is on that turns to the next day, the list that is
// pulled down, the sheet all of it stands in. Each of them listens for itself,
// so which of them a touch belongs to is settled here: the first that is sure
// says so (`takeTouch`), and the rest let go. The innermost is heard first, so
// a row beats its page.
//
// `followFinger` is the listening, once, for everything that moves with a
// finger (`swipe-between.ts`, `drag-close.ts`, `swipe-away.ts`, the sidebar's
// drawer): it waits until the finger has gone far enough to mean something,
// asks whether that is what was wanted, and from then on keeps the browser from
// scrolling under it.

/** How far a finger goes before it is a drag and not a tap. */
export const SLOP = 10

let owner: object | null = null

// A new touch is anybody's again. Heard before everything else on the page;
// with no page (a store read in a test), there is nothing to hear.
globalThis.addEventListener?.(
  'touchstart',
  (e) => {
    if (e.touches.length === 1) owner = null
  },
  { capture: true, passive: true },
)

/** This touch is `who`'s from here on. False when something else has it, and
 *  then `who` must leave it alone. */
export function takeTouch(who: object): boolean {
  if (owner !== null && owner !== who) return false
  owner = who
  return true
}

/** Something other than `who` has the touch that is down. */
export function touchTaken(who: object): boolean {
  return owner !== null && owner !== who
}

/** What `who` took is anybody's again, while the finger is still down. */
export function leaveTouch(who: object): void {
  if (owner === who) owner = null
}

/** `target` is on a sheet that is drawn from inside `within` and stands over
 *  it: what it hears of touches there is not about itself. */
export function onSheetOver(target: EventTarget | null, within?: Element | null): boolean {
  const sheet = target instanceof Element ? target.closest('[aria-modal="true"]') : null
  return !!sheet && !!within && sheet !== within && within.contains(sheet)
}

/**
 * Something between `target` and `within` means something else by a sideways
 * drag: a slider, a field, a strip that scrolls sideways, a chart that is read
 * by dragging along it. Anything of the last kind says so with
 * `data-sideways`. Nor is it a page's while words are selected, whose handles
 * are dragged; nor in the field being written in one line at a time, which
 * scrolls to its end.
 *
 * `edge` for a drag in from the screen's edge, which goes back from a chart as
 * from anything else: what says so with `data-sideways` begins further in.
 */
export function claimsSideways(
  target: EventTarget | null,
  within?: Element | null,
  edge = false,
): boolean {
  if (!(target instanceof Element)) return false
  if (target.closest('input, select, [role="slider"]')) return true
  if (onSheetOver(target, within)) return true
  if (!edge && target.closest('[data-sideways]')) return true
  if (window.getSelection()?.isCollapsed === false) return true
  const area = target.closest('textarea')
  if (area && area.selectionStart !== area.selectionEnd) return true
  for (let at: Element | null = target; at && at !== document.body; at = at.parentElement) {
    if (at === within) return false
    if (at.scrollWidth <= at.clientWidth) continue
    const overflow = getComputedStyle(at).overflowX
    if (overflow === 'auto' || overflow === 'scroll') return true
  }
  return false
}

/** Nothing between `target` and the page has been scrolled down, so a drag
 *  down has nothing of its own to scroll back. */
export function atTop(target: EventTarget | null, within?: Element | null): boolean {
  for (
    let at = target instanceof Element ? target : null;
    at && at !== document.body;
    at = at.parentElement
  ) {
    if (at.scrollTop > 0) return false
    if (at === within) return true
  }
  return true
}

/** How far a drag goes where there is nothing that way: enough to feel that it
 *  was felt, and no more. */
export function rubber(by: number, limit = 64): number {
  if (by === 0) return 0
  return Math.sign(by) * limit * (1 - Math.exp(-Math.abs(by) / (limit * 2.6)))
}

/** How fast a finger was going as it lifted, in pixels a millisecond. */
export interface Speed {
  x: number
  y: number
}

interface Spot {
  x: number
  y: number
  at: number
}

/** The speed over the last few moves. A finger that stopped before it lifted
 *  has none: this was put somewhere, not thrown. */
export function speedOf(trail: readonly Spot[], now: number): Speed {
  const first = trail[0]
  const last = trail.at(-1)
  if (!first || !last || first === last || now - last.at > 90) return { x: 0, y: 0 }
  const spent = Math.max(1, last.at - first.at)
  return { x: (last.x - first.x) / spent, y: (last.y - first.y) / spent }
}

export interface Finger {
  /** A finger came down: might this be ours? */
  begins: (e: TouchEvent, touch: Touch) => boolean
  /** It has gone `SLOP`, this way: is it? */
  wants: (dx: number, dy: number, e: TouchEvent) => boolean
  /** It is ours. Called once, before the first `move`. */
  taken?: () => void
  /** How far from where it was taken. */
  move: (dx: number, dy: number, e: TouchEvent) => void
  end: (dx: number, dy: number, speed: Speed) => void
  /** Taken back: a second finger, or the system. */
  cancel: () => void
  /** Hold the browser back from the very first move `wants` says yes to,
   *  before it is sure: for a drag the browser would scroll by, down a sheet
   *  whose middle scrolls. Not for a sideways one, which `touch-action` has
   *  kept from the browser already -- there it would cost the scroll that a
   *  drag a little off the vertical turns out to be. */
  early?: boolean
}

/**
 * Listen on `node` for one finger's drag. Answers what stops it.
 *
 * The browser decides for itself, within the first few pixels, whether a touch
 * is a scroll, and nothing stops it once it has: from then on its moves cannot
 * be cancelled, and the finger is let go of here. See `early`.
 */
export function followFinger(node: HTMLElement, on: Finger): () => void {
  const me = {}
  let at: { id: number; x: number; y: number; mine: boolean } | null = null
  let trail: Spot[] = []

  function start(e: TouchEvent) {
    if (at) {
      const mine = at.mine
      at = null
      if (mine) on.cancel()
      return
    }
    const touch = e.touches[0]
    if (e.touches.length !== 1 || !touch || !on.begins(e, touch)) return
    at = { id: touch.identifier, x: touch.clientX, y: touch.clientY, mine: false }
    trail = []
  }

  function move(e: TouchEvent) {
    if (!at) return
    const id = at.id
    const touch = [...e.touches].find((t) => t.identifier === id)
    if (!touch) return
    let dx = touch.clientX - at.x
    let dy = touch.clientY - at.y
    if (!at.mine) {
      // The browser is scrolling with it already, or something else has it.
      if (!e.cancelable || touchTaken(me)) {
        at = null
        return
      }
      if (Math.max(Math.abs(dx), Math.abs(dy)) < SLOP) {
        if (on.early && (dx !== 0 || dy !== 0) && on.wants(dx, dy, e)) e.preventDefault()
        return
      }
      if (!on.wants(dx, dy, e) || !takeTouch(me)) {
        at = null
        return
      }
      // From here, so what moves starts from its place and does not jump.
      at = { id, x: touch.clientX, y: touch.clientY, mine: true }
      dx = 0
      dy = 0
      on.taken?.()
    }
    if (e.cancelable) e.preventDefault()
    trail.push({ x: touch.clientX, y: touch.clientY, at: e.timeStamp })
    if (trail.length > 5) trail.shift()
    on.move(dx, dy, e)
  }

  function end(e: TouchEvent) {
    if (!at) return
    const { id, x, y, mine } = at
    const touch = [...e.changedTouches].find((t) => t.identifier === id)
    if (!touch) return
    at = null
    if (mine) on.end(touch.clientX - x, touch.clientY - y, speedOf(trail, e.timeStamp))
  }

  function cancel() {
    const mine = at?.mine
    at = null
    if (mine) on.cancel()
  }

  node.addEventListener('touchstart', start, { passive: true })
  // Not passive: what is ours must not scroll the page as well.
  node.addEventListener('touchmove', move, { passive: false })
  node.addEventListener('touchend', end, { passive: true })
  node.addEventListener('touchcancel', cancel, { passive: true })
  return () => {
    node.removeEventListener('touchstart', start)
    node.removeEventListener('touchmove', move)
    node.removeEventListener('touchend', end)
    node.removeEventListener('touchcancel', cancel)
  }
}

/** The curve everything a finger let go of settles by. */
export const SETTLE = 'cubic-bezier(0.22, 0.8, 0.3, 1)'

/** From where `node` is to `to`, over `ms`, and wait until it is there. Never
 *  longer than it takes: a page put in the background stops its animations,
 *  and what follows has to happen all the same. */
export async function glide(
  node: HTMLElement,
  to: Keyframe,
  ms: number,
  from?: Keyframe,
): Promise<void> {
  if (ms <= 0 || typeof node.animate !== 'function') return
  const run = node.animate(from ? [from, to] : [to], {
    duration: ms,
    easing: SETTLE,
    fill: 'forwards',
  })
  await Promise.race([
    run.finished.catch(() => {}),
    new Promise((done) => setTimeout(done, ms + 120)),
  ])
  // What it was animated to is the caller's to have written down by now.
  requestAnimationFrame(() => run.cancel())
}
