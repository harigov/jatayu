<script lang="ts">
  // Where the time went, by category: one horizontal stacked bar and a keyed
  // list under it, each row on a bar for how it compares with the biggest --
  // `ShareBar`'s form, which is the house answer to part-to-whole, with one
  // thing that one does not do: a category's row is a button. On the summary it narrows the page to that category; on the
  // Overview it opens the summary narrowed to it. Which is the caller's.
  //
  // At most six segments, the tail folded into "N others". The folded row
  // and the uncategorised row are not buttons. The fold is several
  // categories at once; and uncategorised is spelt `null`, which is also how
  // the store spells "no filter", so a filter on it could only ever mean
  // "everything" -- and drawing it as picked whenever nothing was would be
  // the phantom selection the chart notes warn about.

  import { formatDuration } from '../../lib/screentime/screentime'
  import { screentime } from '../../lib/screentime/screentime.svelte'
  import type { ScreenCategoryId, ScreenCategoryTotal } from '../../lib/types'

  interface Props {
    totals: ScreenCategoryTotal[]
    /** The category the page is narrowed to; `null` is none. */
    picked: ScreenCategoryId | null
    /** Narrow to a category, or -- pressing the one picked -- to none. */
    onpick: (category: ScreenCategoryId | null) => void
  }

  const { totals, picked, onpick }: Props = $props()

  interface Row {
    id: string
    category: ScreenCategoryTotal['category']
    name: string
    color: string
    secs: number
    /** For the folded tail: who is in it. */
    detail?: string
    pickable: boolean
  }

  const rows = $derived(
    totals
      .filter((t) => t.secs > 0)
      .sort((a, b) => b.secs - a.secs)
      .map((t): Row => ({
        id: t.category ?? '__none',
        category: t.category,
        name: screentime.categoryOf(t.category)?.name ?? 'No category',
        color: screentime.colorOf(t.category),
        secs: t.secs,
        pickable: t.category !== null,
      })),
  )
  const total = $derived(rows.reduce((sum, r) => sum + r.secs, 0))

  const CAP = 6
  const shown = $derived.by((): Row[] => {
    if (rows.length <= CAP) return rows
    const head = rows.slice(0, CAP - 1)
    const tail = rows.slice(CAP - 1)
    return [
      ...head,
      {
        id: '__rest',
        category: null,
        name: `${tail.length} others`,
        color: 'var(--fg-faint)',
        secs: tail.reduce((sum, r) => sum + r.secs, 0),
        detail: tail.map((r) => r.name).join(', '),
        pickable: false,
      },
    ]
  })

  /** The longest row's bar is the whole width; the fold can be the longest. */
  const biggest = $derived(Math.max(1, ...shown.map((r) => r.secs)))

  const share = (secs: number) => (total === 0 ? 0 : Math.round((secs / total) * 100))

  /** Picked only by a real id: `null` is "no filter", never a row. */
  function isPicked(row: Row): boolean {
    return row.pickable && picked !== null && picked === row.category
  }

  function pick(row: Row) {
    if (!row.pickable) return
    onpick(isPicked(row) ? null : row.category)
  }
</script>

{#if total === 0}
  <p class="none">No screen time in this period.</p>
{:else}
  <div class="stack" role="img" aria-label="Share of screen time by category">
    {#each shown as row (row.id)}
      <span
        class="seg viz-part"
        style:flex-grow={row.secs}
        style:--c={row.color}
        title="{row.name} · {formatDuration(row.secs)} ({share(row.secs)}%)"
      ></span>
    {/each}
  </div>

  <ul class="key">
    {#each shown as row (row.id)}
      <li>
        <svelte:element
          this={row.pickable ? 'button' : 'div'}
          class="entry"
          class:pick={row.pickable}
          class:on={isPicked(row)}
          style:--c={row.color}
          role={row.pickable ? 'button' : undefined}
          aria-pressed={row.pickable ? isPicked(row) : undefined}
          title={row.detail ??
            (row.pickable
              ? isPicked(row)
                ? 'Show every category again'
                : `Show only ${row.name}`
              : undefined)}
          onclick={row.pickable ? () => pick(row) : undefined}
        >
          <span class="back" style:--share={row.secs / biggest} aria-hidden="true"></span>
          <span class="swatch"></span>
          <span class="name">{row.name}</span>
          <span class="pct">{share(row.secs)}%</span>
          <span class="amount">{formatDuration(row.secs)}</span>
          <!-- The title is all a pointer gets of what is grouped here, and a
               finger gets no title. -->
          {#if row.detail}<span class="detail phone-only">{row.detail}</span>{/if}
        </svelte:element>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .stack {
    display: flex;
    gap: 3px;
    width: 100%;
    height: 26px;
  }
  .seg {
    flex-basis: 0;
    min-width: 4px;
    border-radius: var(--radius-sm);
  }

  .key {
    display: grid;
    gap: var(--sp-1);
    /* The rows' padding hangs outside, so their words keep the card's edge. */
    margin: var(--sp-3) calc(-1 * var(--sp-3)) 0;
    padding: 0;
    list-style: none;
  }

  .entry {
    position: relative;
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) 48px 6em;
    align-items: center;
    gap: var(--sp-2);
    width: 100%;
    min-height: 36px;
    padding: 0 var(--sp-3);
    border-radius: var(--radius);
    font-size: var(--text-base);
    color: var(--fg);
    text-align: left;
  }
  .entry.pick {
    cursor: pointer;
  }
  .entry.pick:hover {
    background: var(--bg-hover);
  }
  /* The one the page is narrowed to is ringed in its own colour too. */
  .entry.on {
    background: var(--bg-selected);
    box-shadow: inset 0 0 0 1.5px var(--c);
  }
  .entry.on .name {
    font-weight: 600;
  }
  /* The share as a line under the row, so it never cuts through the name. */
  .back {
    position: absolute;
    bottom: 0;
    left: var(--sp-3);
    width: calc((100% - 2 * var(--sp-3)) * var(--share));
    height: 3px;
    min-width: 4px;
    border-radius: var(--radius-pill);
    background: color-mix(in oklab, var(--c) 55%, transparent);
  }

  .swatch {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--c);
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pct {
    font-size: var(--text-sm);
    font-weight: 500;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .amount {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }

  .none {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }

  /* A phone: a row is a finger tall, and says which categories it groups. */
  :global([data-phone]) .entry {
    min-height: 40px;
  }
  :global([data-phone]) .amount {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .detail {
    grid-column: 2 / -1;
    margin-top: -4px;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
</style>
