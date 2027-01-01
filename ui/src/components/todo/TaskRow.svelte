<script module lang="ts">
  import type { TaskId } from '../../lib/types'
  import type { Zone } from '../../lib/todo/tasklist'
  import type { HoldDrag } from '../../lib/ui/hold-drag'

  type Target = { id: TaskId; zone: Zone; parentId: TaskId | null }

  /**
   * The drag in progress, shared by every row in the list: which task is
   * being carried, and the row and zone it would land in. Module state
   * rather than a prop threaded through the recursion, because a subtask
   * three components down has to know about a drag that began at the top.
   */
  const drag = $state<{
    id: TaskId | null
    over: Target | null
  }>({ id: null, over: null })

  /** The row whose menu is open, which keeps its buttons showing under it. */
  const menuOwner = $state<{ id: TaskId | null }>({ id: null })

  /** What each row on screen answers a finger's drag with. */
  interface Handle {
    /** The task to be picked up, or null while it is being renamed. */
    id: () => TaskId | null
    target: (y: number) => Target | null
    place: (id: TaskId, target: Target) => unknown
  }
  const handles = new WeakMap<Element, Handle>()

  /** Mark where the row being carried would land: the row under the finger. */
  function aim(x: number, y: number) {
    const row = document.elementFromPoint(x, y)?.closest('.row')
    const handle = row ? handles.get(row) : undefined
    const target = handle?.target(y) ?? null
    drag.over = target
    return handle && target ? { handle, target } : null
  }

  function putDown() {
    drag.id = null
    drag.over = null
  }

  /**
   * A phone's drag, for the list to hand to `holdDrag`: hold a row and move
   * it. The same marks and the same drop as the mouse's, below.
   */
  export const rowHold: HoldDrag = {
    hold: true,
    lift: (from) => {
      const row = from.closest('.row')
      const id = row ? (handles.get(row)?.id() ?? null) : null
      drag.id = id
      return id !== null
    },
    move: aim,
    drop: (x, y) => {
      const id = drag.id
      const hit = aim(x, y)
      putDown()
      if (id && hit) void hit.handle.place(id, hit.target)
    },
    cancel: putDown,
  }
</script>

