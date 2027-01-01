<script lang="ts">
  // Vitals: every measurement the body gives -- heart rate, weight, blood
  // pressure, glucose, temperature, oxygen -- one list to choose from and one
  // to look at.
  //
  // The list is grouped the way a person thinks of them (heart, body, vitals,
  // breathing, glucose) and shows only what has been measured, each with its
  // latest value and how long ago, plus which way it went since the reading
  // before. The arrow says direction and nothing else: a falling weight and a
  // falling heart rate are not the same news, and this is not the place that
  // decides which.
  //
  // The measurement chosen is a line over the window with its daily low and
  // high as a faint band behind. Blood pressure is two numbers read together,
  // so it is one row and two lines -- top and bottom -- on a shared time
  // axis, one above the other. Glucose carries the person's own range as a
  // shaded band.
  //
  // Readings can be added by hand, any measurement can be shown on the
  // Overview (it becomes a tracker, so a goal can be set on it), and the
  // readings in the window can be deleted -- which asks first, because a
  // phone cannot send that deletion back.

  import { health } from '../../lib/health/health.svelte'
  import { swipeBetween } from '../../lib/ui/swipe-between'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { dayInstants } from '../../lib/health/health'
  import { plural, relativeTime } from '../../lib/format'
  import { details, phone } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { pageTurn, timeBar } from '../../lib/health/healthbar'
  import type { Latest, Metric, MetricEntry, MetricGroup, SeriesResult } from '../../lib/types'
  import HealthLine from './HealthLine.svelte'
  import Icon from '../ui/Icon.svelte'
  import Figure from '../ui/Figure.svelte'
  import StatTile from '../ui/StatTile.svelte'

  /** The Health app's own colour: every line here is a reading of the body. */
  const HEALTH = 'var(--app-health, var(--accent))'

  const GROUPS: { group: MetricGroup; title: string }[] = [
    { group: 'heart', title: 'Heart' },
    { group: 'body', title: 'Body' },
    { group: 'vitals', title: 'Other' },
    { group: 'respiratory', title: 'Breathing' },
    { group: 'metabolic', title: 'Glucose and insulin' },
  ]

  const SYS: Metric = 'blood_pressure_systolic'
  const DIA: Metric = 'blood_pressure_diastolic'

  /** Blood pressure is one row, led by its top number. */
  const metric = $derived(health.vitalsMetric === DIA ? SYS : health.vitalsMetric)
  const isPressure = $derived(metric === SYS)
  const entry = $derived(health.metricInfo(metric))
  const name = $derived(isPressure ? 'Blood pressure' : (entry?.name ?? metric))
  const unit = $derived(health.displayUnit(metric))

  const latestBy = $derived(new Map(health.latest.map((l) => [l.metric, l] as const)))
  const latest = $derived(latestBy.get(metric) ?? null)

  // ── words for a value ──────────────────────────────────────────────────

  const whole = (m: Metric, v: number) => Math.round(health.toDisplay(m, v))

  function pressure(sys: number, dia: number): string {
    return `${whole(SYS, sys)}/${whole(DIA, dia)} ${health.displayUnit(SYS)}`
  }

  /** A latest reading as text: a pressure's two numbers together. */
  function valueText(l: Latest): string {
    if (l.metric === SYS) {
      const dia = latestBy.get(DIA)
      if (dia) return pressure(l.value, dia.value)
    }
    return health.display(l.metric, l.value)
  }

  /** Which way it went since the reading before. */
  function arrow(l: Latest): { mark: string; words: string } | null {
    if (l.previous === null || l.previous === undefined) return null
    const dia = l.metric === SYS ? latestBy.get(DIA) : undefined
    const before =
      dia && dia.previous !== null && dia.previous !== undefined
        ? pressure(l.previous, dia.previous)
        : health.display(l.metric, l.previous)
    if (Math.abs(l.value - l.previous) <= Math.abs(l.previous) * 0.005) {
      return { mark: '→', words: `Steady at ${before}` }
    }
    return l.value > l.previous
      ? { mark: '↑', words: `Up from ${before}` }
      : { mark: '↓', words: `Down from ${before}` }
  }

  const latestNote = $derived.by(() => {
    if (!latest) return 'Nothing measured yet'
    const a = arrow(latest)
    return [a ? `${a.mark} ${a.words}` : '', relativeTime(latest.at)].filter(Boolean).join(' · ')
  })

  // ── the list ───────────────────────────────────────────────────────────

  interface Row {
    metric: Metric
    name: string
    value: string
    when: string
    mark: string
    words: string
  }

  function rowFor(m: MetricEntry, l: Latest | undefined): Row {
    const a = l ? arrow(l) : null
    return {
      metric: m.metric,
      name: m.metric === SYS ? 'Blood pressure' : m.name,
      value: l ? valueText(l) : 'No readings yet',
      when: l ? relativeTime(l.at) : '',
      mark: a?.mark ?? '',
      words: a?.words ?? '',
    }
  }

  const groups = $derived.by(() => {
    const out: { group: MetricGroup; title: string; rows: Row[] }[] = []
    for (const g of GROUPS) {
      const rows: Row[] = []
      for (const m of health.catalog) {
        if (m.group !== g.group || m.metric === DIA) continue
        const l = latestBy.get(m.metric)
        // What has been measured, and whatever is open even if nothing has.
        if (!l && m.metric !== metric) continue
        rows.push(rowFor(m, l))
      }
      if (rows.length > 0) out.push({ ...g, rows })
    }
    return out
  })

  // ── the chart ──────────────────────────────────────────────────────────

  /** Only a series that is the open measurement's: the last one may still be arriving. */
  const series = $derived(health.series && health.series.metric === metric ? health.series : null)

  // Blood pressure's bottom number is loaded beside the top one by the store.
  const second = $derived(
    isPressure && health.seriesSecond?.metric === DIA ? health.seriesSecond : null,
  )

  function toLine(s: SeriesResult | null, m: Metric) {
    return (s?.points ?? []).map((p) => ({
      at: p.at,
      value: health.toDisplay(m, p.value),
      min: p.min === null || p.min === undefined ? null : health.toDisplay(m, p.min),
      max: p.max === null || p.max === undefined ? null : health.toDisplay(m, p.max),
    }))
  }
  const line = $derived(toLine(series, metric))
  const lineSecond = $derived(toLine(second, DIA))

  /** What a measurement is, for one that isn’t plain from its name. */
  const ABOUT: Partial<Record<Metric, string>> = {
    resting_heart_rate: 'Your heart rate when still. Compare it with your own usual.',
    walking_heart_rate: 'Your average heart rate while walking.',
    heart_rate_variability: 'How much the gap between heartbeats varies.',
    heart_rate_recovery: 'How fast your heart slows after exercise.',
    vo2_max: 'How well your body uses oxygen during exercise. Higher is fitter.',
    respiratory_rate: 'Breaths per minute, usually measured while you sleep.',
    oxygen_saturation: 'The share of your blood carrying oxygen.',
    bmi: 'Weight compared with height. It can’t tell muscle from fat.',
    wrist_temperature: 'Measured at your wrist while you sleep. Not body temperature.',
    lean_body_mass: 'Everything in your body that isn’t fat.',
    visceral_fat: 'Fat around your organs, from a body scan.',
    bone_density: 'How solid your bones are, from a body scan.',
    blood_pressure_systolic: 'Top: pressure when your heart beats. Bottom: between beats.',
  }

  /** Glucose is read against the person’s own range, the consensus one if they have not set it. */
  const band = $derived(
    metric === 'blood_glucose'
      ? {
          low: health.toDisplay(metric, health.settings?.glucoseLow ?? 70),
          high: health.toDisplay(metric, health.settings?.glucoseHigh ?? 180),
        }
      : null,
  )

  function summarize(s: SeriesResult | null) {
    const points = s?.points ?? []
    if (points.length === 0) return null
    let sum = 0
    let lo = Infinity
    let hi = -Infinity
    let readings = 0
    for (const p of points) {
      sum += p.value
      lo = Math.min(lo, p.min ?? p.value)
      hi = Math.max(hi, p.max ?? p.value)
      readings += p.count
    }
    return { mean: sum / points.length, lo, hi, readings }
  }
  const stats = $derived(summarize(series))
  const statsSecond = $derived(summarize(second))

  /** One reading has no average, no spread and no line: the latest says it all. */
  const lone = $derived(stats?.readings === 1)
  const loneWords = $derived.by(() => {
    if (!stats) return ''
    if (health.atPresent) return 'One reading so far.'
    const value =
      isPressure && statsSecond
        ? pressure(stats.mean, statsSecond.mean)
        : health.display(metric, stats.mean)
    return `One reading in this time: ${value}.`
  })
  /** Figures in the row, so that they are set out evenly. */
  const figures = $derived(!stats || lone ? 1 : isPressure ? (statsSecond ? 2 : 1) : 4)

  // ── acts ───────────────────────────────────────────────────────────────

  /** Measurements put on the Overview in this visit, so the button says so. */
  let tracked = $state<Record<string, boolean>>({})
  let tracking = $state(false)

  async function track() {
    if (tracked[metric] || tracking) return
    tracking = true
    health.error = null
    try {
      await health.trackOnOverview(metric, { type: 'auto' }, name)
      if (!health.error) tracked[metric] = true
    } finally {
      tracking = false
    }
  }

  /** Asks first. The readings of the window on screen, whole days. */
  function removeRange(m: Metric, label: string) {
    const span = dayInstants(health.from, health.to)
    health.deleteSamples(m, span.from, span.to, label)
  }

  const hasReadings = $derived((series?.points.length ?? 0) > 0)

  // ── On a phone ───────────────────────────────────────────────────────
  //
  // The list and what it opens do not fit side by side, and one under the
  // other leaves a choice made at the top answered out of sight at the
  // bottom. So the list is a page, and the measurement chosen from it is a
  // page of its own over it, with a way back (`details`, as the journal's
  // entry has: back closes it, and so does choosing Vitals again in the
  // drawer). It is the list again whenever this pane is left and come back to.
  const showList = $derived(!phone.on || !details.isOpen('health'))
  const showDetail = $derived(!phone.on || details.isOpen('health'))

  $effect(() => () => details.close('health'))

  // The measurement's name and its buttons are the bar's, with the stretch of
  // time its charts are drawn over (which the pane's own bar has, for the list).
  inTopBar(() => {
    if (!showDetail || !phone.on || groups.length === 0) return null
    const bar = timeBar(false)
    return {
      title: name,
      detail: bar.detail,
      views: bar.views,
      step: bar.step,
      back: { label: 'Measurements', run: () => details.close('health') },
      actions: [
        {
          id: 'add',
          label: 'Add a reading',
          icon: 'plus',
          primary: true,
          run: () => (health.readingOpen = true),
        },
        bar.today,
        {
          id: 'overview',
          label: tracked[metric] ? 'On Home' : 'Show on Home',
          icon: 'pin',
          disabled: tracked[metric] || tracking,
          run: () => void track(),
        },
      ],
    }
  })

  function choose(m: Metric) {
    health.setVitalsMetric(m)
    details.open('health')
  }
