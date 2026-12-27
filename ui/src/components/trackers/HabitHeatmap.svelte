<script lang="ts">
  // Four months of one habit, a square a day.
  //
  // Sequential rather than categorical: the question a cell answers is "how
  // much", so it is one hue from light to dark and never a second colour.
  // The hue is the tracker's own, so the map matches the chip somebody
  // already recognises, and the steps are opacity over the surface rather
  // than a ramp of mixed colours — which keeps it monotonic by construction
  // and correct in both themes without a second palette to validate.
  //
  // A day with no reading is not a light cell, it is an empty one: the
  // difference between "nothing recorded" and "recorded as nothing" is the
  // whole reason a `Check` stores a 0 rather than being absent, and a ramp
  // that started at the surface colour would erase it.

  import { isMeasured } from '../../lib/trackers/measures'
  import { dateFormat } from '../../lib/format'
  import { addDays, startOfDay } from '../../lib/time'
  import { stepDay } from '../../lib/ui/daypick'
  import StatTile from '../ui/StatTile.svelte'
  import { formatValue } from '../../lib/trackers/tracker'
  import type { Tracker, TrackerDay } from '../../lib/types'

  interface Props {
    tracker: Tracker
    days: TrackerDay[]
    from: string
    to: string
    weekStart: number
    /** The run it is on, and the longest there has been: "4 days", "6 days".
     *  Left out for what has none. */
    run?: { now: string; best: string }
  }

  const { tracker, days, from, to, weekStart, run }: Props = $props()

  const byDate = $derived(new Map(days.map((d) => [d.date, d])))

  /** The value a cell is worth, by what the tracker *is*. */
  function worth(day: TrackerDay): number {
    if (tracker.kind === 'check') return day.count
    if (tracker.kind === 'scale') return day.count === 0 ? 0 : day.sum / day.count
    return day.sum
  }

  const ceiling = $derived(Math.max(1, ...days.map(worth)))
  /** A measured value can be below nought (a loudness), so its steps run from
   *  the lowest day shown to the highest rather than from nothing. */
  const measured = $derived(isMeasured(tracker))
  const low = $derived(Math.min(...days.map(worth)))
  const high = $derived(Math.max(...days.map(worth)))

  /** Columns of seven, oldest first, aligned to the week's first day. */
  const columns = $derived.by(() => {
    const start = new Date(`${from}T00:00:00`)
    // Back up to the week's start so every column is a real week and the
    // rows read as weekdays rather than as an arbitrary seven.
    const shift = (start.getDay() - weekStart + 7) % 7
    let at = addDays(from, -shift)
    const out: string[][] = []
    for (let guard = 0; at <= to && guard < 80; guard++) {
      out.push(Array.from({ length: 7 }, (_, i) => addDays(at, i)))
      at = addDays(at, 7)
    }
    return out
  })

  function level(iso: string): number {
    const day = byDate.get(iso)
    if (!day || day.count === 0) return 0
    // Four steps. Fewer than that and a good day looks like a poor one;
    // more and the difference between them stops being visible in a square.
    if (measured) {
      return high > low ? 1 + Math.min(3, Math.floor(((worth(day) - low) / (high - low)) * 4)) : 4
    }
    return Math.min(4, Math.ceil((worth(day) / ceiling) * 4))
  }

  function title(iso: string): string {
    const when = dateFormat({ weekday: 'short', day: 'numeric', month: 'short' }).format(
      startOfDay(iso),
    )
    const day = byDate.get(iso)
    if (!day || day.count === 0) return `${when}: nothing logged`
    return `${when}: ${formatValue(tracker, worth(day))}`
  }

  /** The day written out under the map: the one picked, or the last one. */
  let picked = $state<string | null>(null)
  const shown = $derived(picked ?? to)

  function key(e: KeyboardEvent) {
    const next = stepDay(shown, e.key, from, to)
    if (next === null) return
    e.preventDefault()
    picked = next
    scroller?.querySelector(`[data-day="${picked}"]`)?.scrollIntoView({
      block: 'nearest',
      inline: 'nearest',
    })
  }

  const recorded = $derived(
    days.filter((d) => d.count > 0 && d.date >= from && d.date <= to).length,
  )

  const shortDay = (iso: string) =>
    dateFormat({ day: 'numeric', month: 'short' }).format(startOfDay(iso))

  /**
   * A month's name over the column holding its first day. The opening column
   * is named too, unless a first falls close enough for the names to collide.
   */
  const months = $derived.by(() => {
    const name = (iso: string) => dateFormat({ month: 'short' }).format(startOfDay(iso))
    const firsts = columns.map((week) => week.find((d) => d.endsWith('-01')) ?? null)
    return columns.map((week, i) => {
      const first = firsts[i]
      if (first) return name(first)
      if (i === 0 && !firsts.slice(1, 4).some(Boolean)) return name(week[0]!)
      return ''
    })
  })

  // A card too narrow for the whole window opens on the newest weeks.
  let scroller: HTMLDivElement | undefined = $state()
  $effect(() => {
    void columns.length
    if (scroller) scroller.scrollLeft = scroller.scrollWidth
  })
