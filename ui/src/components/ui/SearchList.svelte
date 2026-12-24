<script lang="ts" module>
  import type { ClassValue, HTMLButtonAttributes } from 'svelte/elements'

  /** One row of a `SearchList`. */
  export interface SearchOption<T> {
    key: string
    value: T
    /** Said over the first row of each run that shares it. */
    heading?: string
    /** The row's classes: `row`, and any of its kind. */
    class?: string
    /** Classes after the highlight's `on`. */
    after?: ClassValue
    selected?: boolean
    disabled?: boolean
    attrs?: HTMLButtonAttributes
  }
</script>

<script lang="ts" generics="T">
  // A field that narrows a list under it, as it is typed: the arrows walk the
  // rows, Enter takes the one lit, Escape gives up.
  //
  // Use it inside a `Popover`, for choosing one thing from more than can be
  // read at a glance. The caller says which rows there are for what is typed,
  // and draws what is in each. Not for a search of the app (the command bar),
  // a field with suggestions under it (`Suggestions`), or a handful of
  // choices (`Segmented`, a menu).

  import { tick, type Snippet } from 'svelte'
  import { focusOnMount } from '../../lib/ui/focus'

  let {
    id,
    options,
    onpick,
    onclose,
    placeholder,
    label,
    listLabel,
    type,
    row,
    none,
  }: {
    /** A prefix of this list's ids, unique in the window. */
    id: string
    /** The rows for what is typed, in the order drawn. */
    options: (typed: string) => SearchOption<T>[]
    onpick: (value: T) => void
    /** Escape: claimed here, so what is behind does not also take it. */
    onclose: () => void
    placeholder: string
    /** The field's name. */
    label: string
    /** The list's name. */
    listLabel: string
    type?: 'button'
    row: Snippet<[T]>
    /** Instead of rows, when there are none. */
    none: Snippet
  } = $props()

  let text = $state('')
  /** The highlighted row, as an index into `list`. */
  let active = $state(0)
  let listEl = $state<HTMLElement | null>(null)

  const list = $derived(options(text))

  async function reveal() {
    await tick()
    listEl?.querySelector<HTMLElement>('[data-active="true"]')?.scrollIntoView({ block: 'nearest' })
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') {
      e.preventDefault()
      active = Math.max(0, Math.min(list.length - 1, active + 1))
      void reveal()
    } else if (e.key === 'ArrowUp') {
      e.preventDefault()
      active = Math.max(0, active - 1)
      void reveal()
    } else if (e.key === 'Enter') {
      e.preventDefault()
      // Typing resets the highlight to the top, so it is never past the end
      // of a list that has just narrowed -- but clamp anyway.
      const lit = list[Math.min(active, list.length - 1)]
      if (lit) onpick(lit.value)
    } else if (e.key === 'Escape') {
      // Claimed, so the list behind does not also take it as "close what is
      // open".
      e.preventDefault()
      e.stopPropagation()
      onclose()
    }
  }
</script>

<!-- Spread, so the attributes come in the order the two pickers wrote them
     before this part: the phone check compares the markup of two runs as
     text. -->
<input
  {...{
    class: 'search',
    placeholder,
    'aria-label': label,
    autocomplete: 'off',
    spellcheck: 'false',
    'aria-controls': `${id}-list`,
    onkeydown,
    oninput: () => (active = 0),
  }}
  bind:value={text}
  use:focusOnMount
/>
<div
  {...{ class: 'rows', role: 'listbox', 'aria-label': listLabel, id: `${id}-list` }}
  bind:this={listEl}
>
  {#each list as o, i (o.key)}
    {#if o.heading && list[i - 1]?.heading !== o.heading}
      <div class="heading" aria-hidden="true">{o.heading}</div>
    {/if}
    <button
      {...{
        type,
        role: 'option',
        ...o.attrs,
        class: [o.class ?? 'row', active === i && 'on', o.after],
        'data-active': active === i,
        ...(o.selected !== undefined && { 'aria-selected': o.selected }),
        disabled: o.disabled,
        onmouseenter: () => (active = i),
        onclick: () => onpick(o.value),
      }}
    >
      {@render row(o.value)}
    </button>
  {:else}
    {@render none()}
  {/each}
</div>

<style>
  .search {
    margin: var(--sp-2);
    height: 30px;
    padding: 0 var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--fg);
    font-size: var(--text-sm);
    user-select: text;
  }
  .search:focus {
    outline: none;
    border-color: var(--accent);
  }

  .rows {
    max-height: var(--room, 300px);
    overflow-y: auto;
    padding: 0 var(--sp-1) var(--sp-1);
  }

  .heading {
    padding: var(--sp-2) var(--sp-2) 2px;
    font-size: var(--text-xs);
    font-weight: 650;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--fg-faint);
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    width: 100%;
    min-height: var(--row-h);
    padding: 0 var(--sp-2);
    border-radius: var(--radius-sm);
    color: var(--fg);
    font-size: var(--text-sm);
    text-align: left;
  }
  .row.on {
    background: var(--bg-hover);
  }
  .row.new {
    color: var(--accent);
  }

  :global([data-phone]) .search {
    height: 44px;
  }
</style>
