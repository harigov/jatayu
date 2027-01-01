<script module lang="ts">
  /** What was last seen selected, kept across visits: see the column below. */
  let seen: string | null = null
</script>

<script lang="ts">
  // The todo app's main pane: a header, the capture line, and either view.
  //
  // The quick-add bar sits *above* the list rather than at the bottom of it,
  // because it is the thing you came here to use and it should not move when
  // the list grows.

  import { untrack } from 'svelte'
  import {
    FILTER_LABELS,
    TASK_FILTERS,
    groupChoices,
    todo,
    type TaskFilter,
  } from '../../lib/todo/todo.svelte'
  import { SEP, type MenuItem } from '../../lib/ui/menu'
  import { details, phone } from '../../lib/phone/phone.svelte'
  import { purpose, UNATTRIBUTED } from '../../lib/goals/purpose.svelte'
  import { PRIORITY_LABELS } from '../../lib/todo/labels'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { toTopBar, type ListBarSpec } from '../../lib/ui/list-bar'
  import { dayHeading, formatMinutes } from '../../lib/format'
  import { api } from '../../lib/api'
  import { handle } from '../../lib/state.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import ExperimentsPane from '../goals/ExperimentsPane.svelte'
  import GoalsPane from '../goals/GoalsPane.svelte'
  import GoalProjects from '../goals/GoalProjects.svelte'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import SessionColumn from '../sessions/SessionColumn.svelte'
  import SessionsPane from '../sessions/SessionsPane.svelte'
  import QuickAdd from './QuickAdd.svelte'
  import TaskList from './TaskList.svelte'
  import TaskBoard from './TaskBoard.svelte'
  import TaskDetail from './TaskDetail.svelte'
  import DueDatePicker from './DueDatePicker.svelte'
  import ProjectNotes from './ProjectNotes.svelte'
  import TaskProposalDetail from './TaskProposalDetail.svelte'

  void todo.start()

  // ── On a phone ───────────────────────────────────────────────────────
  //
  // The list is the page, and what is opened from it -- a task, a proposed
  // task, a goal in the goals pane -- is a page laid over it, with a way back
  // (in the top bar; see `details` in `phone.svelte.ts`).
  // Whatever opens something here -- a row, a card, a menu's "Open details",
  // the goals pane -- only says which one is selected; this keeps the flag
  // true to that, and the selection true to the flag when back closes it.

  /** What is open over the list, if anything: a task, a proposal or a goal. */
  const selection = $derived(
    todo.showingGoals
      ? purpose.selected
      : todo.goal
        ? null
        : (todo.selectedTask ?? todo.selectedProposal?.id ?? null),
  )

  $effect(() => {
    const open = selection !== null
    untrack(() => (open ? details.open('todo') : details.close('todo')))
  })

  // Back, by the button or Android's: the page goes, and the selection with
  // it -- a row left selected under a closed page would be "Close details" in
  // its menu and a toggle off on its next tap.
  let wasOpen = false
  $effect(() => {
    const open = details.isOpen('todo')
    if (wasOpen && !open) {
      untrack(() => {
        if (todo.showingGoals) purpose.selected = null
        else void todo.open(null)
      })
    }
    wasOpen = open
  })

  // ── The column on the right ──────────────────────────────────────────
  //
  // A session takes it as a task does, and it belongs to whatever was pressed
  // last. One effect for both directions, so that the two cannot undo each
  // other: something newly selected shuts the session, and a session newly
  // there lets go of the selection (so Start on an open task swaps the two).
  // A selection left from before a visit elsewhere is not new.
  const column = $derived(sessions.expanded && sessions.docked)
  let had = false

  $effect(() => {
    const now = column
    const picked = selection
    untrack(() => {
      const fresh = picked !== null && picked !== seen
      const arrived = now && !had
      had = now
      seen = picked
      if (now && fresh) sessions.close()
      else if (arrived) {
        purpose.selected = null
        if (todo.selectedTask || todo.selectedProposal) void todo.open(null)
      }
    })
  })

  let capture = $state<ReturnType<typeof QuickAdd> | null>(null)
  /** The capture line has something in it, so a phone leaves it out. */
  let capturing = $state(false)

  // ── What filing did with this project ────────────────────────────────
  //
  // A new project is put under a goal or an area a second after it is saved.
  // Said here, once, where the person is looking at the project: where it
  // went, with a way back -- and, when it belongs under a goal or area that
  // does not exist yet, the question, since those are only made with a yes.

  const mark = $derived(todo.scope.kind === 'project' ? (todo.project?.filed ?? null) : null)

  /** Where filing put it, while the project still sits there. */
  const filedUnder = $derived.by(() => {
    const p = todo.project
    const o = mark?.outcome
    if (!p || o?.type !== 'filed') return null
    const into = o.into
    if (into.kind !== 'goal' && into.kind !== 'area') return null
    if (p.purpose?.type !== into.kind || p.purpose.id !== into.id) return null
    const label = purpose.describe(p.purpose)
    return label === UNATTRIBUTED ? null : label.name
  })

  const asked = $derived(mark?.outcome.type === 'ask' ? mark.outcome.new : null)

  let answering = $state(false)

  /** Take it back: the project is left unfiled, and `filed` stops it being filed again. */
  async function undoFiling() {
    const p = todo.project
    if (p) await todo.saveProject({ ...$state.snapshot(p), purpose: null })
  }

  async function answerAsk(accept: boolean) {
    const p = todo.project
    if (!p || answering) return
    answering = true
    try {
      await api.answerFiling({ record: { kind: 'project', id: p.id }, accept })
      // Accepting makes a goal or an area and files the project under it.
      await Promise.all([todo.refresh(), purpose.load(true)])
    } catch (e) {
      await handle(e)
    } finally {
      answering = false
    }
  }

  const HEADINGS: Record<string, string> = {
    today: 'Today',
    upcoming: 'Upcoming',
    inbox: 'Inbox',
    all: 'All tasks',
    goals: 'Goals',
  }

  const heading = $derived(
    todo.scope.kind === 'project'
      ? (todo.project?.name ?? 'Project')
      : (HEADINGS[todo.scope.kind] ?? 'Tasks'),
  )

  const GROUPS = $derived(groupChoices(purpose.enabled))

  // Three views for what people look for, the rest behind one row in the
  // Filter menu. A rare status that is the active one is said as a filter in
  // force, so the bar still says what the list is showing.
  const MAIN_FILTERS: TaskFilter[] = ['open', 'done', 'all']
  const MORE_FILTERS = TASK_FILTERS.filter((f) => !MAIN_FILTERS.includes(f))
  const moreOn = $derived(MORE_FILTERS.includes(todo.statusFilter))

  const statusItems = (filters: TaskFilter[]): MenuItem[] =>
    filters.map((f) => ({
      label: FILTER_LABELS[f],
      hint: String(todo.countFor(f)),
      checked: todo.statusFilter === f,
      run: () => todo.setStatusFilter(f),
    }))

  const overdue = $derived(todo.tasks.filter((t) => todo.overdue(t)).length)
  /** A list cut by due date has an Overdue heading, which says it already. */
  const headed = $derived(
    !(todo.effectiveView === 'board' && todo.boardable) && todo.groupBy === 'due',
  )

  /** The one-line summary in the header: what is left, and what it cost. */
  const summary = $derived.by(() => {
    // Beside a pointer the tabs count what is open, and a group by due date
    // what is overdue: the line says what neither does.
    const open = todo.tasks.filter((t) => t.status !== 'done' && t.status !== 'cancelled').length
    const bits = phone.on
      ? [`${open} open`]
      : todo.scope.kind === 'today'
        ? [dayHeading(new Date())]
        : []
    if (overdue > 0 && (phone.on || !headed)) bits.push(`${overdue} overdue`)
    const estimated = todo.tasks
      .filter((t) => t.status !== 'done' && t.status !== 'cancelled')
      .reduce((sum, t) => sum + (t.estimateMinutes ?? 0), 0)
    // A phone's line has no room for it after two counts; each row has its own.
    if (estimated > 0 && !(phone.on && overdue > 0)) {
      bits.push(`${formatMinutes(estimated)} estimated`)
    }
    return bits.join(' · ')
  })

  /**
   * How much of what is in scope is finished, as a dial beside the heading.
   *
   * Over every loaded task rather than over what the filter is showing: the
   * point of the dial is to answer "how far through this am I", and a filter
   * set to "Done" would otherwise report every project as complete.
   */
  const done = $derived(todo.tasks.filter((t) => t.status === 'done').length)
  const counted = $derived(todo.tasks.filter((t) => t.status !== 'cancelled').length)

  /** The tags in scope, most used first, for the tag filter. */
  const tags = $derived(
    [...new Set(todo.tasks.flatMap((t) => t.tags))].sort((a, b) => a.localeCompare(b)),
  )

  // ── The list bar ─────────────────────────────────────────────────────
  //
  // One spec for the header over the list: beside a pointer it is drawn by
  // `ListBar`, on a phone it is the top bar. The capture line stays under it
  // as page content, and the main action puts the cursor in it.

  const filterMenu = (): MenuItem[] => [
    {
      label: 'Priority',
      icon: 'flag',
      checked: todo.priorityFilter !== null,
      items: [
        {
          label: 'Any priority',
          checked: todo.priorityFilter === null,
          run: () => (todo.priorityFilter = null),
        },
        ...todo.usedPriorities.map((p) => ({
          label: PRIORITY_LABELS[p],
          checked: todo.priorityFilter === p,
          run: () => (todo.priorityFilter = p),
        })),
      ],
    },
    ...(tags.length > 0
      ? [
          {
            label: 'Tag',
            icon: 'tag' as const,
            checked: todo.tagFilter !== null,
            items: [
              {
                label: 'Any tag',
                checked: todo.tagFilter === null,
                run: () => (todo.tagFilter = null),
              },
              ...tags.map((tag) => ({
                label: tag,
                checked: todo.tagFilter === tag,
                run: () => (todo.tagFilter = tag),
              })),
            ],
          },
        ]
      : []),
    SEP,
    { label: 'Status', checked: moreOn, items: statusItems(MORE_FILTERS) },
  ]

  /** What is narrowing the list besides the search and the three views. */
  const active = $derived(
    [
      moreOn && {
        id: 'status',
        label: FILTER_LABELS[todo.statusFilter],
        clear: () => todo.setStatusFilter('open'),
      },
      todo.priorityFilter && {
        id: 'priority',
        label: `${PRIORITY_LABELS[todo.priorityFilter]} priority`,
        clear: () => (todo.priorityFilter = null),
      },
      todo.tagFilter && {
        id: 'tag',
        label: `#${todo.tagFilter}`,
        clear: () => (todo.tagFilter = null),
      },
    ].filter((a) => !!a),
  )

  const listSpec = $derived<ListBarSpec>({
    title: heading,
    detail:
      [summary, counted > 0 && todo.project ? `${done}/${counted} done` : '']
        .filter(Boolean)
        .join(' · ') || undefined,
    views: MAIN_FILTERS.map((f) => ({
      id: f,
      label: FILTER_LABELS[f],
      count: todo.countFor(f),
      on: todo.statusFilter === f,
      run: () => todo.setStatusFilter(f),
    })),
    viewsLabel: 'Status',
    filter: filterMenu,
    active,
    clear: () => todo.clearFilters(),
    // Ordering by due, priority or created would need the store to sort
    // within a group, which it does not yet; only the grouping is offered.
    sort:
      todo.effectiveView === 'list'
        ? {
            name: 'Group',
            label: GROUPS.find((g) => g.id === todo.groupBy)?.label ?? '',
            menu: () => [
              { kind: 'heading', label: 'Group by' },
              ...GROUPS.map((g) => ({
                label: g.label,
                checked: todo.groupBy === g.id,
                run: () => todo.setGroupBy(g.id),
              })),
            ],
          }
        : undefined,
    layout: todo.boardable
      ? {
          id: 'layout',
          label: todo.effectiveView === 'board' ? 'Show as a list' : 'Show as a board',
          icon: todo.effectiveView === 'board' ? 'list' : 'board',
          run: () => todo.setView(todo.effectiveView === 'board' ? 'list' : 'board'),
        }
      : undefined,
    main: {
      id: 'add',
      label: todo.project ? `Add to ${todo.project.name}` : 'Add a task',
      icon: 'plus',
      run: () => todo.focusCapture(),
    },
  })

  /** A project's own mark goes before its name beside a pointer; a phone's
   *  bar has a place for it. */
  const deskSpec = $derived<ListBarSpec>(
    todo.project ? { ...listSpec, title: `${todo.project.icon} ${heading}` } : listSpec,
  )

  // Goals have a bar of their own: `GoalsPane`, `GoalProjects`, and the list
  // of experiments, `ExperimentsPane`. So has the page of sessions.
  inTopBar(() =>
    todo.showingGoals ||
    todo.goal ||
    todo.scope.kind === 'experiments' ||
    todo.scope.kind === 'sessions'
      ? null
      : { ...toTopBar(listSpec), mark: todo.project?.icon },
  )

  // Lend the capture line to the store, so Ctrl/Cmd N and the tray's "add a
  // task" can put the cursor in it without holding a reference to this
  // component. Retired on unmount: a request that arrives while the journal
  // is on screen has to wait for the next mount, not focus a dead input.
  $effect(() => {
    todo.bindCapture(() => {
      // A `bind:this` component instance is `any` to typescript-eslint,
      // which cannot resolve types through a `.svelte` import the way
      // svelte-check does -- and that checker does verify this call.
      // eslint-disable-next-line @typescript-eslint/no-unsafe-call
      capture?.focus()
    })
    return () => todo.bindCapture(null)
  })
