<script lang="ts">
  // The calendar app's main pane: a header, a grid, and the rail beside it.
  //
  // The header is the shared list bar: which days (‹ today ›) and how many
  // (day / week / month), the same two every calendar has.

  import { onMount } from 'svelte'
  import { calendar, type View } from '../../lib/calendar/calendar.svelte'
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
    calendar.setRailViewMounted(true)
    void calendar.refreshReadings()
    void calendar.reloadCalendars()
    return () => calendar.setRailViewMounted(false)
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

  /** What the summary line below says, and no longer always one line --
   *  see `.summary`'s own doc for why it wraps now. Each bit's own spaces
   *  are non-breaking, so a wrap (week and month view, with more days
   *  behind the totals, are the ones long enough to need it) only ever
   *  falls at a `·`, never inside "2h 30m" or "10 events". */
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
  // Something opened in a folded rail opens it: the rail is where an event,
  // a draft or a proposal is read and changed, so selecting one while the
  // rail is away brings it back rather than leaving the click with nowhere
  // to show its answer. Reception is deferred while a pointer is held so
  // selecting a block at the start of a drag does not reflow the grid under
  // the pointer, and a drag that moves does not open it at all. Remounting
  // the view (an app switch) starts from the current count, so an already
  // open selection does not unfold a rail somebody folded.
  let lastOpenCount = calendar.openCount
  let wasDesktop = !phone.on
  let pointer: { x: number; y: number; moved: boolean } | null = null
  let revealPending = false
  $effect(() => {
    const desktop = !phone.on
    const count = calendar.openCount
    const shouldReveal =
      desktop && calendar.railFolded && (count !== lastOpenCount || (!wasDesktop && opened))
    lastOpenCount = count
    wasDesktop = desktop
    if (!shouldReveal) return
    if (pointer) {
      revealPending = true
      return
    }
    calendar.setRailFolded(false)
  })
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
      if (dragged || phone.on || !calendar.railFolded) return
      // After the gesture handler has run, so the drop is worked out in the
      // layout it began in and the rail reflows the grid only once it is over.
      setTimeout(() => {
        if (!phone.on && calendar.railFolded) calendar.setRailFolded(false)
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
    // Where this is comes first, as in every app; the steps follow it.
    title: heading,
    detail: calendar.syncNote ?? summary,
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
    // Beside a pointer the list is the rail's own, shown whenever nothing
    // else is open in it.
    actions: [
      !phone.on && {
        id: 'rail',
        label: calendar.railFolded ? 'Show the side panel' : 'Hide the side panel',
        icon: 'sidebarRight',
        on: !calendar.railFolded,
        run: () => calendar.toggleRail(),
      },
      phone.on && {
        id: 'unscheduled',
        label: 'Not scheduled',
        icon: 'clock',
        count: calendar.unscheduled.length,
        run: () => details.open('calendar'),
      },
    ],
  })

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

<main class="cal" class:layered>
  <div class="pane">
    {#if phone.on}
      <!-- Only while one runs: starting one is on the page of what is not
           scheduled, and an idle timer is not worth a strip of the screen. -->
      {#if calendar.timer}<TrackNow />{/if}
    {:else}
      <ListBar spec={{ ...listSpec, detail: undefined }} />

      <!-- The window's totals, under the bar. There used to be a set of
         Both / Plan / Record chips here; a block is an event like any other
         now, and what counts as time spent is decided by the clock -- see
         `Vault::settle_blocks`. -->
      <div class="totals">
        <span class="summary">{summary}</span>
        {#if calendar.syncNote}<span class="note">{calendar.syncNote}</span>{/if}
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
    class:folded={!phone.on && calendar.railFolded}
    inert={!phone.on && calendar.railFolded}
    aria-hidden={!phone.on && calendar.railFolded ? 'true' : undefined}
    bind:this={side}
  >
    <!-- On a phone the timer is under the heading of the page of what is not
         scheduled, where it is started (`EventDetail`). -->
    {#if !phone.on}<TrackNow />{/if}
    <EventDetail />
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
  /* The rail is one column: the timer sits above the panel, and the panel
     scrolls under it rather than pushing it off screen. */
  .side :global(.rail) {
    flex: 1;
    min-height: 0;
    border-top: none;
  }

  .totals {
    display: flex;
    align-items: baseline;
    justify-content: flex-end;
    gap: var(--sp-2);
    padding: 0 var(--sp-4) var(--sp-1);
    flex: none;
  }

  .summary,
  .note {
    font-size: var(--text-xs);
    color: var(--fg-faint);
    font-variant-numeric: tabular-nums;
  }
  .summary {
    /* Was `nowrap` + ellipsis, which in week/month view (more days, so
       longer totals and an event count on top) clipped the count itself --
       Bug: "10 eve…" with no way to read the rest. Wrapping instead, the
       toolbar grows a second line precisely when the summary needs one,
       rather than needing a sizing rule of its own.
       `min-width: 0` is what lets a flex item wrap at all instead of
       holding its one-line width regardless of what it is given. */
    flex: 1;
    min-width: 0;
    text-align: right;
  }
  .note {
    color: var(--fg-subtle);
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
    background: var(--bg-panel);
  }
  :global([data-phone]) .cal.layered .pane {
    visibility: hidden;
  }
</style>
