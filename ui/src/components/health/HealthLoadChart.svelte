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
  // House style: bars at most 24 px wide and rounded 4 px at the data end,
  // square on the baseline; a hairline axis; text in text tokens. Only the
  // peak and the last day are labelled; every column has its own tooltip.

  import { dateFormat } from '../../lib/format'
  import { formatNumber } from '../../lib/health/health'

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

  function points(key: 'acute' | 'chronic'): string {
    const n = rows.length
    if (n === 0) return ''
    return rows
      .map((row, i) => {
        const x = ((i + 0.5) / n) * 100
        const y = 100 - (row[key] / ceiling) * 100
        return `${x.toFixed(2)},${y.toFixed(2)}`
      })
      .join(' ')
  }

  function dayText(date: string): string {
    return dateFormat({ day: 'numeric', month: 'short' }).format(new Date(`${date}T00:00:00`))
  }

  function valueText(value: number): string {
    return formatNumber(value, value >= 10 ? 0 : 1)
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
    >
      <svg class="lines" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
        <polyline
          points={points('chronic')}
          class="line chronic"
          vector-effect="non-scaling-stroke"
        />
        <polyline points={points('acute')} class="line acute" vector-effect="non-scaling-stroke" />
      </svg>
      {#each rows as row (row.date)}
        {@const pct = (row.load / ceiling) * 100}
        <div
          class="slot"
          title="{dayText(row.date)} — load {valueText(row.load)}, acute {valueText(
            row.acute,
          )}, chronic {valueText(row.chronic)}"
        >
          {#if row.load > 0}
            <span class="col" style="height: max(2px, {pct}%)"></span>
          {/if}
        </div>
      {/each}
    </div>
    <p class="peaks">
      {#if peak && last && peak.date !== last.date}
        Peak {valueText(peak.load)} on {dayText(peak.date)} · Last {valueText(last.load)} on {dayText(
          last.date,
        )}
      {:else if peak}
        Peak and last {valueText(peak.load)} on {dayText(peak.date)}
      {/if}
    </p>
    <div class="axis">
      <span>{dayText(rows[0]!.date)}</span>
      <span>{valueText(ceiling)} at most</span>
      <span>{dayText(last!.date)}</span>
    </div>
    <ul class="key">
      <li><span class="swatch bar"></span> Daily load</li>
      <li><span class="swatch stroke acute"></span> Acute (7-day sum)</li>
      <li><span class="swatch stroke chronic"></span> Chronic (28-day average)</li>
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
    height: 140px;
    padding-top: var(--sp-2);
    border-bottom: 1px solid var(--border);
  }
  .lines {
    position: absolute;
    inset: 0 0 0 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    z-index: 1;
  }
  .line {
    fill: none;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .line.acute {
    stroke: var(--c);
    stroke-width: 2;
  }
  .line.chronic {
    stroke: var(--fg-muted);
    stroke-width: 2;
    stroke-dasharray: 4 3;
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
  .col {
    width: 100%;
    max-width: 24px;
    margin: 0 auto;
    border-radius: 4px 4px 0 0;
    background: color-mix(in oklab, var(--c) 45%, transparent);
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
    display: inline-block;
    flex: none;
  }
  .swatch.bar {
    width: 9px;
    height: 9px;
    border-radius: 2px;
    background: color-mix(in oklab, var(--c) 45%, transparent);
  }
  .swatch.stroke {
    width: 16px;
    height: 0;
    border-top: 2px solid var(--c);
  }
  .swatch.stroke.chronic {
    border-top-color: var(--fg-muted);
    border-top-style: dashed;
  }
  .none {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
</style>