<script lang="ts">
  // One task in the list view, with its subtasks nested under it.
  //
  // Recursive by importing itself: the model allows any depth, the interface
  // offers two, and drawing it this way means the third costs nothing if it
  // is ever wanted.

  import { todo, statusesFor, type TaskNode } from '../../lib/todo/todo.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { friendlyDate, formatClock, formatMinutes, plural } from '../../lib/format'
  import { menu } from '../../lib/ui/menu.svelte'
  import { PRIORITY_LABELS, deadlineTitle, deadlineTone } from '../../lib/todo/labels'
  import { taskMenu } from '../../lib/shell/menus'
  import { purpose } from '../../lib/goals/purpose.svelte'
  import { repeatLabel, sessionSummary } from '../../lib/goals/goal-plan'
  import { hasSteps, taskStart } from '../../lib/todo/start'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import { isOpen } from '../../lib/types'
  import { lateLabel, nextReminder, reminderLabel, zoneAt } from '../../lib/todo/tasklist'
  import { addDays, todayIso } from '../../lib/time'
  import type { SwipeAction } from '../../lib/ui/swipe'
  import { tick } from 'svelte'
  import { slide } from 'svelte/transition'
  import { leaving } from '../../lib/ui/leaving'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import SwipeRow from '../ui/SwipeRow.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import ProgressPie from '../ui/ProgressPie.svelte'
  import ProposalGhost from '../assistant/ProposalGhost.svelte'
  import QuickAdd from './QuickAdd.svelte'
  import Self from './TaskRow.svelte'

  let {
    node,
    depth = 0,
    section = '',
  }: {
    node: TaskNode
    depth?: number
    /** The key of the list section this row is drawn in. See `sectionPatch`. */
    section?: string
  } = $props()

  const task = $derived(node.task)
  const open = $derived(todo.isExpanded(task.id))
  // A tuple in one binding: `$derived` initialises a single declaration.
  const progress = $derived(todo.progressOf(task.id))
  const overdue = $derived(todo.overdue(task))
  const late = $derived(todo.daysLate(task))
  /** A deadline nobody can move, while it is still open. */
  const fixed = $derived(todo.isFixed(task))
  const tone = $derived(deadlineTone(task))
  /** Filing found a new goal or area this would sit under, and is waiting to be told. */
  const filingAsks = $derived(task.filed?.outcome.type === 'ask')
  /** When its reminder is next due, while one is waiting. */
  const reminder = $derived(nextReminder(task))
  const assistants = $derived(task.assignee === 'assistant')
  /** Who it is to be raised with at the next meeting they are at, when anybody. */
  const raiseWith = $derived(task.raiseWith ?? [])
  const project = $derived(todo.projectOf(task.projectId))
  /** A session of a goal's plan: which goal, and what is in it. */
  const session = $derived(task.session ?? null)
  const sessionGoal = $derived(session ? (purpose.goal(session.goalId)?.title ?? '') : '')
  const sessionLine = $derived(session ? sessionSummary(task) : '')
  /** "Every Monday", "3 days after done": how it comes back, when it does. */
  const repeatText = $derived(repeatLabel(task.repeat))
  /** Set by hand, so the assistant leaves it where it is. */
  const pinned = $derived(!!task.pins?.time || (!!task.pins?.content && !!session))
  /** The goal and what is in the session, on one line. */
  const sessionText = $derived([sessionGoal, sessionLine].filter(Boolean).join(' · ') || 'Session')
  const sessionName = $derived(
    session
      ? `${session.test ? 'Test' : 'Session'}${sessionGoal ? ` for ${sessionGoal}` : ''}`
      : '',
  )
  /** The project badge is noise inside a project and orientation outside it. */
  const showProject = $derived(project !== null && todo.scope.kind !== 'project')

  /** When it is due, as a row says it: nothing the section's heading has
   *  already said, so a task due today with no time in Today has no date. A
   *  late one says only how late, once; the date is in its name. */
  const dueText = $derived.by(() => {
    if (!task.dueDate) return ''
    if (late > 0) return lateLabel(late)
    const time = task.dueTime ? formatClock(task.dueTime) : ''
    if (section === 'today' && task.dueDate === todayIso()) return time
    return `${friendlyDate(task.dueDate)}${time ? ` ${time}` : ''}`
  })
  /** Under "Overdue" a row keeps to what helps choose what to do first. */
  const pressing = $derived(section === 'overdue')
  /** The first tag, and how many more there are. */
  const tagText = $derived(
    task.tags.length === 0
      ? ''
      : `#${task.tags[0]}${task.tags.length > 1 ? ` +${task.tags.length - 1}` : ''}`,
  )
  /** The same, said in full to a screen reader and on hover. */
  const dueName = $derived(
    task.dueDate
      ? `Due ${friendlyDate(task.dueDate)}${task.dueTime ? ` ${formatClock(task.dueTime)}` : ''}${
          late > 0 ? `, ${lateLabel(late)}` : ''
        }`
      : '',
  )
  const phoneState = $derived(
    task.status === 'doing' ? 'Doing' : task.status === 'blocked' ? 'Blocked' : '',
  )
  /** A phone's one line under the title: whether there is anything for it. */
  const hasLine = $derived(
    !!dueText ||
      showProject ||
      !!phoneState ||
      assistants ||
      raiseWith.length > 0 ||
      !!reminder ||
      fixed ||
      !!session ||
      !!repeatText ||
      task.tags.length > 0,
  )
  const priorityName = $derived(
    task.priority === 'urgent' || task.priority === 'high'
      ? `${PRIORITY_LABELS[task.priority]} priority`
      : '',
  )
  const done = $derived(task.status === 'done')
  /** Start, or Go on, for a task with something to go through. */
  const openSubtasks = $derived(node.children.some((c) => isOpen(c.task.status)))
  const start = $derived(
    isOpen(task.status) && (sessions.forTask(task.id) || hasSteps(task, openSubtasks))
      ? taskStart(task, openSubtasks)
      : null,
  )
  /** Under way, or for today. One left over from another day has its button
   *  on hover, like any other. */
  const today = $derived(task.dueDate === todayIso() || !!sessions.forTask(task.id))
  const tickName = $derived(
    `${done ? 'Mark as not done' : 'Mark as done'}${priorityName ? `, ${priorityName}` : ''}`,
  )

  /** Ticked here, just now: the row is seen done before it folds away. In a
   *  list that shows what is done it stays, and is simply done. */
  let ticked = $state(false)
  function press() {
    todo.tick(task.id)
    ticked = todo.isHeld(task)
  }
  $effect(() => {
    if (!todo.isHeld(task)) ticked = false
  })

  /** Swiping right: done, or not done again. It leaves the list when the
   *  list's filter would not show it as it now is. */
  function toRight(): SwipeAction[] {
    const done = task.status === 'done'
    const shown = statusesFor(todo.statusFilter)
    const next = done ? 'todo' : 'done'
    return [
      {
        label: done ? 'Not done' : 'Done',
        icon: done ? 'circle' : 'check',
        color: 'var(--success)',
        goes: shown.length > 0 && !shown.includes(next),
        run: () => todo.toggleDone(task.id),
      },
    ]
  }

  /** Swiping left: Tomorrow for a task due today, Today for anything else
   *  (late, later, or with no date), and further for the date picker. A
   *  deadline nobody can move offers neither. */
  function toLeft(): SwipeAction[] {
    if (fixed) return []
    const today = todayIso()
    const toToday = task.dueDate !== today
    const day = toToday ? today : addDays(today, 1)
    return [
      {
        label: toToday ? 'Today' : 'Tomorrow',
        icon: 'calendar',
        color: 'var(--warning)',
        run: () => todo.patch(task.id, { dueDate: day, dueTime: task.dueTime }),
      },
      {
        label: 'Schedule…',
        icon: 'calendar',
        color: 'var(--info)',
        run: () => (todo.wantsDue = task.id),
      },
    ]
  }

  let adding = $state(false)
  let confirming = $state(false)
  let renaming = $state(false)
  let field = $state<HTMLInputElement | null>(null)
  let body = $state<HTMLButtonElement | null>(null)

  /** The parent this row is drawn under, which is not always its record's. */
  const drawnParent = $derived(depth === 0 ? null : (task.parentId ?? null))
  const over = $derived(drag.over?.id === task.id ? drag.over.zone : null)

  /** A pending change to *this* task, if a dream proposed one. */
  const replaceProposal = $derived(todo.replaceProposalFor(task.id))
  const deleteProposal = $derived(todo.deleteProposalFor(task.id))

  function rowMenu() {
    return taskMenu(task, {
      // Two levels is what the list offers, so only a top-level row is
      // asked whether it wants another one under it.
      onAddSubtask: depth === 0 ? () => (adding = true) : undefined,
      onRename: () => (renaming = true),
      onDelete: () => (confirming = true),
    })
  }

  function openMenu(e: MouseEvent) {
    menu.show(e, rowMenu())
    menuOwner.id = task.id
  }

  $effect(() => {
    if (!menu.at && menuOwner.id === task.id) menuOwner.id = null
  })

  $effect(() => {
    if (!field) return
    field.focus()
    field.select()
  })

  async function finishRename(save: boolean) {
    if (!renaming || !field) return
    const title = field.value.trim()
    renaming = false
    // An emptied title is a slip, not a rename: a task with no name is one
    // nobody can find again.
    if (save && title && title !== task.title) todo.patch(task.id, { title })
    await tick()
    body?.focus()
  }

  function onRenameKey(e: KeyboardEvent) {
    // The field has the keyboard. Unstopped, Left and Right would walk the
    // row's controls and take the caret out of the word being edited.
    e.stopPropagation()
    if (e.key === 'Enter') void finishRename(true)
    else if (e.key === 'Escape') void finishRename(false)
  }

  /** What dropping here would mean, if the list allows it at all. */
  function dropTarget(row: Element, y: number): Target | null {
    if (!drag.id) return null
    const box = row.getBoundingClientRect()
    const zone = zoneAt(y, box, {
      // Only a task with no parent takes a drop onto it. A subtask drawn at
      // the top level because its parent is hidden still has one.
      nest: !task.parentId && todo.progressOf(drag.id)[1] === 0,
      openParent: open && node.children.length > 0,
    })
    const target = { id: task.id, zone, parentId: drawnParent }
    return todo.canDrop(drag.id, target, section) ? target : null
  }

  function onDragOver(e: DragEvent) {
    if (!drag.id) return
    const target = dropTarget(e.currentTarget as Element, e.clientY)
    if (!target) {
      if (over) drag.over = null
      return
    }
    // Accepting is what `preventDefault` means here; left alone, the
    // platform shows the no-entry cursor, which is the refusal.
    e.preventDefault()
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move'
    if (over !== target.zone) drag.over = target
  }

  async function onDrop(e: DragEvent) {
    e.preventDefault()
    const id = drag.id
    const target = drag.over
    drag.id = null
    drag.over = null
    if (id && target?.id === task.id) await todo.place(id, target, section)
  }

  function droppable(row: HTMLElement) {
    handles.set(row, {
      id: () => (renaming ? null : task.id),
      target: (y) => dropTarget(row, y),
      place: (id, target) => todo.place(id, target, section),
    })
  }
