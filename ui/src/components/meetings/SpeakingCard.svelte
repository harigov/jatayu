<script lang="ts">
  // How you spoke, meeting by meeting: a dot for each, and the median of each
  // day (or week) as a line, narrowed to a microphone, to one-to-ones or to
  // one recurring meeting.
  //
  // The medians are the core's (`measureSummary`), so the card never adds up
  // or averages a measure itself. The one sum made here is for loudness, which
  // means nothing across microphones: it is drawn for one at a time, as the
  // difference from the usual level on that one.
  //
  // Pitch range is measured but not offered here yet: it is waiting to be
  // checked on real calls, Bluetooth ones among them.
  //
  // The same card draws a tracker that follows a measure, narrowed as the
  // tracker is, without the choices.

  import { api } from '../../lib/api'
  import { dateFormat } from '../../lib/format'
  import {
    bucketFor,
    circumstanceWords,
    conditionsOf,
    formatChange,
    formatMeasure,
    isScore,
    lineRuns,
    LOUDNESS,
    meets,
    microphonesOf,
    UNTRUSTED_SCORE_WORDS,
    usualOf,
    wayOf,
    wayOfPoint,
  } from '../../lib/trackers/measures'
  import { measures } from '../../lib/trackers/measures.svelte'
  import { app, quietly } from '../../lib/state.svelte'
  import { currentDay } from '../../lib/today.svelte'
  import { latest } from '../../lib/store/latest'
  import { addDays, startOfDay } from '../../lib/time'
  import { offeredMeasurePresets } from '../../lib/trackers/tracker-presets'
  import type { MeasureSummary, Only, Point, PointQuery, Tracker } from '../../lib/types'
  import Loading from '../ui/Loading.svelte'
  import MeasureChart, { type ChartDot } from '../trackers/MeasureChart.svelte'

  interface Props {
    /** How many days up to today. */
    days: number
    /** The card on the page, whose chosen measure is remembered. */
    id?: string
    /** Draw this tracker's meetings, rather than a measure chosen here. */
    tracker?: Tracker | null
  }

  const { days, id = '', tracker = null }: Props = $props()

  const stored = () => (id ? localStorage.getItem(`jatayu.speaking.${id}`) : null)

  let picked = $state(stored() ?? 'meetings.pace')
  /** The chosen condition and microphone, as JSON and as a name. */
  let condition = $state('')
  let mic = $state('')

  const records = $derived(app.can('recordMeetings'))
  // What can be shown, not what can be followed: figures recorded on a
  // computer are still read where nothing can record.
  const offered = $derived(offeredMeasurePresets(measures.entries, true))
  const followed = $derived(tracker?.source?.type === 'measure' ? tracker.source : null)
  const key = $derived(
    followed?.measure ??
      (offered.some((p) => p.measure === picked) ? picked : (offered[0]?.measure ?? '')),
  )
  const entry = $derived(measures.entries.find((e) => e.key === key))
  const unit = $derived(entry?.unit ?? '')
  const loud = $derived(key === LOUDNESS)

  const today = $derived(currentDay())
  const from = $derived(addDays(today, -(days - 1)))
  const bucket = $derived(bucketFor(days))

  $effect(() => {
    void measures.refresh()
  })

  /** Every point of the measure in the window, however it is narrowed. */
  let points = $state.raw<Point[] | null>(null)
  let names = $state.raw(new Map<string, string>())
  /** The medians, for the narrowing they were asked with. */
  let summaries = $state.raw<MeasureSummary[]>([])

  const reading = latest()
  const summing = latest()

  const span = $derived<PointQuery>({
    from,
    to: today,
    ...(tracker ? { trackers: [tracker.id] } : { measures: [{ measure: key }] }),
  })

  $effect(() => {
    const query = span
    void measures.revision
    if (!key) return
    const mine = reading.next()
    void api
      .measurePoints(query)
      .then(async (found) => {
        const titles = await measures.seriesNames(found)
        if (!reading.isCurrent(mine)) return
        names = titles
        points = found
      })
      .catch(quietly)
  })

  // Another measure's points are not to be drawn under this one's name while
  // its own are on their way.
  const own = $derived(tracker ? points : (points?.filter((p) => p.measure === key) ?? null))

  const microphones = $derived(microphonesOf(own ?? []))
  const onMic = $derived(microphones.includes(mic) ? mic : (microphones[0] ?? ''))
  const conditions = $derived(
    conditionsOf(own ?? [], names).filter((c) => !(loud && c.only.key === 'mic')),
  )

  /** What the choices on the card narrow to. A tracker's own are in the core. */
  const only = $derived.by((): Only[] => {
    if (tracker) return []
    const chosen = conditions.find((c) => JSON.stringify(c.only) === condition)
    return [
      ...(loud && onMic
        ? [{ key: 'mic', is: { type: 'text' as const, value: onMic } } satisfies Only]
        : []),
      ...(chosen ? [chosen.only] : []),
    ]
  })

  // A string, so that a new reading of the same choices does not ask twice.
  const narrowing = $derived(JSON.stringify(only))

  $effect(() => {
    const query = tracker
      ? span
      : { ...span, measures: [{ measure: key, only: JSON.parse(narrowing) as Only[] }] }
    const by = bucket
    void measures.revision
    if (!key) return
    const mine = summing.next()
    void api
      .measureSummary(query, by)
      .then((found) => {
        if (summing.isCurrent(mine)) summaries = found
      })
      .catch(quietly)
  })

  const shown = $derived(
    (own ?? []).filter((p) => meets(p, only) && (!loud || wayOfPoint(p) !== null)),
  )
  /** Loudness with no microphone named: there is nothing to set it against. */
  const noMic = $derived(loud && (own?.length ?? 0) > 0 && shown.length === 0)

  /** The usual level on each microphone, over what is on screen. */
  const usual = $derived(usualOf(shown))
  const drawn = (value: number, way: string | null | undefined) =>
    loud ? value - (usual.get(way ?? '') ?? 0) : value

  const start = $derived(startOfDay(from).getTime())
  const end = $derived(startOfDay(addDays(today, 1)).getTime())

  const at = (p: Point) => (p.at ? Date.parse(p.at) : startOfDay(p.date).getTime() + 43_200_000)

  function words(p: Point): string {
    const when = dateFormat({
      weekday: 'short',
      day: 'numeric',
      month: 'short',
      ...(p.at ? { hour: 'numeric' as const, minute: '2-digit' as const } : {}),
    }).format(at(p))
    const value = loud
      ? `${formatChange(drawn(p.value, wayOfPoint(p)), unit)} from your usual (${formatMeasure(p.value, unit)})`
      : formatMeasure(p.value, unit)
    const were = Object.entries(p.context ?? {})
      .filter(([k]) => ['mic', 'group', 'series', 'place'].includes(k))
      .map(([k, is]) => circumstanceWords(k, is, names))
    return [when, value, ...were].join(' · ')
  }

  const dots = $derived<ChartDot[]>(
    shown.map((p) => ({
      t: at(p),
      value: drawn(p.value, wayOfPoint(p)),
      words: words(p),
      open: () => void measures.openOrigin(p.origin),
    })),
  )

  const runs = $derived(
    lineRuns(
      summaries.filter((s) => s.measure === key),
      bucket,
    ).map((run) =>
      run.map((s) => {
        // The middle of the span it is the median of, held inside the chart.
        const mid = startOfDay(s.from).getTime() + (bucket === 'day' ? 0.5 : 3.5) * 86_400_000
        return { t: Math.min(end, Math.max(start, mid)), value: drawn(s.value, wayOf(s)) }
      }),
    ),
  )

  function choose(measure: string) {
    picked = measure
    condition = ''
    if (id) localStorage.setItem(`jatayu.speaking.${id}`, measure)
  }
