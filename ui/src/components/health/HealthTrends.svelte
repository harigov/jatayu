<script lang="ts">
  // The dashboard's trends, as a list of stocks is read: each series says its
  // latest value large and how that stands to its own reference, with a small
  // line under it, and a switch between the last 7, 30 and 90 days. A series
  // with no data is left out by the vault, not drawn empty.

  import { health } from '../../lib/health/health.svelte'
  import Segmented from '../ui/Segmented.svelte'
  import { addDays } from '../../lib/time'
  import { fmt } from '../../lib/ui/chart-scale'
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

  /** A unit worth writing beside the figure. The others are the series' own
   *  name again ("86 score"), so they stay in the tooltip only. */
  function figureUnit(series: TrendSeries): string {
    return ['mood', 'sleep_score', 'training_load'].includes(series.key) ? '' : unit(series)
  }

  type At = { at: string; value: number }

  /** How the latest value stands to the reference of its own day. */
  function standing(series: TrendSeries, last: At, refs: At[]): string {
    const ref = refs.find((r) => r.at === last.at)
    if (!ref) return ''
    if (series.reference === 'smoothed') return `7-day average ${fmt(ref.value)}`
    const off = last.value - ref.value
    if (Math.abs(off) < 0.005) return 'at your usual'
    return `${fmt(Math.abs(off))} ${off > 0 ? 'over' : 'under'} your usual`
  }

  const trends = $derived(
    series.map((item) => {
      const line = points(item)
      const refs = reference(item)
      // Some series reach back further than the window on show.
      const last = line.filter((p) => p.at >= from && p.at <= date).at(-1)
      return { item, line, refs, last, stands: last ? standing(item, last, refs) : '' }
    }),
  )

  /** What the dashed lines are, said once for the whole grid. */
  const key = $derived.by(() => {
    const kinds = [
      { kind: 'smoothed', text: '7-day average' },
      { kind: 'baseline', text: '30-day baseline' },
    ]
      .map(({ kind, text }) => ({
        text,
        names: trends
          .filter((t) => t.item.reference === kind && t.refs.length > 0)
          .map((t) => t.item.label),
      }))
      .filter((k) => k.names.length > 0)
    if (kinds.length < 2) return kinds[0]?.text ?? ''
    return kinds.map((k) => `${k.text} for ${k.names.join(', ')}`).join('; ')
  })
</script>

<section class="card page-card" aria-labelledby="ht-trends">
  <div class="card-head">
    <h2 class="eyebrow" id="ht-trends">Trends</h2>
    <Segmented
      class="range"
      label="How many days of trends"
      value={health.dashboardDays}
      options={RANGES.map((n) => ({ value: n, label: `${n} days` }))}
      onchange={(n: (typeof RANGES)[number]) => health.setDashboardDays(n)}
    />
  </div>

  {#if series.length === 0}
    <p class="quiet">Nothing recorded in this period yet.</p>
  {:else}
    <div class="grid">
      {#each trends as { item, line, refs, last, stands } (item.key)}
        <div class="trend">
          <h3 class="trend-label">{item.label}</h3>
          {#if last}
            <p class="now">
              <span class="figure">
                {fmt(last.value)}{#if figureUnit(item)}<small>{figureUnit(item)}</small>{/if}
              </span>
              {#if stands}<span class="stands">{stands}</span>{/if}
            </p>
          {/if}
          <HealthLine
            series={line}
            reference={refs}
            unit={unit(item)}
            color="var(--app-health, var(--accent))"
            height={56}
            {from}
            to={date}
            bare
          />
        </div>
      {/each}
    </div>
    {#if key}
      <p class="key">
        <svg width="18" height="2" aria-hidden="true"><line x1="0" x2="18" y1="1" y2="1" /></svg>
        <span>Dashed line: {key}</span>
      </p>
    {/if}
  {/if}
</section>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    min-width: 0;
  }
  .card-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2) var(--sp-3);
  }
  /* "30 days" is one label, however little room the head has. */
  .card-head :global(.range .seg-opt) {
    white-space: nowrap;
  }
  /* Beside the card's title on the narrowest phone, not against it. */
  :global([data-phone]) .card-head :global(.range .seg-opt) {
    padding: 0 var(--sp-2);
  }
  /* Three to a row at most, each wide enough to read, and space rather than
     rules between them. */
  .grid {
    display: grid;
    grid-template-columns: repeat(
      auto-fill,
      minmax(min(100%, max(15rem, (100% - 2 * var(--sp-6)) / 3)), 1fr)
    );
    gap: var(--sp-8) var(--sp-6);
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
    overflow: hidden;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .now {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 0 var(--sp-3);
    margin: 0;
  }
  .figure {
    color: var(--fg);
    font-size: var(--text-xl);
    font-weight: 600;
    line-height: 1.15;
    letter-spacing: -0.01em;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .figure small {
    margin-left: var(--sp-1);
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-weight: 500;
    letter-spacing: 0;
  }
  .stands {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .key {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .key svg {
    flex: none;
  }
  .key line {
    stroke: var(--fg-muted);
    stroke-width: 1.5;
    stroke-dasharray: 4 3;
  }
  .quiet {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
</style>
