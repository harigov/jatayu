<script lang="ts">
  // Today's events, with the one under way picked out.

  import { plural, timeOfDay } from '../../lib/format'
  import { calendar } from '../../lib/calendar/calendar.svelte'
  import { overview } from '../../lib/overview/overview.svelte'
  import { app } from '../../lib/state.svelte'
  import { currentDay } from '../../lib/today.svelte'
  import { eventPhase } from '../../lib/boards/dashboard'
  import type { Widget } from '../../lib/boards/dashboard'
  import type { CalendarEvent } from '../../lib/types'
  import { rowsInList } from '../../lib/cards/rows'
  import { calendarOf } from '../../lib/cards/calendars'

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
      color: calendarOf(event.calendarId)?.color ?? 'var(--fg-subtle)',
      when: eventWhen(event),
      phase: eventPhase(event, calendar.now),
    })),
  )

  /** Open the Calendar on today, with the event picked out in its rail. */
  async function openEvent(id: string) {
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
          <span class="dot" style="background: {row.color}"></span>
          <span class="when">{row.when}</span>
          <span class="nname">{row.title}</span>
          {#if row.phase === 'now'}<span class="now-pill">Now</span>{/if}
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
    color: var(--fg-faint);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .footnote {
    margin: var(--sp-3) 0 0;
    color: var(--fg-faint);
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
  }

  .plain {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }

  .notelink {
    display: flex;
    align-items: baseline;
    gap: var(--sp-3);
    width: 100%;
    padding: var(--sp-1) var(--sp-2);
    margin: 0 calc(var(--sp-2) * -1);
    border-radius: var(--radius-sm);
    text-align: left;
    color: var(--fg-muted);
    font-size: var(--text-base);
  }
  .notelink:hover {
    background: var(--bg-hover);
  }
  .nname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
  }

  /* ── The home cards ─────────────────────────────────────────────── */

  /* Today's events: the calendar's dot, the time in a column of its own so
     the titles line up, then the title. What is over fades rather than
     going, so the day still reads as a day; what is on now is tinted, the
     one row on the card that says "you should be here". */
  .agenda-row .dot {
    align-self: center;
  }
  .agenda-row .when {
    flex: none;
    min-width: 4.5em;
    color: var(--fg-faint);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .agenda-row.past {
    opacity: 0.55;
  }
  .agenda-row.on {
    background: color-mix(in oklab, var(--accent) 10%, transparent);
  }
  .agenda-row.on .when {
    color: var(--accent);
    font-weight: 600;
  }
  .agenda-row.cancelled .nname {
    text-decoration: line-through;
  }
  .now-pill {
    flex: none;
    align-self: center;
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background: var(--accent);
    color: var(--fg-on-accent);
    font-size: var(--text-xs);
    font-weight: 600;
  }

  /* A phone: what a card lists is a thing to press, and a pointer's target is
     not a fingertip's. */
  :global([data-phone]) .notelink {
    min-height: 40px;
  }
  :global([data-phone]) .notelink:not(.mail-row) {
    align-items: center;
  }
</style>
