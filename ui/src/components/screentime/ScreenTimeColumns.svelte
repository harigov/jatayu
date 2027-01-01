<script lang="ts">
  // Screen time over a range, as columns stacked by category: one per hour
  // of a day, or one per day of a week or a month.
  //
  // Columns, not a line, for the reason `ColumnChart` gives: an hour or a day
  // with nothing in it is a gap, not a slope down to zero and back. Stacked,
  // because the question beside "how much" is "of what", and the category
  // split under the chart is its legend -- the same swatches, named, with
  // their figures -- so the colour here only reinforces what that list says.
  //
  // The house marks (`charts.css`): each hour or day has a track as tall as
  // the plot, so one with nothing in it is seen to be there, and the column
  // standing in it is lit from above. The last with any time in it is at full
  // strength: it is now, or the nearest to it. Only the tallest column is
  // labelled, above the tracks; everything else is in each column's tooltip
  // and accessible name.
  //
  // A column that can be opened (a day, onto the timeline) is a real button
  // the width of its slot and the height of the plot, so the target is the
  // time it stands for and not just the ink.
  //
  // A finger cannot hover for the tooltip, and thirty columns across a phone
  // are each a few pixels wide, so on a phone the chart is one touch target:
  // pressing it or dragging along it reads the column under the finger out
  // in a line above the chart, and a column that can be opened is opened
  // from that line.

  import { formatDuration, type ScreenColumn } from '../../lib/screentime/screentime'
  import { screentime } from '../../lib/screentime/screentime.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { scrub } from '../../lib/ui/scrub'
  import Icon from '../ui/Icon.svelte'

  interface Props {
    columns: ScreenColumn[]
    /** Plot height in pixels, the axis band below it not included. */
    height?: number
    /** Read out before the columns: "Screen time by hour". */
    label: string
  }

  const { columns, height = 150, label }: Props = $props()

  const totals = $derived(columns.map((c) => c.segments.reduce((sum, s) => sum + s.secs, 0)))
  const ceiling = $derived(Math.max(1, ...totals))
  /** The tallest column, labelled; the first of equals. */
  const peak = $derived(totals.reduce((best, t, i) => (t > (totals[best] ?? 0) ? i : best), 0))
  /** The last column with time in it, drawn at full strength. */
  const latest = $derived(totals.reduce((last, t, i) => (t > 0 ? i : last), -1))
  /** The gap and the corner give way as there are more columns. */
  const gap = $derived(
    columns.length > 40 ? 1 : columns.length > 20 ? 3 : columns.length > 8 ? 5 : 8,
  )
  const corner = $derived(columns.length > 40 ? 2 : columns.length > 20 ? 4 : 6)

  /** The column a finger last touched. */
  let chosen = $state<number | null>(null)
  const picked = $derived(chosen === null ? null : (columns[chosen] ?? null))
  const pickedTotal = $derived(chosen === null ? 0 : (totals[chosen] ?? 0))
  /** What the touched column holds, biggest first, the first three of it:
   *  "Work 1 h 20 min · News 14 min and 2 more". */
  const pickedParts = $derived.by(() => {
    if (!picked) return ''
    const parts = picked.segments
      .filter((s) => s.secs > 0)
      .sort((a, b) => b.secs - a.secs)
      .map(
        (s) =>
          `${screentime.categoryOf(s.category)?.name ?? 'No category'} ${formatDuration(s.secs)}`,
      )
    return parts.length > 3
      ? `${parts.slice(0, 3).join(' · ')} and ${parts.length - 3} more`
      : parts.join(' · ')
  })
  const anyPick = $derived(columns.some((c) => !!c.onpick))

  let plot = $state<HTMLElement>()

  /** The column under a finger, from how far along the plot it is. */
  function touch(e: PointerEvent) {
    // The chart is what is listened to, so that a press on the line above,
    // where a column is opened from, is not one elsewhere. Only the plot reads.
    if (!plot || !(e.target instanceof Node) || !plot.contains(e.target)) return
    if (columns.length === 0) return
    const box = plot.getBoundingClientRect()
    const at = (e.clientX - box.left) / box.width
    chosen = Math.min(columns.length - 1, Math.max(0, Math.floor(at * columns.length)))
  }

  function describe(c: ScreenColumn, total: number): string {
    if (total === 0) return `${c.name}: nothing`
    const parts = c.segments
      .filter((s) => s.secs > 0)
      .sort((a, b) => b.secs - a.secs)
      .map(
        (s) =>
          `${screentime.categoryOf(s.category)?.name ?? 'No category'} ${formatDuration(s.secs)}`,
      )
    return `${c.name}: ${formatDuration(total)}\n${parts.join('\n')}`
  }
</script>

<div
  class="chart"
  style:--h="{height}px"
  style:--gap="{gap}px"
  style:--corner="{corner}px"
  use:scrub={{
    read: (_x, _y, e) => touch(e),
    clear: () => (chosen = null),
    disabled: !phone.on,
  }}
