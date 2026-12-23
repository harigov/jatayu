// The page under the finger, for a swipe back: it follows the finger off the
// screen with what it was opened over showing beneath it, and either goes the
// rest of the way or comes back, as a page does across iOS.
//
// `phone.svelte.ts` decides when a touch is a swipe back and what going back
// does. This finds what to move, and moves it. Nothing has to be registered
// for it: an app's opened thing on a phone is always a box laid over the
// whole of its list -- `position: absolute; inset: 0`, the list kept under it
// with `visibility: hidden` -- or, where the list is not kept, the stage's own
// content (`.shell-stage`). Whatever covers the screen itself -- the
// assistant, a file being looked at -- is moved whole. A sheet, a menu and
// the sidebar's drawer are not pages, and are left to close as they always
// have.

/** A full-width layer may miss the edges by this much and still be one. */
const SLACK = 2
/** How far behind the list starts, as a share of the width, so that it
 *  arrives as the page leaves rather than having been there all along. */
const PARALLAX = 0.24
const EASE = 'cubic-bezier(0.22, 0.8, 0.3, 1)'

export function reducedMotion(): boolean {
  return (
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches
  )
}

function covers(box: DOMRect): boolean {
  return (
    Math.abs(box.left) <= SLACK &&
    box.width >= window.innerWidth - SLACK &&
    // Not a bar across the screen: a page has most of its height.
    box.height >= window.innerHeight * 0.5
  )
}

/** The page a touch on `target` would take back, or null where what is on
 *  top is not a page. */
export function pageAt(target: EventTarget | null): HTMLElement | null {
  let from = target instanceof Element ? target : null
  // The top bar is the open page's header: it is the page under it that goes.
  if (from?.closest('header.strip')) {
    from = document.elementFromPoint(window.innerWidth / 2, window.innerHeight / 2)
    if (from?.closest('header.strip')) return null
  }
  let page: HTMLElement | null = null
  for (let at: Element | null = from; at && at !== document.body; at = at.parentElement) {
    if (!(at instanceof HTMLElement)) continue
    if (at.matches('.scrim, .sheet, .sidebar.peeking')) return null
    if (at.classList.contains('shell-stage')) return page ?? at
    const { position } = getComputedStyle(at)
    if (position !== 'absolute' && position !== 'fixed') continue
    if (covers(at.getBoundingClientRect())) page = at
    // Fixed and not the whole screen: a dialog or a menu, over everything.
    else if (position === 'fixed') return null
    if (position === 'fixed') return page
  }
  return page
}

export interface PageSlide {
  /** The finger is `dx` pixels from where it started. */
  move(dx: number): void
  /** The rest of the way off. `velocity` is the finger's, in pixels a
   *  millisecond. Settles once the page is off the screen. */
  leave(velocity: number): Promise<void>
  /** Back where it was. */
  stay(): Promise<void>
  /** Everything as it was found; `arrived` when the page did go, so what
   *  is there now comes in rather than appearing. */
  clear(arrived: boolean): void
}

/** Take hold of the page under `target`, or null when there is none to take.
 *  `step` when what is closing is drawn in the page's own place -- a reply
 *  where its conversation was -- so it is not the list that is under it. */