</script>

<!-- Goals are not tasks, so what they get is not a task list: no capture line
     for a task, no status chips, no board, and a detail rail of their own. It
     replaces the whole of this app's pane rather than being a branch inside
     it, because `.pane` is a *column* -- a rail rendered in there would sit
     under the list rather than beside it. -->
{#if todo.showingGoals}
  <main class="todo" class:layered={phone.on && details.isOpen('todo')}>
    <GoalsPane />
    {#if column}<SessionColumn />{/if}
  </main>
{:else if todo.scope.kind === 'experiments'}
  <!-- Every experiment, across goals; a row opens its goal. -->
  <main class="todo">
    <ExperimentsPane />
    {#if column}<SessionColumn />{/if}
  </main>
{:else if todo.goal}
  <!-- One goal: the projects filed under it, as a project is its tasks. -->
  <main class="todo">
    <GoalProjects id={todo.goal} />
    {#if column}<SessionColumn />{/if}
  </main>
{:else if todo.scope.kind === 'sessions'}
  <main class="todo">
    <SessionsPane />
    {#if column}<SessionColumn />{/if}
  </main>
{:else}
  <main class="todo" class:layered={phone.on && details.isOpen('todo')}>
    <!-- A board fills the pane; a list is one column under its title. -->
    <div class="pane" class:column-page={!(todo.effectiveView === 'board' && todo.boardable)}>
      <!-- A phone has this as its top bar: `inTopBar`, above. -->
      <ListBar spec={deskSpec} />

      {#if filedUnder}
        <p class="filing">
          <span>Jatayu filed this under {filedUnder}.</span>
          <button class="linkbtn" onclick={() => void undoFiling()}>Undo</button>
        </p>
      {:else if asked}
        <div class="filing ask" role="group" aria-label="Where this project could go">
          <span>
            {#if asked.kind === 'goal'}
              Create a goal “{asked.title}” in {purpose.area(asked.areaId)?.name ??
                'one of your areas'} for this project?
            {:else if asked.kind === 'goalInNewArea'}
              Create the goal “{asked.title}” and the area “{asked.areaName}” for this project?
            {:else if asked.kind === 'area'}
              Create an area “{asked.name}” for this project?
            {/if}
          </span>
          <button
            class="btn btn-sm btn-outline"
            disabled={answering}
            onclick={() => answerAsk(true)}
            >{asked.kind === 'area' ? 'Create area' : 'Create goal'}</button
          >
          <button class="btn btn-sm" disabled={answering} onclick={() => answerAsk(false)}
            >Dismiss</button
          >
        </div>
      {/if}

      {#if todo.project}
        {#key todo.project.id}<ProjectNotes project={todo.project} />{/key}
      {/if}

      <div class="bar tucked" class:out={capturing}>
        <QuickAdd
          bind:this={capture}
          bind:holding={capturing}
          placeholder={todo.project ? `Add to ${todo.project.name}` : 'Add a task'}
        />
      </div>

      {#if todo.effectiveView === 'board' && todo.boardable}
        <TaskBoard />
      {:else}
        <TaskList />
      {/if}
    </div>

    {#if column}
      <SessionColumn />
    {:else if todo.selectedProposal}
      <!-- Its action pane carries its close; a phone puts it over the list. -->
      <div class="proposalpage">
        <TaskProposalDetail proposal={todo.selectedProposal} />
      </div>
    {:else}
      <TaskDetail />
    {/if}
  </main>
{/if}

{#if todo.wantsDue}
  <DueDatePicker taskId={todo.wantsDue} onclose={() => (todo.wantsDue = null)} />
{/if}

<style>
  .todo {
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

  .bar {
    padding: 0 var(--page-pad) var(--sp-1);
    flex: none;
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* The page for what is opened is laid over the list, which is hidden, not
     taken away, so it is as it was -- scrolled to the same place -- when the
     page is put away. */
  :global([data-phone]) .todo {
    position: relative;
  }
  :global([data-phone]) .todo.layered > :global(.pane) {
    visibility: hidden;
  }
  /* Not a box of its own on a desktop: the rail stays the flex item it was. */
  .proposalpage {
    display: contents;
  }
  :global([data-phone]) .proposalpage {
    position: absolute;
    inset: 0;
    z-index: 3;
    display: flex;
    background: var(--stage);
  }
  :global([data-phone]) .proposalpage > :global(.detail) {
    flex: 1;
    width: auto;
    min-width: 0;
    border-left: none;
  }

  :global([data-phone]) .pane {
    padding-top: var(--sp-2);
  }
  :global([data-phone]) .bar {
    padding: var(--sp-1) var(--sp-4) var(--sp-2);
  }

  /* A phone on its side: what filing said about a project, and the line to
     add a task while it is out, would fill most of a short screen, so they
     scroll away with the tasks rather than standing over them. */
  @media (max-height: 500px) {
    :global([data-phone]) .pane {
      overflow-y: auto;
    }
    :global([data-phone]) .pane > :global(*) {
      flex: none;
    }
    :global([data-phone]) .pane :global(.scroll.list) {
      overflow: visible;
      min-height: auto;
    }
    /* A board's columns scroll by themselves, so it needs a height. */
    :global([data-phone]) .pane :global(.scroll.board) {
      height: 100%;
    }
  }

  .filing {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    margin: 0;
    padding: var(--sp-1) var(--page-pad);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .filing.ask {
    padding-block: var(--sp-2);
  }
  .linkbtn {
    border: none;
    background: none;
    padding: 0;
    color: var(--accent);
    font: inherit;
    cursor: pointer;
  }
  .linkbtn:hover {
    text-decoration: underline;
  }
</style>
