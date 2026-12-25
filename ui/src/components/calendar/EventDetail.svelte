<script lang="ts">
  // The right-hand rail below the timer.
  //
  // Two panels sharing one column, because they answer the two questions you
  // have in front of a calendar and you are never asking both at once:
  //
  //   nothing selected   "what should I be putting in the gaps?"
  //   something selected "what is this, and can I move it?"
  //
  // -- and a third face for the moment something is being *written*: a new
  // event on an account calendar, or one of its events being changed. That
  // is `EventEditor`, here because it is the same rail and the same
  // question, "what is this", answered before the answer exists.
  //
  // The unscheduled list is the drag source that makes the todo app and the
  // calendar one program: a task dropped on Tuesday afternoon becomes a
  // planned time block pointing at it, and drops off this list the moment it
  // does, because a plan you have already made is not a thing to nag about.

  import { untrack } from 'svelte'
  import { askByVoice } from '../../lib/ui/action-pane.svelte'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import { asMenuItem, type TopBarAction } from '../../lib/ui/topbar'
  import { SEP, tidyMenu } from '../../lib/ui/menu'
  import { api } from '../../lib/api'
  import { accounts } from '../../lib/accounts/accounts.svelte'
  import { app } from '../../lib/state.svelte'
  import { calendar } from '../../lib/calendar/calendar.svelte'
  import { blockStart, eventStart } from '../../lib/calendar/start'
  import { errorMessage } from '../../lib/errors'
  import {
    dayHeading,
    formatMinutes,
    friendlyDate,
    timeOfDay,
    toLocalTimeValue,
  } from '../../lib/format'
  import { joinHref, joinLink, takeNotesWindow } from '../../lib/meetings/meeting-hosts'
  import { meetings } from '../../lib/meetings/meetings.svelte'
  import { isWebUrl } from '../../lib/feed/feed'
  import { openExternal } from '../../lib/shell/open-external'
  import { minutesBetween, offsetInDay } from '../../lib/time'
  import { currentDay } from '../../lib/today.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import {
    accountLabel,
    blockMenu,
    calendarChoiceItems,
    calendarTaskMenu,
    emailEveryone,
    eventGuests,
    eventMenu,
  } from '../../lib/shell/menus'
  import { canSendByMail } from '../../lib/mail/send-by-mail'
  import { notify } from '../../lib/ui/notify.svelte'
  import { panels } from '../../lib/ui/panels.svelte'
  import { todo } from '../../lib/todo/todo.svelte'
  import { details, phone } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { describeRecurrence } from '../../lib/calendar/recurrence'
  import DetailShell from '../ui/DetailShell.svelte'
  import BlockProposalDetail from './BlockProposalDetail.svelte'
  import ChoiceDialog from '../ui/ChoiceDialog.svelte'
  import EventEditor from './EventEditor.svelte'
  import Icon from '../ui/Icon.svelte'
  import VideoLinks from '../video/VideoLinks.svelte'
  import Prop from '../ui/Prop.svelte'
  import TimeField from '../ui/TimeField.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import MeetingBriefView from '../meetings/MeetingBriefView.svelte'
  import TrackNow from './TrackNow.svelte'
  import { settledBrief } from '../../lib/meetings/meetingbrief'
  import RepeatField from './RepeatField.svelte'
  import type { StartButton } from '../../lib/todo/start'
  import type {
    CalendarEvent,
    CalendarId,
    EventDraft,
    EventScope,
    MeetingBrief,
    Recurrence,
    Task,
    TimeBlock,
  } from '../../lib/types'

  let pendingDelete = $state<TimeBlock | null>(null)
  let startNotesError = $state<string | null>(null)

  /**
   * A deletion that has to ask which part is meant: one block of a series,
   * or one occurrence of a repeating event. Asked in a `ChoiceDialog`.
   */
  interface Choice {
    title: string
    detail: string
    options: { label: string; danger?: boolean; run: () => unknown }[]
  }
  let choice = $state<Choice | null>(null)
  /** Why the last write from the event panel did not go, beside its buttons. */
  let eventError = $state<string | null>(null)
  /** Asking the server whether an event repeats, before asking which of it to delete. */
  let checking = $state(false)

  function answer(option: Choice['options'][number]) {
    choice = null
    void option.run()
  }

  /**
   * Delete a block, asking first only where there is a real question. A
   * block on its own is a fifteen-second thing to make again, and the
   * existing dialog says so; one of a series could mean three things.
   */
  function askDeleteBlock(block: TimeBlock) {
    if (!block.series) {
      pendingDelete = block
      return
    }
    const id = block.id
    choice = {
      title: 'Delete a repeating time block?',
      detail:
        `${describeRecurrence(block.series.rule, block.start, block.tz)}.` +
        (block.subject.type === 'adhoc' ? '' : ' The task or project stays.'),
      options: [
        { label: 'Only this one', run: () => calendar.removeBlock(id) },
        {
          label: 'This and the ones after it',
          run: () => calendar.deleteBlockSeries(id, 'following'),
        },
        {
          label: 'Every one in the series',
          danger: true,
          run: () => calendar.deleteBlockSeries(id, 'all'),
        },
      ],
    }
  }

  /**
   * Delete an account calendar's event.
   *
   * Whether it repeats is asked of its server first -- the stored copy is
   * one occurrence and does not say -- and while that is in flight the
   * event's page says so. If the server will not answer, the question falls back
   * to the one that is always safe: this occurrence alone.
   */
  async function askDeleteEvent(ev: CalendarEvent) {
    eventError = null
    checking = true
    const loaded = await calendar.loadEditable(ev.id)
    checking = false
    const name = calendar.calendarOf(ev.calendarId)?.name ?? 'its calendar'
    const invited = (ev.attendees?.length ?? 0) > 0 || (loaded?.draft.attendees.length ?? 0) > 0
    const consequence =
      loaded && !loaded.own
        ? ` ${loaded.organizer || 'Someone else'} organized this, so it’s only removed from ${name}.`
        : invited
          ? ' Everyone invited is told it’s canceled.'
          : ''
    const run = (scope: EventScope) => async () => {
      eventError = await calendar.deleteEvent(ev.id, scope)
    }
    choice = loaded?.recurring
      ? {
          title: `Delete “${ev.title}”?`,
          detail: `It’s part of a series.${consequence}`,
          options: [
            { label: 'This event', run: run('occurrence') },
            { label: 'All events', danger: true, run: run('series') },
          ],
        }
      : {
          title: `Delete “${ev.title}”?`,
          detail: `It’s removed from ${name}.${consequence}`,
          options: [{ label: 'Delete', danger: true, run: run('occurrence') }],
        }
  }

  /** Offer a block's calendars -- choosing an account's opens it as a draft bound there. */
  function chooseCalendarFor(e: MouseEvent, block: TimeBlock) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const id = block.id
    menu.showAt(
      box.left,
      box.bottom + 4,
      calendarChoiceItems(null, (target) => {
        if (target) void calendar.moveBlockToCalendar(id, target)
      }),
    )
  }

  // An event's link is whatever its calendar said -- a subscribed feed's
  // publisher, or anyone who can write to a shared calendar -- so it goes to
  // the system browser, and only when it is a web address. A plain anchor
  // here would navigate this window itself.
  function openEventLink(e: MouseEvent, url: string) {
    e.preventDefault()
    void openExternal(url)
  }

  /** `Ann Lee <ann@x.com>` as a name to show and an address to hover. */
  function person(raw: string): { name: string; email: string } {
    const angled = /^(.*?)\s*<([^<>]+)>$/.exec(raw.trim())
    if (angled) return { name: angled[1]!.trim() || angled[2]!, email: angled[2]! }
    return { name: raw, email: raw.includes('@') ? raw : '' }
  }

  /** Could a new event go somewhere other than this computer? */
  const anyAccountCalendar = $derived(
    calendar.calendars.some((c) => c.origin.type === 'account' && c.access !== 'readOnly'),
  )

  // `meetings.starting` (not a local flag) is what disables the button
  // below -- see that field's own doc: a press here must also disable
  // `MeetingOfferBanner`'s and `NotesNav`'s own "take notes" controls, and
  // vice versa, so the three surfaces cannot race each other into starting
  // two recordings at once.
  //
  // Offered on any timed event with somebody else invited, from five minutes
  // before it starts (`takeNotesWindow`), not only an online call -- a
  // meeting in a room is as worth a transcript, and the shell's own offers
  // are broadened the same way. If meeting notes are not set up the button
  // says so and opens Settings instead of starting something that would fail.
  async function takeNotes(ev: CalendarEvent, join: string | null = null) {
    startNotesError = null
    if (needsSetup) {
      panels.openSettings('meetings')
      return
    }
    try {
      // The link first, so the call is opening while the recording starts;
      // a build that cannot open one (no browser to hand it to) still takes
      // the notes.
      if (join) void openExternal(joinHref(join))
      await meetings.startCapture({ eventId: ev.id, title: ev.title })
    } catch (e) {
      startNotesError = e instanceof Error ? e.message : String(e)
    }
  }

  // A follow-up to a meeting is the commonest thing to want from it, and it
  // should not mean retyping the title in another app. The title as written,
  // into the inbox with no date (`todo.addFrom`): an invitation's title is
  // somebody else's, and "#2 @ Acme" in it is not a tag and a date.
  async function makeTask(ev: CalendarEvent) {
    const task = await todo.addFrom(ev.title)
    if (task) notify.info(`Added “${task.title}” to Tasks`)
  }

  // Meeting notes' own settings decide whether "Take notes" can work, and
  // the store only holds them once something has asked -- so ask once, here.
  $effect(() => {
    if (meetings.supported) void meetings.load()
  })
  /** Settings are known and say a recording could not start. */
  const needsSetup = $derived(
    meetings.view != null && !(meetings.view.settings.enabled && meetings.view.usable),
  )

  const selected = $derived(calendar.selected)
  const block = $derived(
    calendar.selection?.kind === 'block' ? (selected as TimeBlock | null) : null,
  )
  const event = $derived(
    calendar.selection?.kind === 'event' ? (selected as CalendarEvent | null) : null,
  )

  // The mail accounts say which address is the person's own, so they have to
  // be loaded by the time "Email everyone" or "Copy" is pressed.
  void accounts.load()

  /** Who at the event can be written to: when nobody, neither action is offered. */
  const writeTo = $derived(event ? eventGuests(event) : [])

  // ── The brief ───────────────────────────────────────────────────────
  //
  // For an event with other people on it: what to know walking in -- the
  // agenda, who is coming, what you meant to raise with them. The service
  // makes one a little before the meeting starts and keeps it, so opening the
  // event asks for that (`meetingBrief` never makes one); "Prepare brief"
  // makes it now, or again, which takes the seconds a model takes. Both are
  // in step with the event shown: an answer for the one before it is dropped.

  let brief = $state<MeetingBrief | null>(null)
  let briefBusy = $state(false)
  let briefError = $state<string | null>(null)
  /** Counted up as the event shown changes, so a late answer for the last one is let go. */
  let briefRun = 0

  /** Set for an event with a time and somebody else on it, and names which. */
  const briefKey = $derived(
    event && !event.allDay && event.status !== 'cancelled' && (event.attendees?.length ?? 0) > 0
      ? `${event.calendarId}\n${event.uid}`
      : null,
  )

  $effect(() => {
    const key = briefKey
    const run = ++briefRun
    brief = null
    briefBusy = false
    briefError = null
    const ev = untrack(() => event)
    if (!key || !ev) return
    void api
      .meetingBrief(ev.calendarId, ev.uid)
      .then(settledBrief)
      .then((found) => {
        if (run === briefRun) brief = found
      })
      // Nothing prepared is the ordinary answer, and a failure to ask is not
      // worth a line of its own: the button is still there.
      .catch(() => {})
  })

  async function prepareBrief(ev: CalendarEvent) {
    const run = briefRun
    briefError = null
    briefBusy = true
    try {
      const made = await api.prepareMeetingBrief(ev.id)
      if (run === briefRun) brief = made
    } catch (e) {
      if (run === briefRun) briefError = errorMessage(e)
    } finally {
      if (run === briefRun) briefBusy = false
    }
  }

  function span(start: string, end: string, allDay = false): string {
    if (allDay) return 'All day'
    return `${timeOfDay(new Date(start))} – ${timeOfDay(new Date(end))}`
  }

  function onTaskDragStart(e: DragEvent, task: Task) {
    e.dataTransfer?.setData('text/x-jatayu-task', task.id)
    if (e.dataTransfer) e.dataTransfer.effectAllowed = 'copy'
  }

  /** Move a block by editing its clock time in the panel. `id` is the block
   *  the field was drawn for: a time still being typed when another block is
   *  opened is not that one's. */
  function setClock(id: string, field: 'start' | 'end', value: string) {
    if (!block || block.id !== id) return
    const [h, m] = value.split(':').map(Number)
    if (h === undefined || m === undefined) return
    const minutes = h * 60 + m
    if (field === 'start') {
      calendar.moveBlock(block.id, block.localDate, minutes)
    } else {
      calendar.resizeBlock(block.id, minutes - offsetInDay(block.start, block.localDate))
    }
  }

  function clockValue(ts: string): string {
    return toLocalTimeValue(new Date(ts))
  }

  async function remove() {
    const doomed = pendingDelete
    pendingDelete = null
    if (doomed) await calendar.removeBlock(doomed.id)
  }

  /** A phone's way back from what is open: the grid, as it was. */
  function putAway() {
    calendar.selection = null
    calendar.closeProposal()
  }

  /** The calendar the open event is on, and where an edit of it has got to. */
  const eventCal = $derived(event ? calendar.calendarOf(event.calendarId) : undefined)
  const eventEdit = $derived(event && calendar.editing?.id === event.id ? calendar.editing : null)

  // A phone shows these over the grid with the way back in its top bar. What
  // can be done with them is in the action pane, below. A proposal and the
  // editor have a bar of their own.
  inTopBar(() => {
    if (calendar.selectedProposal || calendar.draft) return null
    const back = { label: 'Calendar', run: putAway }
    if (block) return { back }
    if (event) {
      if (eventEdit?.status === 'ready' && eventEdit.event.own) return null
      return { back, problem: eventError }
    }
    if (!details.isOpen('calendar')) return null
    return {
      title: 'To schedule',
      back: { label: 'Calendar', run: () => details.close('calendar') },
    }
  })

  // ── The action pane ─────────────────────────────────────────────────

  /** What the menus have that the pane already says. */
  const BLOCK_IN_PANE = new Set(['Show details'])
  const EVENT_IN_PANE = new Set([
    'Show details',
    'Edit…',
    'Make a task',
    'Email everyone…',
    'Set this time aside',
    'Track time on this',
  ])

  /** Start, or Go on, as a pane's main button: the whole label is said. */
  const startAction = (start: StartButton): TopBarAction => ({
    id: 'start',
    label: start.label,
    word: start.label,
    icon: 'play',
    run: start.run,
  })

  /** A block of time on this computer: starting what was planned, and
   *  deleting it. */
  const blockSpec = $derived.by<ActionPaneSpec | null>(() => {
    const now = block
    if (!now) return null
    return {
      // A phone's way back is in its top bar.
      back: phone.on ? undefined : { label: 'Close', run: () => (calendar.selection = null) },
      main: now.kind === 'planned' ? startAction(blockStart(now)) : null,
      voice: askByVoice(),
      actions: [
        {
          id: 'delete',
          label: 'Delete',
          icon: 'trash',
          danger: true,
          run: () => askDeleteBlock(now),
        },
      ],
      more: () => blockMenu(now).filter((row) => row.kind || !BLOCK_IN_PANE.has(row.label)),
    }
  })

  /** An event: the call or its notes by name, changing it, and the rest in the
   *  ⋯ by name. */
  const eventSpec = $derived.by<ActionPaneSpec | null>(() => {
    const now = event
    if (!now) return null
    const writable = eventCal?.access === 'writable'
    const join = joinLink(now)
    const notes = meetings.canRecord && !meetings.capture && takeNotesWindow(now)
    const edit: TopBarAction | null = writable
      ? {
          id: 'edit',
          label: 'Edit',
          icon: 'pencil',
          disabled:
            eventEdit?.status === 'loading' ||
            (eventEdit?.status === 'ready' && !eventEdit.event.own) ||
            now.own === false ||
            calendar.moves.has(now.id),
          run: () => calendar.editEvent(now.id),
        }
      : null
    const takeNotesAction: TopBarAction | null = notes
      ? {
          id: 'notes',
          label: needsSetup
            ? 'Set up meeting notes'
            : meetings.starting
              ? 'Starting…'
              : 'Take notes',
          word: needsSetup || meetings.starting ? undefined : 'Take notes',
          icon: 'file',
          disabled: meetings.starting,
          run: () => void takeNotes(now),
        }
      : null
    const joinAction: TopBarAction | null = join
      ? {
          id: 'open',
          label: 'Join the call',
          word: 'Join call',
          icon: 'link',
          run: () => void openExternal(joinHref(join)),
        }
      : null
    // Only an event named exactly as a saved session or workout can be started.
    const start = eventStart(now.title)
    const startMain = start ? startAction(start) : null
    // What the event is opened to do, else changing it.
    const main = joinAction ?? startMain ?? takeNotesAction ?? edit
    const rows: (TopBarAction | false | null)[] = [
      main !== takeNotesAction && takeNotesAction,
      notes &&
        !!join &&
        !needsSetup && {
          id: 'join-notes',
          label: 'Join & take notes',
          icon: 'globe',
          disabled: meetings.starting,
          run: () => void takeNotes(now, join),
        },
      !join &&
        !!now.url &&
        isWebUrl(now.url) && {
          id: 'open',
          label: 'Open the link',
          icon: 'link',
          run: () => void openExternal(now.url),
        },
      writeTo.length > 0 &&
        canSendByMail() && {
          id: 'email',
          label: 'Email everyone…',
          icon: 'mail',
          run: () => void emailEveryone(now),
        },
      !!briefKey && {
        id: 'brief',
        label: brief ? 'Refresh brief' : 'Prepare brief',
        icon: 'sparkle',
        disabled: briefBusy,
        run: () => void prepareBrief(now),
      },
      {
        id: 'schedule',
        label: 'Set this time aside',
        icon: 'clock',
        run: () =>
          calendar.book({
            subject: { type: 'adhoc' },
            day: now.localDate,
            startMinutes: offsetInDay(now.start, now.localDate),
            minutes: minutesBetween(now.start, now.end),
            title: now.title,
          }),
      },
      main !== startMain && startMain,
      !start && {
        id: 'timer',
        label: 'Track time on this',
        icon: 'hourglass',
        run: () => calendar.startTimer({ type: 'adhoc' }, now.title),
      },
      app.canShow('todo') && {
        id: 'task',
        label: 'Make a task',
        icon: 'check',
        run: () => void makeTask(now),
      },
    ]
    return {
      // A phone's way back is in its top bar.
      back: phone.on ? undefined : { label: 'Close', run: () => (calendar.selection = null) },
      // A read-only calendar's event is not the person's to change.
      main,
      voice: askByVoice(),
      actions: [
        main !== edit && edit,
        writable && {
          id: 'delete',
          label: checking ? 'Checking…' : 'Delete',
          icon: 'trash',
          danger: true,
          disabled: checking,
          run: () => void askDeleteEvent(now),
        },
      ],
      more: () =>
        tidyMenu([
          ...rows.filter((a) => !!a).map((a) => asMenuItem(a, app.section)),
          SEP,
          ...eventMenu(now).filter(
            (row) => row.kind || (!EVENT_IN_PANE.has(row.label) && row.label !== start?.label),
          ),
        ]),
    }
  })
