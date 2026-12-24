<script lang="ts">
  // A row that says what something is for, and opens the picker.
  //
  // The button reads as the value rather than as a control: the common case
  // is nothing at all, and a field that shouted "Purpose: none" at the top of
  // every task detail would be a nag about a thing that is optional on
  // purpose. Unset it is quiet grey text; set it wears its area's colour,
  // which is the same colour the balance chart will draw that hour in.

  import Icon from '../ui/Icon.svelte'
  import PurposePicker from './PurposePicker.svelte'
  import { dismissable } from '../../lib/ui/dismiss'
  import { phone } from '../../lib/phone/phone.svelte'
  import { purpose as store } from '../../lib/goals/purpose.svelte'
  import type { Purpose } from '../../lib/types'

  interface Props {
    value: Purpose | null | undefined
    onchange: (next: Purpose | null) => void
    /** Areas only, no goals. What a subscribed calendar takes. */
    areasOnly?: boolean
    /** What the button says when nothing is set. */
    placeholder?: string
  }

  const { value, onchange, areasOnly = false, placeholder = 'No goal or area' }: Props = $props()

  let open = $state(false)

  const label = $derived(store.describe(value))
  const set = $derived(!!value && label.areaId !== null)

  /**
   * Keeps the open picker on the screen. A phone hangs it from the top as a
   * sheet, on `<body>`: left in a page that scrolls, the rows past its foot
   * counted as part of the page, under the bar of apps. (In a dialog it stays,
   * where the focus is held.) Elsewhere it hangs from the field, turned to the
   * left or upwards where there is no room the other way.
   */
  function place(node: HTMLElement): { destroy: () => void } | void {
    if (phone.on) {
      if (node.closest('.sheet')) return
      document.body.append(node)
      return { destroy: () => node.remove() }
    }
    const field = node.parentElement?.getBoundingClientRect()
    if (!field) return
    const port = node.closest('.scroll')?.getBoundingClientRect()
    const below =
      Math.min(window.innerHeight, port?.bottom ?? window.innerHeight) - field.bottom - 12
    const above = field.top - Math.max(0, port?.top ?? 0) - 12
    // The picker's full height: its rows at their tallest, and the line under.
    const up = below < 370 && above > below
    if (up) {
      node.style.top = 'auto'
      node.style.bottom = 'calc(100% + 4px)'
    }
    node.style.maxHeight = `${Math.max(160, up ? above : below)}px`
    if (field.left + node.offsetWidth > window.innerWidth - 8) {
      node.style.left = 'auto'
      node.style.right = '0'
    }
  }
</script>

<div class="purposefield">
  <button
    class="value"
    class:set
    onclick={() => (open = !open)}
    aria-haspopup="listbox"
    aria-expanded={open}
    title={set ? `Filed under ${label.name}` : 'Which goal or area of your life this is for'}
  >
    {#if set}
      <span class="swatch" style="background: {label.color}"></span>
      <span class="name">{label.name}</span>
    {:else}
      <Icon name="compass" size={13} />
      <span class="name muted">{placeholder}</span>
    {/if}
  </button>

  {#if open}
    <div
      class="pop"
      use:place
      use:dismissable={{ onaway: () => (open = false), within: '.purposefield .value' }}
    >
      <PurposePicker {value} {onchange} {areasOnly} onclose={() => (open = false)} />
    </div>
  {/if}
</div>

<style>
  .purposefield {
    position: relative;
  }

  .value {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    width: 100%;
    min-height: 28px;
    padding: 0 var(--sp-2);
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--fg-muted);
    font: inherit;
    font-size: var(--text-sm);
    text-align: left;
    cursor: pointer;
  }

  .value:hover,
  .value:focus-visible {
    background: var(--bg-hover);
  }

  .value.set {
    color: var(--fg);
  }

  .swatch {
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 50%;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name.muted {
    color: var(--fg-subtle);
  }

  .pop {
    position: absolute;
    z-index: 40;
    top: calc(100% + 4px);
    left: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--float);
    box-shadow: var(--shadow-lg);
    display: flex;
    flex-direction: column;
  }
  /* The rows give way, and scroll, where the height is short. */
  .pop :global(.picker) {
    min-height: 0;
  }
  .pop :global(.rows) {
    min-height: 0;
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* A row a finger can hit, and the picker a sheet hung from the top under
     the status bar, as every sheet is: opening downward from a field in the
     middle of a page ran it off the right edge and under the bar of apps. */
  :global([data-phone]) .value {
    min-height: 44px;
    border-radius: var(--radius);
    font-size: var(--text-base);
  }
  :global([data-phone]) .pop {
    position: fixed;
    z-index: 68;
    left: var(--sp-3);
    right: var(--sp-3);
    top: calc(var(--safe-top) + max(8dvh, var(--sp-4)));
    max-height: calc(
      100dvh - var(--safe-top) - max(8dvh, var(--sp-4)) - var(--bottombar-h) - var(--safe-bottom) -
        var(--sp-3)
    );
  }
</style>