</script>

{#if !measures.loaded && !tracker}
  <Loading />
{:else if !key}
  <p class="dim">
    {records
      ? 'No meeting figures yet. Record a meeting to see them.'
      : 'Recording a meeting needs a computer.'}
  </p>
{:else}
  {#if !tracker}
    <div class="choices">
      <select
        class="field"
        aria-label="What to show"
        value={key}
        onchange={(e) => choose(e.currentTarget.value)}
      >
        {#each offered as p (p.measure)}
          <option value={p.measure}>{p.name}</option>
        {/each}
      </select>
      {#if loud && microphones.length > 0}
        <select
          class="field"
          aria-label="Microphone"
          value={onMic}
          onchange={(e) => (mic = e.currentTarget.value)}
        >
          {#each microphones as name (name)}
            <option value={name}>{name}</option>
          {/each}
        </select>
      {/if}
      {#if conditions.length > 0}
        <select class="field" aria-label="Which meetings" bind:value={condition}>
          <option value="">All meetings</option>
          {#each conditions as c (JSON.stringify(c.only))}
            <option value={JSON.stringify(c.only)}>{c.label}</option>
          {/each}
        </select>
      {/if}
    </div>
  {/if}

  {#if measures.loaded && !entry && isScore(key)}
    <p class="dim">{UNTRUSTED_SCORE_WORDS}.</p>
  {:else if own === null}
    <Loading />
  {:else if own.length === 0 && !records}
    <p class="dim">Recording a meeting needs a computer.</p>
  {:else if own.length === 0}
    <p class="dim">
      A dot appears here for each recorded meeting in which you speak for a minute or more, once its
      notes are written.
    </p>
  {:else if noMic}
    <p class="dim">Can’t compare loudness: these meetings don’t say which microphone was used.</p>
  {:else if shown.length === 0}
    <p class="dim">No meeting on these days matches.</p>
  {:else}
    <MeasureChart
      {dots}
      {runs}
      from={start}
      to={end}
      {unit}
      difference={loud}
      color={tracker?.color ?? 'var(--app-calendar)'}
      lineName="Each {bucket}'s {entry?.stat === 'sum' ? 'total' : 'median'}"
      label="{entry?.name ?? 'Meetings'}{loud ? `, difference from your usual on ${onMic}` : ''}"
    />
  {/if}
{/if}

<style>
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    margin-bottom: var(--sp-2);
  }
  .choices select {
    width: auto;
    min-width: 0;
    max-width: 100%;
    height: var(--ctl);
    font-size: var(--text-sm);
  }
  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  :global([data-phone]) .choices select {
    height: 44px;
    font-size: var(--text-md);
  }
</style>
