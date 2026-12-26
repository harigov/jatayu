<script lang="ts">
  // What is done to several rows of a sidebar at once: one line on the rows'
  // own edges, with a box for all of them, how many are picked, and the round
  // buttons that act on those. It stands under the heading of what they are
  // picked from, and is held there while a long list scrolls under it.
  //
  // Use it while a sidebar is being picked from, with its rows as
  // `SidePickRow`. The word that starts it is in the heading's ⋯ ("Select
  // sources"), and the one that ends it is a `.side-pick` in the heading
  // ("Done").
  //
  // What can be done is given as the bars take it (`TopBarAction`), the most
  // wanted first, and is drawn as `ActionPane` draws it for a list: two icons,
  // the rest in the ⋯, and what deletes always there -- but where it is the
  // only thing to do, when it is the icon. All of it is there before anything
  // is picked, faint, so nothing moves as the first row is.

  import type { TopBarAction } from '../../../lib/ui/topbar'
  import { asMenuItem } from '../../../lib/ui/topbar'
  import { SEP, tidyMenu, type MenuItem } from '../../../lib/ui/menu'
  import { menu } from '../../../lib/ui/menu.svelte'
  import IconButton from '../IconButton.svelte'

  /** What the narrowest sidebar has room for beside the count and the ⋯. */
  const MOST = 2

  let {
    label,
    count,
    all,
    some,
    disabled = false,
    keys = false,
    note,
    actions,
    onall,
  }: {
    /** What the line is about, for a screen reader: "Selected sources". */
    label: string
    /** How many are picked. */
    count: number
    /** Every row the box covers is picked. */
    all: boolean
    /** At least one of them is. */
    some: boolean
    /** There is nothing for the box to pick. */
    disabled?: boolean
    /** There are keys for what is picked: see `SidePickRow`. */
    keys?: boolean
    /** A line under it, for what "All" left out. */
    note?: string | null
    actions: TopBarAction[]
    onall: () => void
  } = $props()

  const shown = $derived(
    actions.length === 1 ? actions : actions.filter((a) => !a.danger && !a.tucked).slice(0, MOST),
  )
  const rest = $derived(actions.filter((a) => !shown.includes(a)))

  function more(): MenuItem[] {
    return tidyMenu([
      ...rest.filter((a) => !a.danger).map((a) => asMenuItem(a)),
      SEP,
      ...rest.filter((a) => a.danger).map((a) => asMenuItem(a)),
    ])
  }
</script>

<div class="pick" role="group" aria-label={label}>
  <div class="pick-line">
    <label class="pick-all">
      <input
        type="checkbox"
        data-pick={keys || undefined}
        checked={all}
        indeterminate={some && !all}
        {disabled}
        aria-label="Select all"
        onchange={onall}
      />
      <span class="pick-count" role="status">
        {count > 0 ? `${count.toLocaleString()} selected` : 'All'}
      </span>
    </label>
    {#each shown as action (action.id)}
      <IconButton
        icon={action.icon ?? 'more'}
        label={action.label}
        size="small"
        danger={action.danger}
        shortcut={action.shortcut}
        disabled={count === 0 || action.disabled}
        onclick={(e: MouseEvent) => void action.run?.(e)}
      />
    {/each}
    {#if rest.length > 0}
      <IconButton
        icon="more"
        label="More for the selected"
        size="small"
        menu
        disabled={count === 0}
        onclick={(e: MouseEvent) => (menu.at ? menu.close() : menu.show(e, more()))}
      />
    {/if}
  </div>
  {#if note}<p class="pick-note">{note}</p>{/if}
</div>

<style>
  /* Solid, since rows scroll under it: the ground it stands on, over a base no
     theme draws through (as the folded sidebar's is, `Sidebar.svelte`). A list
     drawn as a page says its own ground with `--side-ground`. */
  .pick {
    position: sticky;
    top: 0;
    z-index: 1;
    margin-bottom: 2px;
    border-radius: var(--radius);
    background: var(--float);
    box-shadow: inset 0 0 0 100vmax var(--side-ground, var(--sidebar));
  }
  /* A row like those under it, its box over theirs. */
  .pick-line {
    display: flex;
    align-items: center;
    height: var(--side-row-h);
    padding: 0 var(--sp-1) 0 var(--sp-3);
  }
  .pick-all {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 10px;
    min-width: 0;
    height: 100%;
    cursor: pointer;
  }
  .pick-all input {
    flex: none;
    margin: 0;
    accent-color: var(--accent);
  }
  .pick-count {
    overflow: hidden;
    font-size: var(--text-sm);
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
  }
  .pick-note {
    margin: 0;
    padding: 0 var(--sp-3) var(--sp-2);
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }

  :global([data-phone]) .pick-line {
    gap: var(--sp-2);
    height: 44px;
  }
  :global([data-phone]) .pick-all input {
    width: 22px;
    height: 22px;
  }
</style>
