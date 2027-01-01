<script lang="ts">
  // Each column a whole, split into the same few parts in the same order, so
  // a colour means one thing across the chart. The keyed list under it is the
  // legend and the reading: it gives the figures of the column being looked
  // at, the latest until one is. With two or three parts it is one line.

  import { scrub } from '../../../lib/ui/scrub'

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
    /** Said in place of a chart with nothing in it. */
    empty?: string
    /** A part was pressed, in a column or (no column) in the list. */
    onpick?: (segment: string, column?: string) => void
  }

  const {
    columns,
    keys,
    format,
    height = 130,
    label,
    empty = 'Nothing spent in these months.',
    onpick,
  }: Props = $props()

  const total = (c: Column) => c.segments.reduce((n, s) => n + s.value, 0)
  const ceiling = $derived(Math.max(1, ...columns.map(total)))
  const last = $derived(columns[columns.length - 1])
  const peak = $derived(
    columns.reduce<Column | null>((best, c) => (!best || total(c) > total(best) ? c : best), null),
  )
  let picked = $state<string | null>(null)
  const shown = $derived(columns.find((c) => c.id === picked) ?? last)
  /** The column being read as this press began, and whether a finger made it:
   *  a finger's first press on a column says what is in it, and the next one
   *  on a part of it goes there. A pointer has read it on the way. */
  let press: { on: string | null; touch: boolean } = { on: null, touch: false }

  function read(e: PointerEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const at = Math.floor(((e.clientX - box.left) / box.width) * columns.length)
    picked = columns[Math.max(0, Math.min(columns.length - 1, at))]?.id ?? null
  }

  function pick(segment: string, column: string) {
    if (press.touch && press.on !== column) return
    onpick?.(segment, column)
  }

  const key = (id: string) => keys.find((k) => k.id === id)
  const value = (id: string) => shown?.segments.find((s) => s.id === id)?.value ?? 0
</script>

{#if columns.every((c) => total(c) === 0)}
  <p class="none">{empty}</p>
{:else}
  <div class="chart" style="--gap: {columns.length > 20 ? 3 : columns.length > 8 ? 5 : 8}px">
    <div
      class="plot"
      style="height: {height}px"
      role="group"
      aria-label={label}
      onpointerdowncapture={(e) => (press = { on: picked, touch: e.pointerType === 'touch' })}
      use:scrub={{ read: (_x, _y, e) => read(e), clear: () => (picked = null) }}
    >
      {#each columns as c (c.id)}
        {@const sum = total(c)}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <div
          class="slot"
          class:on={picked === c.id}
          role="group"
          tabindex="0"
          aria-label="{c.title}: {format(sum)}"
          onfocus={(e) => {
            if (e.currentTarget.matches(':focus-visible')) picked = c.id
          }}
          onblur={() => {
            // A tap has already read the next one as the focus leaves this.
            if (picked === c.id) picked = null
          }}
        >
          <span class="track viz-track" aria-hidden="true"></span>
          {#if sum > 0 && (c.id === peak?.id || c.id === last?.id)}
            <span class="tip">{format(sum)}</span>
          {/if}
          <div
            class="stack"
            class:past={c.id !== last?.id && picked !== c.id}
            style="height: {(sum / ceiling) * 100}%"
          >
            {#each c.segments.filter((s) => s.value > 0) as s (s.id)}
              <!-- The list below is the keyboard's way to the same place. -->
              <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
              <span
                class="seg viz-part"
                class:press={!!onpick}
                style="flex: {s.value} 1 0; --c: {key(s.id)?.color}"
                title="{c.title} — {key(s.id)?.name}: {format(s.value)}"
                onclick={() => pick(s.id, c.id)}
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
    <ul class:few={keys.length <= 3}>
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
    gap: var(--gap);
    padding-top: 20px;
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
  }
  .track,
  .stack {
    width: 100%;
    max-width: 38px;
    border-radius: min(7px, 40%);
  }
  .track {
    position: absolute;
    inset: 0 auto 0 50%;
    translate: -50% 0;
  }
  .slot.on .track {
    background: var(--bg-active);
  }
  /* Over the column, and over the top of its track when it fills it. */
  .tip {
    position: relative;
    z-index: 1;
    margin-top: -20px;
    line-height: 18px;
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .stack {
    display: flex;
    flex: none;
    flex-direction: column-reverse;
    position: relative;
    gap: 2px;
    overflow: hidden;
    animation: rise 0.5s var(--ease);
    transform-origin: bottom;
  }
  .stack.past {
    opacity: 0.72;
  }
  .seg {
    min-height: 2px;
    border-radius: 2px;
  }
  .seg.press {
    cursor: pointer;
  }
  .axis {
    display: flex;
    gap: var(--gap);
    padding-top: 2px;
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
  ul.few {
    display: flex;
    flex-wrap: wrap;
    gap: 0 var(--sp-5);
  }
  .few .name {
    flex: none;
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
    width: 8px;
    height: 8px;
    border-radius: 50%;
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
