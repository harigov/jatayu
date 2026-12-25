<script lang="ts">
  // The calendar app's main pane: a header, a grid, and the rail beside it.
  //
  // The header is the shared list bar: which days (‹ today ›) and how many
  // (day / week / month), the same two every calendar has.

  import { onMount, untrack } from 'svelte'
  import { calendar, type View } from '../../lib/calendar/calendar.svelte'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import { dateFormat, dayHeading, formatMinutes, monthYear } from '../../lib/format'
  import { closesOnBack, details, phone } from '../../lib/phone/phone.svelte'
  import { proposals } from '../../lib/assistant/proposals.svelte'
  import { addDays, instantAt, todayIso } from '../../lib/time'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { toTopBar, type ListBarSpec } from '../../lib/ui/list-bar'
  import ListBar from '../ui/ListBar.svelte'
  import CalendarAgenda from './CalendarAgenda.svelte'
  import TimeGrid from './TimeGrid.svelte'
  import MonthGrid from './MonthGrid.svelte'
  import EventDetail from './EventDetail.svelte'
  import PaneResizer from '../ui/PaneResizer.svelte'
  import TrackNow from './TrackNow.svelte'
  import type { IconName } from '../../lib/icons'

  void calendar.start()
  // Readings are written in the journal app, under an entry, so coming back
  // to the calendar is the moment this store can learn about them. `start`
  // only runs once in a session; this runs every time the app is shown.
  onMount(() => {
    void calendar.refreshReadings()
    void calendar.reloadCalendars()
    // Which blocks and events are a saved session by name.
    void sessions.refresh()
  })

  // Every pending block proposal in the window on screen -- the week grid's
  // ghosts and the month grid's chips both come from here -- is seen the
  // moment it is drawn. While this computer is hidden they are not drawn, so
  // they are not marked as seen either.
  $effect(() => {
    if (!calendar.thisComputerVisible) return
    const [from, to] = calendar.range
    const shown = proposals.inRange(from, to, 'block')
    if (shown.length > 0) void proposals.markSeen(shown)
  })

  const VIEWS: { id: View; label: string; icon: IconName }[] = [
    { id: 'day', label: 'Day', icon: 'day' },
    { id: 'week', label: 'Week', icon: 'week' },
    { id: 'month', label: 'Month', icon: 'month' },
  ]

  /** What the header calls the window on screen. */
  const heading = $derived.by(() => {
    const days = calendar.days
    const first = new Date(days[0] + 'T00:00')
    const last = new Date(days[days.length - 1] + 'T00:00')
    if (calendar.view === 'day') {
      // "Wednesday, November 25" is as wide as a small phone's heading, with
      // the arrows beside it: the month short is not.
      return phone.on
        ? dateFormat({ weekday: 'long', month: 'short', day: 'numeric' }).format(first)
        : dayHeading(first)
    }
    if (calendar.view === 'month') {
      return monthYear(new Date(calendar.anchor + 'T00:00'))
    }
    // A week that straddles two months should say so, and one that straddles
    // two years doubly so. `formatRange` decides all of that for itself and
    // in the reader's own language, which the two hand-built halves this
    // replaces did not: asking for a day and a year with no month between
    // them is a combination `Intl` has no pattern for, so a week inside one
    // month came out reading "Sep 6 – 2026 (day: 12)".
    return dateFormat({
      day: 'numeric',
      month: 'short',
      year: 'numeric',
    }).formatRange(first, last)
  })

  /** The window's totals, the title's second line. Each bit's own spaces are
   *  non-breaking, so a wrap only ever falls at a `·`, never inside "2h 30m"
   *  or "10 events". */
  const summary = $derived.by(() => {
    let booked = 0
    for (const iso of calendar.days) booked += calendar.minutesOn(iso)
    const bits: string[] = []
    if (booked > 0) bits.push(`${formatMinutes(booked)} booked`.replace(/ /g, '\u00a0'))
    const meetings = calendar.events.length
    if (meetings > 0) {
      bits.push(`${meetings}\u00a0${meetings === 1 ? 'event' : 'events'}`)
    }
    return bits.join(' · ')
  })

  // ── On a phone ───────────────────────────────────────────────────────
  //
  // The grid has the whole screen, and what the rail holds -- an event
  // opened, one being written, the list of what is not scheduled -- is a
  // page laid over it, with a way back (in the top bar, which that page
  // declares) and Android's back button to the same end. The grid stays
  // where it was underneath, scroll and all.

  /** The range as a phone's top bar has room for it: no year in this one, a short weekday. */
  const shortHeading = $derived.by(() => {
    const days = calendar.days
    const first = new Date(days[0] + 'T00:00')
    const last = new Date(days[days.length - 1] + 'T00:00')
    const year = new Date().getFullYear()
    const other = first.getFullYear() !== year || last.getFullYear() !== year
    if (calendar.view === 'day') {
      return dateFormat({
        weekday: 'short',
        month: 'short',
        day: 'numeric',
        ...(other && { year: 'numeric' }),
      }).format(first)
    }
    if (calendar.view === 'month') {
      const at = new Date(calendar.anchor + 'T00:00')
      return dateFormat({ month: 'long', ...(other && { year: 'numeric' }) }).format(at)
    }
    return dateFormat({
      day: 'numeric',
      month: 'short',
      ...(other && { year: 'numeric' }),
    }).formatRange(first, last)
  })

  /** Something is open in the rail: an event, a block, a proposal, a draft. */
  const opened = $derived(
    calendar.selection !== null || calendar.selectedProposal !== null || calendar.draft !== null,
  )
  /** The list of what is not scheduled, opened from the header. */
  const listing = $derived(details.isOpen('calendar'))
  const layered = $derived(phone.on && (opened || listing))

  /** The desktop rail wrapper, for a drag to set its width on. */
  let side = $state<HTMLElement | null>(null)
  // What is opened on the grid is read and changed in the pane beside it, so
  // the pane comes out for it whether or not the list is out. It waits while a
  // pointer is held, so that selecting a block at the start of a drag does not
  // reflow the grid under the pointer, and a drag that moves does not bring it
  // out at all.
  let unfolded = $state(untrack(() => opened))
  let lastOpenCount = calendar.openCount
  let wasDesktop = !phone.on
  let pointer: { x: number; y: number; moved: boolean } | null = null
  let revealPending = false
  $effect(() => {
    const desktop = !phone.on
    const count = calendar.openCount
    const asked = count !== lastOpenCount || !wasDesktop
    lastOpenCount = count
    wasDesktop = desktop
    if (!desktop || !opened) {
      unfolded = false
      return
    }
    if (!asked) return
    if (pointer) revealPending = true
    else unfolded = true
  })
  const sideShown = $derived(phone.on || !calendar.railFolded || (opened && unfolded))
  /** The height of what stands over the grid, for a pane laid over it. */
  let barHeight = $state(0)
  let paneWidth = $state(0)
  $effect(() => {
    if (typeof window === 'undefined') return
    const down = (e: PointerEvent) => {
      pointer = { x: e.clientX, y: e.clientY, moved: false }
      revealPending = false
    }
    const move = (e: PointerEvent) => {
      if (
        pointer &&
        !pointer.moved &&
        Math.hypot(e.clientX - pointer.x, e.clientY - pointer.y) > 4
      ) {
        pointer = { ...pointer, moved: true }
      }
    }
    const up = () => {
      const dragged = pointer?.moved ?? false
      pointer = null
      if (!revealPending) return
      revealPending = false
      if (dragged || phone.on) return
      // After the gesture handler has run, so the drop is worked out in the
      // layout it began in and the pane reflows the grid only once it is over.
      setTimeout(() => {
        if (!phone.on && opened) unfolded = true
      }, 0)
    }
    const cancel = () => {
      pointer = null
      revealPending = false
    }
    window.addEventListener('pointerdown', down, true)
    window.addEventListener('pointermove', move, true)
    window.addEventListener('pointerup', up, true)
    window.addEventListener('pointercancel', cancel, true)
    return () => {
      window.removeEventListener('pointerdown', down, true)
      window.removeEventListener('pointermove', move, true)
      window.removeEventListener('pointerup', up, true)
      window.removeEventListener('pointercancel', cancel, true)
    }
  })

  // What the header held: where this is, the totals, the views, the steps,
  // new, today, and the list of what is not scheduled. The pages laid over
  // the grid say their own.
  // A month's grid has the neighbours' days at its ends, so today on screen
  // is not yet today's month; and the day picked in one is what its list shows.
  const awayFromToday = $derived(
    calendar.view === 'month'
      ? !calendar.inAnchorMonth(todayIso()) || (calendar.picked ?? todayIso()) !== todayIso()
      : !calendar.days.includes(todayIso()),
  )

  // Where this is, the views, the steps, new, and the list of what is not
  // scheduled, as one spec: the list bar beside a pointer, the top bar on a
  // phone. The pages laid over the grid say their own bar.
  const listSpec = $derived<ListBarSpec>({
    // Where this is comes first, as in every app; the steps follow it. With
    // something open beside the grid, or in a narrow pane, the long form of a
    // day is cut before it has said the date.
    title:
      (!phone.on && opened && sideShown) || (paneWidth > 0 && paneWidth < 880)
        ? shortHeading
        : heading,
    // What the last save or sync said takes the totals' place on a phone; beside
    // a pointer it has a line of its own under the bar, read whole.
    detail: (phone.on && calendar.syncNote) || summary,
    views: VIEWS.map((v) => ({
      id: v.id,
      label: v.label,
      icon: v.icon,
      on: calendar.view === v.id,
      run: () => calendar.setView(v.id),
    })),
    viewsLabel: 'Calendar view',
    step: {
      prev: { label: 'Previous', run: () => calendar.step(-1) },
      next: { label: 'Next', run: () => calendar.step(1) },
      today: { label: 'Today', disabled: !awayFromToday, run: () => calendar.goToday() },
    },
    main: { id: 'new', label: 'New event', icon: 'plus', run: startEvent },
    actions: [
      {
        id: 'unscheduled',
        label: 'To schedule',
        word: 'To schedule',
        icon: 'clock',
        count: calendar.unscheduled.length,
        shortcut: 'calendar:rail',
        on: (!phone.on && !calendar.railFolded && !opened) || undefined,
        disabled: calendar.draft !== null || calendar.editing !== null,
        run: () => (phone.on ? details.open('calendar') : calendar.toggleRail()),
      },
    ],
  })
  /** While the list is closed, what is being timed stands under the title. */
  const timing = $derived(!phone.on && !sideShown && calendar.timer !== null)

  inTopBar(() => (layered ? null : { ...toTopBar(listSpec), title: shortHeading }))

  closesOnBack(
    () => phone.on && opened,
    () => {
      calendar.selection = null
      calendar.closeProposal()
    },
  )
  // An event being changed goes back to the event, not off the page.
  closesOnBack(
    () => phone.on && calendar.editing?.status === 'ready' && calendar.editing.event.own,
    () => calendar.cancelEdit(),
  )

  /**
   * A new event on the day picked in the month, or today if it is on screen,
   * or the day the view is on: at the next whole hour of today -- nine
   * tomorrow when that is past eleven at night -- or at nine on any other
   * day, written to the calendar new events go to. Opened as a draft, so
   * nothing exists until Save and Cancel leaves nothing behind -- a tap on
   * an empty hour is how this would be made on a desktop, and on a phone a
   * tap is too often a scroll.
   */
  function startEvent() {
    const today = todayIso()
    const picked =
      calendar.view === 'month' && calendar.picked && calendar.days.includes(calendar.picked)
        ? calendar.picked
        : null
    let day = picked ?? (calendar.days.includes(today) ? today : calendar.anchor)
    let startMinutes = 9 * 60
    if (day === today) {
      const next = (new Date().getHours() + 1) * 60
      if (next <= 23 * 60) startMinutes = next
      else day = addDays(today, 1)
    }
    const target = calendar.defaultCalendar
    // Nowhere for it to go: `newEvent` says so, once.
    if (!target && !calendar.thisComputerOn) {
      void calendar.newEvent({ day, startMinutes, minutes: 60 })
      return
    }
    calendar.openDraft(target?.id ?? null, {
      title: '',
      description: '',
      location: '',
      start: instantAt(day, startMinutes),
      end: instantAt(day, startMinutes + 60),
      allDay: false,
      tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
      attendees: [],
      recurrence: null,
    })
  }

  // The bare-letter shortcuts this view used to own -- d, w, m, t, the
  // arrows and Delete -- are rows in `lib/shell/shortcuts.svelte.ts` now, gated on
  // the calendar being the app on screen. They were a second
  // `<svelte:window>` keydown handler beside the one in `App.svelte`, with
  // its own idea of what counted as typing and no way for anything to list
  // them; see that file for what having one table buys.
