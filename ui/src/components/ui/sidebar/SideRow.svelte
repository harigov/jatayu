<script lang="ts">
  // One row of a sidebar: an icon, a name, and after it a count, a dot or
  // whatever else the row says. The look is the shared sidebar's (app.css,
  // "Sidebars"); this is its markup, written once.
  //
  // Use it for a row that is one button. A row that carries controls of its
  // own -- a note with a proposal on it, a calendar with its switch, a
  // checkbox to pick sources by -- is not one button and writes its own.
  //
  // The row is drawn here, so a sidebar's scoped CSS does not reach it: it
  // writes `.side-nav :global(.x)`. What it passes in as a snippet is still
  // its own, and is styled as before.

  import type { Snippet } from 'svelte'
  import type { ClassValue, HTMLButtonAttributes } from 'svelte/elements'
  import type { SymbolName } from '../../../lib/symbols'
  import Symbol from '../Symbol.svelte'

  let {
    label,
    selected = false,
    current = false,
    icon,
    size = 17,
    leading,
    count,
    strong = false,
    countTitle,
    children,
    class: kind,
    also,
    style,
    before,
    ...rest
  }: Omit<HTMLButtonAttributes, 'class' | 'style' | 'children'> & {
    label: string
    /** The open row. */
    selected?: boolean
    /** Say so to a screen reader too (`aria-current`). Its own prop because
     *  not every sidebar does yet, and one row is selected and not current. */
    current?: boolean
    /** A symbol before the name, `size` wide. */
    icon?: SymbolName
    size?: number
    /** In the icon's place: an emoji, a picture, a dot. */
    leading?: Snippet
    /** Drawn after the name unless `null`: pass `null` to leave a nought out. */
    count?: number | string | null
    /** The one count in a sidebar drawn as a badge. */
    strong?: boolean
    countTitle?: string
    /** After the count, or in its place. */
    children?: Snippet
    /** A class of the row's own kind, always on. */
    class?: string
    /** Classes that come and go, after `sel`. */
    also?: ClassValue
    style?: string
    /** Attributes the row carries ahead of its class, where a screen's markup
     *  always had them there. */
    before?: HTMLButtonAttributes
  } = $props()

  const row = $derived({
    ...before,
    class: ['side-row', kind, selected && 'sel', also],
    'aria-current': current ? ('page' as const) : undefined,
    ...rest,
    style,
  })
</script>

<button {...row}>
  {#if leading}
    {@render leading()}
  {:else if icon}
    <span class="side-icon"><Symbol name={icon} {size} /></span>
  {/if}
  <span class="side-text">{label}</span>
  {#if count !== undefined && count !== null}
    <span class="side-count" class:strong title={countTitle}>{count}</span>
  {/if}
  {@render children?.()}
</button>
