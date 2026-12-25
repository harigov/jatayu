<script lang="ts">
  // An event as it is being written: a new one, before it exists anywhere,
  // or an account calendar's event read fresh from its server to be changed.
  //
  // One editor for both, because they are the same form -- a title, a time,
  // a repeat, a place, the people, a description -- and two copies would
  // disagree within a month about which of those an event has. What differs
  // is small and said where it differs: a new event chooses its calendar,
  // an existing one stays on its own; Save on an existing repeating event
  // asks whether it means this one or all of them.
  //
  // The working copy lives in the calendar store, not here (`calendar.draft`
  // and `calendar.editing`), and every change goes back through `onpatch`.
  // That is what lets the grid draw a new event's slot from the same draft
  // the fields show, and lets dragging the slot move the times typed here.
  //
  // Times are edited on this machine's clock, as the grid draws them. An
  // all-day event's days are the days of the zone it is quoted in, which is
  // what "all day" means to the server it is written to.

  import { untrack } from 'svelte'
  import { calendar } from '../../lib/calendar/calendar.svelte'
  import { formatMinutes, toLocalTimeValue } from '../../lib/format'
  import { focusOnMount } from '../../lib/ui/focus'
  import { menu } from '../../lib/ui/menu.svelte'
  import { calendarChoiceItems } from '../../lib/shell/menus'
  import { carryRule, dayIn, midnightIn, sameRecurrence } from '../../lib/calendar/recurrence'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import {
    addDays,
    daysApart,
    instantAt,
    isoDate,
    minutesBetween,
    offsetInDay,
  } from '../../lib/time'
  import { looksLikeEmail } from '../../lib/calendar/guests'
  import GuestsField from './GuestsField.svelte'
  import DateField from '../ui/DateField.svelte'
  import Icon from '../ui/Icon.svelte'
  import VideoLinks from '../video/VideoLinks.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import TimeField from '../ui/TimeField.svelte'
  import RepeatField from './RepeatField.svelte'
  import type {
    Attendee,
    CalendarId,
    EditableEvent,
    EventDraft,
    EventScope,
    Recurrence,
  } from '../../lib/types'

  let {
    draft,
    calendarId,
    editing = null,
    moving = false,
    onpatch,
    oncalendar,
    onsave,
    oncancel,
  }: {
    /** The working copy. Read here; changed only through `onpatch`. */
    draft: EventDraft
    /** Where it is written: an account calendar, or `null` for this computer. */
    calendarId: CalendarId | null
    /** The event as its server had it, when changing one; absent for a new one. */
    editing?: EditableEvent | null
    /** A block of your own on its way to an account calendar. */
    moving?: boolean
    onpatch: (changes: Partial<EventDraft>) => unknown
    /** Offered only for a new event: an existing one stays on its calendar. */
    oncalendar?: (id: CalendarId | null) => unknown
    /** Write it. Answers why not, to be shown here. */
    onsave: (scope: EventScope) => Promise<string | null>
    oncancel: () => unknown
  } = $props()

  const uid = $props.id()

  const isNew = $derived(!editing)
  const local = $derived(calendarId === null)
  const cal = $derived(calendarId ? calendar.calendarOf(calendarId) : null)
  const colour = $derived(calendar.colorOfCalendar(calendarId))

  /** The first day it covers: the zone's own day when all-day, this machine's otherwise. */
  const firstDay = $derived(
    draft.allDay ? dayIn(draft.start, draft.tz) : isoDate(new Date(draft.start)),
  )
  /**
   * The last day an all-day event covers. Its end is the midnight *after*
   * that day, so a moment before the end is on it.
   */
  const lastDay = $derived.by(() => {
    if (!draft.allDay) return firstDay
    const last = dayIn(new Date(Date.parse(draft.end) - 1).toISOString(), draft.tz)
    return last < firstDay ? firstDay : last
  })
  const fromClock = $derived(toLocalTimeValue(new Date(draft.start)))
  const toClock = $derived(toLocalTimeValue(new Date(draft.end)))
  const endsNextDay = $derived(!draft.allDay && isoDate(new Date(draft.end)) > firstDay)

  let saving = $state(false)
  let error = $state<string | null>(null)
  /** Save was pressed on one of a series, and is waiting to hear which part. */
  let askingScope = $state(false)
  /** An address typed into Guests and not yet a chip. */
  let guestText = $state('')

  /**
   * Was the repeat itself changed? Then the change can only mean the whole
   * series -- "this one occurrence now repeats monthly" is not a thing any
   * calendar can hold -- and Save does not ask.
   */
  const ruleChanged = $derived(
    !!editing &&
      !sameRecurrence(editing.draft.recurrence, draft.recurrence, editing.draft.start, draft.tz),
  )

  const hasGuests = $derived(!local && draft.attendees.length > 0)
  const saveLabel = $derived(
    saving
      ? 'Saving…'
      : !hasGuests
        ? 'Save'
        : isNew
          ? 'Save and send invitations'
          : 'Save and tell guests',
  )

  /** `HH:MM` to minutes since midnight, or `null` for a cleared field. */
  function clockMinutes(clock: string): number | null {
    const [h, m] = clock.split(':').map(Number)
    if (h === undefined || m === undefined || !Number.isFinite(h) || !Number.isFinite(m)) {
      return null
    }
    return h * 60 + m
  }

  /**
   * Move it to another day, keeping its time, its length and what its
   * repeat meant. A repeat the server already had is left as it was: this
   * may be one occurrence moving, and Save asks -- `saveEdit` carries the
   * repeat over if the answer is all of them. One that is new, or changed
   * here, is carried now, since it is this draft's own.
   */
  function setDay(day: string) {
    if (!day) return
    const recurrence =
      isNew || ruleChanged ? carryRule(draft.recurrence, firstDay, day) : draft.recurrence
    if (draft.allDay) {
      const span = daysApart(firstDay, lastDay)
      onpatch({
        start: midnightIn(day, draft.tz),
        end: midnightIn(addDays(day, span + 1), draft.tz),
        recurrence,
      })
      return
    }
    const from = offsetInDay(draft.start, firstDay)
    const length = minutesBetween(draft.start, draft.end)
    onpatch({ start: instantAt(day, from), end: instantAt(day, from + length), recurrence })
  }

  function setLastDay(day: string) {
    if (!day) return
    onpatch({ end: midnightIn(addDays(day < firstDay ? firstDay : day, 1), draft.tz) })
  }

  /** A new start keeps the length, the way dragging it on the grid does. */
  function setFrom(clock: string) {
    const minutes = clockMinutes(clock)
    if (minutes === null) return
    const length = minutesBetween(draft.start, draft.end)
    onpatch({ start: instantAt(firstDay, minutes), end: instantAt(firstDay, minutes + length) })
  }

  /**
   * An end earlier than the start is the next morning -- "22:00 to 01:00"
   * is a late night, not a mistake. Equal to it is a mistake, and Save says
   * so.
   */
  function setTo(clock: string) {
    const minutes = clockMinutes(clock)
    if (minutes === null) return
    const from = offsetInDay(draft.start, firstDay)
    onpatch({ end: instantAt(firstDay, minutes < from ? minutes + 24 * 60 : minutes) })
  }

  function setAllDay(on: boolean) {
    if (on) {
      onpatch({
        allDay: true,
        start: midnightIn(firstDay, draft.tz),
        end: midnightIn(addDays(firstDay, 1), draft.tz),
      })
    } else {
      // The first hour of the working day: an all-day event has no time of
      // its own to go back to.
      onpatch({
        allDay: false,
        start: instantAt(firstDay, 9 * 60),
        end: instantAt(firstDay, 10 * 60),
      })
    }
  }

  function chooseCalendar(e: MouseEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    // A block on its way to a calendar is already on this computer: sending
    // it "back" would write a second copy beside the first. Cancel is how
    // it stays where it is.
    menu.showAt(
      box.left,
      box.bottom + 4,
      calendarChoiceItems(calendarId, (id) => oncalendar?.(id), { local: !moving }),
    )
  }

  /** What stops this being saved, in a sentence -- or nothing. */
  function problem(): string | null {
    if (!draft.title.trim()) return 'Give it a title.'
    if (!draft.allDay && Date.parse(draft.end) <= Date.parse(draft.start)) {
      return 'Set an end time after the start.'
    }
    if (!local) {
      if (guestText.trim()) return `Finish adding “${guestText.trim()}” as a guest, or clear it.`
      const bad = draft.attendees.find((g) => !looksLikeEmail(g.email))
      if (bad) return `“${bad.email}” isn’t an email address.`
    }
    const until = draft.recurrence?.until
    if (until && until < firstDay) return 'The repeat can’t end before the first event.'
    return null
  }

  async function save() {
    error = problem()
    if (error) return
    if (editing?.recurring && !ruleChanged) {
      askingScope = true
      return
    }
    await commit(ruleChanged ? 'series' : 'occurrence')
  }

  async function commit(scope: EventScope) {
    askingScope = false
    saving = true
    error = await onsave(scope)
    saving = false
  }

  // A phone's editor is a page with Cancel as its way back and Save in the
  // top bar, which stays put while the form scrolls: Save at the foot would
  // be under the assistant's button. What it is called is read once: the
  // editor is made afresh for each event, and its props are the store's
  // state, gone before the bar has finished reading them when it closes.
  const [heading, goesBackTo] = untrack(() => [
    editing ? 'Edit event' : moving ? 'Move to a calendar' : 'New event',
    editing ? 'the event' : 'Calendar',
  ])
  inTopBar(() => ({
    title: heading,
    // Not while it is being saved: the answer would come to nobody.
    back: { label: goesBackTo, run: () => oncancel(), disabled: saving },
    problem: error,
    actions: [
      {
        id: 'save',
        label: 'Save',
        primary: true,
        busy: saving,
        disabled: saving || askingScope,
        run: () => save(),
      },
    ],
  }))
