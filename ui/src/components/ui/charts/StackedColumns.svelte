<script lang="ts">
  // Each column a whole, split into the same few parts in the same order, so
  // a colour means one thing across the chart. The keyed list under it is the
  // legend and the reading: it gives the figures of the column being looked
  // at, the latest until one is.

  interface Column {
    id: string
    label: string
    title: string
    segments: { id: string; value: number }[]
  }

  interface Props {
    columns: Column[]
    /** The parts, in the order they stack from the baseline. */
    keys: { id: string; name: string; color: string }[]
    format: (v: number) => string
    height?: number
    label: string
    /** A part was pressed, in a column or (no column) in the list. */
    onpick?: (segment: string, column?: string) => void
  }

  const { columns, keys, format, height = 130, label, onpick }: Props = $props()

  const total = (c: Column) => c.segments.reduce((n, s) => n + s.value, 0)
  const ceiling = $derived(Math.max(1, ...columns.map(total)))
  const last = $derived(columns[columns.length - 1])
  const peak = $derived(
    columns.reduce<Column | null>((best, c) => (!best || total(c) > total(best) ? c : best), null),
  )
  let picked = $state<string | null>(null)
  const shown = $derived(columns.find((c) => c.id === picked) ?? last)
  const key = (id: string) => keys.find((k) => k.id === id)
  const value = (id: string) => shown?.segments.find((s) => s.id === id)?.value ?? 0
</script>

{#if columns.every((c) => total(c) === 0)}
  <p class="none">Nothing spent in these months.</p>
{:else}
  <div class="chart">
    <div class="plot" style="height: {height}px" role="group" aria-label={label}>
      {#each columns as c (c.id)}
        {@const sum = total(c)}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <div
          class="slot"
          class:on={picked === c.id}
          role="group"
          tabindex="0"
          aria-label="{c.title}: {format(sum)}"
          onpointerenter={() => (picked = c.id)}
          onpointerleave={(e) => {
            if (e.pointerType !== 'touch') picked = null
          }}
          onpointerdown={() => (picked = c.id)}
          onfocus={() => (picked = c.id)}
          onblur={() => (picked = null)}
        >
          {#if sum > 0 && (c.id === peak?.id || c.id === last?.id)}
            <span class="tip">{format(sum)}</span>
          {/if}
          <div class="stack" style="height: {(sum / ceiling) * 100}%">
            {#each c.segments as s (s.id)}
              <!-- The list below is the keyboard's way to the same place. -->
              <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
              <span
                class="seg"
                class:press={!!onpick}
                style="flex: {s.value} 1 0; background: {key(s.id)?.color}"
                title="{c.title} — {key(s.id)?.name}: {format(s.value)}"
                onclick={() => onpick?.(s.id, c.id)}
              ></span>
            {/each}
          </div>
        </div>
      {/each}
    </div>
    <div class="axis" aria-hidden="true">
      {#each columns as c (c.id)}<span>{c.label}</span>{/each}
    </div>
    {#if shown}<p class="when">{shown.title}</p>{/if}
    <ul>
      {#each keys as k (k.id)}
        <li>
          <button disabled={!onpick} onclick={() => onpick?.(k.id)}>
            <i style="background: {k.color}"></i>
            <span class="name">{k.name}</span>
            <span class="amount">{format(value(k.id))}</span>
          </button>
        </li>
      {/each}
    </ul>
  </div>
{/if}

<style>
  .chart {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
  }
  .plot {
    display: flex;
    gap: var(--sp-2);
    padding-top: var(--sp-4);
    border-bottom: 1px solid var(--border);
  }
  .slot {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    align-items: center;
    flex: 1 1 0;
    min-width: 0;
    height: 100%;
    border-radius: var(--radius-sm);
  }
  .slot.on {
    background: var(--bg-hover);
  }
  .tip {
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .stack {
    display: flex;
    flex: none;
    flex-direction: column-reverse;
    gap: 2px;
    width: 100%;
    max-width: 24px;
    overflow: hidden;
    border-radius: 4px 4px 0 0;
    animation: rise 0.5s var(--ease);
    transform-origin: bottom;
  }
  .seg {
    min-height: 1px;
  }
  .seg.press {
    cursor: pointer;
  }
  .axis {
    display: flex;
    gap: var(--sp-2);
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .axis span {
    flex: 1 1 0;
    min-width: 0;
    text-align: center;
  }
  .when {
    margin: var(--sp-1) 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 11rem), 1fr));
    column-gap: var(--sp-4);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li button {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    width: 100%;
    padding: 2px 0;
    border: 0;
    background: none;
    color: var(--fg-muted);
    font: inherit;
    font-size: var(--text-sm);
    text-align: left;
  }
  li button:not(:disabled) {
    cursor: pointer;
  }
  li button:not(:disabled):hover .name {
    text-decoration: underline;
  }
  i {
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 2px;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .amount {
    color: var(--fg);
    font-variant-numeric: tabular-nums;
  }
  .none {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  @keyframes rise {
    from {
      transform: scaleY(0);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .stack {
      animation: none;
    }
  }
</style>
