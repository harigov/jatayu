<script lang="ts">
  // A sidebar's row while its rows are being picked: a box, and the row's own
  // icon and name after it.
  //
  // The whole row is the box's label, and a click anywhere on it ticks it, with
  // the keyboard reaching the box. A click beside the box is answered here and
  // not passed on to it by the browser: Firefox passes none on with Shift down,
  // and the one others make from it may not say that Shift was. Either click is
  // stopped on the way in, since the sidebar puts a phone's drawer away on any
  // row clicked, and a row ticked is not somewhere chosen; the box is ticked
  // all the same, which no stopping prevents.

  import type { Snippet } from 'svelte'
  import type { ClassValue, HTMLLabelAttributes } from 'svelte/elements'

  let {
    label,
    picked,
    disabled = false,
    keys = false,
    ontoggle,
    leading,
    children,
    also,
    ...rest
  }: Omit<HTMLLabelAttributes, 'class' | 'children'> & {
    label: string
    picked: boolean
    /** It cannot be picked now. */
    disabled?: boolean
    /** There are keys for what is picked, which work with the box in focus. */
    keys?: boolean
    /** `through` is a press with Shift: the rows from the last one as well. */
    ontoggle: (through: boolean) => void
    leading?: Snippet
    /** After the name: a count, a dot. */
    children?: Snippet
    /** Classes that come and go. */
    also?: ClassValue
  } = $props()

  let box: HTMLInputElement | undefined

  /** Shift was down in the click on the box, whose `change` does not say. */
  let through = false

  function click(e: MouseEvent) {
    e.stopPropagation()
    if (e.target === box) {
      through = e.shiftKey
      return
    }
    e.preventDefault()
    if (disabled) return
    box?.focus({ preventScroll: true })
    ontoggle(e.shiftKey)
  }
</script>

<label
  class={['side-row', 'pick-row', picked && 'picked', disabled && 'off', also]}
  onclickcapture={click}
  {...rest}
>
  <input
    bind:this={box}
    type="checkbox"
    data-pick={keys || undefined}
    checked={picked}
    {disabled}
    onchange={() => ontoggle(through)}
  />
  {#if leading}{@render leading()}{/if}
  <span class="side-text">{label}</span>
  {@render children?.()}
</label>

<style>
  /* Shift and a click would select the words between the two rows. */
  .pick-row {
    cursor: pointer;
    user-select: none;
  }
  .pick-row.picked {
    background: var(--bg-selected);
    color: var(--fg);
  }
  .pick-row.off {
    cursor: default;
    opacity: 0.5;
  }
  .pick-row input {
    flex: none;
    margin: 0;
    accent-color: var(--accent);
  }
  :global([data-phone]) .pick-row input {
    width: 22px;
    height: 22px;
  }
</style>