>
  {#if phone.on}
    <!-- Reserved whether or not a column is touched, so touching one does
         not move the chart. -->
    <div class="readout" class:pickable={anyPick} aria-live="polite">
      {#if picked}
        <span class="r-head">
          <strong>{picked.name}</strong>
          {pickedTotal > 0 ? formatDuration(pickedTotal) : 'nothing'}
        </span>
        {#if pickedParts}<span class="r-parts">{pickedParts}</span>{/if}
        {#if picked.onpick}
          <button class="r-go" onclick={picked.onpick}>
            {picked.pickLabel ?? 'Open'}
            <Icon name="chevron" size={12} weight={2} />
          </button>
        {/if}
      {:else}
        <span class="r-parts">Select a column to see its time.</span>
      {/if}
    </div>
  {/if}
  <div class="plot" bind:this={plot} role="group" aria-label={label}>
    {#each columns as column, i (column.id)}
      {@const total = totals[i] ?? 0}
      {@const at = columns.length > 1 ? i / (columns.length - 1) : 0.5}
      {@const tip = describe(column, total)}
      {@const spoken = tip.split('\n').join(', ')}
      <svelte:element
        this={column.onpick && !phone.on ? 'button' : 'div'}
        class="slot"
        class:pick={!!column.onpick && !phone.on}
        class:chosen={phone.on && chosen === i}
        role={column.onpick && !phone.on ? 'button' : 'img'}
        aria-label={column.onpick && column.pickLabel ? `${spoken}. ${column.pickLabel}` : spoken}
        title={tip}
        onclick={phone.on ? undefined : column.onpick}
      >
        <span class="track viz-track" aria-hidden="true"></span>
        {#if i === peak && total > 0}
          <span class="peak" class:start={at < 0.12} class:end={at > 0.88}
            >{formatDuration(total)}</span
          >
        {/if}
        {#if total > 0}
          <span
            class="col"
            class:past={i !== latest}
            style:height="max(var(--corner), {(total / ceiling) * 100}%)"
          >
            {#each column.segments as s, j (j)}
              {#if s.secs > 0}
                <span class="seg viz-part" style:flex-grow={s.secs} style:--c={s.color}></span>
              {/if}
            {/each}
          </span>
        {/if}
      </svelte:element>
    {/each}
  </div>
  <div class="axis" class:dense={columns.length > 7} aria-hidden="true">
    {#each columns as column (column.id)}
      <span class="tick">{column.tick ?? ''}</span>
    {/each}
  </div>
</div>

<style>
  .chart {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .plot {
    display: flex;
    align-items: flex-end;
    gap: var(--gap);
    height: var(--h);
    padding-top: var(--sp-5);
  }

  /* One slot per hour or day, empty or not, so the spacing is time. */
  .slot {
    position: relative;
    flex: 1 1 0;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    padding: 0;
    border-radius: var(--radius-sm);
  }
  .slot.pick {
    cursor: pointer;
  }
  .slot.pick:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  /* Capped, never the whole slot: the leftover is the air. */
  .track,
  .col {
    width: 100%;
    max-width: 34px;
    border-radius: min(var(--corner), 40%);
  }
  .track {
    position: absolute;
    inset: 0 auto 0 50%;
    translate: -50% 0;
  }
  .slot:hover .track,
  .slot.chosen .track {
    background: var(--bg-active);
  }
  /* The clip is on marks alone -- no text lives inside. */
  .col {
    position: relative;
    display: flex;
    flex-direction: column-reverse;
    gap: 2px;
    overflow: hidden;
    transform-origin: bottom;
    animation: viz-rise 0.6s var(--ease);
  }
  .col.past {
    opacity: 0.72;
  }
  .slot:hover .col,
  .slot:focus-visible .col,
  .slot.chosen .col {
    opacity: 1;
  }
  .seg {
    flex-basis: 0;
    min-height: 2px;
    border-radius: 2px;
  }
  @media (prefers-reduced-motion: reduce) {
    .col {
      animation: none;
    }
  }

  /* In the room over the tracks, so it never lies across one. */
  .peak {
    position: absolute;
    bottom: calc(100% + 2px);
    left: 50%;
    translate: -50% 0;
    white-space: nowrap;
    line-height: 16px;
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    pointer-events: none;
  }
  .peak.start {
    left: 0;
    translate: 0 0;
  }
  .peak.end {
    left: auto;
    right: 0;
    translate: 0 0;
  }

  .axis {
    display: flex;
    gap: var(--gap);
    padding-top: var(--sp-1);
  }
  /* A flex box, so a label wider than its slot overhangs both sides
     equally and stays centred under its column. */
  .tick {
    flex: 1 1 0;
    min-width: 0;
    display: flex;
    justify-content: center;
    white-space: nowrap;
    color: var(--fg-subtle);
    font-size: var(--text-2xs);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  /* Where columns are narrower than their labels, the first starts where the
     plot does rather than hanging out of it. A week's seven have the room. */
  .axis.dense .tick:first-child {
    justify-content: flex-start;
  }

  /* A phone: the line that stands in for the tooltip, above the plot. */
  .readout {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 var(--sp-3);
    min-height: 3.4em;
    font-size: var(--text-sm);
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
  }
  /* A day or week of columns can be opened: the way there shares the head's
     line, above what the column holds. */
  .readout.pickable {
    align-content: flex-start;
    min-height: calc(36px + 2.8em);
  }
  .r-head {
    flex: 1 1 100%;
    color: var(--fg);
  }
  .readout.pickable .r-head {
    flex: 1 1 0;
  }
  .r-head strong {
    font-weight: 600;
    margin-right: var(--sp-1);
  }
  .r-parts {
    flex: 1 1 100%;
    color: var(--fg-subtle);
  }
  .readout.pickable .r-head ~ .r-parts {
    order: 1;
  }
  .r-go {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    min-height: 36px;
    color: var(--accent);
    font-weight: 500;
  }
</style>