</script>

<div
  class="wrap"
  class:sub={depth > 0}
  class:starts={!!start && !phone.on && !today}
  style="--depth: {depth}"
  out:slide={leaving(ticked ? 0 : null)}
>
  <SwipeRow {toRight} {toLeft} disabled={renaming}>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="row list-row"
      class:sel={todo.selectedTask === task.id}
      class:done
      class:cancelled={task.status === 'cancelled'}
      class:lifted={drag.id === task.id}
      class:drop-before={over === 'before'}
      class:drop-after={over === 'after'}
      class:drop-into={over === 'into'}
      data-row={task.id}
      use:droppable
      draggable={!renaming && !phone.on}
      ondragstart={(e) => {
        drag.id = task.id
        if (!e.dataTransfer) return
        e.dataTransfer.effectAllowed = 'move'
        // Some payload is required or Firefox refuses to start the drag at all.
        e.dataTransfer.setData('text/plain', task.id)
      }}
      ondragend={() => {
        drag.id = null
        drag.over = null
      }}
      ondragover={onDragOver}
      ondragleave={(e) => {
        if (over && !e.currentTarget.contains(e.relatedTarget as Node)) drag.over = null
      }}
      ondrop={onDrop}
      oncontextmenu={openMenu}
    >
      <span class="grip" aria-hidden="true"><Icon name="grip" size={14} /></span>

      <!-- Priority is the ring's colour and weight; the tick's name and title
         say it in words. -->
      <button
        class="tick"
        class:on={done}
        class:p-high={task.priority === 'high'}
        class:p-urgent={task.priority === 'urgent'}
        aria-label={tickName}
        title={priorityName || undefined}
        onclick={press}
      >
        <span class="ring">
          <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4.4 8.3l2.4 2.4 4.8-5.1" /></svg>
        </span>
      </button>

      {#if renaming}
        <div class="body">
          <input
            bind:this={field}
            class="rename"
            value={task.title}
            aria-label="Task title"
            onkeydown={onRenameKey}
            onblur={() => finishRename(true)}
          />
        </div>
      {:else}
        <button
          bind:this={body}
          class="body"
          class:desk={!phone.on}
          data-rowfocus
          onclick={() => todo.open(todo.selectedTask === task.id ? null : task.id)}
        >
          <span class="title">
            <span class="titletext">{task.title}</span>
            {#if filingAsks}
              <span class="ask" title="Jatayu suggests where this belongs"
                ><Icon name="sparkle" size={11} weight={1.7} /></span
              >
            {/if}
          </span>

          {#if phone.on}
            {#if hasLine}
              <!-- One quiet line, as plain text. Only a late date is coloured:
                 it is the thing to look at. The tail is what is cut. -->
              <span class="line">
                {#if dueText}
                  <span
                    class="part due"
                    class:late={overdue}
                    class:warn={tone === 'warning'}
                    class:urgent={tone === 'danger'}
                    title={dueName}
                  >
                    {dueText}<span class="sr-only"
                      >{late > 0 && task.dueDate ? `, due ${friendlyDate(task.dueDate)}` : ''}</span
                    >
                  </span>
                {/if}
                {#if showProject && project}
                  <span class="part project" style="--dot: {project.color}">
                    <span class="dot"></span><span class="cut">{project.name}</span>
                  </span>
                {/if}
                {#if phoneState}
                  <span class="part state {phoneState.toLowerCase()}">{phoneState}</span>
                {/if}
                {#if assistants || raiseWith.length > 0 || reminder || fixed}
                  <span class="part marks">
                    {#if assistants}
                      <span role="img" aria-label="Jatayu does this one">
                        <Icon name="sparkle" size={12} weight={1.7} />
                      </span>
                    {/if}
                    {#if raiseWith.length > 0}
                      {@const who = raiseWith.map((p) => p.name).join(', ')}
                      <span role="img" aria-label="To raise with {who} at your next meeting">
                        <Icon name="people" size={12} weight={1.7} />
                      </span>
                    {/if}
                    {#if reminder && task.remindAt}
                      <span
                        role="img"
                        aria-label="{assistants ? 'Jatayu starts' : 'Reminder'} {reminderLabel(
                          task.remindAt,
                        )}"
                      >
                        <Icon name="bell" size={12} weight={1.7} />
                      </span>
                    {/if}
                    {#if fixed}
                      <span role="img" aria-label={deadlineTitle(task)}>
                        <Icon name="hourglass" size={12} weight={1.7} />
                      </span>
                    {/if}
                  </span>
                {/if}
                {#if session}
                  <span class="part session cut" title={sessionName}>
                    {session.test ? 'Test · ' : ''}{sessionText}
                  </span>
                {/if}
                {#if repeatText && !pressing}
                  <span class="part cut" title="Repeats">{repeatText}</span>
                {/if}
                {#if tagText}
                  <span class="part tags cut">{tagText}</span>
                {/if}
              </span>
            {/if}
          {:else if task.dueDate || task.estimateMinutes || task.tags.length || showProject || task.status === 'blocked' || task.status === 'doing' || reminder || assistants || raiseWith.length || session || repeatText}
            <span class="meta">
              {#if task.status === 'doing'}<span class="chip state">Doing</span>{/if}
              {#if task.status === 'blocked'}<span class="chip state blocked">Blocked</span>{/if}
              {#if task.dueDate}
                <span
                  class="chip due"
                  class:late={overdue}
                  class:warn={tone === 'warning'}
                  class:urgent={tone === 'danger'}
                  title={fixed ? deadlineTitle(task) : dueName}
                >
                  {#if fixed}<Icon name="hourglass" size={11} weight={1.7} />{/if}
                  {late > 0
                    ? lateLabel(late)
                    : `${friendlyDate(task.dueDate)}${task.dueTime ? ` ${formatClock(task.dueTime)}` : ''}`}
                  {#if late > 0}<span class="sr-only">, due {friendlyDate(task.dueDate)}</span>{/if}
                </span>
              {/if}
              {#if showProject && project}
                <!-- Not a button: it sits inside the row's own button, and
                   buttons do not nest. Out of the tab order for the same
                   reason; the sidebar and the row's menu reach a project by
                   keyboard. -->
                <span
                  class="chip project"
                  role="link"
                  tabindex="-1"
                  title="Open {project.name}"
                  style="--dot: {project.color}"
                  onclick={(e) => {
                    e.stopPropagation()
                    void todo.setScope({ kind: 'project', id: project.id })
                  }}
                  onkeydown={(e) => {
                    if (e.key !== 'Enter') return
                    e.stopPropagation()
                    void todo.setScope({ kind: 'project', id: project.id })
                  }}
                >
                  <span class="dot"></span>{project.name}
                </span>
              {/if}
              {#if task.estimateMinutes}
                <span class="chip">{formatMinutes(task.estimateMinutes)}</span>
              {/if}
              {#if session}
                <span class="chip session" title={sessionName}>
                  <Icon name="target" size={11} weight={1.7} />
                  {#if session.test}<b class="test">Test</b>{/if}
                  <span class="sumtext">{sessionText}</span>
                </span>
              {/if}
              {#if repeatText && !pressing}
                <span class="chip" title="Repeats">{repeatText}</span>
              {/if}
              {#if reminder && task.remindAt && !pressing}
                <span class="chip" title={assistants ? 'When Jatayu starts' : 'Reminder'}>
                  <Icon name="bell" size={11} weight={1.7} />
                  {reminderLabel(task.remindAt)}
                </span>
              {/if}
              {#if pinned && !pressing}
                <span class="chip" title="You set this, so Jatayu won’t move it"> Locked </span>
              {/if}
              {#if assistants && !pressing}
                <span class="chip" title="Jatayu does this one">
                  <span class="spark"><Icon name="sparkle" size={11} weight={1.7} /></span>Jatayu
                </span>
              {/if}
              {#if raiseWith.length > 0 && !pressing}
                <span
                  class="chip raise"
                  title="To raise with {raiseWith
                    .map((p) => p.name)
                    .join(', ')} at your next meeting"
                >
                  <Icon name="people" size={11} weight={1.7} />
                  {raiseWith[0]!.name}{raiseWith.length > 1 ? ` +${raiseWith.length - 1}` : ''}
                </span>
              {/if}
              {#if tagText}
                <span class="chip" title={task.tags.map((t) => `#${t}`).join(' ')}>{tagText}</span>
              {/if}
            </span>
          {/if}
        </button>
      {/if}

      <!-- On hover, or when the keyboard is in the row: the things done to a
         task often enough to be worth one click rather than a right-click. -->
      <div class="actions" class:held={menu.at !== null && menuOwner.id === task.id}>
        {#if start && !phone.on && !today}
          <button class="btn btn-sm act start" onclick={start.run}>
            <Icon name="play" size={12} filled />
            {start.label}
          </button>
        {/if}
        <IconButton
          class="act"
          size="small"
          icon="pencil"
          label="Rename"
          onclick={() => (renaming = true)}
        />
        {#if depth === 0}
          <IconButton
            class="act"
            size="small"
            icon="plus"
            label="Add a subtask"
            onclick={() => (adding = true)}
          />
        {/if}
        <IconButton
          class="act"
          size="small"
          icon="more"
          label="More actions"
          menu
          data-menu-trigger
          onclick={(e: MouseEvent) =>
            menu.at && menuOwner.id === task.id ? menu.close() : openMenu(e)}
        />
      </div>

      {#if progress[1] > 0}
        <button
          class="disclose"
          class:open
          aria-label="{open ? 'Hide' : 'Show'} subtasks, {progress[0]} of {progress[1]} done"
          aria-expanded={open}
          onclick={() => todo.toggleExpanded(task.id)}
        >
          <!-- The dial rather than the fraction, for the reason in
             `ProgressPie`: "2/5" is read and a filled circle is seen. The
             numbers stay beside it, because a dial cannot tell you that the
             five are five. -->
          <span class="pie">
            <ProgressPie
              done={progress[0]}
              total={progress[1]}
              size={14}
              color={project?.color ?? 'var(--journal-accent, var(--accent))'}
            />
          </span>
          <span class="progress">{progress[0]}/{progress[1]}</span>
          <Icon name="chevron" size={13} weight={1.8} />
        </button>
      {/if}

      <!-- What is for today is one press away, with nothing to hover over. -->
      {#if start && today}
        <button class="btn btn-sm start" onclick={start.run}>
          <Icon name="play" size={12} filled />
          {start.label}
        </button>
      {/if}
    </div>
  </SwipeRow>

  {#if replaceProposal}
    <!-- The proposed after-image, directly under the row it would replace.
         No `children`: the caption alone says what changed ("Update task:
         …"), and opening it is what shows the whole draft. -->
    <div class="replace-ghost">
      <ProposalGhost
        proposal={replaceProposal}
        color={project?.color}
        onopen={() => todo.openProposal(replaceProposal)}
      />
    </div>
  {/if}

  {#if deleteProposal}
    <!-- A suggestion to delete it, as a row of its own under the task: said
         in words, with the reason and the two answers. -->
    <div class="replace-ghost">
      <ProposalGhost proposal={deleteProposal}>Delete this task?</ProposalGhost>
    </div>
  {/if}

  <!-- `node.children.length` and not just `open`: subtasks are expanded by
       default now, so a task with none would otherwise draw an empty
       disclosure containing nothing but its own "Add a subtask" row -- a
       permanent second line under every task in the list. The button is
       still there on hover, at the end of the row. -->
  {#if (open && node.children.length > 0) || adding}
    <div class="kids">
      {#each node.children as child (child.task.id)}
        <Self node={child} depth={depth + 1} {section} />
      {/each}
      {#if adding}
        <div class="subadd">
          <QuickAdd
            parentId={task.id}
            placeholder="Add a subtask"
            autofocus
            compact
            onclose={() => (adding = false)}
          />
        </div>
      {:else}
        <!-- Its own row in the arrow-key sequence, which is what it looks
             like: arrowing down past the last subtask lands here. Without a
             marker it is a control inside the list that the roving tabindex
             does not own, and so a second tab stop for every expanded task. -->
        <button class="addsub-inline" data-row="{task.id}:add" onclick={() => (adding = true)}>
          <Icon name="plus" size={12} weight={1.8} /> Add a subtask
        </button>
      {/if}
    </div>
  {/if}
</div>

{#if confirming}
  <ConfirmDialog
    title={'Delete “' + (task.title || 'this task') + '”?'}
    detail={progress[1] > 0
      ? `Its ${plural(progress[1], 'subtask')} and booked time go with it. You can restore them from Recently deleted.`
      : 'Its booked time goes with it. You can restore it from Recently deleted.'}
    confirmLabel="Delete task"
    onconfirm={() => {
      confirming = false
      void todo.remove(task.id)
    }}
    oncancel={() => (confirming = false)}
  />
{/if}

<style>
  .wrap {
    padding-left: calc(var(--depth) * 28px);
  }

  /* The card, its hover and the open one's tint are the shared `.list-row`
     in app.css. Not its inset, though: `TaskList` already pads the column,
     which is what lines a task up with the capture line and the section
     headings above it, and a second inset on top would push every row in
     past both. */
  .row {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    width: auto;
    margin-inline: 0;
    padding: var(--sp-2) var(--sp-2);
    container: taskrow / inline-size;
  }

  /* In the gutter to the left of the tick, so showing it moves nothing. */
  .grip {
    position: absolute;
    left: -14px;
    top: calc(var(--sp-2) + 2px);
    display: flex;
    color: var(--fg-faint);
    cursor: grab;
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  .row:hover .grip {
    opacity: 1;
  }

  .row.lifted {
    opacity: 0.45;
  }
  /* A line where it would land beside, a wash where it would land onto. */
  .row.drop-before::before,
  .row.drop-after::after {
    content: '';
    position: absolute;
    left: var(--sp-2);
    right: 0;
    height: 2px;
    border-radius: 1px;
    background: var(--accent);
    pointer-events: none;
  }
  .row.drop-before::before {
    top: -1px;
  }
  .row.drop-after::after {
    bottom: -1px;
  }
  .row.drop-into {
    background: color-mix(in oklab, var(--accent) 12%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in oklab, var(--accent) 45%, transparent);
  }

  .tick {
    display: flex;
    flex: none;
    margin-top: 1px;
    border-radius: 50%;
    transition: scale var(--fast) var(--ease);
  }
  .tick:hover {
    scale: 1.08;
  }
  /* The ring, filled from its centre and then ticked when the task is done. */
  .ring {
    position: relative;
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    box-sizing: border-box;
    border: 1.5px solid var(--fg-subtle);
    border-radius: 50%;
    transition: border-color 180ms var(--ease);
  }
  .tick:hover .ring {
    border-color: var(--accent);
  }
  .tick.p-high .ring,
  .tick.p-urgent .ring {
    border-width: 2px;
    border-color: var(--warning);
  }
  .tick.p-urgent .ring::after {
    content: '';
    position: absolute;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--warning);
  }
  .ring::before {
    content: '';
    position: absolute;
    inset: -2px;
    border-radius: 50%;
    background: var(--accent);
    scale: 0;
    transition: scale 180ms var(--ease);
  }
  .ring svg {
    position: absolute;
    z-index: 1;
    width: 16px;
    height: 16px;
    fill: none;
    stroke: var(--fg-on-accent);
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-dasharray: 12;
    stroke-dashoffset: 12;
    opacity: 0;
    transition:
      stroke-dashoffset 140ms var(--ease),
      opacity 0s 140ms;
  }
  .tick.on .ring {
    border-color: var(--accent);
  }
  .tick.on .ring::before {
    scale: 1;
  }
  .tick.on .ring::after {
    display: none;
  }
  .tick.on .ring svg {
    stroke-dashoffset: 0;
    opacity: 1;
    transition:
      stroke-dashoffset 140ms var(--ease) 180ms,
      opacity 0s 180ms;
  }
  @media (prefers-reduced-motion: reduce) {
    .ring,
    .ring::before,
    .ring svg,
    .tick.on .ring svg {
      transition: none;
    }
  }

  .body {
    flex: 1;
    min-width: 0;
    text-align: left;
    color: inherit;
  }

  .title {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-base);
    line-height: var(--leading-snug);
    color: var(--fg);
  }
  .titletext {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Finished work stays legible -- it is the record of what you did -- but
     stops competing with what is left. */
  .titletext {
    transition: color 200ms var(--ease);
  }
  .row.done .titletext {
    color: var(--fg-subtle);
    text-decoration: line-through;
  }
  .rename {
    width: 100%;
    margin: -2px 0 -2px -5px;
    padding: 1px 4px;
    border: 1px solid var(--accent);
    border-radius: var(--radius-sm);
    background: var(--bg-raised);
    color: var(--fg);
    font-size: var(--text-base);
    line-height: var(--leading-snug);
    outline: none;
  }

  .row.cancelled .titletext {
    color: var(--fg-subtle);
    text-decoration: line-through;
  }

  /* The facts as plain text with a dot between them: only what is late or
     waiting is coloured. */
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    margin-top: 2px;
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    white-space: nowrap;
  }
  /* After a fact and not before the next, so a line that wraps does not
     begin with a dot. */
  .chip:not(:last-child)::after {
    content: '·';
    margin-inline: 2px 6px;
  }
  .chip.state {
    color: var(--fg-muted);
    font-weight: 500;
  }
  .chip.state.blocked,
  .chip.due.warn {
    color: var(--warning);
  }
  .chip.due.late,
  .chip.due.urgent {
    color: var(--danger);
  }
  /* A quiet mark after the title: filing has something to ask in the panel. */
  .ask {
    display: inline-flex;
    margin-left: var(--sp-1);
    color: var(--wing-ink);
    vertical-align: -1px;
  }
  .chip.project {
    cursor: pointer;
  }
  .chip.project:hover {
    color: var(--fg);
    text-decoration: underline;
  }
  .spark {
    display: flex;
    color: var(--wing-ink);
  }
  /* What is in a session, cut short rather than wrapping the row. */
  .chip.session {
    max-width: min(22rem, 100%);
    min-width: 0;
  }
  .chip.session .sumtext {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .chip.session .test {
    font-weight: 600;
  }
  /* With room, the facts stand at the end of the title's own line. */
  @container taskrow (min-width: 720px) {
    .body.desk {
      display: flex;
      flex-wrap: wrap;
      align-items: baseline;
      column-gap: var(--sp-3);
    }
    /* A long title has the line to itself, and the facts go under it whole. */
    .body.desk .title {
      flex: 1 1 auto;
      max-width: 100%;
    }
    .body.desk .meta {
      margin-top: 0;
      font-size: var(--text-xs);
    }
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--dot);
  }

  .disclose {
    display: flex;
    align-items: center;
    gap: 3px;
    flex: none;
    margin-top: 1px;
    padding: 2px 5px;
    border-radius: var(--radius-sm);
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .disclose:hover {
    background: var(--bg-active);
    color: var(--fg);
  }
  /* One chevron, rotated, rather than two glyphs that could drift apart. */
  .disclose :global(svg) {
    transition: rotate var(--fast) var(--ease);
  }
  .disclose.open :global(svg) {
    rotate: 90deg;
  }

  /* The row's buttons appear on hover: useful, and not worth a permanent
     column of icons down the list. They take no room of their own, so the
     facts reach the row's edge; while they show, the title is cut shorter and
     the facts beside it move in, so nothing is under a button. Kept while the row's own menu is open, so the button that opened it
     does not vanish from under it. */
  .actions {
    display: flex;
    flex: none;
    justify-content: flex-end;
    gap: 1px;
    width: 0;
    margin: -1px 0 -1px -10px;
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  .row:hover .actions,
  .row:focus-within .actions,
  .actions.held {
    opacity: 1;
  }
  .row.lifted .actions {
    opacity: 0;
  }
  /* Room for the three buttons; a subtask has two. */
  .wrap {
    --start: 0px;
    --acts: calc(88px + var(--start));
  }
  .wrap.sub {
    --acts: calc(60px + var(--start));
  }
  .wrap.starts {
    --start: 72px;
  }
  .start {
    flex: none;
    white-space: nowrap;
  }
  .row:hover .body.desk .titletext,
  .row:focus-within .body.desk .titletext,
  .row:has(.actions.held) .body.desk .titletext {
    max-width: calc(100% - var(--acts));
  }
  /* Where the facts stand on the title's line they move in by the same room.
     What one gives the other takes, so the line breaks where it did and the
     row keeps its height. */
  @container taskrow (min-width: 720px) {
    .row:hover .body.desk .title,
    .row:focus-within .body.desk .title,
    .row:has(.actions.held) .body.desk .title {
      min-width: 0;
      margin-right: calc(-1 * var(--acts));
    }
    .row:hover .body.desk .meta,
    .row:focus-within .body.desk .meta,
    .row:has(.actions.held) .body.desk .meta {
      margin-right: var(--acts);
    }
  }
  /* No taller than the row's one line. */
  .actions :global(.act) {
    margin-block: -3px;
  }

  .replace-ghost {
    margin: 2px 0 var(--sp-2) 36px;
  }

  .kids {
    padding: 2px 0 var(--sp-2);
  }
  .subadd {
    padding: 2px 0 0 28px;
  }

  .addsub-inline {
    display: flex;
    align-items: center;
    gap: 5px;
    margin-left: 28px;
    padding: 3px var(--sp-2);
    border-radius: var(--radius-sm);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .addsub-inline:hover {
    background: var(--bg-hover);
    color: var(--fg-muted);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* The title is the loud thing; under it one quiet line of plain text, and
     a hairline between rows that starts under the title, as the Feed's and
     Mail's rows do. A row is a finger tall: its controls reach past its
     padding instead of making it taller. */
  :global([data-phone]) .wrap {
    padding-left: calc(var(--depth) * 20px);
  }
  :global([data-phone]) .row {
    gap: var(--sp-2);
    min-height: 44px;
    padding-block: var(--sp-2);
    border-radius: 0;
  }
  :global([data-phone]) .row::after {
    content: '';
    position: absolute;
    left: 44px;
    right: 0;
    bottom: 0;
    height: 1px;
    background: var(--border);
    pointer-events: none;
  }
  :global([data-phone]) .row.list-row:active {
    background: var(--bg-hover);
  }
  /* Where a carried row would land, over the hairline drawn above. */
  :global([data-phone]) .row.drop-after::after {
    left: var(--sp-2);
    bottom: -1px;
    height: 2px;
    background: var(--accent);
  }
  :global([data-phone]) .tick {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    margin: -9px -6px -9px -10px;
  }
  /* The press that opens the task reaches the whole of the row's height, not
     only the lines of text in it. */
  :global([data-phone]) .body {
    margin-block: -8px;
    padding-block: 8px;
    min-height: 44px;
  }
  :global([data-phone]) .title {
    min-height: 26px;
  }
  :global([data-phone]) .titletext {
    white-space: normal;
    overflow-wrap: anywhere;
  }
  /* A step of the job above it: lighter than the task itself. */
  :global([data-phone]) .wrap.sub .titletext {
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  :global([data-phone]) .grip {
    display: none;
  }

  /* One line, never two: what is least important is cut, tags first. */
  .line {
    display: flex;
    align-items: center;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
    color: var(--fg-subtle);
  }
  .part {
    display: flex;
    flex: none;
    align-items: center;
    min-width: 0;
  }
  .part + .part::before {
    content: '·';
    flex: none;
    margin-inline: 6px;
  }
  .part.due.late,
  .part.due.urgent {
    color: var(--danger);
  }
  .part.due.warn,
  .part.state.blocked {
    color: var(--warning);
  }
  .part.state.doing {
    color: var(--fg-muted);
    font-weight: 500;
  }
  .part.project {
    flex: 0 10 auto;
  }
  .part.project .dot {
    flex: none;
    margin-right: 4px;
  }
  .part.marks {
    gap: 6px;
  }
  .part.marks > span {
    display: flex;
  }
  .part.tags {
    display: block;
    flex: 0 100 auto;
  }
  .cut {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* The row's buttons are not drawn on a phone: a long press and the swipes
     reach the same menu. They stay for a screen reader and the keyboard, and
     show while one of them has focus. */
  :global([data-phone]) .actions {
    position: absolute;
    top: 0;
    right: 0;
    z-index: 2;
    width: 1px;
    height: 1px;
    margin: 0;
    overflow: hidden;
    opacity: 0;
    pointer-events: none;
  }
  :global([data-phone]) .actions:focus-within {
    width: auto;
    height: auto;
    overflow: visible;
    opacity: 1;
    pointer-events: auto;
    border-radius: var(--radius-sm);
    background: var(--bg-raised);
  }
  :global([data-phone]) .actions :global(.act:not([data-menu-trigger])) {
    display: none;
  }
  :global([data-phone]) .actions :global(.act) {
    width: 44px;
    height: 44px;
  }
  :global([data-phone]) .disclose {
    min-height: 44px;
    margin: -9px -6px -9px 0;
    padding: 0 var(--sp-2);
    font-size: var(--text-sm);
  }
  :global([data-phone]) .pie {
    display: none;
  }
  :global([data-phone]) .addsub-inline {
    min-height: 40px;
    margin-left: 44px;
    padding: 0 var(--sp-2);
  }
  :global([data-phone]) .subadd,
  :global([data-phone]) .replace-ghost {
    margin-left: 44px;
    padding-left: 0;
  }
  :global([data-phone]) .replace-ghost {
    margin-block: 0 var(--sp-2);
  }
</style>
