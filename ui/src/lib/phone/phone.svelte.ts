// Whether the interface is laid out for a phone, and the phone's back button.
//
// One question, asked of the screen and nowhere else: is it narrow, or short
// and not wide (a phone on its side)? The answer is `phone.on` for script and
// `data-phone` on <html> for CSS -- `:global([data-phone]) .thing { ... }` in
// a component, `[data-phone] .thing` in app.css -- so every rule a phone
// needs is keyed off the same breakpoint, and nothing compares widths of its
// own. It is the screen's question, not the shell's: a phone's browser on web
// access gets the phone's layout too, and the desktop app in a narrow window
// would. Which shell commands exist is `mobileShell` in `api.ts`, a separate
// matter.
//
// The breakpoint: every phone held upright is under 640 px wide (the widest,
// 440), and every tablet is over it; a phone on its side is under 500 px
// tall, which no laptop window that anybody works in is.

import { tick } from 'svelte'
import { api, mobileShell } from '../api'
import type { Section } from '../apps'
import { isIOS } from '../platform'
import { holdPage, reducedMotion, type PageSlide } from '../ui/back-swipe'
import { claimsSideways, takeTouch } from '../ui/finger'

const QUERY = '(max-width: 640px), (max-height: 500px) and (max-width: 960px)'

class Phone {
  /** Laid out for a phone. */
  on = $state(false)

  constructor() {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return
    const query = window.matchMedia(QUERY)
    // Only on a change: a page starts without `data-phone`, so a desktop
    // never touches <html> for it.
    const apply = () => {
      const on = query.matches || (mobileShell && window.innerWidth <= 960)
      if (on === this.on) return
      this.on = on
      document.documentElement.toggleAttribute('data-phone', on)
    }
    apply()
    query.addEventListener('change', apply)
    // The phone shell's own clause is a width the query does not ask about:
    // a tablet or an unfolded phone turned across 960 px changes it without
    // the query's answer changing.
    if (mobileShell) window.addEventListener('resize', apply)
  }
}

export const phone = new Phone()

/**
 * A phone in the hand, not just a narrow layout: the phone shell, or a
 * browser driven by a finger and laid out for a phone. A computer's window
 * made narrow is laid out as a phone too, but its screen does not go dark
 * by itself and its page is not suspended, so what keeps a phone's
 * conversation going does not apply to it.
 */
export function inTheHand(): boolean {
  if (mobileShell) return true
  if (!phone.on || typeof window === 'undefined' || typeof window.matchMedia !== 'function')
    return false
  return window.matchMedia('(pointer: coarse)').matches
}

// ── The screen's edges and the keyboard ──────────────────────────────────
//
// How far in from each edge is clear of the status bar, the gesture bar and
// a notch is CSS's `env(safe-area-inset-*)`, which iOS gives in full. The
// Android shell measures them itself and says so -- its webview leaves some
// out -- through `window.JatayuInsets` and a `jatayu:insets` event
// (`MainActivity.kt`); they become `--edge-*` here, and app.css's
// `--safe-*` takes whichever is larger. `data-keyboard` on <html> is set
// while the on-screen keyboard is up, so what a phone keeps along the bottom
// -- the bar of apps -- can step aside for it.

interface Edges {
  top: number
  right: number
  bottom: number
  left: number
  keyboard: number
}

function applyEdges(edges: Edges) {
  const style = document.documentElement.style
  for (const side of ['top', 'right', 'bottom', 'left'] as const) {
    style.setProperty(`--edge-${side}`, `${edges[side]}px`)
  }
  document.documentElement.toggleAttribute('data-keyboard', edges.keyboard > 0)
}

if (typeof window !== 'undefined') {
  const bridge = (window as { JatayuInsets?: { get(): string } }).JatayuInsets
  if (bridge) {
    try {
      applyEdges(JSON.parse(bridge.get()) as Edges)
    } catch {
      // A shell too old to say: env() is all there is.
    }
    window.addEventListener('jatayu:insets', (e) => applyEdges((e as CustomEvent<Edges>).detail))
  } else if (window.visualViewport) {
    // Elsewhere -- iOS, a phone's browser -- the keyboard is noticed by the
    // visible part of the page shrinking well short of the window.
    const viewport = window.visualViewport
    const watch = () => {
      const up = phone.on && window.innerHeight - viewport.height > 150
      document.documentElement.toggleAttribute('data-keyboard', up)
    }
    // iOS raises `resize` as the keyboard starts to slide in, while the
    // visible part is still the whole window, and not again once it is up,
    // so a look at that moment always said "no keyboard". Look again when
    // it has settled. (iOS itself scrolls the field being typed in into
    // sight; this is only for what the page keeps along the bottom.)
    const settle = () => {
      watch()
      setTimeout(watch, 400)
    }
    viewport.addEventListener('resize', settle)
  }
}

