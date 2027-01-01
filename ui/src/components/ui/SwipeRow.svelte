<script lang="ts">
  // A row of a list that can be swiped sideways on a phone: to the right for
  // one thing, to the left for another, and further for a second where there
  // is one. What letting go would do is drawn behind the row as it moves, in
  // that thing's colour, and fills in once it has gone far enough.
  //
  // Not on a desktop, where the row is drawn with nothing round it: a pointer
  // has the row's own buttons and its menu. Everything a swipe does is in
  // that menu too.
  //
  // A drag up or down is the list's: `touch-action: pan-y` leaves those to
  // the browser and gives this the rest. A touch that starts at the screen's
  // edge is a swipe back (`phone.svelte.ts`), and is left alone.
  import type { Snippet } from 'svelte'
  import { phone, SWIPE_EDGE } from '../../lib/phone/phone.svelte'
  import { claimsSideways, takeTouch } from '../../lib/ui/finger'
  import { armed, give, released, type SwipeAction } from '../../lib/ui/swipe'
  import Icon from './Icon.svelte'

  let {
    toRight,
    toLeft,
    disabled = false,
    children,
  }: {
    /** What swiping to the right does: near, then far. Asked as a swipe
     *  starts, not for every row drawn. */
    toRight?: () => SwipeAction[]
    /** What swiping to the left does: near, then far. */
    toLeft?: () => SwipeAction[]
    /** The row is being written in, or picked with others: no swiping. */
    disabled?: boolean
    children: Snippet
  } = $props()

  const SLOP = 10
  const SETTLE_MS = 220
  /** This row, to whatever else would have the touch. */
  const me = {}

  let box = $state<HTMLElement | null>(null)
  /** How far the row is from its place. */
  let dx = $state(0)
  /** On its way back, or off: drawn with a transition, and not to be touched. */
  let settling = $state(false)
  /** Which way it last went, so what is behind it stays drawn until the row
   *  is back over it. */
  let toward = $state(1)
  let right = $state.raw<SwipeAction[]>([])
  let left = $state.raw<SwipeAction[]>([])
  let width = $state(0)
  /** Let go on this one: what is drawn while the row settles. */
  let picked = $state<number | null>(null)

  let start: { id: number; x: number; y: number; swiping: boolean } | null = null
  let trail: { x: number; at: number }[] = []
  let swipedAt = 0

  const side = $derived(toward > 0 ? right : left)
  const at = $derived(armed(dx, width, side.length))
  const shown = $derived(dx !== 0 || settling ? side[picked ?? at ?? 0] : undefined)

  function down(e: PointerEvent) {
    if (e.pointerType !== 'touch' || !e.isPrimary || disabled || settling) return
    if (e.clientX <= SWIPE_EDGE) return
    // A field's drag moves its caret, and a wide table's scrolls it.
    if (e.target instanceof Element && e.target.closest('textarea, [contenteditable]')) return
    if (claimsSideways(e.target, box)) return
    start = { id: e.pointerId, x: e.clientX, y: e.clientY, swiping: false }
    trail = []
  }

  function move(e: PointerEvent) {
    if (!start || e.pointerId !== start.id) return
    const across = e.clientX - start.x
    const down = Math.abs(e.clientY - start.y)
    if (!start.swiping) {
      if (down > SLOP && down >= Math.abs(across)) {
        start = null
        return
      }
      if (Math.abs(across) < SLOP) return
      right = toRight?.() ?? []
      left = toLeft?.() ?? []
      // Nothing to do that way is the page's to answer: it may turn. So is a
      // touch something else has -- the row is being carried off somewhere.
      const ways = across > 0 ? right : left
      if (ways.length === 0 || !takeTouch(me)) {
        start = null
        return
      }
      width = box?.offsetWidth ?? window.innerWidth
      // From here, so the row starts from its place and does not jump.
      start = { ...start, x: start.x + Math.sign(across) * SLOP, swiping: true }
      box?.setPointerCapture(e.pointerId)
    }
    trail.push({ x: e.clientX, at: e.timeStamp })
    if (trail.length > 4) trail.shift()
    const was = at
    const gone = e.clientX - start.x
    if (gone !== 0) toward = Math.sign(gone)
    dx = give(gone, right.length, left.length)
    if (at !== null && at !== was) navigator.vibrate?.(8)
  }

  function up(e: PointerEvent) {
    if (!start || e.pointerId !== start.id) return
    const swiping = start.swiping
    start = null
    if (!swiping) return
    swipedAt = e.timeStamp
    const first = trail[0]
    const spent = first ? e.timeStamp - first.at : 0
    const speed = first && spent > 0 ? (e.clientX - first.x) / spent : 0
    picked = released(dx, width, side.length, speed)
    void finish(picked === null ? undefined : side[picked])
  }

  /** Taken over by the browser, or by a menu a long press opened: the row
   *  goes back to its place and nothing is done. */
  function cancel() {
    const swiping = start?.swiping
    start = null
    if (swiping) void finish(undefined)
  }

  const after = (ms: number) => new Promise((done) => setTimeout(done, ms))

  async function finish(action: SwipeAction | undefined) {
    settling = true
    if (action?.goes) {
      dx = toward * width
      await after(SETTLE_MS)
      // The list takes the row away when it is done. Where it does not --
      // refused, or the row stays in this list after all -- it comes back.
      await Promise.race([Promise.resolve(action.run()).catch(() => {}), after(1200)])
      await after(60)
    } else if (action) {
      void action.run()
    }
    dx = 0
    await after(SETTLE_MS)
    settling = false
    picked = null
  }

  /** The lift at the end of a swipe is not a tap on the row. */
  function click(e: MouseEvent) {
    if (e.timeStamp - swipedAt > 400) return
    e.preventDefault()
    e.stopPropagation()
  }
