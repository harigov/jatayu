<script lang="ts">
  // One measure over time, drawn three ways.

  import { overview } from '../../lib/overview/overview.svelte'
  import { tracking } from '../../lib/trackers/tracking.svelte'
  import { isMeasured, isUnknownSource, UNKNOWN_SOURCE_WORDS } from '../../lib/trackers/measures'
  import { addDays, localeWeekStart } from '../../lib/time'
  import { currentDay } from '../../lib/today.svelte'
  import { formatValue } from '../../lib/trackers/tracker'
  import type { Widget } from '../../lib/boards/dashboard'
  import ColumnChart from '../ui/ColumnChart.svelte'
  import HabitHeatmap from '../trackers/HabitHeatmap.svelte'
  import SpeakingCard from '../meetings/SpeakingCard.svelte'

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
</script>

<!-- ── A habit, day by day ───────────────────────────────────────── -->
{#if widget.type === 'habitHeatmap'}
  {#if !subject}
    <p class="dim">Nothing is tracked yet.</p>
  {:else if isUnknownSource(subject)}
    <p class="dim">{subject.name}: {UNKNOWN_SOURCE_WORDS}.</p>
  {:else}
    <HabitHeatmap
      tracker={subject}
      days={overview.habitDays.filter((d) => d.trackerId === subject.id)}
      from={overview.habitFrom}
      to={today}
      {weekStart}
    />
  {/if}
  <!-- ── A number over time ────────────────────────────────────────── -->
{:else if widget.type === 'trackerChart'}
  {#if !subject}
    <p class="dim">Nothing is tracked yet.</p>
  {:else if isUnknownSource(subject)}
    <p class="dim">{subject.name}: {UNKNOWN_SOURCE_WORDS}.</p>
  {:else if isMeasured(subject)}
    <!-- Every meeting and the medians, not a column a day: a measure may be
         below nought, and changes of method have to show. -->
    <SpeakingCard days={widget.days ?? 30} tracker={subject} />
  {:else}
    <ColumnChart points={series} color={subject.color} unit={subject.unit} />
  {/if}
  <!-- ── Speaking ──────────────────────────────────────────────────── -->
{:else if widget.type === 'speaking'}
  <SpeakingCard days={widget.days ?? 30} id={widget.id} />
{/if}

<style>
  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
</style>