export function holdPage(target: EventTarget | null, step = false): PageSlide | null {
  const found = pageAt(target)
  if (!found) return null
  const page = found
  const width = window.innerWidth
  const stage = page.closest('.shell-stage')
  const isStage = page === stage

  // Every style set, with what was written there before, to put back: one by
  // one, since a component may set another of the element's own meanwhile.
  const before = new Map<HTMLElement, Map<string, string>>()
  function set(el: HTMLElement, property: string, value: string) {
    const was = before.get(el) ?? new Map<string, string>()
    before.set(el, was)
    if (!was.has(property)) was.set(property, el.style.getPropertyValue(property))
    el.style.setProperty(property, value)
  }

  // What the page was opened over: kept in the page, hidden, beside it or
  // beside a box it is in.
  const under: HTMLElement[] = []
  if (!isStage && !step && stage) {
    for (let at: HTMLElement = page; at !== stage && at.parentElement; at = at.parentElement) {
      for (const near of at.parentElement.children) {
        if (near === at || !(near instanceof HTMLElement)) continue
        if (getComputedStyle(near).visibility === 'hidden') under.push(near)
      }
    }
  }
  // The top bar belongs to the page going: its words fade as it goes.
  const bar = stage
    ? [...document.querySelectorAll<HTMLElement>('header.strip > *')].filter(
        (el) => el.offsetWidth > 0,
      )
    : []
  // A list under the finger would scroll with whatever drift there is in a
  // sideways drag; it holds still until the finger lifts.
  for (
    let at: Element | null = target instanceof Element ? target : null;
    at && at !== document.body;
    at = at.parentElement
  ) {
    if (!(at instanceof HTMLElement) || at.scrollHeight <= at.clientHeight) continue
    if (/(auto|scroll)/.test(getComputedStyle(at).overflowY)) set(at, 'overflow-y', 'hidden')
  }

  // Half off the screen it is wider than the document, and a phone's browser
  // zooms out to fit what is wider than the document.
  for (const el of [stage, stage?.parentElement]) {
    if (el instanceof HTMLElement && el !== page) set(el, 'overflow', 'hidden')
  }

  set(page, 'will-change', 'transform')
  set(page, 'box-shadow', '-12px 0 32px rgb(0 0 0 / 0.18)')
  // Over the list, which is drawn again now, and under what floats over both.
  if (!isStage && !(Number(getComputedStyle(page).zIndex) >= 1)) set(page, 'z-index', '1')
  for (const el of under) {
    set(el, 'visibility', 'visible')
    set(el, 'z-index', '0')
    set(el, 'will-change', 'transform')
    set(el, 'pointer-events', 'none')
  }

  /** What is under the page with the page's edge at `dx`: a little way
   *  behind it, and only as much as the page has uncovered -- the page may
   *  have no background of its own, or one that can be seen through. */
  function beneath(dx: number) {
    const back = PARALLAX * (width - dx)
    return {
      transform: `translate3d(${-back}px, 0, 0)`,
      clipPath: `inset(0 ${width - dx - back}px 0 0)`,
    }
  }

  let at = 0
  function draw(dx: number) {
    at = Math.max(0, Math.min(width, dx))
    set(page, 'transform', `translate3d(${at}px, 0, 0)`)
    const { transform, clipPath } = beneath(at)
    for (const el of under) {
      set(el, 'transform', transform)
      set(el, 'clip-path', clipPath)
    }
    for (const el of bar) set(el, 'opacity', String(1 - at / width))
  }
  draw(0)

  /** From where things are to `dx`, over `ms`. */
  async function go(dx: number, ms: number): Promise<void> {
    const timing = { duration: ms, easing: EASE, fill: 'forwards' as const }
    const runs = [
      page.animate([{ transform: `translate3d(${dx}px, 0, 0)` }], timing),
      ...under.map((el) => el.animate([beneath(dx)], timing)),
      ...bar.map((el) => el.animate([{ opacity: String(1 - dx / width) }], timing)),
    ]
    // Never waited on for longer than it takes: a page put in the background
    // half way stops its animations, and back has to happen all the same.
    await Promise.race([
      Promise.allSettled(runs.map((run) => run.finished)),
      new Promise((done) => setTimeout(done, ms + 120)),
    ])
    draw(dx)
    for (const run of runs) run.cancel()
  }

  return {
    move: draw,
    leave(velocity) {
      const left = width - at
      // At the finger's own speed, within reason: a flick is quick, and a
      // slow drag let go past the middle still finishes promptly.
      const ms = Math.max(120, Math.min(280, left / Math.max(velocity, 1.1)))
      return go(width, ms)
    },
    stay: () => go(0, 200),
    clear(arrived) {
      for (const [el, was] of before) {
        for (const [property, value] of was) {
          if (value) el.style.setProperty(property, value)
          else el.style.removeProperty(property)
        }
      }
      if (!arrived) return
      // Still there, so it is the same box with something else in it.
      if (page.isConnected && getComputedStyle(page).visibility !== 'hidden') {
        page.animate(
          [{ transform: `translate3d(${-PARALLAX * width}px, 0, 0)`, opacity: 0.4 }, {}],
          { duration: 200, easing: EASE },
        )
      }
      for (const el of document.querySelectorAll('header.strip > *')) {
        el.animate([{ opacity: 0 }, {}], { duration: 160, easing: 'ease-out' })
      }
    },
  }
}