</script>

<div class="wrap">
  <div class="lead">
    <StatTile
      value={recorded.toLocaleString()}
      unit={recorded === 1 ? 'day' : 'days'}
      note="logged since {shortDay(from)}"
    />
    {#if run}
      <dl>
        <div>
          <dt>In a row</dt>
          <dd>{run.now}</dd>
        </div>
        <div>
          <dt>Longest</dt>
          <dd>{run.best}</dd>
        </div>
      </dl>
    {/if}
  </div>

  <div class="days">
    <div class="scroller" bind:this={scroller}>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div
        class="map"
        role="group"
        tabindex="0"
        aria-label="{tracker.name}: the last few months. {title(
          shown,
        )}. Arrow keys move between days."
        style="--weeks: {columns.length}; --c: {tracker.color}"
        onkeydown={key}
        onpointerleave={(e) => {
          if (e.pointerType === 'mouse') picked = null
        }}
      >
        {#each columns as week, i (week[0])}
          <div class="week">
            <span class="month" aria-hidden="true">{months[i]}</span>
            {#each week as iso (iso)}
              {#if iso >= from && iso <= to}
                <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                <div
                  class="cell"
                  class:on={picked === iso}
                  class:today={iso === to}
                  data-day={iso}
                  data-level={level(iso)}
                  title={title(iso)}
                  onpointerenter={(e) => {
                    if (e.pointerType === 'mouse') picked = iso
                  }}
                  onclick={() => (picked = iso)}
                ></div>
              {:else}
                <div class="cell out" data-level="0"></div>
              {/if}
            {/each}
          </div>
        {/each}
      </div>
    </div>
    <p class="said" aria-live="polite">{title(shown)}</p>
  </div>
</div>

<style>
  /* The figures beside the squares on a wide card, over them on a narrow one. */
  .wrap {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-5) var(--sp-8);
    min-width: 0;
  }

  .lead {
    display: flex;
    flex: 1 1 12rem;
    flex-wrap: wrap;
    gap: var(--sp-4) var(--sp-8);
    --figure-size: var(--text-3xl);
  }
  dl {
    display: flex;
    gap: var(--sp-6);
    align-self: flex-end;
    margin: 0;
  }
  dt {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  dd {
    margin: 2px 0 0;
    color: var(--fg);
    font-size: var(--text-lg);
    font-weight: 600;
    white-space: nowrap;
  }

  .days {
    flex: 0 1 auto;
    min-width: 0;
  }
  .said {
    margin: var(--sp-2) 0 0;
    color: var(--fg);
    font-size: var(--text-sm);
  }

  .scroller {
    overflow-x: auto;
    padding-bottom: 2px;
  }

  /* Squares fill the width up to a size that still reads as days, and past
     the smallest the window scrolls sideways. */
  .map {
    display: grid;
    grid-auto-flow: column;
    grid-template-rows: 16px repeat(7, auto);
    grid-template-columns: repeat(var(--weeks), minmax(10px, 26px));
    gap: 4px;
  }

  .week {
    display: contents;
  }

  .month {
    color: var(--fg-subtle);
    font-size: var(--text-2xs);
    line-height: 16px;
    white-space: nowrap;
  }
  /* The last name reads inwards, rather than past the card's edge. */
  .week:last-child .month {
    justify-self: end;
  }

  .cell {
    width: 100%;
    aspect-ratio: 1;
    border-radius: var(--radius-xs);
    background: var(--chart-track);
  }

  .cell.today {
    box-shadow: inset 0 0 0 1.5px var(--fg-muted);
  }
  .cell.on {
    box-shadow: inset 0 0 0 1px var(--fg);
  }

  /* Nothing recorded keeps the track, so an empty day is visibly empty
     rather than being the palest step of the ramp. */
  .cell[data-level='1'] {
    background: color-mix(in oklab, var(--c) 30%, var(--card));
  }
  .cell[data-level='2'] {
    background: color-mix(in oklab, var(--c) 54%, var(--card));
  }
  .cell[data-level='3'] {
    background: color-mix(in oklab, var(--c) 77%, var(--card));
  }
  .cell[data-level='4'] {
    background: var(--c);
  }

  /* Days the padding week reaches outside the window. Drawn, so the grid
     keeps its shape, and faint, so they are not read as data. */
  .cell.out {
    opacity: 0.35;
  }

  /* A phone: squares a fingertip can land on, scrolled along. */
  :global([data-phone]) .map {
    grid-template-columns: repeat(var(--weeks), 24px);
  }
</style>
