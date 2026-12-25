<script lang="ts">
  // Every app and site ever seen, and what you have said about each: its
  // name, its category, whether it counts at all, and -- for a site --
  // whether its subdomains count as one.
  //
  // Edited where they stand, the way a list of labels wants to be: the name
  // is a field that looks like text until it is clicked, the category is the
  // same chip the summary uses, and ignoring is one button. Nothing waits on
  // a Save; each change is a label patch, shown at once and put back by the
  // store if the vault refuses it.
  //
  // Ordered by the last thirty days' time, most first, because the items
  // worth a label are the ones that take the time. The two things that
  // cannot be undone with a click -- dropping a label and forgetting an
  // item's history -- are on the row's menu, and the second asks first.

  import { formatDuration, keyText, rowName } from '../../lib/screentime/screentime'
  import { screentime, type LabelPatch } from '../../lib/screentime/screentime.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { alsoInTopBar } from '../../lib/ui/topbar.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { plural, relativeTime } from '../../lib/format'
  import type { ListBarSpec } from '../../lib/ui/list-bar'
  import type { ScreenAppRow, ScreenCategoryId } from '../../lib/types'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import ScreenTimeCategoryPicker from './ScreenTimeCategoryPicker.svelte'

  type Filter = 'all' | 'apps' | 'sites' | 'uncategorised' | 'ignored'
  const FILTERS: { id: Filter; label: string }[] = [
    { id: 'all', label: 'All' },
    { id: 'apps', label: 'Apps' },
    { id: 'sites', label: 'Sites' },
    { id: 'uncategorised', label: 'No category' },
    { id: 'ignored', label: 'Ignored' },
  ]

  let filter = $state<Filter>('all')

  /** The category a row counts under, and whether that is only a suggestion. */
  function categoryOf(row: ScreenAppRow): { id: ScreenCategoryId | null; suggested: boolean } {
    const label = row.label
    if (label?.uncategorized) return { id: null, suggested: false }
    if (label?.category) return { id: label.category, suggested: false }
    return { id: row.suggested, suggested: row.suggested !== null }
  }

  function matches(row: ScreenAppRow, f: Filter): boolean {
    switch (f) {
      case 'apps':
        return row.kind === 'app'
      case 'sites':
        return row.kind === 'site'
      case 'uncategorised':
        return categoryOf(row).id === null && !row.label?.ignored
      case 'ignored':
        return !!row.label?.ignored
      default:
        return true
    }
  }

  const counts = $derived(
    Object.fromEntries(
      FILTERS.map((f) => [f.id, screentime.apps.filter((r) => matches(r, f.id)).length]),
    ) as Record<Filter, number>,
  )

  /** The bar over the list, beside a pointer: the five ways to look at it are
   *  its chips. A phone has them as the top bar's Filter, below. */
  const listSpec = $derived<ListBarSpec>({
    title: 'Apps & sites',
    detail:
      screentime.apps.length > 0
        ? `${plural(screentime.apps.length, 'app or site', 'apps and sites')} · the last 30 days`
        : undefined,
    views: FILTERS.map((f) => ({
      id: f.id,
      label: f.label,
      count: f.id !== 'all' && counts[f.id] > 0 ? counts[f.id] : undefined,
      on: filter === f.id,
      run: () => (filter = f.id),
    })),
    viewsLabel: 'Show',
  })

  // On a phone the chips are the top bar's filter: see `ScreenTimeView`.
  alsoInTopBar(() => [
    {
      id: 'filter',
      label: 'Filter',
      icon: 'filter',
      on: filter !== 'all',
      menu: () =>
        FILTERS.map((f) => ({
          label: f.label,
          hint: f.id !== 'all' && counts[f.id] > 0 ? String(counts[f.id]) : undefined,
          checked: filter === f.id,
          run: () => (filter = f.id),
        })),
    },
  ])

  // The query is typed in the top bar (see `apps.ts`), held by the store.
  const needle = $derived(screentime.appsQuery.trim().toLowerCase())
  const rows = $derived(
    screentime.apps
      .filter((r) => matches(r, filter))
      .filter(
        (r) =>
          needle === '' ||
          rowName(r).toLowerCase().includes(needle) ||
          r.key.toLowerCase().includes(needle) ||
          r.hosts.some((h) => h.toLowerCase().includes(needle)),
      )
      .sort((a, b) => b.recentSecs - a.recentSecs || rowName(a).localeCompare(rowName(b))),
  )

  /** Under the name: what it is recorded as, where that differs, and when. */
  function about(row: ScreenAppRow, name: string): string {
    const key = keyText(row.key)
    const seen = row.lastSeen ? `seen ${relativeTime(row.lastSeen)}` : ''
    return [key === name ? '' : key, seen].filter(Boolean).join(' · ')
  }

  function rename(row: ScreenAppRow, input: HTMLInputElement) {
    const next = input.value.trim()
    const now = row.label?.name ?? ''
    if (next === now || (next === row.defaultName && now === '')) {
      input.value = rowName(row)
      return
    }
    // Typing the collector's own name back, or nothing, goes back to it.
    void screentime.saveLabel(row.key, row.kind, { name: next === row.defaultName ? '' : next })
  }

  const names: Record<string, HTMLInputElement | undefined> = {}

  function nameKeys(row: ScreenAppRow, e: KeyboardEvent) {
    const input = e.currentTarget as HTMLInputElement
    if (e.key === 'Enter') {
      e.preventDefault()
      input.blur()
    } else if (e.key === 'Escape') {
      e.preventDefault()
      e.stopPropagation()
      input.value = rowName(row)
      input.blur()
    }
  }

  function rowMenu(row: ScreenAppRow): MenuItem[] {
    const name = rowName(row)
    return tidyMenu([
      // The name is a field in its row, which only a pointer passing over it
      // finds out.
      {
        label: 'Rename',
        icon: 'pencil',
        run: () => {
          names[row.key]?.focus()
          names[row.key]?.select()
        },
      },
      {
        label: row.label?.ignored ? 'Include in totals' : 'Ignore',
        icon: row.label?.ignored ? 'eye' : 'hidden',
        run: () => void screentime.saveLabel(row.key, row.kind, { ignored: !row.label?.ignored }),
      },
      SEP,
      {
        label: 'Reset name and category',
        icon: 'refresh',
        disabled: !row.label,
        run: () => void screentime.clearLabel(row.key),
      },
      {
        label: 'Delete history…',
        icon: 'trash',
        danger: true,
        run: () => screentime.forgetItem(row.key, name),
      },
    ])
  }
