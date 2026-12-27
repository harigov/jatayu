<script lang="ts">
  // Everything about one task, and the time booked against it.
  //
  // The panel edits the object that is already in the list rather than a
  // copy of it, so the row behind updates as you type and there is never a
  // moment where the two disagree about what the task says.

  import { onMount, tick, untrack } from 'svelte'
  import { todo } from '../../lib/todo/todo.svelte'
  import { details, phone } from '../../lib/phone/phone.svelte'
  import { askByVoice } from '../../lib/ui/action-pane.svelte'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import type { TopBarAction } from '../../lib/ui/topbar'
  import { taskMenu } from '../../lib/shell/menus'
  import { hasSteps, taskStart } from '../../lib/todo/start'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import { SEP } from '../../lib/ui/menu'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import PurposeField from '../goals/PurposeField.svelte'
  import TaskRepeat from './TaskRepeat.svelte'
  import TaskSession from './TaskSession.svelte'
  import {
    formatInstantTime,
    formatMinutes,
    friendlyDate,
    toLocalInputValue,
  } from '../../lib/format'
  import DetailShell from '../ui/DetailShell.svelte'
  import Icon from '../ui/Icon.svelte'
  import VideoLinks from '../video/VideoLinks.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import { PRIORITIES, TASK_STATUSES, isOpen } from '../../lib/types'
  import type {
    Assignee,
    FiledInto,
    Priority,
    Purpose,
    QuickTaskDraft,
    Task,
    TaskStatus,
  } from '../../lib/types'
  import { nextReminder, reminderSent } from '../../lib/todo/tasklist'
  import { personSaid } from '../../lib/todo/taskperson'
  import { mergeTags } from '../../lib/ui/tags'
  import { STATUS_LABELS, PRIORITY_LABELS, TIME_SENSITIVE } from '../../lib/todo/labels'
  import { isoDate } from '../../lib/time'
  import { api } from '../../lib/api'
  import { mail } from '../../lib/mail/mail.svelte'
  import { purpose } from '../../lib/goals/purpose.svelte'
  import { ask, quick, slot } from '../../lib/assistant/quick.svelte'
  import Suggestions from '../ui/Suggestions.svelte'
  import Prop from '../ui/Prop.svelte'
  import InfoTip from '../ui/InfoTip.svelte'
  import DateField from '../ui/DateField.svelte'
  import TimeField from '../ui/TimeField.svelte'
  import DateTimeField from '../ui/DateTimeField.svelte'
  import { menu } from '../../lib/ui/menu.svelte'

  const task = $derived(todo.detail)
  const project = $derived(todo.projectOf(task?.projectId))

  /** A session lives under its goal, not in the inbox or a project, so that
   *  is what the heading names. */
  const where = $derived.by(() => {
    if (task?.session) return purpose.goal(task.session.goalId)?.title ?? 'A session'
    return project ? project.name : 'Inbox'
  })
  const time = $derived(todo.detailMinutes)
  const assistants = $derived(task?.assignee === 'assistant')
  /** Set, and already gone out: the field says so rather than looking pending. */
  const sent = $derived(!!task && reminderSent(task))
  /** The assistant has started on it before, and nothing is waiting to start it again. */
  const ran = $derived(!!task?.remindedAt && !nextReminder(task))

  // A phone shows the task over its list, with the way back in its top bar.
  inTopBar(() =>
    task
      ? {
          title: where,
          mark: project?.icon,
          back: { label: 'Tasks', run: () => details.close('todo') },
        }
      : null,
  )

  let confirming = $state(false)
  /** Asked whether to unlock a time-sensitive task's date. */
  let unlocking = $state(false)
  /** The person said yes: its date can be edited until another task is opened. */
  let unlocked = $state(false)
  let answering = $state(false)
  let booking = $state(false)
  let bookStart = $state('')
  let bookMinutes = $state(30)
  let tagDraft = $state('')
  let raiseDraft = $state('')

  // The facts most tasks never have wait behind one "Add…" menu that names
  // them. One that is set is always shown, so nothing is ever hidden, and one
  // that was shown stays until another task is opened: a row that left as its
  // value was cleared would take the field from under the hand.
  const EXTRAS = [
    'estimate',
    'assignee',
    'remind',
    'start',
    'repeat',
    'purpose',
    'tags',
    'raise',
    'starts',
  ] as const
  type Extra = (typeof EXTRAS)[number]

  function isSet(field: Extra): boolean {
    const t = task
    if (!t) return false
    switch (field) {
      case 'estimate':
        return t.estimateMinutes != null
      case 'assignee':
        return t.assignee === 'assistant'
      case 'remind':
        return !!t.remindAt || t.assignee === 'assistant'
      case 'start':
        return !!t.startDate
      case 'repeat':
        return !!t.repeat
      case 'purpose':
        return !!t.purpose
      case 'tags':
        return t.tags.length > 0
      case 'raise':
        return (t.raiseWith?.length ?? 0) > 0
      case 'starts':
        return !!t.starts
    }
  }

  const openId = $derived(task?.id)
  let added = $state<Extra[]>([])
  $effect(() => {
    void openId
    added = []
  })
  $effect(() => {
    const set = EXTRAS.filter(isSet)
    untrack(() => {
      const fresh = set.filter((f) => !added.includes(f))
      if (fresh.length > 0) added = [...added, ...fresh]
    })
  })

  // What a task can be set to start: the saved sessions and saved workouts.
  onMount(() => void sessions.refresh())
  const choices = $derived(
    (sessions.overview?.saved ?? []).flatMap((row) =>
      row.from.type === 'saved' || row.from.type === 'workout'
        ? [{ key: `${row.from.type}:${row.from.id}`, name: row.name, starts: row.from }]
        : [],
    ),
  )
  const startsKey = $derived(task?.starts ? `${task.starts.type}:${task.starts.id}` : '')

  /** A session comes round by its plan, not by a rule of its own, and what its
   *  items say is what starting it goes through. */
  const applies = (field: Extra) => !(task?.session && (field === 'repeat' || field === 'starts'))

  const shows = (field: Extra) => applies(field) && (added.includes(field) || isSet(field))

  const extraName = (field: Extra): string =>
    ({
      estimate: 'Estimate',
      assignee: 'Done by',
      remind: assistants ? 'Do at' : 'Reminder',
      start: 'Start date',
      repeat: 'Repeat',
      purpose: 'Goal or area',
      tags: 'Tags',
      raise: 'Raise with',
      starts: 'Starts',
    })[field]

  const missing = $derived(
    EXTRAS.filter((f) => applies(f) && !shows(f) && !(f === 'starts' && choices.length === 0)),
  )

  /** Show a fact's row and put the keyboard in it. */
  async function addField(field: Extra) {
    added = [...added, field]
    await tick()
    requestAnimationFrame(() =>
      document
        .querySelector<HTMLElement>(`[data-field="${field}"] :is(input, select, button)`)
        ?.focus(),
    )
  }

  function addMenu(e: MouseEvent) {
    menu.show(
      e,
      missing.map((f) => ({ label: extraName(f), run: () => void addField(f) })),
    )
  }

  // ── a deadline nobody can move ───────────────────────────────────────
  //
  // The date of a time-sensitive task is read-only until the person has been
  // asked and said yes, and then it stays editable for as long as this task
  // is open. A prompt on every edit would fire on the first digit typed into
  // a date field. Clearing the date takes the mark with it, because the
  // service refuses one without the other.

  const locked = $derived(!!task?.timeSensitive && !unlocked)
  $effect(() => {
    void task?.id
    unlocked = false
    unlocking = false
  })

  function editDue(which: 'date' | 'time', value: string) {
    const target = task
    if (!target || locked) return
    const dueDate = which === 'date' ? value || null : (target.dueDate ?? null)
    const dueTime =
      which === 'date' ? (value ? (target.dueTime ?? null) : null) : value ? `${value}:00` : null
    const changes: Partial<Task> = { dueDate, dueTime }
    if (!target.timeSensitive) {
      todo.patch(target.id, changes)
      return
    }
    todo.patch(target.id, dueDate === null ? { ...changes, timeSensitive: false } : changes, {
      confirmed: true,
    })
  }

  // ── where it came from, and what filing did ──────────────────────────

  const source = $derived(task?.source?.type === 'mail' ? task.source : null)

  /** Who wrote it, said quietly -- only when it was not the owner. */
  const originHint = $derived.by(() => {
    if (!task) return ''
    const goal = task.session ? purpose.goal(task.session.goalId)?.title : null
    switch (task.origin) {
      case 'plan':
        return goal ? `From the plan for ${goal}` : 'From a plan'
      case 'assistant':
        return 'Added by Jatayu'
      case 'repeat':
        return 'Created by a repeating task'
      default:
        return ''
    }
  })

  // What the owner set by hand, which the assistant then leaves alone.
  const pinnedTime = $derived(!!task?.pins?.time)
  const pinnedContent = $derived(!!task?.pins?.content && !!task?.session)

  async function openEmail() {
    if (source) await mail.openFromElsewhere(source.threadId)
  }

  // The areas and goals are named from the purpose store, which may not have
  // been read yet if the goals pane was never opened.
  $effect(() => {
    if (task?.filed) void purpose.load()
  })

  function nameOf(into: FiledInto): string | null {
    switch (into.kind) {
      case 'project':
      case 'newProject':
        return todo.projectOf(into.id)?.name ?? null
      case 'goal':
        return purpose.goal(into.id)?.title ?? null
      case 'area':
        return purpose.area(into.id)?.name ?? null
    }
  }

  /** Is the task still where filing put it? Moved by hand, the line would be a lie. */
  function stillThere(t: Task, into: FiledInto): boolean {
    switch (into.kind) {
      case 'project':
      case 'newProject':
        return t.projectId === into.id
      case 'goal':
        return t.purpose?.type === 'goal' && t.purpose.id === into.id
      case 'area':
        return t.purpose?.type === 'area' && t.purpose.id === into.id
    }
  }

  const filedInto = $derived.by(() => {
    const outcome = task?.filed?.outcome
    if (!task || outcome?.type !== 'filed' || !stillThere(task, outcome.into)) return null
    return { name: nameOf(outcome.into) }
  })

  const filingAsk = $derived.by(() => {
    const outcome = task?.filed?.outcome
    if (outcome?.type !== 'ask') return null
    const made = outcome.new
    switch (made.kind) {
      case 'goal': {
        const area = purpose.area(made.areaId)?.name
        return {
          text: `Create a goal “${made.title}”${area ? ` in ${area}` : ''} for this?`,
          button: 'Create goal',
        }
      }
      case 'goalInNewArea':
        return {
          text: `Create the goal “${made.title}” and the area “${made.areaName}” for this?`,
          button: 'Create goal',
        }
      case 'area':
        return {
          text: `Create an area “${made.name}” for this?`,
          button: 'Create area',
        }
    }
  })

  async function answer(accept: boolean) {
    const target = task
    if (!target || answering) return
    answering = true
    try {
      await todo.answerFiling(target.id, accept)
    } finally {
      answering = false
    }
  }

  // ── breaking it down, and sizing it ──────────────────────────────────
  //
  // Both on demand, from the panel, and both proposals. The estimate is the
  // interesting one: the model is handed what *this person's* similar tasks
  // were actually estimated at, so the answer is grounded in how they size
  // work rather than in the model's own sense of how long things take.

  let stepChips = $state<{ key: string; label: string }[]>([])
  let steps = $state<QuickTaskDraft[]>([])
  let breaking = $state(false)
  let estimate = $state<number | null>(null)
  const stepSlot = slot<QuickTaskDraft[]>()

  async function breakDown() {
    const target = task
    if (!target) return
    breaking = true
    await todo.flush()
    await stepSlot.run(
      'todo.subtasks',
      () => api.quickSubtasks(target.id),
      (found) => {
        breaking = false
        steps = found ?? []
        stepChips = steps.map((t, i) => ({ key: String(i), label: t.title }))
      },
    )
    breaking = false
  }

  async function acceptStep(key: string) {
    const draft = steps[Number(key)]
    const target = task
    if (!draft || !target) return
    // A subtask is a task with a parent, so this is the ordinary add with the
    // parent named -- not a second way of making one.
    await todo.add(draft.title, { parentId: target.id })
  }

  async function suggestEstimate() {
    const target = task
    if (!target) return
    await todo.flush()
    estimate = await ask('todo.estimate', () => api.quickEstimate(target.id))
  }

  /** The booking form opens from the pane, so it may be out of sight. */
  function reveal(el: HTMLElement) {
    el.scrollIntoView({ block: 'nearest' })
  }

  function openBooking() {
    const now = new Date()
    // Round back to the last half hour: nobody starts work at 14:37, and a
    // field pre-filled with 14:37 has to be corrected before it is useful.
    now.setMinutes(now.getMinutes() - (now.getMinutes() % 30), 0, 0)
    bookStart = toLocalInputValue(now)
    bookMinutes = task?.estimateMinutes ?? 30
    booking = true
  }

  async function book() {
    if (!bookStart || bookMinutes <= 0) return
    await todo.addBlock(bookStart, bookMinutes)
    booking = false
  }

  // What can be done with the task, in the action pane. Its row menu is the
  // rest, less the rows the pane already has.
  const IN_PANE = new Set(['Mark as done', 'Mark as not done', 'Open details', 'Close details'])
  // The pane has its own delete, with its key beside it.
  IN_PANE.add('Delete task…')
  const spec = $derived.by<ActionPaneSpec | null>(() => {
    const t = task
    if (!t) return null
    const done = t.status === 'done'
    const doneAction: TopBarAction = {
      id: 'done',
      label: done ? 'Mark as not done' : 'Mark as done',
      icon: 'tick',
      on: done || undefined,
      run: () => todo.toggleDone(t.id),
    }
    // A task with something to go through is opened to start it.
    const openSubtasks = todo.tasks.some((s) => s.parentId === t.id && isOpen(s.status))
    const start =
      isOpen(t.status) && (sessions.forTask(t.id) || hasSteps(t, openSubtasks))
        ? taskStart(t, openSubtasks)
        : null
    const main: TopBarAction = start
      ? { id: 'start', label: start.label, word: start.label, icon: 'play', run: start.run }
      : doneAction
    return {
      // A phone's way back is in its top bar.
      back: phone.on ? undefined : { label: 'Close', run: () => todo.open(null) },
      main,
      voice: askByVoice(),
      actions: [
        main !== doneAction && doneAction,
        { id: 'schedule', label: 'Book time', icon: 'clock', run: openBooking },
        {
          id: 'delete',
          label: 'Delete task',
          icon: 'trash',
          danger: true,
          run: () => (confirming = true),
        },
        quick.enabled('todo.subtasks') &&
          !t.parentId && {
            id: 'break-down',
            label: 'Break it down',
            icon: 'sparkle',
            busy: breaking,
            disabled: breaking,
            run: () => void breakDown(),
          },
        !!source && {
          id: 'open',
          label: 'Open the message',
          icon: 'link',
          run: () => void openEmail(),
        },
      ],
      more: () => [
        ...(filedInto
          ? [
              {
                label: filedInto.name ? `Remove from ${filedInto.name}` : 'Remove goal or area',
                icon: 'inbox' as const,
                run: () => todo.unfile(t.id),
              },
              SEP,
            ]
          : []),
        ...taskMenu(t, { onDelete: () => (confirming = true) }).filter((row) =>
          !row.kind || row.kind === 'item' ? !IN_PANE.has((row as { label: string }).label) : true,
        ),
      ],
    }
  })

  function addTag() {
    const tag = tagDraft.trim().replace(/^#/, '')
    tagDraft = ''
    if (!task || !tag) return
    const next = mergeTags(task.tags, [tag])
    if (next.length === task.tags.length) return
    todo.patch(task.id, { tags: next })
  }

  // Who this is to be raised with. A name is all a person needs here, but an
  // address helps: the brief before a meeting matches who is coming by
  // address, by their card on the Contacts shelf, or by name. So what is typed
  // is read the way the core reads it -- `Jake Smith <jake@acme.com>` is a
  // name and an address, a bare address is its own name -- and the service
  // finds the card.
  function addRaiseWith() {
    const person = personSaid(raiseDraft)
    raiseDraft = ''
    if (!task || !person.name) return
    const current = task.raiseWith ?? []
    const same = (p: { name: string; email?: string }) =>
      p.name.toLowerCase() === person.name.toLowerCase() ||
      (!!person.email && p.email?.toLowerCase() === person.email)
    if (current.some(same)) return
    todo.patch(task.id, { raiseWith: [...current, person] })
  }

  function removeRaiseWith(index: number) {
    if (!task) return
    todo.patch(task.id, { raiseWith: (task.raiseWith ?? []).filter((_, i) => i !== index) })
  }

  /** `<input type="number">` gives '' for a cleared field, which means "none". */
  function minutesFrom(value: string): number | null {
    const n = Number(value)
    return value.trim() === '' || !Number.isFinite(n) || n <= 0 ? null : Math.round(n)
  }
</script>

{#if task}
  <aside class="detail">
    <!-- Beside a pointer it is straight above the task; a phone has it
         floating at the foot, below. -->
    <DetailShell {spec} label="Actions for this task">
      <header class="top desktop-only">
        <span class="eyebrow where">{where}</span>
      </header>

      <div class="scroll body">
        <textarea
          class="title"
          rows="1"
          placeholder="Task title"
          value={task.title}
          oninput={(e) => todo.patch(task.id, { title: e.currentTarget.value })}
        ></textarea>

        {#if source}
          <div class="note-line source">
            <span class="said">
              From {source.from}: “{source.subject}”
            </span>
          </div>
        {/if}

        {#if originHint}
          <div class="note-line"><span class="said">{originHint}</span></div>
        {/if}

        {#if filedInto}
          <div class="note-line">
            <span class="said">
              {filedInto.name ? `Jatayu filed this under ${filedInto.name}` : 'Jatayu filed this'}
            </span>
          </div>
        {/if}

        {#if filingAsk}
          <div class="banner">
            <p>{filingAsk.text}</p>
            <div class="bannerrow">
              <button class="btn btn-sm" disabled={answering} onclick={() => void answer(false)}>
                Dismiss
              </button>
              <button
                class="btn btn-sm btn-outline"
                disabled={answering}
                onclick={() => void answer(true)}
              >
                {filingAsk.button}
              </button>
            </div>
          </div>
        {/if}

        <div class="props">
          <Prop label="Status" for="d-status">
            <select
              id="d-status"
              class="field-quiet"
              value={task.status}
              onchange={(e) => todo.setStatus(task.id, e.currentTarget.value as TaskStatus)}
            >
              {#each TASK_STATUSES as s (s)}<option value={s}>{STATUS_LABELS[s]}</option>{/each}
            </select>
          </Prop>

          <Prop label="Priority" for="d-priority">
            <select
              id="d-priority"
              class="field-quiet"
              value={task.priority}
              onchange={(e) => todo.patch(task.id, { priority: e.currentTarget.value as Priority })}
            >
              {#each PRIORITIES as p (p)}
                <option value={p}>{PRIORITY_LABELS[p]}</option>
              {/each}
            </select>
          </Prop>

          {#if !task.session}
            <Prop label="Project" for="d-project">
              <select
                id="d-project"
                class="field-quiet"
                value={task.projectId ?? ''}
                onchange={(e) => todo.setProject(task.id, e.currentTarget.value || null)}
              >
                <option value="">Inbox</option>
                {#each todo.liveProjects as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
              </select>
            </Prop>
          {/if}

          <Prop label="Due" for="d-due">
            <div class="pair">
              <DateField
                id="d-due"
                class="field-quiet"
                label="Due date"
                disabled={locked}
                value={task.dueDate ?? ''}
                onchange={(iso: string) => editDue('date', iso)}
              />
              <!-- A time with no date would be an hour attached to nothing. -->
              {#if task.dueDate}
                <div class="time">
                  <TimeField
                    class="field-quiet"
                    label="Due time"
                    disabled={locked}
                    value={task.dueTime?.slice(0, 5) ?? ''}
                    onchange={(hhmm: string) => editDue('time', hhmm)}
                  />
                </div>
              {/if}
              {#if locked}
                <button
                  class="lock"
                  aria-label="Change deadline…"
                  onclick={() => (unlocking = true)}
                >
                  <Icon name="lock" size={13} weight={1.7} />
                </button>
              {/if}
            </div>
            {#if (task.deferrals ?? 0) > 0}
              <!-- Said plainly and once: how often it has been moved on, not a
                 verdict on why. Past one, the assistant may ask about it. -->
              <p class="hint">
                Put off {task.deferrals === 1 ? 'once' : `${task.deferrals} times`}
              </p>
            {/if}
          </Prop>

          <!-- A session is never time-sensitive: the core refuses it, since the
             plan moves sessions and a deadline nobody can move is not one. A
             date is needed first, so the row comes with one. -->
          {#if !task.session && (task.dueDate || task.timeSensitive)}
            <Prop label={TIME_SENSITIVE.label} for="d-sensitive">
              <span class="sensitive">
                <input
                  id="d-sensitive"
                  type="checkbox"
                  checked={!!task.timeSensitive}
                  onchange={(e) => todo.setTimeSensitive(task.id, e.currentTarget.checked)}
                />
                <InfoTip label={TIME_SENSITIVE.label} text={TIME_SENSITIVE.hint} />
              </span>
            </Prop>
          {/if}

          {#if shows('estimate')}
            <Prop label="Estimate" for="d-estimate">
              <div class="pair" data-field="estimate">
                <input
                  id="d-estimate"
                  class="field-quiet minutes"
                  type="number"
                  min="0"
                  step="15"
                  placeholder="Minutes"
                  value={task.estimateMinutes ?? ''}
                  onchange={(e) =>
                    todo.patch(task.id, {
                      estimateMinutes: minutesFrom(e.currentTarget.value),
                    })}
                />
                {#if task.estimateMinutes}
                  <span class="unit"
                    >{task.estimateMinutes < 60 ? 'min' : formatMinutes(task.estimateMinutes)}</span
                  >
                {/if}
                {#if quick.enabled('todo.estimate') && task.estimateMinutes == null}
                  <IconButton
                    size="small"
                    icon="sparkle"
                    label="Suggest an estimate"
                    onclick={() => void suggestEstimate()}
                  />
                {/if}
              </div>
              {#if estimate != null && task.estimateMinutes == null}
                <Suggestions
                  scope={task.id}
                  items={[{ key: 'e', label: formatMinutes(estimate) }]}
                  onaccept={() => {
                    todo.patch(task.id, { estimateMinutes: estimate })
                    estimate = null
                  }}
                  ondismiss={() => (estimate = null)}
                />
              {/if}
            </Prop>
          {/if}

          {#if shows('assignee')}
            <Prop
              label="Done by"
              for="d-assignee"
              tip="Choose Jatayu to have the task done at the time you set, with a note of what happened."
            >
              <div data-field="assignee">
                <select
                  id="d-assignee"
                  class="field-quiet"
                  value={task.assignee ?? 'owner'}
                  onchange={(e) => {
                    const assignee = e.currentTarget.value as Assignee
                    // Handed over: whatever went out for it as yours is not the
                    // assistant having done it, so its start is due afresh.
                    todo.patch(
                      task.id,
                      assignee === 'assistant' ? { assignee, remindedAt: null } : { assignee },
                    )
                  }}
                >
                  <option value="owner">Me</option>
                  <option value="assistant">Jatayu</option>
                </select>
              </div>
            </Prop>
          {/if}

          {#if shows('remind')}
            <Prop label={assistants ? 'Do at' : 'Remind'} for="d-remind">
              <div data-field="remind">
                <DateTimeField
                  id="d-remind"
                  class="field-quiet"
                  label={assistants ? 'Do at' : 'Remind'}
                  value={task.remindAt ? toLocalInputValue(new Date(task.remindAt)) : ''}
                  onchange={(local: string) =>
                    todo.patch(task.id, {
                      // Read as local time, which is what the field shows.
                      remindAt: local ? new Date(local).toISOString() : null,
                    })}
                />
              </div>
              {#if sent}<p class="hint">Sent</p>{/if}
              {#if assistants}
                <p class="hint">
                  {#if task.status === 'doing'}
                    Jatayu is working on it and will tell you when it’s done.
                  {:else if ran}
                    Jatayu has done this. Set a new time to run it again.
                  {:else if task.remindAt}
                    Jatayu does it then and tells you what it did.
                  {:else}
                    Jatayu starts within a minute and tells you what it did. Set a time to start
                    later.
                  {/if}
                </p>
              {/if}
            </Prop>
          {/if}

          {#if shows('start')}
            <Prop label="Start" for="d-start">
              <div data-field="start">
                <DateField
                  id="d-start"
                  class="field-quiet"
                  label="Start date"
                  value={task.startDate ?? ''}
                  onchange={(iso: string) => todo.patch(task.id, { startDate: iso || null })}
                />
              </div>
            </Prop>
          {/if}

          {#if shows('starts')}
            <Prop label="Starts" for="d-starts">
              <div data-field="starts">
                <select
                  id="d-starts"
                  class="field-quiet"
                  value={startsKey}
                  onchange={(e) => {
                    const chosen = choices.find((c) => c.key === e.currentTarget.value)
                    todo.patch(task.id, { starts: chosen?.starts ?? null })
                  }}
                >
                  <option value="">Nothing saved</option>
                  {#each choices as c (c.key)}<option value={c.key}>{c.name}</option>{/each}
                  <!-- Deleted since it was chosen: the task starts as itself. -->
                  {#if startsKey && sessions.overview && !choices.some((c) => c.key === startsKey)}
                    <option value={startsKey}>One that was deleted</option>
                  {/if}
                </select>
              </div>
            </Prop>
          {/if}

          {#if shows('repeat')}
            <Prop label="Repeat" for="d-repeat" tall>
              <div data-field="repeat"><TaskRepeat {task} /></div>
            </Prop>
          {/if}

          {#if shows('purpose')}
            <Prop label="Goal or area">
              <!-- Left blank on nearly every task, and that is the expected
                 shape: a task under a filed project is already attributed. -->
              <div data-field="purpose">
                <PurposeField
                  value={task.purpose}
                  onchange={(purpose: Purpose | null) => todo.patch(task.id, { purpose })}
                  placeholder={project?.purpose ? 'Same as the project' : 'No goal or area'}
                />
              </div>
            </Prop>
          {/if}

          {#if shows('tags')}
            <Prop label="Tags" tall>
              <div class="tags" data-field="tags">
                {#each task.tags as tag (tag)}
                  <span class="tag">
                    #{tag}
                    <button
                      class="x"
                      aria-label="Remove {tag}"
                      onclick={() =>
                        todo.patch(task.id, { tags: task.tags.filter((t) => t !== tag) })}
                    >
                      <Icon name="close" size={10} weight={2} />
                    </button>
                  </span>
                {/each}
                <input
                  class="tagin"
                  placeholder="Add tag"
                  aria-label="Add tag"
                  bind:value={tagDraft}
                  onblur={addTag}
                  onkeydown={(e) => {
                    if (e.key === 'Enter') {
                      e.preventDefault()
                      addTag()
                    }
                    if (e.key === 'Escape') tagDraft = ''
                  }}
                  list="known-tags"
                />
                <datalist id="known-tags">
                  {#each todo.tags as t (t.tag)}<option value={t.tag}></option>{/each}
                </datalist>
              </div>
            </Prop>
          {/if}

          {#if shows('raise')}
            <Prop label="Raise with" tall>
              <div class="tags" data-field="raise">
                {#each task.raiseWith ?? [] as person, i (i)}
                  <span class="tag" title={person.email}>
                    {person.name}
                    <button
                      class="x"
                      aria-label="Remove {person.name}"
                      onclick={() => removeRaiseWith(i)}
                    >
                      <Icon name="close" size={10} weight={2} />
                    </button>
                  </span>
                {/each}
                <input
                  class="tagin who"
                  placeholder="Add a person"
                  aria-label="Raise with"
                  bind:value={raiseDraft}
                  onblur={addRaiseWith}
                  onkeydown={(e) => {
                    if (e.key === 'Enter') {
                      e.preventDefault()
                      addRaiseWith()
                    }
                    if (e.key === 'Escape') raiseDraft = ''
                  }}
                />
              </div>
              <p class="hint">Shows in the brief before your next meeting with them.</p>
            </Prop>
          {/if}
        </div>

        {#if missing.length > 0}
          <button class="btn btn-sm add-field" data-menu-trigger onclick={addMenu}>
            <Icon name="plus" size={12} weight={2} /> Add…
          </button>
        {/if}

        {#if pinnedTime || pinnedContent}
          <!-- Set by hand, so the assistant leaves it where it is. One tap hands
             it back. -->
          <div class="tags pins">
            {#if pinnedTime}
              <span class="tag" title="You set the time, so Jatayu won’t move it">
                Time locked
                <button
                  class="x"
                  title="Let Jatayu move it"
                  aria-label="Unlock the time"
                  onclick={() => void todo.unpin(task.id, 'time')}
                >
                  <Icon name="close" size={10} weight={2} />
                </button>
              </span>
            {/if}
            {#if pinnedContent}
              <span class="tag" title="You edited this, so Jatayu won’t rewrite it">
                Text locked
                <button
                  class="x"
                  title="Let Jatayu rewrite it"
                  aria-label="Unlock the text"
                  onclick={() => void todo.unpin(task.id, 'content')}
                >
                  <Icon name="close" size={10} weight={2} />
                </button>
              </span>
            {/if}
          </div>
          <p class="hint pinhint">You set this, so Jatayu won’t change it.</p>
        {/if}

        {#if task.session}<TaskSession {task} />{/if}

        <div class="head"><span class="eyebrow">Notes</span></div>
        <textarea
          class="notes field-quiet"
          rows="4"
          placeholder="Add notes"
          value={task.notes}
          oninput={(e) => todo.patch(task.id, { notes: e.currentTarget.value })}
        ></textarea>
        <VideoLinks text={task.notes} />

        {#if quick.enabled('todo.subtasks') && !task.parentId && (breaking || stepChips.length > 0)}
          <div class="head">
            <span class="eyebrow">Subtasks</span>
          </div>
          <!-- Proposals, one chip each. Tapping one makes an ordinary subtask
             -- a task with a parent -- rather than going through a second
             creation path that could drift from the first. -->
          <Suggestions
            scope={task.id}
            items={stepChips}
            busy={breaking}
            onaccept={(key: string) => void acceptStep(key)}
            ondismiss={() => stepSlot.dismiss(() => (stepChips = []))}
          />
        {/if}

        <div class="head">
          <span class="eyebrow">Time</span>
        </div>

        {#if time.logged > 0 || time.planned > 0}
          <p class="totals">
            {#if time.logged > 0}<strong>{formatMinutes(time.logged)}</strong> logged{/if}
            {#if time.logged > 0 && time.planned > 0}
              ·
            {/if}
            {#if time.planned > 0}{formatMinutes(time.planned)} planned{/if}
            {#if task.estimateMinutes}
              · estimate {formatMinutes(task.estimateMinutes)}
            {/if}
          </p>
        {/if}

        {#if booking}
          <div class="booker" use:reveal>
            <DateTimeField label="Start" required bind:value={bookStart} />
            <!-- Named, so it does not read as a stray box under the start. -->
            <label class="length">
              Length
              <input
                class="field minutes"
                type="number"
                min="5"
                step="15"
                aria-label="Length in minutes"
                bind:value={bookMinutes}
              />
              <span class="unit">min</span>
            </label>
            <div class="bookrow">
              <button class="btn btn-sm" onclick={() => (booking = false)}>Cancel</button>
              <button class="btn btn-sm btn-primary" onclick={book}>Book time</button>
            </div>
          </div>
        {/if}

        {#each todo.detailBlocks as block (block.id)}
          <div class="block">
            <span class="kind" class:actual={block.kind === 'actual'}>
              <Icon name={block.kind === 'actual' ? 'check' : 'clock'} size={12} weight={1.7} />
            </span>
            <span class="when">
              {friendlyDate(block.localDate)}, {formatInstantTime(block.start)}
            </span>
            <span class="len">
              {formatMinutes((Date.parse(block.end) - Date.parse(block.start)) / 60_000)}
            </span>
            <IconButton
              size="small"
              icon="close"
              label="Remove time block"
              onclick={() => todo.removeBlock(block.id)}
            />
          </div>
        {/each}

        {#if todo.detailBlocks.length === 0 && !booking}
          <p class="quiet">
            No time booked yet. Book a time block to set time aside on your calendar.
          </p>
        {/if}

        <p class="stamp">
          Created {friendlyDate(isoDate(new Date(task.createdAt)))}
          {#if task.completedAt}
            · done {friendlyDate(isoDate(new Date(task.completedAt)))}{/if}
        </p>
      </div>
    </DetailShell>
  </aside>

  {#if unlocking}
    <ConfirmDialog
      title="Change this deadline?"
      detail="It’s time-sensitive. Clearing the date also turns that off."
      confirmLabel="Change deadline"
      danger={false}
      onconfirm={() => {
        unlocking = false
        unlocked = true
      }}
      oncancel={() => (unlocking = false)}
    />
  {/if}

  {#if confirming}
    <ConfirmDialog
      title={'Delete “' + (task.title || 'this task') + '”?'}
      detail={todo.progressOf(task.id)[1] > 0
        ? 'Its subtasks and booked time go with it. You can restore them from Recently deleted.'
        : 'Its booked time goes with it. You can restore it from Recently deleted.'}
      confirmLabel="Delete task"
      onconfirm={() => {
        confirming = false
        void todo.remove(task.id)
      }}
      oncancel={() => (confirming = false)}
    />
  {/if}
{/if}

<style>
  .detail {
    width: var(--detail-w);
    flex: none;
    display: flex;
    flex-direction: column;
    background: var(--bg-panel);
    border-left: 1px solid var(--border);
  }

  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: var(--header-h);
    padding: 0 var(--sp-4);
    flex: none;
  }

  .body {
    flex: 1;
    padding: 0 var(--sp-4) var(--sp-8);
  }

  /* A textarea rather than an input, so a long title wraps instead of
     scrolling sideways past the end of the panel. */
  .title {
    width: 100%;
    border: none;
    background: none;
    resize: none;
    field-sizing: content;
    font-size: var(--text-lg);
    font-weight: 600;
    letter-spacing: var(--track-title);
    line-height: var(--leading-snug);
    color: var(--fg);
    user-select: text;
  }
  .title:focus:not(:focus-visible) {
    outline: none;
  }

  .props {
    margin-top: var(--sp-4);
  }
  .props select,
  .props :global(.datefield) {
    width: 100%;
    min-width: 0;
  }
  .pair {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    min-width: 0;
  }
  .pair > :global(.datefield) {
    flex: 1 1 0;
  }
  .time {
    flex: 0 0 5rem;
  }
  .time :global(input.field-quiet) {
    width: 100%;
    min-width: 0;
  }
  .minutes {
    width: 6.5rem;
    flex: none;
  }
  .sensitive {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .hint {
    margin: 0;
    padding-inline: calc(var(--sp-2) + 1px);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    line-height: 1.4;
  }
  .lock {
    display: flex;
    align-items: center;
    padding: 0 var(--sp-1);
    border-radius: var(--radius-sm);
    color: var(--warning);
  }
  .lock:hover {
    background: var(--bg-hover);
  }
  .add-field {
    margin-top: var(--sp-2);
  }

  /* Where it came from and what filing did: quiet lines above the fields. */
  .note-line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .note-line .said {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .banner {
    margin-top: var(--sp-3);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .banner p {
    margin: 0;
    line-height: var(--leading-normal);
  }
  .bannerrow {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-1);
    margin-top: var(--sp-2);
  }
  .unit {
    display: flex;
    align-items: center;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    white-space: nowrap;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--sp-5) 0 var(--sp-2);
  }

  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
    align-items: center;
  }
  .x {
    display: flex;
    color: var(--fg-subtle);
    border-radius: var(--radius-pill);
    padding: 2px;
  }
  .x:hover {
    color: var(--danger);
    background: var(--bg-hover);
  }
  .tagin {
    height: var(--ctl-sm);
    width: 92px;
    padding: 0 var(--sp-3);
    border: 1px solid transparent;
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    font-size: var(--text-sm);
    user-select: text;
  }
  .tagin:focus:not(:focus-visible) {
    outline: none;
  }
  .tagin:focus {
    border-color: var(--accent);
  }
  .tagin.who {
    width: 116px;
  }
  .tags.pins {
    margin-top: var(--sp-4);
  }
  .hint.pinhint {
    margin-top: var(--sp-1);
    padding-inline: 0;
  }

  /* Its words start under the heading; the field reaches past them. */
  .notes {
    width: calc(100% + var(--sp-4));
    margin-inline: calc(-1 * var(--sp-2));
    font-family: var(--font-read);
    line-height: var(--leading-normal);
    resize: vertical;
  }

  .totals {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    margin-bottom: var(--sp-2);
  }
  .totals strong {
    color: var(--fg);
    font-weight: 600;
  }

  .booker {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    margin-bottom: var(--sp-3);
  }
  .booker .length {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .bookrow {
    display: flex;
    gap: var(--sp-1);
    justify-content: flex-end;
    margin-top: 2px;
  }
  .block {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: 4px var(--sp-1);
    font-size: var(--text-sm);
    color: var(--fg-muted);
    border-radius: var(--radius-sm);
  }
  .block:hover {
    background: var(--bg-hover);
  }
  .kind {
    display: flex;
    color: var(--fg-faint);
  }
  /* Time that has passed counts as logged; time ahead is only planned. */
  .kind.actual {
    color: var(--success);
  }
  .when {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .len {
    font-variant-numeric: tabular-nums;
    color: var(--fg-subtle);
  }

  .quiet {
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }

  .stamp {
    margin-top: var(--sp-4);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* A page over the list, the whole of the stage, with the way back first in
     its header. */
  :global([data-phone]) .detail {
    position: absolute;
    inset: 0;
    z-index: 3;
    width: auto;
    border-left: none;
    background: var(--stage);
  }
  :global([data-phone]) .notes {
    width: 100%;
    margin-inline: 0;
  }
  :global([data-phone]) .body {
    padding: var(--sp-2) var(--sp-4) var(--fab-clear);
  }
  :global([data-phone]) .hint,
  :global([data-phone]) .note-line,
  :global([data-phone]) .stamp,
  :global([data-phone]) .unit {
    font-size: var(--text-sm);
  }
  /* A phone's values stand at the right of their rows. */
  :global([data-phone]) .pair {
    justify-content: flex-end;
  }
  :global([data-phone]) .pair > :global(.datefield) {
    flex: 0 1 auto;
    width: auto;
  }
  :global([data-phone]) .time {
    flex: none;
  }
  :global([data-phone]) .bannerrow .btn {
    height: 40px;
    font-size: var(--text-base);
  }
  :global([data-phone]) .add-field {
    height: 44px;
    align-self: flex-start;
  }
  :global([data-phone]) .tag {
    height: 34px;
    padding: 0 var(--sp-1) 0 var(--sp-3);
    font-size: var(--text-sm);
  }
  :global([data-phone]) .x {
    padding: 8px;
  }
  :global([data-phone]) .tagin {
    height: 34px;
    width: 120px;
    padding: 0 var(--sp-3);
  }
  :global([data-phone]) .tagin.who {
    width: 140px;
  }
  :global([data-phone]) .tags {
    gap: var(--sp-2);
  }
  :global([data-phone]) .bookrow .btn {
    height: 40px;
    font-size: var(--text-base);
  }
  :global([data-phone]) .block {
    min-height: 44px;
    font-size: var(--text-base);
  }
</style>
