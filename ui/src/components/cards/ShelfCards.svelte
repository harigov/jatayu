<script lang="ts">
  // What is under way on one shelf. The three cards are one component: which
  // shelf is the only thing that differs, and `nowShelf` answers it by slug.
  // The first thing is drawn large, with its cover; the rest are rows under it.

  import { plural } from '../../lib/format'
  import { overview } from '../../lib/overview/overview.svelte'
  import { app } from '../../lib/state.svelte'
  import { nowShelf } from '../../lib/boards/dashboard'
  import type { Widget } from '../../lib/boards/dashboard'
  import type { Item } from '../../lib/types'
  import Cover from '../library/Cover.svelte'
  import { rowsInList } from '../../lib/cards/rows'
  import { openItem } from '../../lib/cards/open'

  const { widget }: { widget: Widget } = $props()

  /** Rows a list card draws: a few when narrow, a page's worth across. */
  const listRows = $derived(rowsInList(widget.size))

  const shelfSlug = $derived(nowShelf(widget.type))

  const shelf = $derived(
    shelfSlug ? (overview.goingShelves.find((k) => k.slug === shelfSlug) ?? null) : null,
  )

  const shelfItems = $derived(shelf ? overview.goingItems.filter((i) => i.kindId === shelf.id) : [])

  const lead = $derived(shelfItems[0])
  const rest = $derived(shelfItems.slice(1, listRows))

  const tint = $derived(shelf?.color ?? 'var(--app-library)')

  /**
   * What a shelf card says with nothing on it, naming the shelf -- by its
   * own name when it exists, and by the name the app gives it when it does
   * not, so "Watching now" on a vault with no TV shelf says which shelf it
   * was looking for rather than that nothing is happening.
   */
  const shelfEmpty = $derived.by(() => {
    if (!app.supportsLibrary) return 'The Library isn’t available on this device.'
    if (overview.loading && overview.goingShelves.length === 0) return 'Looking at the shelves…'
    const fallback: Record<string, [string, string]> = {
      book: ['Books', 'Reading'],
      series: ['TV Shows', 'Watching'],
      game: ['Games', 'Playing'],
    }
    const [name, verb]: [string, string] = shelf
      ? [shelf.name, shelf.verbs.active || 'Started']
      : (fallback[shelfSlug ?? ''] ?? ['this shelf', 'Started'])
    if (!shelf && overview.goingShelves.length > 0) {
      return `There is no ${name} shelf in the Library.`
    }
    return `Nothing on ${name} is under way. Mark one “${verb}” and it shows here.`
  })

  /** How far through, as words: "120 of 300 pages", "4 episodes". Null with nothing to say. */
  function progressLine(item: Item): string | null {
    const p = item.progress
    if (!p || p.position <= 0) return null
    if (p.total) {
      return p.unit
        ? `${p.position.toLocaleString()} of ${plural(p.total, p.unit)}`
        : `${p.position.toLocaleString()} of ${p.total.toLocaleString()}`
    }
    return p.unit ? plural(p.position, p.unit) : null
  }

  /** The share done, 0 to 1, where there is a finish line to measure against. */
  function progressShare(item: Item): number | null {
    const p = item.progress
    return p && p.total ? Math.min(Math.max(p.position / p.total, 0), 1) : null
  }
</script>

<!-- ── Reading, watching, playing now ────────────────────────────── -->
{#if !lead}
  <p class="dim">{shelfEmpty}</p>
{:else}
  {@const leadLine = progressLine(lead)}
  {@const leadShare = progressShare(lead)}
  <button class="shelf-row shelf-lead" onclick={() => void openItem(lead.id)}>
    <span class="lead-cover">
      <!-- `drawn` is the longer side: 84 wide at two by three. -->
      <Cover blob={lead.cover} title={lead.title} symbol={shelf?.icon} color={tint} drawn={126} />
    </span>
    <span class="lead-text">
      <span class="lead-title">{lead.title}</span>
      {#if lead.creator}<span class="lead-by">{lead.creator}</span>{/if}
      {#if leadShare !== null}
        <span class="lead-track viz-track" aria-hidden="true">
          <span class="lead-fill viz-bar" style="--c: {tint}; width: {leadShare * 100}%"></span>
        </span>
      {/if}
      {#if leadLine}
        <span class="lead-progress">
          {leadLine}{leadShare !== null ? ` · ${Math.floor(leadShare * 100)}%` : ''}
        </span>
      {/if}
    </span>
  </button>
  {#if rest.length > 0}
    <ul class="plain shelf-list">
      {#each rest as item (item.id)}
        {@const line = progressLine(item)}
        {@const share = progressShare(item)}
        <li>
          <button class="shelf-row" onclick={() => void openItem(item.id)}>
            <span class="shelf-cover">
              <Cover
                blob={item.cover}
                title={item.title}
                symbol={shelf?.icon}
                color={tint}
                drawn={52}
              />
            </span>
            <span class="shelf-text">
              <span class="nname">{item.title}</span>
              {#if item.creator}<span class="shelf-by">{item.creator}</span>{/if}
              {#if share !== null}
                <span class="shelf-bar" aria-hidden="true">
                  <span style="width: {share * 100}%; background: {tint}"></span>
                </span>
              {/if}
              {#if line && widget.size !== 'small'}<span class="shelf-by">{line}</span>{/if}
            </span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  {#if shelfItems.length > listRows}
    <p class="footnote">
      And {(shelfItems.length - listRows).toLocaleString()} more on {shelf?.name}.
    </p>
  {/if}
{/if}

<style>
  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .footnote {
    margin: var(--sp-3) 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
  }

  .plain {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .nname {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
    font-weight: 500;
  }

  /* The shelf cards: a small cover, the title and who made it, and how far
     in, as a hairline in the shelf's own colour. */
  .shelf-list {
    gap: var(--sp-1);
    margin-top: var(--sp-3);
  }
  .shelf-row {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    /* Wider than its column by the padding, so the words stand on the card's
       own margins and only the wash under the pointer reaches past them. */
    width: calc(100% + var(--sp-2) * 2);
    padding: var(--sp-1) var(--sp-2);
    margin: 0 calc(var(--sp-2) * -1);
    border-radius: var(--radius);
    text-align: left;
    color: var(--fg-muted);
    font-size: var(--text-base);
  }
  .shelf-row:hover {
    background: var(--bg-hover);
  }
  .shelf-cover {
    flex: none;
    width: 34px;
  }
  .shelf-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .shelf-by {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .shelf-bar {
    display: block;
    height: 3px;
    margin-top: 2px;
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    overflow: hidden;
  }
  .shelf-bar span {
    display: block;
    height: 100%;
  }

  /* The first one: a cover big enough to be recognised, and how far in as a
     meter rather than a hairline. */
  .shelf-lead {
    gap: var(--sp-4);
  }
  .lead-cover {
    flex: none;
    width: 84px;
  }
  .lead-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
    max-width: 34rem;
  }
  .lead-title {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    overflow-wrap: anywhere;
    color: var(--fg);
    font-size: var(--text-md);
    font-weight: 600;
    line-height: var(--leading-snug);
  }
  .lead-by {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .lead-track {
    display: block;
    height: 8px;
    margin-top: var(--sp-2);
    overflow: hidden;
    border-radius: var(--radius-pill);
  }
  .lead-fill {
    display: block;
    height: 100%;
    border-radius: var(--radius-pill);
  }
  .lead-progress {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }

  /* A phone: what a card lists is a thing to press, and a pointer's target is
     not a fingertip's. */
  :global([data-phone]) .shelf-row {
    min-height: 40px;
  }
</style>