</script>

<div class="vitals scroll" use:pullToRefresh={{ refresh: () => health.refreshNow() }}>
  <div class="page page-column" use:swipeBetween={pageTurn()}>
    {#if groups.length === 0}
      <section class="card page-card">
        <p class="quiet">
          Heart rate, weight, blood pressure and more show here. Connect your phone, or add a
          reading.
        </p>
        <div>
          <button class="btn btn-primary" onclick={() => (health.readingOpen = true)}>
            Add a reading
          </button>
        </div>
      </section>
    {:else}
      <div class="cols">
        {#if showList}
          <nav class="metrics" aria-label="Measurements">
            {#each groups as g (g.group)}
              <h2 class="eyebrow group">{g.title}</h2>
              {#each g.rows as r (r.metric)}
                <button
                  class="list-row metric"
                  class:sel={r.metric === metric && !phone.on}
                  aria-current={r.metric === metric ? 'true' : undefined}
                  onclick={() => choose(r.metric)}
                >
                  <span class="mname">{r.name}</span>
                  <span class="mval">
                    <Figure text={r.value} />
                    {#if r.mark}<span class="mark" title={r.words}
                        >{r.mark}<span class="sr-only"> {r.words}</span></span
                      >{/if}
                  </span>
                  <span class="mwhen">{r.when}</span>
                </button>
              {/each}
            {/each}
          </nav>
        {/if}

        {#if showDetail}
          <section class="detail" aria-label={name}>
            {#if !phone.on}
              <div class="head">
                <h2 class="title">{name}</h2>
                <div class="acts">
                  <button
                    class="btn btn-sm btn-outline"
                    onclick={() => (health.readingOpen = true)}
                  >
                    <Icon name="plus" size={13} />
                    Add a reading
                  </button>
                  <button
                    class="btn btn-sm btn-outline"
                    disabled={tracked[metric] || tracking}
                    onclick={() => void track()}
                  >
                    {tracked[metric] ? 'On Home' : 'Show on Home'}
                  </button>
                </div>
              </div>
            {/if}

            {#if ABOUT[metric]}<p class="foot">{ABOUT[metric]}</p>{/if}

            <div class="tiles" style:--figures={figures}>
              <StatTile
                units
                aligned
                label="Latest"
                value={latest ? valueText(latest) : '—'}
                note={latestNote}
              />
              {#if stats && !lone}
                {#if isPressure && statsSecond}
                  <StatTile
                    units
                    aligned
                    label="Average"
                    value={pressure(stats.mean, statsSecond.mean)}
                    note="Average of each day’s value"
                  />
                {:else if !isPressure}
                  <StatTile
                    units
                    aligned
                    label="Average"
                    value={health.display(metric, stats.mean)}
                    note="Average of each day’s value"
                  />
                  <StatTile units aligned label="Lowest" value={health.display(metric, stats.lo)} />
                  <StatTile
                    units
                    aligned
                    label="Highest"
                    value={health.display(metric, stats.hi)}
                  />
                {/if}
              {/if}
            </div>

            {#if lone}
              <p class="quiet">{loneWords}</p>
            {:else if isPressure}
              <section
                class="card page-card"
                aria-label="Top number (systolic), {health.rangeLabel}"
              >
                <h2 class="eyebrow">Top number</h2>
                <HealthLine
                  series={line}
                  {unit}
                  color={HEALTH}
                  from={health.from}
                  to={health.to}
                  height={line.length < 3 ? 100 : 160}
                />
                {#if stats}<p class="foot">{plural(stats.readings, 'reading')}</p>{/if}
              </section>
              <section
                class="card page-card"
                aria-label="Bottom number (diastolic), {health.rangeLabel}"
              >
                <h2 class="eyebrow">Bottom number</h2>
                <HealthLine
                  series={lineSecond}
                  {unit}
                  color="var(--fg-subtle)"
                  from={health.from}
                  to={health.to}
                />
              </section>
            {:else}
              <section class="card page-card" aria-label="{name}, {health.rangeLabel}">
                <HealthLine
                  series={line}
                  {band}
                  {unit}
                  color={HEALTH}
                  from={health.from}
                  to={health.to}
                />
                {#if band}
                  <p class="foot">
                    Shaded: your glucose range, {Math.round(band.low * 10) / 10} to {Math.round(
                      band.high * 10,
                    ) / 10}
                    {unit}.
                  </p>
                {:else if stats && line.some((p) => p.min !== p.value || p.max !== p.value)}
                  <p class="foot">The faint band shows each day’s lowest to highest.</p>
                {/if}
              </section>
            {/if}

            {#if hasReadings}
              <div class="removal">
                {#if isPressure}
                  <button
                    class="btn btn-sm btn-ghost-danger"
                    title="Only the readings in the range shown above"
                    onclick={() => removeRange(SYS, 'systolic readings')}
                  >
                    Delete systolic readings…
                  </button>
                  <button
                    class="btn btn-sm btn-ghost-danger"
                    title="Only the readings in the range shown above"
                    onclick={() => removeRange(DIA, 'diastolic readings')}
                  >
                    Delete diastolic readings…
                  </button>
                {:else}
                  <button
                    class="btn btn-sm btn-ghost-danger"
                    title="Only the readings in the range shown above"
                    onclick={() => removeRange(metric, name.toLowerCase())}
                  >
                    Delete {stats?.readings === 1
                      ? 'this reading'
                      : `these ${plural(stats?.readings ?? 0, 'reading')}`}…
                  </button>
                {/if}
              </div>
            {/if}
          </section>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .vitals {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  /* The list beside what it opens: a column that stays its own width, and a
     detail that takes the rest. They wrap, list first, when the pane is
     narrow. */
  .cols {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: var(--sp-5);
  }
  .metrics {
    flex: 0 0 260px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    /* The rows' own inset, taken back, so the names start under the title. */
    margin-left: calc(-1 * (var(--sp-2) + var(--sp-3)));
  }
  .detail {
    flex: 1 1 420px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    /* Its own width decides how the figures are set out. */
    container: vital / inline-size;
  }

  .group {
    padding: var(--sp-4) calc(var(--sp-2) + var(--sp-3)) var(--sp-1);
  }
  .group:first-child {
    padding-top: 0;
  }

  /* One row: its name over its value, and when it was measured at the end.
     The shared `.list-row` insets itself from its column's edges, which is
     what this is. */
  .metric {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    column-gap: var(--sp-3);
    row-gap: 1px;
    padding: var(--sp-2) var(--sp-3);
  }
  .mname {
    grid-column: 1 / -1;
    font-weight: 500;
    color: var(--fg);
    font-size: var(--text-base);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mval {
    --unit-size: 0.85em;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .mark {
    margin-left: var(--sp-1);
    color: var(--fg-subtle);
  }
  .mwhen {
    justify-self: end;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--sp-3);
  }
  .title {
    font-size: var(--text-lg);
    font-weight: 600;
    letter-spacing: var(--track-title);
    line-height: var(--leading-tight);
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }

  /* Tiles share their lines (`StatTile` `aligned`), with sentence-case
     labels, which are narrower than capitals. */
  .tiles {
    --unit-size: 0.6em;
    display: grid;
    grid-template-columns: repeat(var(--figures), minmax(0, 1fr));
    gap: var(--sp-4) var(--sp-5);
  }
  /* Four go two and two before any is left on a line alone. */
  @container vital (max-width: 36rem) {
    .tiles {
      grid-template-columns: repeat(min(var(--figures), 2), minmax(0, 1fr));
    }
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }

  .quiet {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }
  .foot {
    margin: 0;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }

  .removal {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    /* Their words start under the figures, not inside their padding. */
    margin-left: calc(-1 * var(--sp-3));
  }

  /* A phone: the list is a page (see `details`), each measurement a row
     a finger can hit, and the one chosen a page with its way back at the
     head. */
  :global([data-phone]) .cols {
    display: block;
  }
  :global([data-phone]) .metrics {
    width: 100%;
    margin-left: 0;
  }
  :global([data-phone]) .metric {
    min-height: 56px;
  }

  :global([data-phone]) .tiles {
    gap: var(--sp-3) var(--sp-4);
  }
</style>
