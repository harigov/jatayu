<script lang="ts">
  // Every tooltip in the window.
  //
  // One host rather than a tooltip per button, because the rule is about the
  // window and not about any button in it: what is only an icon says its name
  // and its key, what is cut short is said whole, and nothing else speaks
  // (`lib/ui/tooltip.ts`). A component says what a thing is -- `aria-label`, a
  // `title` where there is more to say, `data-shortcut` for its key -- and never
  // how that is shown.
  //
  // The browser would draw a `title` too, after its own delay and in its own
  // style, so while the pointer is on an element its `title` is emptied and
  // kept here. Empty and not removed: an empty one also stops the browser from
  // falling back to an outer element's, and leaves something for the observer
  // to see when the component changes or drops it.
  //
  // Mounted once per window, on `<body>`. Not drawn on a phone, which has no
  // pointer to rest: see docs/plans/consistency.md, "Tooltips".

  import { onMount, tick } from 'svelte'
  import { keysFor } from '../../lib/ui/key-hints'
  import { placeTip, tipFor, type Tip } from '../../lib/ui/tooltip'
  import Kbd from './Kbd.svelte'

  /** Long enough not to follow a pointer across the window, short enough to
   *  answer somebody who has stopped to ask. */
  const WAIT = 500
  /** After one has been read, the next along the row comes at once. */
  const WARM = 400

  const CONTROL =
    'button, a[href], summary, [role="button"], [role="tab"], [role="switch"], [role="menuitem"], [role="radio"]'
  const TARGET = `[title], [data-shortcut], :is(${CONTROL}, [role="img"])[aria-label]`
  /** A dot or a badge says what it means, as an icon's button does. A picture
   *  or a chart, which is also an `img` with a name, does not. */
  const MARK = 40

  let tip = $state<Tip | null>(null)
  let at = $state<{ left: number; top: number } | null>(null)
  let box = $state<HTMLDivElement | null>(null)

  const id = $props.id()

  onMount(() => {
    let target: HTMLElement | null = null
    let pointerX: number | null = null
    let timer: ReturnType<typeof setTimeout> | undefined
    let alive: ReturnType<typeof setInterval> | undefined
    let closedAt = -Infinity
    /** The last key was one that moves the focus, so a focus is somebody
     *  looking and not a dialog handing it back. */
    let walking = false

    // ── The browser's own ──────────────────────────────────────────────
    let held: { el: Element; title: string } | null = null
    const watch = new MutationObserver(() => {
      if (!held) return
      const now = held.el.getAttribute('title')
      if (now === '') return
      if (now === null) held = null
      else {
        held.title = now
        held.el.setAttribute('title', '')
        watch.takeRecords()
      }
      if (tip) show()
    })
    function hold(el: Element | null) {
      if (held?.el === el) return
      watch.disconnect()
      if (held && held.el.getAttribute('title') === '') held.el.setAttribute('title', held.title)
      held = null
      const title = el?.getAttribute('title')
      if (!el || !title) return
      held = { el, title }
      el.setAttribute('title', '')
      watch.observe(el, { attributeFilter: ['title'] })
    }

    // ── What it is resting on ──────────────────────────────────────────
    function read(el: HTMLElement): Tip | null {
      // Its menu is open, which says more than its name does.
      if (el.getAttribute('aria-expanded') === 'true' && el.hasAttribute('aria-haspopup'))
        return null
      return tipFor({
        title: held?.el === el ? held.title : (el.getAttribute('title') ?? ''),
        name: el.getAttribute('aria-label') ?? '',
        words: wordsOn(el),
        control: el.matches(CONTROL) || isMark(el),
        cut: isCut(el),
        keys: keysFor(el.dataset.shortcut),
      })
    }
    /** What can be read on it: not what only a screen reader is told. */
    function wordsOn(el: HTMLElement): string {
      if (!el.querySelector('.sr-only')) return el.innerText ?? ''
      return [...el.childNodes]
        .filter((n) => !(n instanceof Element && n.matches('.sr-only')))
        .map((n) => (n instanceof HTMLElement ? n.innerText : (n.textContent ?? '')))
        .join(' ')
    }
    /** The element's own box, or the one line inside it that is cut. */
    function isCut(el: HTMLElement): boolean {
      const over = (e: Element) => e.scrollWidth > e.clientWidth + 1
      return over(el) || [...el.children].some(over)
    }

    function show() {
      if (!target?.isConnected) return hide()
      const said = read(target)
      if (!said) return hide()
      tip = said
      at = null
      void tick().then(() => {
        if (!target || !box) return
        at = placeTip(
          target.getBoundingClientRect(),
          { width: box.offsetWidth, height: box.offsetHeight },
          { width: window.innerWidth, height: window.innerHeight },
          pointerX,
        )
      })
      if (!target.hasAttribute('aria-describedby')) target.setAttribute('aria-describedby', id)
      // What it is on can go without a word: an archived row, a page changed
      // under a still pointer.
      clearInterval(alive)
      alive = setInterval(() => target?.isConnected || hide(), 400)
    }
    function hide() {
      clearTimeout(timer)
      clearInterval(alive)
      if (tip) closedAt = performance.now()
      if (target?.getAttribute('aria-describedby') === id)
        target.removeAttribute('aria-describedby')
      tip = null
      at = null
    }
    function rest(el: HTMLElement | null, x: number | null) {
      if (el === target) return
      hide()
      target = el
      pointerX = x
      hold(el)
      if (!el) return
      timer = setTimeout(show, performance.now() - closedAt < WARM ? 0 : WAIT)
    }

    function isMark(el: Element): boolean {
      if (el.getAttribute('role') !== 'img') return false
      const { width, height } = el.getBoundingClientRect()
      return width <= MARK && height <= MARK
    }
    function targetOf(e: Event): HTMLElement | null {
      let el = e.target instanceof Element ? e.target.closest<HTMLElement>(TARGET) : null
      while (el?.getAttribute('role') === 'img' && !el.hasAttribute('title') && !isMark(el))
        el = el.parentElement?.closest<HTMLElement>(TARGET) ?? null
      return el
    }

    // ── Listening ──────────────────────────────────────────────────────
    const over = (e: PointerEvent) => {
      if (e.pointerType !== 'mouse' || e.buttons !== 0) return
      const el = targetOf(e)
      rest(el instanceof HTMLElement ? el : null, e.clientX)
    }
    const out = (e: PointerEvent) => {
      if (!e.relatedTarget) rest(null, null)
    }
    const press = () => hide()
    const key = (e: KeyboardEvent) => {
      walking = e.key === 'Tab' || e.key.startsWith('Arrow')
      hide()
    }
    const focus = (e: FocusEvent) => {
      if (!walking) return
      const el = targetOf(e)
      if (el === e.target && el?.matches(':focus-visible')) rest(el, null)
    }
    const blur = () => rest(null, null)

    document.addEventListener('pointerover', over, { passive: true })
    document.addEventListener('pointerout', out, { passive: true })
    document.addEventListener('pointerdown', press, { capture: true, passive: true })
    document.addEventListener('keydown', key, true)
    document.addEventListener('focusin', focus)
    document.addEventListener('scroll', press, { capture: true, passive: true })
    window.addEventListener('blur', blur)
    return () => {
      rest(null, null)
      watch.disconnect()
      document.removeEventListener('pointerover', over)
      document.removeEventListener('pointerout', out)
      document.removeEventListener('pointerdown', press, { capture: true })
      document.removeEventListener('keydown', key, true)
      document.removeEventListener('focusin', focus)
      document.removeEventListener('scroll', press, { capture: true })
      window.removeEventListener('blur', blur)
    }
  })
</script>

{#if tip}
  <div
    {id}
    class="tooltip"
    role="tooltip"
    bind:this={box}
    style:left="{at?.left ?? 0}px"
    style:top="{at?.top ?? 0}px"
    style:visibility={at ? 'visible' : 'hidden'}
  >
    <span class="said">{tip.text}</span>
    {#if tip.keys}<Kbd keys={tip.keys} />{/if}
  </div>
{/if}

<style>
  .tooltip {
    position: fixed;
    /* Over everything, a sheet's own buttons included. */
    z-index: 3000;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    width: max-content;
    max-width: min(320px, calc(100vw - 16px));
    padding: 5px var(--sp-2) 5px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
    box-shadow: var(--shadow);
    color: var(--fg);
    font-size: var(--text-xs);
    font-weight: 500;
    line-height: var(--leading-snug);
    pointer-events: none;
  }
  .said {
    min-width: 0;
    padding-right: 2px;
    overflow-wrap: anywhere;
    white-space: pre-line;
  }
</style>