</script>

<div class="editor" style="--c: {colour}">
  <div class="panel scroll">
    <header class="phead" class:asking={askingScope}>
      <span class="kind" class:desktop-only={isNew}>
        <span class="cdot" aria-hidden="true"></span>
        {#if isNew}
          {moving ? 'Move to a calendar' : 'New event'}
        {:else}
          {cal?.name ?? 'Event'}
        {/if}
      </span>
      <IconButton class="shut" icon="close" label="Close" size="small" onclick={() => oncancel()} />
      {#if askingScope}
        <!-- The second half of pressing Save, up here under the button that was
           pressed, wherever the form is scrolled to. -->
        <div class="pask phone-only">
          <p class="ask">This is part of a series. Save the change to…</p>
          <button class="btn btn-primary" onclick={() => commit('occurrence')}
            >Only this event</button
          >
          <button class="btn btn-outline" onclick={() => commit('series')}
            >All events in the series</button
          >
          <button class="btn" onclick={() => (askingScope = false)}>Back</button>
        </div>
      {/if}
    </header>

    <input
      class="titlefield"
      placeholder="Add a title"
      aria-label="Title"
      value={draft.title}
      use:focusOnMount={isNew && !draft.title}
      oninput={(e) => onpatch({ title: e.currentTarget.value })}
      onkeydown={(e) => {
        if (e.key === 'Enter' && !e.isComposing) {
          e.preventDefault()
          void save()
        }
      }}
    />

    {#if isNew}
      <div class="row">
        <span class="lbl">Calendar</span>
        <button class="field pick choose" title="Where this is saved" onclick={chooseCalendar}>
          <span class="pdot" aria-hidden="true"></span>
          <span class="pname">{cal?.name ?? 'Jatayu'}</span>
          <span class="chev" aria-hidden="true"><Icon name="chevron" size={11} /></span>
        </button>
      </div>
    {/if}

    <div class="times">
      <div class="when-field">
        <label class="lbl" for="{uid}-day">{draft.allDay ? 'From' : 'Date'}</label>
        <DateField id="{uid}-day" required value={firstDay} onchange={setDay} />
      </div>
      {#if draft.allDay}
        <div class="when-field">
          <label class="lbl" for="{uid}-last">To</label>
          <DateField
            id="{uid}-last"
            required
            min={firstDay}
            value={lastDay}
            onchange={setLastDay}
          />
        </div>
      {/if}
    </div>

    {#if !draft.allDay}
      <div class="times">
        <div class="when-field">
          <label class="lbl" for="{uid}-from">From</label>
          <TimeField id="{uid}-from" step={15} required value={fromClock} onchange={setFrom} />
        </div>
        <div class="when-field">
          <label class="lbl" for="{uid}-to">
            To
            {#if endsNextDay}<span class="nextday">next day</span>{/if}
          </label>
          <TimeField id="{uid}-to" step={15} required value={toClock} onchange={setTo} />
        </div>
      </div>
      <p class="length">{formatMinutes(minutesBetween(draft.start, draft.end))}</p>
    {/if}

    <!-- This computer has nowhere to draw an all-day block of its own -- the
       band over the grid holds calendars' days -- so the switch is only
       offered where the answer can be kept. -->
    {#if !local}
      <label class="check">
        <input
          type="checkbox"
          checked={draft.allDay}
          onchange={(e) => setAllDay(e.currentTarget.checked)}
        />
        All day
      </label>
    {/if}

    <div class="row">
      <label class="lbl" for="{uid}-repeat">Repeat</label>
      {#if editing?.customRecurrence}
        <p class="note">
          Change how this repeats in the calendar it came from. You can edit the rest here.
        </p>
      {:else}
        <RepeatField
          id="{uid}-repeat"
          value={draft.recurrence ?? null}
          start={draft.allDay ? firstDay : draft.start}
          tz={draft.tz}
          onchange={(recurrence: Recurrence | null) => onpatch({ recurrence })}
        />
      {/if}
    </div>

    <div class="row">
      <label class="lbl" for="{uid}-where">Location</label>
      <input
        id="{uid}-where"
        class="field pick"
        placeholder="A place, or a link to the call"
        value={draft.location}
        oninput={(e) => onpatch({ location: e.currentTarget.value })}
      />
    </div>

    <div class="row">
      <label class="lbl" for="{uid}-guests">Guests</label>
      {#if local}
        <p class="note">To invite guests, save this to a calendar from one of your accounts.</p>
      {:else}
        <GuestsField
          id="{uid}-guests"
          guests={draft.attendees}
          bind:typed={guestText}
          onchange={(attendees: Attendee[]) => onpatch({ attendees })}
        />
        {#if hasGuests}
          <!-- What Save says on a desktop, where the button can say it. -->
          <p class="note phone-only">
            {isNew ? 'Saving sends the invitations.' : 'Guests are told when you save.'}
          </p>
        {/if}
      {/if}
    </div>

    <div class="row">
      <label class="lbl" for="{uid}-about">Description</label>
      <textarea
        id="{uid}-about"
        class="field notes"
        rows="4"
        placeholder={local ? 'Notes' : 'Anything the people coming should know'}
        value={draft.description}
        oninput={(e) => onpatch({ description: e.currentTarget.value })}
      ></textarea>
      <VideoLinks text={draft.description} />
    </div>
  </div>

  <!-- Pinned under the form, so Save is never below the fold. -->
  <div class="foot">
    {#if error}<p class="error">{error}</p>{/if}

    <div class="actions">
      {#if askingScope}
        <!-- Asked here rather than in a dialog over the window: it is the
             second half of pressing Save, and the fields it is about should
             stay in view while it is answered. -->
        <p class="ask">This is part of a series. Save the change to…</p>
        <button class="btn btn-primary" onclick={() => commit('occurrence')}>Only this event</button
        >
        <button class="btn btn-outline" onclick={() => commit('series')}
          >All events in the series</button
        >
        <button class="btn" onclick={() => (askingScope = false)}>Back</button>
      {:else}
        <button class="btn btn-primary" disabled={saving} onclick={() => save()}>{saveLabel}</button
        >
        <button class="btn" disabled={saving} onclick={() => oncancel()}>Cancel</button>
      {/if}
    </div>
  </div>
</div>

<style>
  /* The rail's own panel and field styles, as `EventDetail` draws them --
     this is that rail's other face, and it should not look like a form
     dropped into it from somewhere else. */
  .editor {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .panel {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-4);
  }
  .foot {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-3) var(--sp-4);
    border-top: 1px solid var(--border);
  }
  .phead {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .kind {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--fg-muted);
  }
  .cdot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--c);
  }
  .titlefield {
    width: 100%;
    border: none;
    background: none;
    padding: 0;
    font-size: var(--text-lg);
    font-weight: 600;
    letter-spacing: var(--track-title);
    user-select: text;
  }
  .titlefield::placeholder {
    color: var(--fg-subtle);
    font-weight: 500;
  }
  .titlefield:focus {
    outline: none;
  }

  .row {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .lbl {
    display: flex;
    align-items: baseline;
    gap: 6px;
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--fg-subtle);
  }
  .nextday {
    font-weight: 500;
    color: var(--fg-subtle);
  }

  .times {
    display: flex;
    gap: var(--sp-2);
  }
  .when-field {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .length {
    margin-top: calc(-1 * var(--sp-2));
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }

  /* A field-shaped button: the calendar, with its colour, opening a menu. */
  .choose {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    text-align: left;
  }
  .choose:hover {
    border-color: var(--border-strong);
  }
  .pdot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--c);
  }
  .pname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chev {
    display: flex;
    rotate: 90deg;
    color: var(--fg-subtle);
  }

  .check {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .note {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    line-height: var(--leading-normal);
  }

  .notes {
    line-height: var(--leading-normal);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .ask {
    flex-basis: 100%;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* A page of its own: Cancel and Save are in the top bar, so the header
     here is the calendar's name and the "which part?" question, which stays
     in sight until it is answered, and the form scrolls below. Fields tall
     enough to hit, in type iOS will not zoom into. */
  :global([data-phone]) .panel {
    padding: var(--sp-4) var(--sp-4) var(--fab-clear);
  }
  :global([data-phone]) .phead {
    flex-wrap: wrap;
    justify-content: flex-start;
  }
  :global([data-phone]) .phead :global(.icon-button.shut) {
    display: none;
  }
  :global([data-phone]) .phead.asking {
    position: sticky;
    /* Sticking is measured from inside the panel's padding. */
    top: calc(-1 * var(--sp-4));
    z-index: 2;
    margin: calc(-1 * var(--sp-4)) calc(-1 * var(--sp-4)) 0;
    padding: var(--sp-3) var(--sp-4) var(--sp-1);
    border-bottom: 1px solid var(--border);
    background: var(--stage);
  }
  .pask {
    flex-basis: 100%;
    margin: 0 0 var(--sp-2);
  }
  .pask {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .pask .btn {
    min-height: 44px;
  }
  :global([data-phone]) .foot {
    display: none;
  }

  /* Larger than the labels under it, past the phone's own rule for inputs,
     with a line under it while it is empty so it reads as a field. */
  :global([data-phone]) input.titlefield {
    min-height: 56px;
    font-size: var(--text-lg);
  }
  :global([data-phone]) input.titlefield:placeholder-shown {
    border-bottom: 1px solid var(--border-strong);
  }
  :global([data-phone] .editor :is(.datefield, .timefield)),
  :global([data-phone]) .pick {
    height: 44px;
    font-size: var(--text-md);
  }
  :global([data-phone]) .length {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .notes {
    font-size: var(--text-md);
  }
  :global([data-phone]) .check {
    min-height: 44px;
    font-size: var(--text-base);
  }
  :global([data-phone]) .check input {
    width: 20px;
    height: 20px;
  }

  /* On its side, a phone has no height to spare for a tall title. */
  @media (max-height: 500px) {
    :global([data-phone]) .titlefield {
      min-height: 44px;
    }
  }
</style>
