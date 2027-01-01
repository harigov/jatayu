<script lang="ts">
  // A square a day, darker the more: one hue, because the figure only runs
  // one way. One tab stop, walked with the arrow keys; the day being looked
  // at is written out underneath, so shade never says it alone. Today is
  // ringed. On a phone the first press on a day reads it, the next goes to it.

  import { dateFormat, weekdayShort } from '../../lib/format'
  import { phone } from '../../lib/phone/phone.svelte'
  import { heatLevel, heatThresholds, weekColumns, type DayValue } from '../../lib/money/moneyhome'
  import { startOfDay } from '../../lib/time'
  import { currentDay } from '../../lib/today.svelte'
  import { stepDay } from '../../lib/ui/daypick'

  interface Props {
    /** A value a day, oldest first. */
    days: DayValue[]
    weekStart: number
    format: (v: number) => string
    label: string
    onpick?: (day: string) => void
  }

  const { days, weekStart, format, label, onpick }: Props = $props()

  const by = $derived(new Map(days.map((d) => [d.day, d.value])))
  const from = $derived(days[0]?.day ?? '')
  const to = $derived(days[days.length - 1]?.day ?? '')
  const weeks = $derived(days.length ? weekColumns(from, to, weekStart) : [])
  const thresholds = $derived(heatThresholds(days.map((d) => d.value)))

  const months = $derived(
    weeks.map((week, i) => {
      const first = week.find((d) => d.endsWith('-01'))
      // The opening column is named too, unless a new month is about to be.
      const head = i === 0 && !weeks.slice(1, 4).some((w) => w.some((d) => d.endsWith('-01')))
      const at = first ?? (head ? week[0] : undefined)
      return at ? dateFormat({ month: 'short' }).format(startOfDay(at)) : ''
    }),
  )
  const rowNames = $derived((weeks[0] ?? []).map((d, i) => (i % 2 === 1 ? weekdayShort(d) : '')))

  let picked = $state<string | null>(null)
  const shown = $derived(picked ?? to)

  // Opened on the newest weeks when the year is wider than the card.
  let scroller: HTMLDivElement | undefined = $state()
  $effect(() => {
    void weeks.length
    if (scroller) scroller.scrollLeft = scroller.scrollWidth
  })

  function say(day: string): string {
    const when = dateFormat({ weekday: 'short', day: 'numeric', month: 'short' }).format(
      startOfDay(day),
    )
    const value = by.get(day) ?? 0
    if (value === 0) return `${when}: nothing spent`
    return value > 0 ? `${when}: ${format(value)} spent` : `${when}: ${format(-value)} refunded`
  }

  function key(e: KeyboardEvent) {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault()
      onpick?.(shown)
      return
    }
    const next = stepDay(shown, e.key, from, to)
    if (next === null) return
    e.preventDefault()
    picked = next
    scroller?.querySelector(`[data-day="${picked}"]`)?.scrollIntoView({
      block: 'nearest',
      inline: 'nearest',
    })
  }
</script>

{#if days.length === 0}
  <p class="none">Nothing to show yet.</p>
{:else}
  <div class="wrap">
    <div class="scroller" bind:this={scroller}>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div
        class="grid"
        role="group"
        tabindex="0"
        aria-label="{label}. {say(shown)}. Arrow keys move between days."
        style="--weeks: {weeks.length}"
        onkeydown={key}
        onpointerleave={(e) => {
          if (e.pointerType !== 'touch') picked = null
        }}
      >
        <span></span>
        {#each rowNames as name, i (i)}<span class="row" aria-hidden="true">{name}</span>{/each}
        {#each weeks as week, i (week[0])}
          <span class="month" aria-hidden="true">{months[i]}</span>
          {#each week as day (day)}
            {#if day >= from && day <= to}
              <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
              <span
                class="cell"
                class:on={picked === day}
                class:today={day === currentDay()}
                data-day={day}
                data-level={heatLevel(by.get(day) ?? 0, thresholds)}
                title={say(day)}
                onpointerenter={(e) => {
                  if (e.pointerType !== 'touch') picked = day
                }}
                onclick={() => {
                  if (phone.on && picked !== day) {
                    picked = day
                    return
                  }
                  picked = day
                  onpick?.(day)
                }}
              ></span>
            {:else}
              <span></span>
            {/if}
          {/each}
        {/each}
      </div>
    </div>
    <div class="foot">
      <p aria-live="polite">{say(shown)}</p>
      <div class="key" aria-hidden="true">
        <span>Less</span>
        {#each [0, 1, 2, 3, 4] as level (level)}
          <span class="cell swatch" data-level={level}></span>
        {/each}
        <span>More</span>
      </div>
    </div>
  </div>
{/if}

<style>
  .wrap {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .scroller {
    overflow-x: auto;
    padding-bottom: 2px;
  }
  .grid {
    display: grid;
    grid-auto-flow: column;
    grid-template-rows: 16px repeat(7, auto);
    grid-template-columns: max-content repeat(var(--weeks), minmax(10px, 22px));
    gap: 4px;
  }
  .row,
  .month {
    color: var(--fg-subtle);
    font-size: var(--text-2xs);
    font-weight: 500;
  }
  .row {
    align-self: center;
    padding-right: var(--sp-1);
    line-height: 1;
  }
  .month {
    width: 0;
    line-height: 16px;
    white-space: nowrap;
  }
  .cell {
    display: block;
    aspect-ratio: 1;
    border-radius: var(--radius-xs);
    background: var(--chart-track);
    cursor: pointer;
  }
  .cell.today {
    box-shadow: inset 0 0 0 1.5px var(--fg-muted);
  }
  .cell.on {
    box-shadow: inset 0 0 0 1px var(--fg);
  }
  .cell[data-level='1'] {
    background: color-mix(in oklab, var(--app-money) 28%, var(--bg-sunken));
  }
  .cell[data-level='2'] {
    background: color-mix(in oklab, var(--app-money) 50%, var(--bg-sunken));
  }
  .cell[data-level='3'] {
    background: color-mix(in oklab, var(--app-money) 74%, var(--bg-sunken));
  }
  .cell[data-level='4'] {
    background: var(--app-money);
  }
  .foot {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  p {
    margin: 0;
    color: var(--fg);
    font-size: var(--text-sm);
  }
  .key {
    display: flex;
    align-items: center;
    gap: 3px;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .swatch {
    width: 11px;
    cursor: default;
  }
  .key span:first-child {
    margin-right: 3px;
  }
  .key span:last-child {
    margin-left: 3px;
  }
  .none {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  :global([data-phone]) .grid {
    grid-template-columns: max-content repeat(var(--weeks), 24px);
  }
</style>
