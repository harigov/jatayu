<script lang="ts">
  // What an experiment found in a measure with a point for every event: how
  // you spoke in each meeting, before the change and since.
  //
  // Every point is drawn, with the two medians, because two averages would
  // hide what usually decides whether to believe them: how far meetings
  // scatter, and what else was different. The judgement the numbers allow is
  // said in words beneath, and where there are too few to judge, that is said
  // too and the numbers stay.

  import { dateFormat, friendlyDate, plural } from '../../lib/format'
  import { circumstanceWords, formatChange, formatMeasure } from '../../lib/trackers/measures'
  import { measures } from '../../lib/trackers/measures.svelte'
  import type { DateSpan, EventComparison, Point } from '../../lib/types'
  import MeasureChart, { type ChartDot } from '../trackers/MeasureChart.svelte'

  interface Props {
    name: string
    unit: string
    events: EventComparison
    before: DateSpan
    during: DateSpan
  }

  const { name, unit, events, before, during }: Props = $props()

  const midnight = (date: string) => new Date(`${date}T00:00:00`).getTime()
  const DAY_MS = 86_400_000

  const points = $derived([...events.before.points, ...events.during.points])
  const meetings = $derived(points.every((p) => p.measure.startsWith('meetings.')))

  let names = $state.raw(new Map<string, string>())
  $effect(() => {
    const wanted = points
    void measures.seriesNames(wanted).then((found) => {
      names = found
    })
  })

  function words(point: Point): string {
    const when = point.at
      ? `${friendlyDate(point.date)}, ${dateFormat({ hour: 'numeric', minute: '2-digit' }).format(new Date(point.at))}`
      : friendlyDate(point.date)
    const was = Object.entries(point.context ?? {})
      .filter(([key]) => key === 'mic' || key === 'group' || key === 'series')
      .map(([key, is]) => circumstanceWords(key, is, names))
    return [when, formatMeasure(point.value, unit), ...was].join(' · ')
  }

  const dots = $derived<ChartDot[]>(
    points.map((point) => ({
      t: point.at ? Date.parse(point.at) : midnight(point.date) + DAY_MS / 2,
      value: point.value,
      words: words(point),
      open: point.origin ? () => void measures.openOrigin(point.origin) : undefined,
    })),
  )

  /** A median held level across the days it is the median of. */
  function level(span: DateSpan, median: number | null | undefined) {
    if (median == null) return []
    return [
      [
        { t: midnight(span.from), value: median },
        { t: midnight(span.to) + DAY_MS, value: median },
      ],
    ]
  }

  const runs = $derived([
    ...level(before, events.before.median),
    ...level(during, events.during.median),
  ])

  function count(n: number): string {
    return meetings ? plural(n, 'meeting') : plural(n, 'time')
  }

  function side(sample: EventComparison['before']): string {
    const n = sample.points.length
    if (sample.median == null) return n === 0 ? 'none' : count(n)
    return `${formatMeasure(sample.median, unit)} (${count(n)} on ${plural(sample.days, 'day')})`
  }

  const change = $derived.by(() => {
    const by = events.change
    if (by == null) return null
    if (Math.round(by * 10) === 0) return 'No change in the median.'
    return `${by > 0 ? 'Up' : 'Down'} ${formatMeasure(Math.abs(by), unit)}.`
  })
</script>

<div class="events">
  <h4>{name}</h4>
  {#if dots.length > 0}
    <MeasureChart
      {dots}
      {runs}
      from={midnight(before.from)}
      to={midnight(during.to) + DAY_MS}
      {unit}
      dotName={meetings ? 'A meeting' : 'One time'}
      lineName="The median, before and since"
      label="{name}, before the change and since"
    />
  {/if}
  <p class="line">Before: {side(events.before)}</p>
  <p class="line">Since: {side(events.during)}</p>
  {#if change}<p class="line strong">{change}</p>{/if}
  <!-- Against no change at all, every stretch moved as much: nothing said. -->
  {#if events.usual && Math.round((events.change ?? 0) * 10) !== 0}
    <p class="line">
      A change this big came up in {events.usual.asBig} of your last {events.usual.stretches} such stretches.
    </p>
  {/if}
  {#if events.alike.length > 0}
    <p class="line"><b>Like with like:</b></p>
    <ul>
      {#each events.alike as a (a.kind)}
        <li>
          {a.kind.charAt(0).toUpperCase() + a.kind.slice(1)}: {formatMeasure(a.before, unit)} to {formatMeasure(
            a.during,
            unit,
          )}
          ({formatChange(a.change, unit)}; {a.beforeEvents} before, {a.duringEvents} since)
        </li>
      {/each}
    </ul>
  {/if}
  {#if events.elseChanged.length > 0}
    <p class="line"><b>What else changed:</b></p>
    <ul>
      {#each events.elseChanged as sentence (sentence)}<li>{sentence}</li>{/each}
    </ul>
  {/if}
  {#if events.tooFew}
    <p class="line caution" role="status">Cannot say yet: {events.tooFew}.</p>
  {/if}
</div>

<style>
  .events {
    min-width: 0;
    margin-top: var(--sp-3);
  }
  h4 {
    margin: 0 0 var(--sp-1);
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .line {
    margin: var(--sp-1) 0 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
  .strong {
    color: var(--fg);
    font-weight: 600;
  }
  ul {
    margin: 0 0 0 var(--sp-4);
    padding: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .caution {
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius-sm);
    background: color-mix(in oklab, var(--warning) 14%, var(--bg-sunken));
    color: var(--fg);
  }
</style>