</script>

{#if phone.on}
  <!-- The row inside has its own role and its own name; this is only the box
       it moves in. -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="swipe"
    class:moving={dx !== 0}
    class:settling
    bind:this={box}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={cancel}
    onclickcapture={click}
    oncontextmenucapture={cancel}
  >
    {#if shown}
      <div
        class="behind"
        class:left={toward < 0}
        class:armed={(picked ?? at) !== null}
        style:--tone={shown.color}
        style:width="{Math.abs(dx)}px"
        aria-hidden="true"
      >
        <span class="what"><Icon name={shown.icon} size={20} />{shown.label}</span>
      </div>
    {/if}
    <div class="front" style:transform={dx === 0 ? undefined : `translate3d(${dx}px, 0, 0)`}>
      {@render children()}
    </div>
  </div>
{:else}
  {@render children()}
{/if}

<style>
  .swipe {
    position: relative;
    touch-action: pan-y;
  }
  /* Only while it moves, so a row's focus ring and shadow are never cut. */
  .swipe.moving,
  .swipe.settling {
    overflow: hidden;
  }
  .front {
    position: relative;
  }
  .settling .front {
    transition: transform 220ms cubic-bezier(0.22, 0.8, 0.3, 1);
  }
  .settling {
    pointer-events: none;
  }

  /* As wide as the row has gone, and no wider: a row is drawn on whatever
     is under the list, which in a glass theme can be seen through. */
  .behind {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    display: flex;
    align-items: center;
    justify-content: flex-start;
    overflow: hidden;
    background: color-mix(in oklab, var(--tone) 22%, transparent);
    color: color-mix(in oklab, var(--tone) 70%, var(--fg));
    transition:
      background var(--fast) var(--ease),
      color var(--fast) var(--ease);
  }
  .behind.left {
    left: auto;
    right: 0;
    justify-content: flex-end;
  }
  .settling .behind {
    transition: width 220ms cubic-bezier(0.22, 0.8, 0.3, 1);
  }
  .behind.armed {
    background: var(--tone);
    /* The one token for words on a filled colour that says something: each
       theme's four are equally light, so what reads on its red reads on
       the rest. */
    color: var(--fg-on-danger);
  }
  .what {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    padding: 0 var(--sp-5);
    font-size: var(--text-sm);
    font-weight: 600;
    white-space: nowrap;
  }
  .behind.left .what {
    flex-direction: row-reverse;
  }
</style>