// ── Back ──────────────────────────────────────────────────────────────────
//
// Android's back button asks the webview to go back a page, and a page with
// no history to go back to leaves the app. So each layer the interface opens
// on a phone that back ought to close -- the sidebar's drawer, a sheet, an
// item opened from its list, the assistant over an app -- leaves an entry in
// the page's history while it is open, and going back takes the entry and
// closes the layer. Closed any other way (its own button, a choice made in
// it), it takes its entry back off quietly, so the next back closes the layer
// under it rather than nothing. iOS has no back button: a swipe in from the
// left edge goes back instead (`#swipeBack`), and the layers' own buttons
// take this module's quiet path.
//
// Only on a phone: the desktop's history is left alone.

/** How near the left edge a swipe back starts, in CSS pixels: Safari's own
 *  strip is about this wide. `SwipeRow` leaves a touch that begins here alone. */
export const SWIPE_EDGE = 24
/** How far a touch moves before it is called a swipe or a scroll. */
const SWIPE_SLOP = 8
/** Let go past this share of the width, the page goes; */
const SWIPE_SHARE = 0.35
/** or sooner, if the finger was moving at least this fast, in pixels a
 *  millisecond, and had gone `SWIPE_FLICK` pixels. */
const SWIPE_SPEED = 0.35
const SWIPE_FLICK = 40

interface Layer {
  id: number
  close: () => void
  /** Its entry is on the history. A layer opened while a traversal is still
   *  landing is not yet. */
  pushed: boolean
  /** Closing it shows something else in the same page: see `closesOnBack`. */
  step: boolean
}

class Back {
  #layers: Layer[] = []
  #next = 0
  /** Going back that this module asked for itself, so `popstate` ignores it. */
  #quiet = 0
  /** Layers opened while that was still landing: their entries are pushed
   *  when it has, in the order they were opened. */
  #waiting: Layer[] = []
  #timer: ReturnType<typeof setTimeout> | undefined
  /** Entries to be taken off, of layers closing together. */
  #owed = 0
  #listening = false
  #held = false

