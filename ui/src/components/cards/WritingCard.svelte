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
<StatTile
  value={plural(writing.entries, 'entry', 'entries')}
  note="{writing.words.toLocaleString()} words in this window"
/>
<ColumnChart points={writing.points} height={64} />
