<script lang="ts">
  // The dashboard's trends: one small chart per series, in the house style,
  // with a switch between the last 7, 30 and 90 days. A series with no data
  // is left out by the vault, not drawn empty.

  import { health } from '../../lib/health/health.svelte'
  import { addDays } from '../../lib/time'
  import type { TrendSeries } from '../../lib/types'
  import HealthLine from './HealthLine.svelte'

  interface Props {
    series: TrendSeries[]
    days: number
    date: string
  }
  const { series, days, date }: Props = $props()

  const RANGES = [7, 30, 90] as const
  const from = $derived(addDays(date, -(days - 1)))

  function value(series: TrendSeries, raw: number): number {
    return series.metric ? health.toDisplay(series.metric, raw) : raw
  }

  function unit(series: TrendSeries): string {
    if (series.metric) return health.displayUnit(series.metric)
    if (series.key === 'mood') return 'mood'
    if (series.key === 'sleep_score') return 'score'
    if (series.key === 'training_load') return 'load'
    return series.unit
  }

  function points(series: TrendSeries) {
    return [...series.points]
      .sort((a, b) => a.date.localeCompare(b.date))
      .map((p) => ({ at: p.date, value: value(series, p.value) }))
  }

  function reference(series: TrendSeries) {
    if (!series.reference) return []
    return series.points
      .filter((p) => p.reference != null)
      .map((p) => ({ at: p.date, value: value(series, p.reference as number) }))
  }

  function referenceText(series: TrendSeries): string {
    if (series.reference === 'smoothed') return '7-day average'
    if (series.reference === 'baseline') return '30-day baseline'
    return ''
  }
</script>

<section class="card page-card" aria-labelledby="ht-trends">
  <div class="card-head">
    <h2 class="eyebrow" id="ht-trends">Trends</h2>
    <div class="range" role="group" aria-label="How many days of trends">
      {#each RANGES as range (range)}
        <button
          type="button"
          class="range-btn"
          class:on={health.dashboardDays === range}
          aria-pressed={health.dashboardDays === range}
          onclick={() => health.setDashboardDays(range)}
        >
          {range} days
        </button>
      {/each}
    </div>
  </div>

  {#if series.length === 0}
    <p class="quiet">Nothing recorded in this window yet.</p>
  {:else}
    <div class="grid">
      {#each series as item (item.key)}
        <div class="trend">
          <h3 class="trend-label">{item.label}</h3>
          <HealthLine
            series={points(item)}
            reference={reference(item)}
            unit={unit(item)}
            color="var(--app-health, var(--accent))"
            height={84}
            {from}
            to={date}
          />
          {#if referenceText(item)}
            <p class="key"><span class="swatch"></span>{referenceText(item)}</p>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</section>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .card-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2) var(--sp-3);
  }
  .range {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
  }
  .range-btn {
    padding: 4px 10px;
    border-radius: var(--radius-pill);
    background: var(--bg-sunken);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .range-btn.on {
    background: color-mix(in oklab, var(--app-health, var(--accent)) 18%, transparent);
    color: var(--fg);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(17rem, 1fr));
    gap: var(--sp-4) var(--sp-5);
    min-width: 0;
  }
  .trend {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
  }
  .trend-label {
    margin: 0;
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .key {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .swatch {
    flex: none;
    width: 18px;
    border-top: 1.5px dashed var(--fg-muted);
  }
  .quiet {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }

  :global([data-phone]) .grid {
    grid-template-columns: minmax(0, 1fr);
  }
</style>