</script>

<div class="apps">
  {#if !phone.on}
    <ListBar spec={listSpec} />
  {/if}

  <div class="list scroll">
    <div class="page-column">
      {#if screentime.apps.length === 0}
        <EmptyState lead="No apps or sites seen yet." centred={false}>
          {#snippet note()}Apps and sites appear here as you use them.{/snippet}
        </EmptyState>
      {:else if rows.length === 0}
        <EmptyState
          lead={needle ? `Nothing matches “${screentime.appsQuery.trim()}”.` : 'Nothing here.'}
          centred={false}
        />
      {:else}
        <ul class="hung-rows">
          {#each rows as row (row.key)}
            {@const cat = categoryOf(row)}
            {@const name = rowName(row)}
            {@const ignored = !!row.label?.ignored}
            <li>
              <!-- The menu is also the ⋯ button's, so the keyboard reaches it. -->
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div class="list-row" class:ignored oncontextmenu={(e) => menu.show(e, rowMenu(row))}>
                <span class="glyph" aria-hidden="true">
                  <Icon name={row.kind === 'site' ? 'globe' : 'monitor'} size={16} />
                </span>

                <div class="who">
                  <input
                    bind:this={names[row.key]}
                    class="name"
                    value={name}
                    aria-label="Name of {keyText(row.key)}"
                    title="Rename"
                    spellcheck="false"
                    autocomplete="off"
                    onblur={(e) => rename(row, e.currentTarget)}
                    onkeydown={(e) => nameKeys(row, e)}
                  />
                  <span class="key">{about(row, name)}</span>
                  {#if row.kind === 'site' && row.hosts.length > 1}
                    <label class="split">
                      <input
                        type="checkbox"
                        checked={!!row.label?.split}
                        onchange={(e) =>
                          void screentime.saveLabel(row.key, row.kind, {
                            split: e.currentTarget.checked,
                          })}
                      />
                      <span>Count subdomains separately</span>
                      <span class="hosts" title={row.hosts.join(', ')}>{row.hosts.join(', ')}</span>
                    </label>
                  {/if}
                </div>

                <span class="secs" title="The last 30 days">
                  {row.recentSecs > 0 ? formatDuration(row.recentSecs) : '—'}
                </span>

                <div class="cat">
                  <ScreenTimeCategoryPicker
                    value={cat.id}
                    suggested={cat.suggested}
                    suggestion={row.suggested}
                    itemName={name}
                    align="right"
                    disabled={ignored}
                    onchange={(patch: LabelPatch) => screentime.saveLabel(row.key, row.kind, patch)}
                  />
                </div>

                <IconButton
                  icon={ignored ? 'hidden' : 'eye'}
                  label={ignored
                    ? `Count ${name} again`
                    : `Ignore ${name}: leave it out of every total`}
                  size="small"
                  on={ignored}
                  class="ignore"
                  onclick={() =>
                    void screentime.saveLabel(row.key, row.kind, { ignored: !ignored })}
                />
                <IconButton
                  icon="more"
                  label="More for {name}"
                  size="small"
                  menu
                  class="row-more"
                  onclick={(e: MouseEvent) => menu.show(e, rowMenu(row))}
                />
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  </div>
</div>

<style>
  .apps {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .list {
    flex: 1;
    min-height: 0;
  }
  li + li {
    border-top: 1px solid var(--border);
  }
  .list-row {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) var(--sp-3);
  }
  .list-row.ignored .name,
  .list-row.ignored .secs {
    color: var(--fg-subtle);
  }
  .list-row.ignored .glyph {
    opacity: 0.5;
  }

  .glyph {
    flex: none;
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    color: var(--fg-subtle);
  }

  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  /* A field that reads as the name until it is clicked. */
  .name {
    width: 100%;
    min-width: 0;
    margin-left: -5px;
    padding: 1px 4px;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--fg);
    font: inherit;
    font-size: var(--text-base);
    text-overflow: ellipsis;
    user-select: text;
  }
  .name:hover {
    border-color: var(--border);
  }
  .name:focus {
    outline: none;
    border-color: var(--accent);
    background: var(--bg-raised);
  }
  .key {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }

  .split {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
    margin-top: 2px;
    font-size: var(--text-xs);
    color: var(--fg-muted);
    cursor: pointer;
  }
  .split input {
    flex: none;
    margin: 0;
  }
  .split > span:not(.hosts) {
    flex: none;
  }
  .hosts {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-subtle);
  }

  .secs {
    flex: none;
    width: 6em;
    text-align: right;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .cat {
    flex: none;
    width: 11.5em;
    display: flex;
    justify-content: flex-end;
  }

  /* ── A phone ────────────────────────────────────────────────────────
     A row is two lines, the name and where it was seen on the first and,
     on the second, the time with the category's
     picker and the two buttons -- six things do not fit in one. Both
     buttons are a finger's size (the row's long-press menu is the same
     "more"). */
  :global([data-phone]) .list-row {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto auto;
    column-gap: var(--sp-2);
    row-gap: 0;
    align-items: center;
    padding: var(--sp-2) var(--sp-3);
  }
  :global([data-phone]) .glyph {
    grid-column: 1;
    grid-row: 1 / span 2;
    align-self: start;
    margin-top: 4px;
  }
  :global([data-phone]) .who {
    grid-column: 2 / span 2;
    grid-row: 1;
  }
  :global([data-phone]) .secs {
    grid-column: 2;
    grid-row: 2;
    width: auto;
    text-align: left;
  }
  :global([data-phone]) .cat {
    grid-column: 3;
    grid-row: 2;
    width: auto;
  }
  :global([data-phone]) .list-row :global(.icon-button) {
    width: 40px;
    height: 40px;
  }
  /* Ignore is one visible button on a desktop; on a phone it is the menu's
     (the "more" button, or a long press), so a row keeps one button. */
  :global([data-phone]) .list-row :global(.icon-button.ignore) {
    display: none;
  }
  :global([data-phone]) .list-row :global(.row-more) {
    grid-column: 4;
    grid-row: 2;
  }
  :global([data-phone]) .split {
    min-height: 40px;
    font-size: var(--text-sm);
  }
</style>
