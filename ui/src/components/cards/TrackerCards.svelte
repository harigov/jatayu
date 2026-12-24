<script lang="ts">
  // One measure over time, drawn three ways.

  import { overview } from '../../lib/overview/overview.svelte'
  import { tracking } from '../../lib/trackers/tracking.svelte'
  import { isMeasured, isUnknownSource, UNKNOWN_SOURCE_WORDS } from '../../lib/trackers/measures'
  import { addDays, localeWeekStart } from '../../lib/time'
  import { currentDay } from '../../lib/today.svelte'
  import { boundsFor, describeStreak, streakTarget } from '../../lib/trackers/habits'
  import { purpose } from '../../lib/goals/purpose.svelte'
  import { formatValue } from '../../lib/trackers/tracker'
  import { friendlyDate } from '../../lib/format'
  import type { Widget } from '../../lib/boards/dashboard'
  import { shownColor } from '../../lib/ui/shown-color'
  import ColumnChart from '../ui/ColumnChart.svelte'
  import HabitHeatmap from '../trackers/HabitHeatmap.svelte'
  import SpeakingCard from '../meetings/SpeakingCard.svelte'
  import StatTile from '../ui/StatTile.svelte'

  const { widget }: { widget: Widget } = $props()

  // Followed across midnight: an Overview left open overnight counts the
  // week and the streak up to the day it is, not the day it was opened.
  const today = $derived(currentDay())

  const weekStart = localeWeekStart()

  /**
   * The tracker a habit widget is about.
   *
   * Falls through to the first live tracker when nothing has been chosen, so
   * a widget added from the catalogue draws something immediately rather than
   * asking a question before it has said what it is.
   */
  const subject = $derived(
    (widget.subject ? tracking.tracker(widget.subject) : null) ?? tracking.live[0] ?? null,
  )

  /** The chosen tracker's window, a point a day, oldest first. */
  const series = $derived.by(() => {
    if (!subject) return []
    const days = widget.days ?? 30
    const byDate = new Map(
      overview.habitDays.filter((d) => d.trackerId === subject.id).map((d) => [d.date, d]),
    )
    return Array.from({ length: days }, (_, i) => {
      const date = addDays(today, -(days - 1 - i))
      const day = byDate.get(date)
      // The same rule the heatmap uses, and for the same reason: what a day
      // is *worth* depends on what the tracker is. A scale is the day's mean
      // -- three readings of "4" is a 4 kind of day, not a 12 kind of day.
      const value = !day
        ? 0
        : subject.kind === 'check'
          ? day.count
          : subject.kind === 'scale'
            ? day.count === 0
              ? 0
              : day.sum / day.count
            : day.sum
      return { date, value, label: formatValue(subject, value) }
    })
  })

  /**
   * The one figure over the chart: for a check, the days it was done; for the
   * rest, the latest reading, since a total of weights or scores means nothing.
   */
  const lead = $derived.by(() => {
    if (!subject) return null
    const check = subject.kind === 'check'
    const held = new Set(
      overview.habitDays
        .filter((d) => d.trackerId === subject.id && (check ? d.sum > 0 : d.count > 0))
        .map((d) => d.date),
    )
    const rows = series.filter((p) => held.has(p.date))
    const latest = rows[rows.length - 1]
    if (!latest) return null
    if (check) {
      return {
        value: rows.length.toLocaleString(),
        unit: rows.length === 1 ? 'day' : 'days',
        note: `done in the last ${widget.days ?? 30} days`,
      }
    }
    return { value: latest.label, unit: undefined, note: `Latest: ${friendlyDate(latest.date)}` }
  })

  /** The run a habit is on and its longest, for one that has had any. */
  const run = $derived.by(() => {
    if (widget.type !== 'habitHeatmap' || !subject) return undefined
    const { streak, best } = overview.habit(subject.id)
    if (best === 0) return undefined
    const { per } = streakTarget(
      boundsFor(
        purpose.goals.flatMap((g) => g.targets ?? []),
        subject.id,
      ),
    )
    return { now: describeStreak(streak, per), best: describeStreak(best, per) }
  })
</script>

<!-- ── A habit, day by day ───────────────────────────────────────── -->
{#if widget.type === 'habitHeatmap'}
  {#if !subject}
    <p class="dim">No trackers yet. Log something and it shows here.</p>
  {:else if isUnknownSource(subject)}
    <p class="dim">{subject.name}: {UNKNOWN_SOURCE_WORDS}.</p>
  {:else}
    <HabitHeatmap
      tracker={subject}
      days={overview.habitDays.filter((d) => d.trackerId === subject.id)}
      from={overview.habitFrom}
      to={today}
      {weekStart}
      {run}
    />
  {/if}
  <!-- ── A number over time ────────────────────────────────────────── -->
{:else if widget.type === 'trackerChart'}
  {#if !subject}
    <p class="dim">No trackers yet. Log something and it shows here.</p>
  {:else if isUnknownSource(subject)}
    <p class="dim">{subject.name}: {UNKNOWN_SOURCE_WORDS}.</p>
  {:else if isMeasured(subject)}
    <!-- Every meeting and the medians, not a column a day: a measure may be
         below nought, and changes of method have to show. -->
    <div class="speak">
      <SpeakingCard days={widget.days ?? 30} tracker={subject} />
    </div>
  {:else}
    <div class="trend" data-fill>
      {#if lead}
        <StatTile value={lead.value} unit={lead.unit} units note={lead.note} />
      {/if}
      <div class="foot">
        <ColumnChart
          points={series}
          color={shownColor(subject.color)}
          unit={subject.unit}
          height={110}
        />
      </div>
    </div>
  {/if}
  <!-- ── Speaking ──────────────────────────────────────────────────── -->
{:else if widget.type === 'speaking'}
  <div class="speak">
    <SpeakingCard days={widget.days ?? 30} id={widget.id} />
  </div>
{/if}

<style>
  .trend {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    --figure-size: var(--text-3xl);
  }
  /* At the card's foot, and as tall as the card has room for when a longer
     one beside it stretches the row. */
  .foot {
    display: flex;
    flex: 1;
    flex-direction: column;
    justify-content: flex-end;
  }
  .foot > :global(.chart) {
    flex: 1;
    max-height: 300px;
  }
  .foot :global(.plot) {
    flex: 1 0 auto;
  }

  /* The speaking card's choices as quiet pills: on a card of figures, boxed
     selects read as a form. */
  .speak :global(.choices select) {
    height: var(--ctl-sm);
    padding: 0 var(--sp-3);
    border: 0;
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  :global([data-phone]) .speak :global(.choices select) {
    height: 44px;
    font-size: var(--text-md);
  }

  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
</style>
