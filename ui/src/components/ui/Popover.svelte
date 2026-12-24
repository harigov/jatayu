<script lang="ts">
  // A small panel hung from what opened it: it closes on a press elsewhere,
  // and on a phone it can stand over a scrim and be put away by back.
  //
  // Use it for a picker or a short form beside its button. The button, and
  // the positioned box the panel hangs from, are the caller's; so is the
  // panel's look, which reaches it as `.wrapper :global(.pop)` -- a panel
  // left with the class `pop` also has the plain floating box below. Escape
  // is the caller's too: it belongs to whatever holds the keyboard inside.
  //
  // Not for a menu (`MenuPanel`, `ContextMenu`), a dialog that holds the
  // focus (`Sheet`, a story's reading settings), or a panel that moves itself
  // out to the page (`PurposeField`).

  import type { Snippet } from 'svelte'
  import type { HTMLAttributes } from 'svelte/elements'
  import { dismissable } from '../../lib/ui/dismiss'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'

  let {
    open,
    onclose,
    within,
    scrim,
    back = true,
    flip,
    onmount,
    children,
    ...rest
  }: Omit<HTMLAttributes<HTMLDivElement>, 'children'> & {
    open: boolean
    onclose: () => void
    /** A selector for what else counts as inside: the button that opens it,
     *  or a press on that would close and reopen it (`dismiss.ts`). */
    within?: string
    /** On a phone, what stands between the panel and the page. `closes`: a
     *  tap on it closes, as a press outside does anyway. `quiet`: it is only
     *  drawn, and hidden from a screen reader. */
    scrim?: 'closes' | 'quiet'
    /** `false` where the caller answers a phone's back itself, because one
     *  step back covers several panels of which one is open. */
    back?: boolean
    /** The element that opened it, to open upwards where there is more room
     *  above than below. Not given: it always opens where its CSS says. */
    flip?: HTMLElement | null
    /** The panel's element, as it is drawn. */
    onmount?: (node: HTMLElement) => void
    children: Snippet
  } = $props()

  closesOnBack(
    () => back && open,
    () => onclose(),
  )

  /** Whether the panel opens above its button, and how tall its rows may be:
   *  room enough for both, measured as it opens. Below the button and 300 px
   *  tall regardless, a picker near the bottom of a window -- the category
   *  of a transaction being typed in -- ran its last hundred pixels of rows
   *  past the window's edge, where nothing could reach them. */
  function measure(trigger: HTMLElement): { up: boolean; room: number } {
    // A phone's is a sheet of its own size (see the caller's styles).
    if (phone.on) return { up: false, room: 300 }
    // The search box, the padding and a margin from the window's edge.
    const overhead = 64
    const r = trigger.getBoundingClientRect()
    const below = window.innerHeight - r.bottom - overhead
    const above = r.top - overhead
    const up = below < 220 && above > below
    return { up, room: Math.max(120, Math.min(300, up ? above : below)) }
  }
  const spot = $derived(open && flip ? measure(flip) : null)

  // The rest is the panel's own attributes, spread in the order the caller
  // wrote them: the phone check compares the markup of two runs as text.
  const panel = $derived({
    ...rest,
    class: [rest.class ?? 'pop', spot?.up && 'up'],
    ...(spot && { style: `--room: ${spot.room}px;` }),
  })

  function mounted(node: HTMLElement) {
    onmount?.(node)
  }
</script>

{#if open}
  {#if phone.on && scrim === 'closes'}
    <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
    <div class="scrim" onclick={onclose}></div>
  {:else if phone.on && scrim === 'quiet'}
    <div class="scrim" aria-hidden="true"></div>
  {/if}
  <div {...panel} use:dismissable={{ onaway: () => onclose(), within }} use:mounted>
    {@render children()}
  </div>
{/if}

<style>
  .pop {
    position: absolute;
    z-index: 40;
    top: calc(100% + 4px);
    left: 0;
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--float);
    box-shadow: var(--shadow-lg);
  }
  .pop.up {
    top: auto;
    bottom: calc(100% + 4px);
  }
</style>
