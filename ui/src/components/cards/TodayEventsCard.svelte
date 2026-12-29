<script lang="ts">
  // Today's events down a rail of their calendars' colours, with the one under
  // way picked out.

  import { formatMinutes, plural, timeOfDay } from '../../lib/format'
  import { calendar } from '../../lib/calendar/calendar.svelte'
  import { overview } from '../../lib/overview/overview.svelte'
  import { app } from '../../lib/state.svelte'
  import { currentDay } from '../../lib/today.svelte'
  import { eventPhase } from '../../lib/boards/dashboard'
  import type { Widget } from '../../lib/boards/dashboard'
  import type { CalendarEvent } from '../../lib/types'
  import { rowsInList } from '../../lib/cards/rows'
  import { calendarOf } from '../../lib/cards/calendars'
  import { shownColor } from '../../lib/ui/shown-color'
  import { handedOver } from '../../lib/shell/handed-over'

  const { widget }: { widget: Widget } = $props()

  // Followed across midnight: an Overview left open overnight counts the
  // week and the streak up to the day it is, not the day it was opened.
  const today = $derived(currentDay())

  /** Rows a list card draws: a few when narrow, a page's worth across. */
  const listRows = $derived(rowsInList(widget.size))

  /**
   * When an event says it is: "All day", its start, or -- for one that began
   * before today and is still going, a night flight or a conference -- when
   * it ends, since its start is yesterday's news.
   */
  function eventWhen(event: CalendarEvent): string {
    if (event.allDay) return 'All day'
    if (event.localDate < today) return `until ${timeOfDay(new Date(event.end))}`
    return timeOfDay(new Date(event.start))
  }

  /** Where it is, or else how long it runs. Empty for a day-long one with no place. */
  function eventDetail(event: CalendarEvent): string {
    const place = event.location.trim()
    if (place || event.allDay) return place
    const minutes = (Date.parse(event.end) - Date.parse(event.start)) / 60000
    return minutes > 0 ? formatMinutes(minutes) : ''
  }

  /** "25m left", for the one under way. Empty where its end is not known. */
  function timeLeft(event: CalendarEvent, now: number): string {
    const minutes = Math.ceil((Date.parse(event.end) - now) / 60000)
    return minutes > 0 ? `${formatMinutes(minutes)} left` : ''
  }

  /**
   * Today's events as rows, each with its calendar's colour and where it
   * stands against the clock. `calendar.now` ticks every half minute while
   * this card is on the page (see `overview.refresh`), so the highlight
   * moves on to the next meeting without anybody reloading.
   */
  const agenda = $derived(
    overview.todayEvents.map((event) => ({
      event,
      // The same tidied title the Calendar draws, when that is switched on.
      title: calendar.tidyTitle(event.title).trim() || 'Untitled event',
      color: shownColor(calendarOf(event.calendarId)?.color ?? 'var(--fg-subtle)'),
      when: eventWhen(event),
      detail: eventDetail(event),
      phase: eventPhase(event, calendar.now),
    })),
  )

  /** Open the Calendar on today, with the event picked out in its rail. */
  async function openEvent(id: string) {
    if (handedOver('calendar', `event:${id}`)) return
    if (!(await app.goTo('calendar'))) return
    calendar.goToday()
    calendar.selection = { kind: 'event', id }
  }
</script>

<!-- ── Today's events ────────────────────────────────────────────── -->
{#if !app.supportsCalendar}
  <p class="dim">The calendar isn’t available on this device.</p>
{:else if agenda.length === 0}
  <p class="dim">
    {overview.loading ? 'Reading the calendar…' : 'Nothing on the calendar today.'}
  </p>
{:else}
  <ul class="plain">
    {#each agenda.slice(0, listRows) as row (row.event.id)}
      <li>
        <button
          class="notelink agenda-row"
          class:past={row.phase === 'past'}
          class:on={row.phase === 'now'}
          class:cancelled={row.event.status === 'cancelled'}
          onclick={() => void openEvent(row.event.id)}
        >
          <span class="when">{row.when}</span>
          <span class="rail" style="background: {row.color}" aria-hidden="true"></span>
          <span class="what">
            <span class="nname">{row.title}</span>
            {#if row.detail}<span class="detail">{row.detail}</span>{/if}
          </span>
          {#if row.phase === 'now'}
            {@const left = timeLeft(row.event, calendar.now)}
            <span class="now">
              <span class="now-word">Now</span>
              {#if left}<span class="detail">{left}</span>{/if}
            </span>
          {/if}
        </button>
      </li>
    {/each}
  </ul>
  {#if agenda.length > listRows}
    <p class="footnote">And {plural(agenda.length - listRows, 'more event')}.</p>
  {/if}
{/if}

<style>
  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .footnote {
    margin: var(--sp-3) 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
  }

  .plain {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* The time in a column of its own, the calendar's colour as a bar the
     height of the row, then what it is. */
  .notelink {
    display: flex;
    align-items: baseline;
    gap: var(--sp-3);
    /* Wider than its column by the padding, so the words stand on the card's
       own margins. */
    width: calc(100% + var(--sp-2) * 2);
    padding: 6px var(--sp-2);
    margin: 0 calc(var(--sp-2) * -1);
    border-radius: var(--radius);
    text-align: left;
    color: var(--fg-muted);
    font-size: var(--text-base);
  }
  .notelink:hover {
    background: var(--bg-hover);
  }
  .when {
    flex: none;
    width: 4.75rem;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .rail {
    flex: none;
    align-self: stretch;
    width: 3px;
    border-radius: var(--radius-pill);
  }
  .what {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .nname,
  .detail {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .nname {
    color: var(--fg);
    font-weight: 500;
  }
  .detail {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }

  /* What is over goes quieter rather than going, so the day still reads as a
     day; what is on now is heavier and says so in words. */
  .agenda-row.past .nname {
    color: var(--fg-subtle);
    font-weight: 400;
  }
  .agenda-row.past .rail {
    opacity: 0.4;
  }
  .agenda-row.on .when {
    color: var(--fg);
    font-weight: 600;
  }
  .agenda-row.on .nname,
  .now-word {
    font-weight: 600;
  }
  .agenda-row.cancelled .nname {
    text-decoration: line-through;
  }
  .now {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: flex-end;
    gap: 1px;
  }
  .now-word {
    color: var(--fg);
    font-size: var(--text-sm);
  }

  /* A phone: what a card lists is a thing to press, and a pointer's target is
     not a fingertip's. */
  :global([data-phone]) .notelink {
    min-height: 40px;
  }
</style>
