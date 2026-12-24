<script lang="ts">
  // Entries and words over the window.

  import { plural } from '../../lib/format'
  import { overview } from '../../lib/overview/overview.svelte'
  import { addDays, localeWeekStart, startOfWeek } from '../../lib/time'
  import { currentDay } from '../../lib/today.svelte'
  import type { Widget } from '../../lib/boards/dashboard'
  import ColumnChart from '../ui/ColumnChart.svelte'
  import StatTile from '../ui/StatTile.svelte'

  const { widget }: { widget: Widget } = $props()

  // Followed across midnight: an Overview left open overnight counts the
  // week and the streak up to the day it is, not the day it was opened.
  const today = $derived(currentDay())

  const weekStart = localeWeekStart()

  /**
   * Entries per week over the window, oldest first.
   *
   * Bucketed by week rather than by day, because writing is a weekly habit
   * for almost everybody who keeps a journal and a daily column chart of it
   * is a comb: two hundred slots, a dozen of them one high.
   */
  const writing = $derived.by(() => {
    const days = widget.days ?? 90
    const buckets = new Map<string, number>()
    for (let at = startOfWeek(addDays(today, -days), weekStart); at <= today;) {
      buckets.set(at, 0)
      at = addDays(at, 7)
    }
    // Counted from the buckets, not from `overview.entries`. The store
    // fetches the *longest* window any writing card asks for, so two cards
    // set to thirty days and a year read the same array -- and the shorter
    // one would have reported the longer one's totals under the words
    // "in this window", contradicting the chart drawn directly beneath it.
    let entries = 0
    let words = 0
    for (const entry of overview.entries) {
      const bucket = startOfWeek(entry.localDate, weekStart)
      if (!buckets.has(bucket)) continue
      buckets.set(bucket, (buckets.get(bucket) ?? 0) + 1)
      entries += 1
      words += entry.wordCount
    }
    return {
      entries,
      words,
      points: [...buckets].map(([date, value]) => ({
        date,
        value,
        label: plural(value, 'entry', 'entries'),
      })),
    }
  })
</script>

<!-- ── What you have written ─────────────────────────────────────── -->
<div class="writing" data-fill>
  <StatTile
    value={writing.entries.toLocaleString()}
    unit={writing.entries === 1 ? 'entry' : 'entries'}
    note="{writing.words.toLocaleString()} words in the last {widget.days ?? 90} days"
  />
  <div class="foot">
    <ColumnChart points={writing.points} height={100} every="week" />
  </div>
</div>

<style>
  .writing {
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
</style>