  /** From the first layer on: a desktop never listens. */
  #listen() {
    if (this.#listening) return
    this.#listening = true
    this.#swipeBack()
    window.addEventListener('popstate', () => {
      if (this.#quiet > 0) {
        this.#quiet--
        if (this.#quiet === 0) this.#landed()
        return
      }
      // The entry gone is the topmost layer's that has one: a layer still
      // waiting for its entry to be pushed is not what back took away.
      for (let at = this.#layers.length - 1; at >= 0; at--) {
        const layer = this.#layers[at]
        if (!layer?.pushed) continue
        this.#layers.splice(at, 1)
        layer.close()
        this.#closing?.()
        return
      }
    })
  }

  /**
   * A layer has opened: `close` closes it when back is pressed. Answers what
   * to call when it closes some other way.
   */
  open(close: () => void, step = false): () => void {
    if (!phone.on) return () => {}
    this.#listen()
    const layer: Layer = { id: ++this.#next, close, pushed: false, step }
    this.#layers.push(layer)
    // One layer closing as another opens -- a menu's item raising a dialog --
    // is the usual way in here, and `go(-1)` for the first only takes effect
    // after the push for the second: the history then lands one entry too
    // far back, and the next back leaves the app. So the second waits for the
    // first to land.
    if (this.#quiet > 0) this.#waiting.push(layer)
    else this.#push(layer)
    return () => this.#closed(layer.id)
  }

  /**
   * While `on`, going back closes nothing: the app lock's cover is over
   * every layer there is (`AppLockCover.svelte`). A swipe does nothing, and
   * Android's button leaves the app (`MainActivity.kt`), as it does from any
   * app with nothing to go back to. Not a layer of its own that opens itself
   * again: Chromium skips an entry the page added without the person having
   * touched it, so back would go on to the layers underneath.
   */
  hold(on: boolean) {
    this.#held = on
    if (typeof window === 'undefined') return
    ;(window as { JatayuWindow?: { holdBack(on: boolean): void } }).JatayuWindow?.holdBack(on)
  }

  /**
   * A swipe in from the left edge goes back, as it does in Safari and
   * across iOS: the button every layer has (the top bar's way back, a close button)
   * under the thumb rather than at the top of the screen. It is Android's
   * back made a gesture, so it takes the same path -- `history.back()`,
   * whose `popstate` closes the topmost layer -- and does nothing with no
   * layer open, where back would leave the page. Not in the Android shell
   * (`JatayuInsets`), whose own back gesture comes in from the same edge.
   *
   * A page goes with the finger (`back-swipe.ts`), over what it was opened
   * on, and is gone or back in its place once the finger lifts. What is not
   * a page -- a sheet, a menu, the drawer -- closes as the finger lifts.
   */
  #swipeBack() {
    if ((window as { JatayuInsets?: unknown }).JatayuInsets) return
    /** A touch that began at the edge; null for any other. `slide` is there
     *  once it has turned out to be a swipe, and null then for a layer that
     *  does not move. */
    let touching: {
      x: number
      y: number
      target: EventTarget | null
      slide?: PageSlide | null
      /** Where the finger was a moment ago, for its speed. */
      was: { x: number; at: number }[]
    } | null = null
    /** The last page is still on its way: one swipe at a time. */
    let busy = false

    const letGo = async (go: boolean, speed: number) => {
      const slide = touching?.slide
      touching = null
      if (!slide) {
        if (go) history.back()
        return
      }
      busy = true
      try {
        if (go) {
          await slide.leave(speed)
          // Closed from somewhere else in the meantime: nothing left to go
          // back from, and one more would take the layer under it.
          if (this.#layers.length > 0) await this.#goneBack()
        } else {
          await slide.stay()
        }
      } finally {
        slide.clear(go)
        busy = false
      }
    }

    window.addEventListener(
      'touchstart',
      (e) => {
        const touch = e.touches[0]
        // A second finger: not a swipe any more.
        if (touching && e.touches.length > 1) {
          void letGo(false, 0)
          return
        }
        touching =
          e.touches.length === 1 &&
          touch &&
          !busy &&
          touch.clientX <= SWIPE_EDGE &&
          this.#layers.length > 0 &&
          !this.#held &&
          // The drawer is pushed back the other way, and what is beside it is
          // there to be tapped (`shell/drawer.ts`).
          !(e.target as Element).closest?.('.sidebar.peeking, .scrim.drawer') &&
          !claimsSideways(e.target, null, true)
            ? { x: touch.clientX, y: touch.clientY, target: e.target, was: [] }
            : null
      },
      { passive: true },
    )
    window.addEventListener(
      'touchmove',
      (e) => {
        const touch = e.touches[0]
        if (!touching || !touch) return
        const across = touch.clientX - touching.x
        const down = Math.abs(touch.clientY - touching.y)
        if (touching.slide === undefined) {
          if (Math.max(Math.abs(across), down) < SWIPE_SLOP) return
          // More down than across: a scroll that began at the edge.
          // Or something else has it: a row in the hand, two fingers.
          if (across < down * 1.2 || !phone.on || this.#layers.length === 0 || !takeTouch(this)) {
            touching = null
            return
          }
          touching.slide = reducedMotion()
            ? null
            : holdPage(touching.target, this.#layers.at(-1)?.step)
        }
        touching.was.push({ x: touch.clientX, at: e.timeStamp })
        if (touching.was.length > 4) touching.was.shift()
        touching.slide?.move(across)
      },
      { passive: true },
    )
    window.addEventListener(
      'touchend',
      (e) => {
        const touch = e.changedTouches[0]
        if (!touching || touching.slide === undefined || !touch) {
          touching = null
          return
        }
        const across = touch.clientX - touching.x
        const first = touching.was[0]
        const spent = first ? e.timeStamp - first.at : 0
        const speed = first && spent > 0 ? (touch.clientX - first.x) / spent : 0
        const far = touching.slide ? window.innerWidth * SWIPE_SHARE : 64
        const go =
          speed > -0.1 && (across >= far || (across >= SWIPE_FLICK && speed >= SWIPE_SPEED))
        void letGo(go && this.#layers.length > 0, speed)
      },
      { passive: true },
    )
    // iOS takes a touch over for a gesture of its own -- the browser's own
    // way back among them: the page goes back where it was.
    window.addEventListener('touchcancel', () => void letGo(false, 0), { passive: true })
  }

  /** Waiting for the next back to have closed its layer; see `#goneBack`. */
  #closing: (() => void) | null = null

  /** Go back, and wait until the layer has closed and the page has been drawn
   *  without it -- or a moment, when nothing comes of it. */
  async #goneBack(): Promise<void> {
    await new Promise<void>((done) => {
      const late = setTimeout(done, 500)
      this.#closing = () => {
        clearTimeout(late)
        done()
      }
      history.back()
    })
    this.#closing = null
    await tick()
  }

  /** How many layers are open, for a test. */
  get depth(): number {
    return this.#layers.length
  }

  #push(layer: Layer) {
    history.pushState({ layer: layer.id }, '')
    layer.pushed = true
  }

  #landed() {
    clearTimeout(this.#timer)
    // Not those closed while they waited.
    for (const layer of this.#waiting.splice(0)) {
      if (this.#layers.includes(layer)) this.#push(layer)
    }
  }

  #closed(id: number) {
    const at = this.#layers.findIndex((l) => l.id === id)
    if (at < 0) return
    // Only this layer: one opened over it that closes with it -- a sheet in
    // an item put away -- says so itself as its component goes, and one that
    // stays -- a dialog opened from the drawer as the drawer slides away --
    // keeps its entry, so the next back closes it rather than the app. The
    // entries are alike, so taking any one off the end is taking this one.
    const [layer] = this.#layers.splice(at, 1)
    if (!layer?.pushed) return
    // Those closing together -- four folders left by one press -- are one step
    // back: asked to go back four times in a row, a browser goes once.
    if (this.#owed++ > 0) return
    this.#quiet++
    queueMicrotask(() => {
      const by = this.#owed
      this.#owed = 0
      history.go(-by)
      // A traversal that cannot happen -- already at the first entry -- never
      // says so; the layers waiting on it are not left waiting for ever.
      clearTimeout(this.#timer)
      this.#timer = setTimeout(() => {
        this.#quiet = 0
        this.#landed()
      }, 500)
    })
  }
}

export const back = new Back()

/**
 * Call while a component sets up: for as long as `open()` is true, back
 * closes it by calling `close`. `open` is read in an effect, so a store's
 * field or a `$state` works.
 *
 * `step` is for something drawn in the place of what it closes to, in the
 * same page: a reply, over its conversation. A swipe back then does not show
 * the list under the page as it goes.
 */
export function closesOnBack(
  open: () => boolean,
  close: () => void,
  { step = false }: { step?: boolean } = {},
) {
  // Through a derived boolean, so going from one open item to another -- a
  // second thread picked from the list -- is not a close and an open, each
  // moving the history.
  const isOpen = $derived(open())
  $effect(() => {
    if (!isOpen) return
    return back.open(close, step)
  })
}

/** Steps gone into that back leaves one by one; deeper ones go together. */
const STEPS = 16

/**
 * The same for what is gone into a step at a time: a folder in a folder, the
 * questions of a form. Back goes `up` one of the `depth()` steps. A layer for
 * each of them and not one that opens itself again: see `hold`.
 */
export function stepsOnBack(depth: () => number, up: () => void) {
  for (let level = 1; level <= STEPS; level++) {
    closesOnBack(() => depth() >= level, up, { step: true })
  }
}

/**
 * Tell the phone's shell whether the theme on screen is dark, so the status
 * bar's clock and icons over the page are light over it and dark over a
 * light one. Android hears it through `MainActivity.kt`. An iPhone draws the
 * bar from the window's style, not the page's `color-scheme`, so it is told
 * too; `follows` leaves that with the system, which forcing a style would
 * freeze for the page as well. A browser follows the page by itself.
 */
export function tellShellTheme(dark: boolean, follows: boolean) {
  if (typeof window === 'undefined') return
  ;(window as { JatayuWindow?: { setDark(dark: boolean): void } }).JatayuWindow?.setDark(dark)
  if (mobileShell && isIOS()) {
    const scheme = follows ? null : dark ? 'dark' : 'light'
    void api.phoneSetAppearance(scheme).catch(() => {})
  }
}

// ── An app's list, and what was opened from it ───────────────────────────
//
// A desktop app shows its list and the thing opened from it side by side. A
// phone has room for one, so it shows the list until something in it is
// opened, then that thing over the whole screen with a way back
// (the top bar's: `inTopBar`), and back -- the button, Android's -- shows the list again.
// Whether an app is showing the opened thing is kept here, one flag per app,
// so leaving an app and coming back finds it as it was; `App.svelte` makes
// back close whichever is open. An app's view decides what "opened" means
// (an entry, a thread, an event) and calls `open` when the person opens one
// and `close` when it goes. On a desktop the flag is kept and ignored.

class Details {
  #open = $state<Partial<Record<Section, boolean>>>({})

  /** The app is showing something opened from its list, over it. */
  isOpen(section: Section): boolean {
    return phone.on && this.#open[section] === true
  }

  open(section: Section) {
    this.#open[section] = true
  }

  close(section: Section) {
    this.#open[section] = false
  }
}

export const details = new Details()