</script>

{#snippet tracking()}<TrackNow place="title" />{/snippet}

<main class="cal" class:layered style="--cal-bar: {barHeight}px">
  <div class="pane" bind:clientWidth={paneWidth}>
    {#if phone.on}
      <!-- Only while one runs: starting one is on the page of what is not
           scheduled, and an idle timer is not worth a strip of the screen. -->
      <TrackNow place="title" />
    {:else}
      <div class="over" bind:clientHeight={barHeight}>
        <ListBar spec={listSpec} under={timing ? tracking : undefined} />
        {#if calendar.syncNote}<p class="note" role="status">{calendar.syncNote}</p>{/if}
      </div>
    {/if}

    {#if calendar.view === 'month'}
      <MonthGrid days={calendar.days} />
    {:else if phone.on && calendar.view === 'week'}
      <!-- A week is seven columns of fifty pixels on a phone: a list of the
           days, each with the whole width, instead. -->
      <CalendarAgenda days={calendar.days} scrollToToday />
    {:else}
      <TimeGrid days={calendar.days} />
    {/if}
  </div>

  <div
    class="side"
    class:over={!phone.on && opened && unfolded}
    class:folded={!sideShown}
    inert={!sideShown}
    aria-hidden={!sideShown ? 'true' : undefined}
    bind:this={side}
  >
    <EventDetail />
    <!-- One line under what is open; the list says it at its head. -->
    {#if !phone.on && opened}<TrackNow place="foot" />{/if}
    {#if !phone.on}
      <PaneResizer
        edge="left"
        cssVar="--calendar-rail-w"
        storageKey="pane-w:calendar-rail"
        defaultWidth={366}
        min={280}
        max={640}
        scope={() => side}
      />
    {/if}
  </div>
</main>

<style>
  .cal {
    /* As tall as the stage by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    flex: 1;
    min-width: 0;
    display: flex;
  }
  .pane {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .side {
    position: relative;
    /* A preferred width the rail can shrink from when the window is narrow:
       `max-width` leaves the grid (and its list bar) 420px when there is room
       for both, and the 240px minimum lets the rail give way rather than
       spill past the edge when there is not. */
    flex: 0 1 var(--calendar-rail-w, var(--list-w));
    width: var(--calendar-rail-w, var(--list-w));
    min-width: min(240px, 100%);
    max-width: max(min(240px, 100%), calc(100% - 420px));
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .side.folded {
    display: none;
  }
  /* The rail is one column: the panel scrolls, and the running timer's line
     stays under it. */
  .side :global(.rail) {
    flex: 1;
    min-height: 0;
    border-top: none;
  }

  .over {
    flex: none;
  }
  /* A narrow window has no room for both: what is opened lies over the grid,
     under the title row, and the grid stays as it was. The list of what is
     not scheduled stays beside it: its tasks are dragged onto days, and a
     day under the pane could not be reached. `over` waits for the pointer as
     `unfolded` does, so the grid does not move under a drag. */
  @media (max-width: 1279px) {
    :global(:root:not([data-phone])) .cal {
      position: relative;
    }
    :global(:root:not([data-phone])) .side.over {
      position: absolute;
      top: var(--cal-bar, var(--header-h));
      right: 0;
      bottom: 0;
      z-index: 6;
      max-width: calc(100% - var(--sp-8));
      background: var(--bg-panel);
      box-shadow: var(--shadow-lg);
    }
  }

  .note {
    flex: none;
    margin: 0;
    padding: 0 var(--sp-4) var(--sp-2);
    font-size: var(--text-xs);
    color: var(--fg-muted);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* The rail is not beside the grid: it is a page over it, while something
     is open in it. The grid is only hidden, not taken away, so it is as it
     was -- scrolled to the same hour -- when the page is put away. */
  :global([data-phone]) .cal {
    position: relative;
  }
  :global([data-phone]) .pane {
    min-width: 0;
  }
  :global([data-phone]) .side {
    display: none;
    width: auto;
    min-width: 0;
    max-width: none;
  }
  :global([data-phone]) .cal.layered .side {
    display: flex;
    position: absolute;
    inset: 0;
    z-index: 3;
    background: var(--stage);
  }
  :global([data-phone]) .cal.layered .pane {
    visibility: hidden;
  }
</style>
