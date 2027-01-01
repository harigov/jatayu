<script lang="ts">
  // Training load over eight weeks: one column per day, with the rolling
  // seven-day sum (acute) and the rolling twenty-eight-day average (chronic)
  // drawn over them.
  //
  // A column chart rather than a line for the daily load, for ColumnChart's
  // reason: a day is a total, and a line between two days would assert a
  // value on the days between. The two rolling lines are summaries of the
  // same days, so they are lines; their key below names them, and the colour
  // only reinforces the names.
  //
  // The house marks: columns at most 24 px wide, the last day at full
  // strength; hairline rules; the acute line smooth, ending in a dot; text in
  // text tokens. Only the peak and the last day are labelled; every column
  // has its own tooltip, which a phone reads under the plot, by touching it.
  // No wash under the line: the columns are behind it.

  import { dateFormat } from '../../lib/format'
  import { formatNumber } from '../../lib/health/health'
  import { phone } from '../../lib/phone/phone.svelte'
  import { curve } from '../../lib/ui/curve'
  import { scrub } from '../../lib/ui/scrub'

  interface Props {
    /** Oldest first, one `[YYYY-MM-DD, load]` per day. */
    days: [string, number][]
    color?: string
  }

  const { days, color = 'var(--app-health, var(--accent))' }: Props = $props()

  const rows = $derived.by(() => {
    const values = days.map(([, value]) => value)
    return days.map(([date, load], i) => {
      const acute = values.slice(Math.max(0, i - 6), i + 1).reduce((sum, v) => sum + v, 0)
      const chronic = values.slice(Math.max(0, i - 27), i + 1).reduce((sum, v) => sum + v, 0) / 4
      return { date, load, acute, chronic }
    })
  })

  const ceiling = $derived(Math.max(1, ...rows.map((r) => Math.max(r.load, r.acute, r.chronic))))

  const peak = $derived(
    rows.reduce<(typeof rows)[number] | null>(
      (best, row) => (!best || row.load > best.load ? row : best),
      null,
    ),
  )
  const last = $derived(rows[rows.length - 1] ?? null)

  /** Where a day stands, across and down the plot, in percent. */
  const across = (i: number) => ((i + 0.5) / rows.length) * 100
  const down = (value: number) => 100 - (value / ceiling) * 100

  /** A rolling line, on the 1000 by 1000 box the lines are stretched from. */
  function path(key: 'acute' | 'chronic'): string {
    return curve(rows.map((row, i) => ({ x: across(i) * 10, y: down(row[key]) * 10 })))
  }

  function dayText(date: string): string {
    return dateFormat({ day: 'numeric', month: 'short' }).format(new Date(`${date}T00:00:00`))
  }

  function valueText(value: number): string {
    return formatNumber(value, value >= 10 ? 0 : 1)
  }

  function dayLine(row: (typeof rows)[number]): string {
    return `${dayText(row.date)}: load ${valueText(row.load)}, last 7 days ${valueText(
      row.acute,
    )}, usual week ${valueText(row.chronic)}`
  }

  /** The day a finger is reading. */
  let picked = $state<number | null>(null)
  const read = $derived(picked === null ? null : (rows[picked] ?? null))

  function readAt(x: number, e: PointerEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const at = Math.floor(((x - box.left) / box.width) * rows.length)
    picked = Math.max(0, Math.min(rows.length - 1, at))
  }
</script>