</script>

<aside class="rail">
  {#if calendar.selectedProposal}
    <BlockProposalDetail proposal={calendar.selectedProposal} />
  {:else if calendar.draft}
    {@const open = calendar.draft}
    {#key open}
      <EventEditor
        draft={open.draft}
        calendarId={open.calendarId}
        moving={!!open.fromBlock}
        onpatch={(changes: Partial<EventDraft>) => calendar.patchDraft(changes)}
        oncalendar={(id: CalendarId | null) => calendar.setDraftCalendar(id)}
        onsave={() => calendar.saveDraft()}
        oncancel={() => calendar.cancelDraft()}
      />
    {/key}
  {:else if block}
    {@const colour = calendar.colorOfBlock(block)}
    <!-- Straight above the block beside a pointer; a phone has it floating at
         the foot, below. -->
    <DetailShell spec={blockSpec} label="Actions for this time block">
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="panel scroll"
        style="--c: {colour}"
        oncontextmenu={(e) => menu.show(e, blockMenu(block))}
      >
        <input
          class="titlefield"
          class:named={block.subject.type !== 'adhoc'}
          aria-label="Title"
          placeholder={calendar.titleOfBlock(block)}
          value={block.title}
          oninput={(e) => calendar.patch(block.id, { title: e.currentTarget.value })}
        />

        <div class="props">
          <Prop label="Date">
            <span
              >{dayHeading(new Date(block.start))} · {formatMinutes(
                minutesBetween(block.start, block.end),
              )}</span
            >
          </Prop>
          <!-- Fields of their own for each block, so that what is half typed
               in one is never carried to the next. -->
          {#each [block.id] as drawn (drawn)}
            <Prop label="From" for="from-{drawn}">
              <TimeField
                id="from-{drawn}"
                class="field-quiet"
                step={15}
                required
                value={clockValue(block.start)}
                onchange={(v: string) => setClock(drawn, 'start', v)}
              />
            </Prop>
            <Prop label="To" for="to-{drawn}">
              <TimeField
                id="to-{drawn}"
                class="field-quiet"
                step={15}
                required
                value={clockValue(block.end)}
                onchange={(v: string) => setClock(drawn, 'end', v)}
              />
            </Prop>
          {/each}

          <!-- Where it lives. On the Jatayu calendar, until an account calendar is
               picked -- which opens it as a draft bound there, to be saved
               (with guests, if it wants them) or cancelled. -->
          <Prop label="Calendar">
            {#if block.subject.type === 'adhoc' && anyAccountCalendar}
              <button
                class="field-quiet choose"
                title="Move to an account calendar"
                onclick={(e) => chooseCalendarFor(e, block)}
              >
                <span class="pdot" aria-hidden="true"></span>
                <span class="pname">Jatayu</span>
              </button>
            {:else}
              <span>Jatayu</span>
            {/if}
          </Prop>

          {#if block.subject.type === 'task'}
            {@const task = calendar.taskOf(block.subject.id)}
            <Prop label="Task">
              <span
                >{task?.title ?? 'A task'}{#if task?.estimateMinutes}<span class="est">
                    · about {formatMinutes(task.estimateMinutes)}</span
                  >{/if}</span
              >
            </Prop>
          {:else if block.subject.type === 'project'}
            {@const project = calendar.projectOf(block.subject.id)}
            <Prop label="Project">
              <span>{project?.icon ?? ''} {project?.name ?? 'A project'}</span>
            </Prop>
          {/if}

          <Prop label="Repeat" for="repeat-{block.id}" tall>
            <div class="setting">
              {#key block.id}
                <RepeatField
                  id="repeat-{block.id}"
                  value={block.series?.rule ?? null}
                  start={block.start}
                  tz={block.tz}
                  confirm
                  quiet
                  onchange={(rule: Recurrence | null) => calendar.repeatBlock(block.id, rule)}
                />
              {/key}
              {#if block.series}
                <p class="series">
                  <Icon name="refresh" size={12} />
                  <span>{describeRecurrence(block.series.rule, block.start, block.tz)}</span>
                </p>
                <!-- Each block of a series is its own record, so an edit here
                     stays here until it is carried forward on purpose. -->
                <button
                  class="btn btn-outline btn-sm small"
                  title="Change later blocks to match this one"
                  onclick={() => calendar.applyToFollowing(block.id)}
                >
                  Update later blocks
                </button>
              {/if}
            </div>
          </Prop>
        </div>

        <textarea
          class="field notes"
          rows="3"
          placeholder="Notes"
          value={block.notes}
          oninput={(e) => calendar.patch(block.id, { notes: e.currentTarget.value })}
        ></textarea>
        <VideoLinks text={block.notes} />
      </div>
    </DetailShell>
  {:else if event}
    {@const cal = eventCal}
    {@const edit = eventEdit}
    {#if edit?.status === 'ready' && edit.event.own}
      {#key edit.id}
        <EventEditor
          draft={edit.draft}
          calendarId={edit.event.calendarId}
          editing={edit.event}
          onpatch={(changes: Partial<EventDraft>) => calendar.patchEdit(changes)}
          onsave={(scope: EventScope) => calendar.saveEdit(scope)}
          oncancel={() => calendar.cancelEdit()}
        />
      {/key}
    {:else}
      <DetailShell spec={eventSpec} label="Actions for this event">
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="panel scroll"
          style="--c: {cal?.color ?? 'var(--fg-subtle)'}"
          oncontextmenu={(e) => menu.show(e, eventMenu(event))}
        >
          <h2 class="etitle" class:cancelled={event.status === 'cancelled'}>{event.title}</h2>

          <div class="props">
            <Prop label="When" tall>
              <span class="when"
                >{dayHeading(new Date(event.start))}<br />{span(
                  event.start,
                  event.end,
                  event.allDay,
                )}</span
              >
            </Prop>
            <Prop label="Calendar">
              <span
                ><span class="cdot" aria-hidden="true"></span>
                {cal?.name ?? 'Subscribed calendar'}</span
              >
            </Prop>
            {#if event.status !== 'confirmed'}
              <Prop label="Status">
                <span>{event.status === 'cancelled' ? 'Canceled' : 'Tentative'}</span>
              </Prop>
            {/if}
            {#if event.location}
              <Prop label="Location" tall><span class="long">{event.location}</span></Prop>
            {/if}
            {#if event.organizer}
              <Prop label="Organizer" tall><span class="long">{event.organizer}</span></Prop>
            {/if}
            {#if event.attendees?.length}
              <!-- Who is coming, as the calendar gave them: a name where it had
                   one, the address where it did not. The editor has them by
                   address, with their answers, once it is opened. -->
              <Prop label="Guests" tall>
                <ul class="guestlist" aria-label="Guests">
                  {#each event.attendees as raw, i (i)}
                    {@const who = person(raw)}
                    <li title={who.email}>{who.name}</li>
                  {/each}
                </ul>
              </Prop>
            {/if}
            {#if event.url}
              {@const link = event.url}
              <Prop label="Link" tall>
                {#if isWebUrl(link)}<a
                    class="long"
                    href={link}
                    rel="noreferrer"
                    onclick={(e) => openEventLink(e, link)}>{link}</a
                  >{:else}<span class="long">{link}</span>{/if}
              </Prop>
            {/if}
          </div>
          {#if event.description}
            <p class="desc">{event.description}</p>
            <!-- Somebody else's words: YouTube hears of it when Play is pressed. -->
            <VideoLinks text={event.description} ask={event.own === true} />
          {/if}

          {#if checking}
            <!-- Delete is in the ⋯, which is shut by now. -->
            <p class="hint" role="status">Checking whether it repeats…</p>
          {/if}

          {#if edit?.status === 'loading'}
            <p class="readonly">
              <span class="spin"><Icon name="refresh" size={13} /></span>
              Asking {cal?.name ?? 'the calendar'} for the latest…
            </p>
          {:else if edit?.status === 'failed'}
            <p class="error">{edit.error}</p>
          {:else if edit?.status === 'ready' && !edit.event.own}
            <!-- Somebody else's meeting on your calendar: theirs to change, and
               a change made here would only diverge from the one they send. -->
            <p class="readonly">
              <Icon name="lock" size={13} />
              Only {edit.event.organizer || 'the organizer'} can change this event.
            </p>
          {:else if event.own === false && cal?.access === 'writable'}
            <!-- The same, known from the sync without asking the server. -->
            <p class="readonly">
              <Icon name="lock" size={13} />
              Only {event.organizer || 'the organizer'} can change this event.
            </p>
          {/if}

          {#if cal?.access === 'needsSignIn'}
            <p class="readonly">
              <Icon name="lock" size={13} />
              <span>
                Sign in to {accountLabel(cal) ?? 'its account'} again to change events here.
                <button class="textlink" onclick={() => panels.openSettings('accounts')}
                  >Open Accounts</button
                >
              </span>
            </p>
          {:else if cal?.access !== 'writable'}
            <!-- The one honest thing to say about a read-only calendar: this is a
               copy, and editing it here would not reach the people in the room. -->
            <p class="readonly">
              <Icon name="globe" size={13} />
              Read-only. Make changes in {cal?.name ?? 'the calendar this came from'}.
            </p>
          {/if}

          {#if briefKey}
            <hr class="sep" />
            <section class="brief" aria-label="Brief">
              <div class="brief-head">
                <span class="eyebrow">Brief</span>
                {#if briefBusy}<span class="hint" role="status">Preparing…</span>{/if}
              </div>
              {#if brief}
                <MeetingBriefView {brief} onchange={(next: MeetingBrief) => (brief = next)} />
              {:else if !briefBusy}
                <p class="hint">
                  Who’s coming and what to raise with them. Jatayu prepares one before each meeting.
                </p>
              {/if}
              {#if briefError}<p class="notes-error">{briefError}</p>{/if}
            </section>
          {/if}

          {#if eventError && !phone.on}<p class="notes-error">{eventError}</p>{/if}
          {#if startNotesError}<p class="notes-error">{startNotesError}</p>{/if}
        </div>
      </DetailShell>
    {/if}
  {:else}
    <div class="panel scroll">
      <div class="phead desktop-only">
        <span class="eyebrow">To schedule</span>
      </div>
      <!-- The timer: what is running, or the way to start one. -->
      <TrackNow />
      <p class="blurb">
        {phone.on
          ? 'Tap a task to book the next free time.'
          : 'Drag a task onto the calendar to set time aside for it.'}
      </p>

      {#each calendar.unscheduled as task (task.id)}
        {@const project = calendar.projectOf(task.projectId)}
        <!-- A button, not a div with a drag handler. Dragging is the better
             gesture and the rail is built around it, but a feature only a
             mouse can reach is one that half the people using it do not
             have -- so Enter finds the task a time instead. -->
        <button
          class="todo"
          class:overdue={!!task.dueDate && task.dueDate < currentDay()}
          style="--c: {project?.color ?? 'var(--fg-subtle)'}"
          title="Drag onto the calendar, or press Enter to book the next free time"
          draggable={!phone.on}
          ondragstart={(e) => onTaskDragStart(e, task)}
          onclick={() => calendar.scheduleNext(task.id)}
          oncontextmenu={(e) => menu.show(e, calendarTaskMenu(task))}
        >
          {#if !phone.on}<span class="grip"><Icon name="grip" size={14} /></span>{/if}
          <span class="tinfo">
            <span class="tname">{task.title}</span>
            <span class="tmeta">
              {#if project}<span class="pname">{project.name}</span>{/if}
              {#if task.dueDate}
                <!-- Against today, not the day the calendar is showing: a
                     week ahead, Tuesday's task is not late yet. -->
                <span>
                  {#if task.dueDate < currentDay()}
                    <span class="late">Overdue</span> · {friendlyDate(task.dueDate)}
                  {:else}
                    {friendlyDate(task.dueDate)}
                  {/if}
                </span>
              {/if}
              {#if task.estimateMinutes}<span>{formatMinutes(task.estimateMinutes)}</span>{/if}
            </span>
          </span>
        </button>
      {/each}

      {#if calendar.unscheduled.length === 0}
        <p class="blank">Every open task has time booked.</p>
      {/if}
    </div>
  {/if}
</aside>

{#if pendingDelete}
  <ConfirmDialog
    title="Delete this time block?"
    detail="The task or project stays."
    confirmLabel="Delete"
    onconfirm={remove}
    oncancel={() => (pendingDelete = null)}
  />
{/if}

{#if choice}
  <ChoiceDialog
    title={choice.title}
    detail={choice.detail}
    options={choice.options.map((o) => ({ ...o, run: () => answer(o) }))}
    oncancel={() => (choice = null)}
  />
{/if}

<style>
  .rail {
    width: 100%;
    min-width: 0;
    flex: none;
    display: flex;
    flex-direction: column;
    min-height: 0;
    border-left: 1px solid var(--border);
    background: var(--bg-panel);
  }

  /* The foot is kept clear of the floating assistant button, which sits
     over this corner of the window: the actions at the bottom of a panel
     are the ones a person reaches for last, and one hidden under the
     button cannot be reached at all. */
  .panel {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-4) var(--sp-4) var(--fab-clear);
  }

  .phead {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }

  .cdot {
    display: inline-block;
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
  /* The task's or project's name, shown until another is typed: it is the
     title, not a prompt. */
  .titlefield.named::placeholder {
    color: var(--fg);
    font-weight: 600;
  }
  :global([data-phone]) input.titlefield {
    font-size: var(--text-lg);
  }
  :global([data-phone]) input.titlefield:placeholder-shown:not(.named) {
    border-bottom: 1px solid var(--border-strong);
  }

  .etitle {
    font-size: var(--text-lg);
    font-weight: 600;
    letter-spacing: var(--track-title);
  }
  .etitle.cancelled {
    text-decoration: line-through;
    color: var(--fg-subtle);
  }

  /* Plain values that are not one short word: two lines of a date, an address
     longer than the pane. */
  .when,
  .long {
    display: block;
    padding-block: var(--sp-1);
    overflow-wrap: anywhere;
    user-select: text;
  }
  /* Level with the other values, both of its lines. */
  .when,
  .long {
    padding-inline: calc(var(--sp-2) + 1px);
  }
  :global([data-phone]) .when,
  :global([data-phone]) .long {
    padding-inline: 0;
  }
  .est {
    color: var(--fg-subtle);
  }

  .notes {
    line-height: var(--leading-normal);
  }

  .desc {
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-muted);
    white-space: pre-wrap;
    user-select: text;
  }

  .readonly {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    line-height: var(--leading-normal);
  }

  /* ── A block's calendar and repeat ──────────────────────────────────── */

  /* Not `.field`: that is app.css's text input, and a wrapper wearing it
     would be drawn as one. */
  .setting {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
  }
  .choose {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
    text-align: left;
  }
  .pdot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
  }
  .pname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .series {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    line-height: var(--leading-normal);
  }
  .small {
    align-self: flex-start;
  }

  /* ── An event's guests ──────────────────────────────────────────────── */

  .guestlist {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    margin: 0;
    padding: var(--sp-1) calc(var(--sp-2) + 1px);
    list-style: none;
    user-select: text;
  }
  .guestlist li {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global([data-phone]) .guestlist {
    padding-inline: 0;
  }
  .textlink {
    color: var(--accent);
    font-size: inherit;
  }
  .textlink:hover {
    text-decoration: underline;
  }
  .spin {
    display: flex;
    animation: turn 1.1s linear infinite;
  }
  @keyframes turn {
    to {
      rotate: 360deg;
    }
  }

  .notes-error {
    margin: var(--sp-2) 0 0;
    color: var(--danger);
    font-size: var(--text-sm);
  }

  /* ── An event's brief ───────────────────────────────────────────────── */

  .brief {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .brief-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }

  /* ── The unscheduled list ───────────────────────────────────────────── */

  .blurb {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    line-height: var(--leading-normal);
    text-wrap: pretty;
  }

  /* Rows, not cards: the list is secondary to the grid beside it. A row's
     fill reaches a little past the words, which stay on the pane's edge. */
  .todo {
    position: relative;
    width: calc(100% + var(--sp-2) * 2);
    margin-inline: calc(var(--sp-2) * -1);
    text-align: left;
    display: flex;
    align-items: center;
    min-height: 44px;
    padding: var(--sp-1) var(--sp-6) var(--sp-1) var(--sp-2);
    border-radius: var(--radius);
    cursor: grab;
    min-width: 0;
  }
  .todo + .todo {
    margin-top: calc(var(--sp-3) * -1 + 2px);
  }
  .todo:hover {
    background: var(--bg-hover);
  }
  .todo:active {
    cursor: grabbing;
  }

  .grip {
    position: absolute;
    right: var(--sp-2);
    color: var(--fg-faint);
    display: flex;
    opacity: 0;
  }
  .todo:hover .grip,
  .todo:focus-visible .grip {
    opacity: 1;
  }
  .tinfo {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .tname {
    font-size: var(--text-base);
    line-height: 20px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tmeta {
    display: flex;
    white-space: nowrap;
    font-size: var(--text-xs);
    line-height: 16px;
    color: var(--fg-subtle);
  }
  .tmeta > span + span::before {
    content: '·';
    margin: 0 var(--sp-1);
  }
  .tmeta > span {
    flex: none;
  }
  .tmeta .pname {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tmeta .pname::before {
    content: '';
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: 5px;
    border-radius: 50%;
    background: var(--c);
  }
  .tmeta .late {
    color: var(--danger);
  }

  .blank {
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* The rail is a page over the grid, the whole width, and its way back is in
     the top bar: the header is what is left, the calendar's name. */
  :global([data-phone]) .rail {
    width: 100%;
    border-left: none;
  }
  :global([data-phone]) .panel {
    gap: var(--sp-3);
    padding: var(--sp-4) var(--sp-4) var(--fab-clear);
  }
  :global([data-phone]) .phead {
    justify-content: flex-start;
  }

  /* Fields a finger can hit, in type iOS will not zoom into. */
  :global([data-phone]) .titlefield {
    min-height: 44px;
  }
  :global([data-phone]) .notes {
    font-size: var(--text-md);
  }
  :global([data-phone]) .small {
    height: 40px;
  }
  :global([data-phone]) .textlink {
    min-height: 32px;
  }

  /* A task to be given a time is a row, tall enough to tap. */
  :global([data-phone]) .todo {
    min-height: 56px;
    padding-right: var(--sp-2);
    cursor: default;
  }
  /* Seven weekdays need the card's whole width, not the value's half. */
  :global([data-phone] .prop:has(.custom)) {
    grid-template-columns: minmax(0, 1fr);
  }
  :global([data-phone]) .tmeta {
    font-size: var(--text-sm);
  }
</style>