{#if rows.length === 0}
  <p class="none">Nothing recorded in the last eight weeks.</p>
{:else}
  <div class="chart" style="--c: {color}">
    <div
      class="plot"
      role="img"
      aria-label="Daily training load over {rows.length} days, peak {valueText(peak?.load ?? 0)}"
      use:scrub={{
        read: (x, _y, e) => readAt(x, e),
        clear: () => (picked = null),
        disabled: !phone.on,
      }}
    >
      <span class="rule top" aria-hidden="true"></span>
      <span class="rule half" aria-hidden="true"></span>
      {#each rows as row, i (row.date)}
        {@const pct = (row.load / ceiling) * 100}
        <div class="slot" class:on={picked === i} title={dayLine(row)}>
          {#if row.load > 0}
            <span
              class="col viz-col"
              class:past={i < rows.length - 1}
              style="height: max(3px, {pct}%)"
            ></span>
          {/if}
        </div>
      {/each}
      <svg class="lines" viewBox="0 0 1000 1000" preserveAspectRatio="none" aria-hidden="true">
        <path d={path('chronic')} class="chronic" vector-effect="non-scaling-stroke" />
        <path d={path('acute')} class="viz-line" vector-effect="non-scaling-stroke" />
      </svg>
      <!-- A box of its own, unstretched, so the dot stays round. -->
      {#if last}
        <svg class="lines" aria-hidden="true">
          <circle cx="{across(rows.length - 1)}%" cy="{down(last.acute)}%" r="8" class="viz-glow" />
          <circle cx="{across(rows.length - 1)}%" cy="{down(last.acute)}%" r="4" class="viz-end" />
        </svg>
      {/if}
    </div>
    <p class="peaks" aria-live="polite">
      {#if read}
        {dayLine(read)}
      {:else if peak && last && peak.date !== last.date}
        Peak {valueText(peak.load)} on {dayText(peak.date)} · Last {valueText(last.load)} on {dayText(
          last.date,
        )}
      {:else if peak}
        Peak and last {valueText(peak.load)} on {dayText(peak.date)}
      {/if}
    </p>
    <div class="axis">
      <span>{dayText(rows[0]!.date)}</span>
      <span>Scale to {valueText(ceiling)}</span>
      <span>{dayText(last!.date)}</span>
    </div>
    <ul class="key">
      <li><span class="swatch"></span> Daily load</li>
      <li>
        <svg width="16" height="3" aria-hidden="true">
          <line x1="1" x2="15" y1="1.5" y2="1.5" class="acute" />
        </svg>
        Last 7 days
      </li>
      <li>
        <svg width="16" height="3" aria-hidden="true">
          <line x1="0" x2="16" y1="1.5" y2="1.5" class="chronic" />
        </svg>
        Usual week (4-week average)
      </li>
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
    position: relative;
    display: flex;
    align-items: flex-end;
    gap: 2px;
    height: 160px;
    padding-top: var(--sp-2);
    border-bottom: 1px solid var(--border-strong);
  }
  .rule {
    position: absolute;
    left: 0;
    right: 0;
    height: 1px;
    background: var(--border);
  }
  .rule.top {
    top: var(--sp-2);
  }
  .rule.half {
    top: calc(50% + var(--sp-2) / 2);
  }
  /* Over the columns, on the same height as they stand in. */
  .lines {
    position: absolute;
    top: var(--sp-2);
    left: 0;
    width: 100%;
    height: calc(100% - var(--sp-2));
    overflow: visible;
    pointer-events: none;
    z-index: 1;
  }
  .chronic {
    fill: none;
    stroke: var(--fg-muted);
    stroke-width: 1.5;
    stroke-dasharray: 4 3;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .slot {
    position: relative;
    flex: 1 1 0;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: flex-end;
    z-index: 0;
  }
  .slot:hover,
  .slot.on {
    background: var(--bg-hover);
  }
  .col {
    width: 100%;
    max-width: 24px;
    margin: 0 auto;
    border-radius: var(--radius-xs);
  }
  .peaks {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .axis {
    display: flex;
    justify-content: space-between;
    gap: var(--sp-2);
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .key {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2) var(--sp-4);
    margin: var(--sp-1) 0 0;
    padding: 0;
    list-style: none;
    color: var(--fg-muted);
    font-size: var(--text-xs);
  }
  .key li {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .swatch {
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 3px;
    background: var(--c);
  }
  .key svg {
    flex: none;
  }
  .acute {
    stroke: var(--c);
    stroke-width: 2.5;
    stroke-linecap: round;
  }
  .none {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
</style>
