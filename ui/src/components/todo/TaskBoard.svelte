<script lang="ts">
  // The board view: one column per status, cards in manual order.
  //
  // Only top-level tasks are cards. A subtask is a step inside one piece of
  // work, and giving it its own card would mean a board where "Pack the
  // study" sits in Doing while three of its own steps sit in four other
  // columns -- which tells you less than the progress pill on the parent
  // does.
  //
  // Dragging uses the platform's own drag and drop rather than pointer
  // events: it gives the drag image, the cursor and the escape-to-cancel for
  // free, all of which would otherwise have to be rebuilt badly. That is a
  // mouse's; a finger holds a card and moves it (`hold-drag.ts`), below.

  import { todo } from '../../lib/todo/todo.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { friendlyDate, formatMinutes } from '../../lib/format'
  import { menu } from '../../lib/ui/menu.svelte'
  import { holdDrag, nudge, type HoldDrag } from '../../lib/ui/hold-drag'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { taskMenu } from '../../lib/shell/menus'
  import { proposals, recordAs } from '../../lib/assistant/proposals.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import TaskGhostRow from './TaskGhostRow.svelte'
  import QuickAdd from './QuickAdd.svelte'
  import type { Task, TaskStatus } from '../../lib/types'
  import {
    STATUS_LABELS as LABELS,
    PRIORITY_LABELS,
    deadlineTitle,
    deadlineTone,
  } from '../../lib/todo/labels'

  /** Pending task-create proposals for one column, at its foot. Never counted
   *  in the column's own total -- a ghost is not yet a card. */
  function ghostsFor(status: TaskStatus) {
    return todo.ghostTasks.filter((p) => recordAs(p, 'task')?.status === status)
  }

  // Every ghost across every column is "on screen" the moment the board is,
  // since the board (unlike the list) never scrolls a column out of view.
  const allGhosts = $derived(todo.columns.flatMap((s) => ghostsFor(s)))
  $effect(() => {
    if (allGhosts.length > 0) void proposals.markSeen(allGhosts)
  })

  let dragging = $state<Task | null>(null)
  /** Where the card would land: the column and the slot within it. */
  let over = $state<{ status: TaskStatus; index: number } | null>(null)
  let adding = $state<TaskStatus | null>(null)

  // ── On a phone ───────────────────────────────────────────────────────
  //
  // The columns are a strip, one to a screen, that snaps; which one is showing
  // is the tab that is lit, and a tab is also how to get to another.

  let strip = $state<HTMLElement | null>(null)
  let tabs = $state<HTMLElement | null>(null)
  let showing = $state(0)

  $effect(() => {
    tabs?.children[showing]?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  })

  function onStrip() {
    if (strip) showing = Math.round(strip.scrollLeft / Math.max(1, strip.clientWidth))
  }

  function showColumn(i: number) {
    strip?.scrollTo({ left: i * strip.clientWidth, behavior: 'smooth' })
  }

  function start(e: DragEvent, task: Task) {
    dragging = task
    if (!e.dataTransfer) return
    e.dataTransfer.effectAllowed = 'move'
    // Some payload is required or Firefox refuses to start the drag at all.
    e.dataTransfer.setData('text/plain', task.id)
  }

  /**
   * Which slot the pointer is nearest, by asking the cards where they are.
   *
   * Measuring rather than tracking per-card `dragenter` events: the events
   * fire in an order that depends on how fast the pointer moved, and the
   * geometry does not.
   */
  function slotAt(column: HTMLElement, y: number): number {
    const cards = [...column.querySelectorAll<HTMLElement>('[data-card]')]
    let index = 0
    for (const card of cards) {
      if (card.dataset.card === dragging?.id) continue
      const box = card.getBoundingClientRect()
      if (y > box.top + box.height / 2) index += 1
    }
    return index
  }

  function moveOver(e: DragEvent, status: TaskStatus) {
    if (!dragging) return
    e.preventDefault()
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move'
    over = { status, index: slotAt(e.currentTarget as HTMLElement, e.clientY) }
  }

  async function drop(e: DragEvent, status: TaskStatus) {
    e.preventDefault()
    await land(status)
  }

  /** Put the card being dragged into `status`, where the slot is. */
  async function land(status: TaskStatus) {
    const task = dragging
    const at = over
    dragging = null
    over = null
    if (!task) return
    await todo.move(task.id, status, at?.status === status ? at.index : 0)
  }

  // ── A card carried by a finger ───────────────────────────────────────
  //
  // Held, it comes up as a copy under the finger. Near the strip's left or
  // right edge the board turns to the next column, and near the top or foot of
  // a column its cards go by: not `holdDrag`'s own scrolling, which would stay
  // with the column the card came from.

  /** How near the side of the strip, and how long there, before it turns. */
  const EDGE = 28
  const TURN_MS = 600

  let copy: HTMLElement | null = null
  let grab = { x: 0, y: 0 }
  /** Where the finger is, once it has moved: until then nothing goes by. */
  let finger: { x: number; y: number } | null = null
  let edgeSince = 0
  let ticking: ReturnType<typeof setInterval> | undefined

  function place(x: number, y: number) {
    if (copy) copy.style.transform = `translate3d(${x - grab.x}px, ${y - grab.y}px, 0)`
  }

  function columnAt(x: number, y: number) {
    return document.elementFromPoint(x, y)?.closest<HTMLElement>('[data-status]') ?? null
  }

  function aim(x: number, y: number) {
    const column = columnAt(x, y)
    if (!column) {
      over = null
      return
    }
    const status = column.dataset.status as TaskStatus
    const index = slotAt(column, y)
    if (over?.status !== status || over.index !== index) over = { status, index }
  }

  function tick() {
    if (!finger || !strip) return
    const { x, y } = finger
    const box = strip.getBoundingClientRect()
    const way = x < box.left + EDGE ? -1 : x > box.right - EDGE ? 1 : 0
    const now = performance.now()
    if (way === 0) edgeSince = 0
    else if (!edgeSince) edgeSince = now
    else if (now - edgeSince > TURN_MS) {
      showColumn(showing + way)
      edgeSince = now
    }
    const cards = columnAt(x, y)?.querySelector<HTMLElement>('.cards')
    if (cards) {
      const r = cards.getBoundingClientRect()
      cards.scrollTop += nudge(y, r.top, r.bottom)
    }
    aim(x, y)
  }

  function putDown() {
    clearInterval(ticking)
    copy?.remove()
    copy = null
    finger = null
    edgeSince = 0
  }

  const carrying: HoldDrag = {
    hold: true,
    scrolls: () => null,
    lift: (from, x, y) => {
      const card = from.closest<HTMLElement>('[data-card]')
      const task = todo.tasks.find((t) => t.id === card?.dataset.card)
      if (!card || !task) return false
      const box = card.getBoundingClientRect()
      copy = card.cloneNode(true) as HTMLElement
      copy.removeAttribute('data-card')
      copy.classList.add('carried')
      copy.setAttribute('aria-hidden', 'true')
      copy.style.width = `${box.width}px`
      grab = { x: x - box.left, y: y - box.top }
      document.body.append(copy)
      place(x, y)
      dragging = task
      over = null
      ticking = setInterval(tick, 16)
      return true
    },
    move: (x, y) => {
      finger = { x, y }
      place(x, y)
      aim(x, y)
    },
    drop: (x, y) => {
      aim(x, y)
      putDown()
      // Let go over no column, it stays where it was.
      if (over) void land(over.status)
      else dragging = null
    },
    cancel: () => {
      putDown()
      dragging = null
      over = null
    },
  }

  function progress(task: Task): [number, number] {
    return todo.progressOf(task.id)
  }

  let pendingDelete = $state<Task | null>(null)

  /**
   * A card's menu is the list's menu.
   *
   * The same tasks, drawn two ways, so the actions have one definition in
   * `lib/shell/menus.ts` -- with one difference the board makes on its own: a card
   * is always a top-level task, and "add a subtask" there would add a step
   * to a piece of work whose steps the board deliberately does not draw.
   */
  function cardMenu(task: Task): MenuItem[] {
    return taskMenu(task, { reorder: 'column', onDelete: () => (pendingDelete = task) })
  }

  /** A column, where there is no card under the pointer. */
  function columnMenu(status: TaskStatus): MenuItem[] {
    return tidyMenu([
      {
        label: `Add to ${LABELS[status]}`,
        icon: 'plus',
        run: () => (adding = status),
      },
      SEP,
      { label: 'Switch to the list', icon: 'list', run: () => todo.setView('list') },
    ])
  }
</script>

{#if phone.on}
  <div class="colbar" role="tablist" aria-label="Columns" bind:this={tabs}>
    {#each todo.columns as status, i (status)}
      <button
        class="coltab"
        class:on={showing === i}
        role="tab"
        aria-selected={showing === i}
        onclick={() => showColumn(i)}
      >
        {LABELS[status]}
        <span class="tabn">{todo.column(status).length}</span>
      </button>
    {/each}
  </div>
{/if}

<!-- Where a new card is typed: under the column's heading, or on a phone,
     which has no heading, where its "Add to …" row is. -->
{#snippet adder(status: TaskStatus)}
  <div class="adder">
    <QuickAdd
      {status}
      placeholder="Add to {LABELS[status]}"
      autofocus
      compact
      onclose={() => (adding = null)}
    />
  </div>
{/snippet}

<div
  class="scroll board"
  bind:this={strip}
  data-key-list
  onscroll={phone.on ? onStrip : undefined}
  use:holdDrag={carrying}
>
  {#each todo.columns as status (status)}
    {@const cards = todo.column(status)}
    <section
      class="col"
      class:target={over?.status === status && dragging !== null}
      ondragover={(e) => moveOver(e, status)}
      ondragleave={(e) => {
        // Only when the pointer has actually left the column, not when it
        // crosses from the column into a card inside it.
        if (!e.currentTarget.contains(e.relatedTarget as Node)) over = null
      }}
      ondrop={(e) => drop(e, status)}
      oncontextmenu={(e) => menu.show(e, columnMenu(status))}
      aria-label={LABELS[status]}
      data-status={status}
    >
      <header class="colhead">
        <span class="eyebrow">{LABELS[status]}</span>
        <span class="n">{cards.length}</span>
        <IconButton
          size="small"
          icon="plus"
          label="Add to {LABELS[status]}"
          onclick={() => (adding = adding === status ? null : status)}
        />
      </header>

      {#if adding === status && !phone.on}
        {@render adder(status)}
      {/if}

      <div class="cards" use:pullToRefresh={{ refresh: () => todo.refresh() }}>
        {#each cards as task, i (task.id)}
          {#if over?.status === status && over.index === i && dragging}
            <div class="slot"></div>
          {/if}
          <article
            class="card"
            class:lifted={dragging?.id === task.id}
            class:sel={todo.selectedTask === task.id}
            data-card={task.id}
            draggable={!phone.on}
            ondragstart={(e) => start(e, task)}
            ondragend={() => {
              dragging = null
              over = null
            }}
            oncontextmenu={(e) => menu.show(e, cardMenu(task))}
          >
            <button
              class="cardbody"
              data-row={task.id}
              onclick={() => todo.open(todo.selectedTask === task.id ? null : task.id)}
            >
              <span class="title">{task.title}</span>
              {#if task.dueDate || (task.priority !== 'none' && task.priority !== 'low')}
                <span class="meta">
                  {#if task.dueDate}
                    {@const fixed = todo.isFixed(task)}
                    {@const tone = deadlineTone(task)}
                    <span
                      class="chip due"
                      class:late={todo.overdue(task)}
                      class:warn={tone === 'warning'}
                      class:urgent={tone === 'danger'}
                      title={fixed ? deadlineTitle(task) : undefined}
                    >
                      {#if fixed}<Icon name="hourglass" size={11} weight={1.7} />{/if}
                      {friendlyDate(task.dueDate)}
                    </span>
                  {/if}
                  {#if task.priority !== 'none' && task.priority !== 'low'}
                    <span
                      class="chip p-{task.priority}"
                      title="{PRIORITY_LABELS[task.priority]} priority"
                    >
                      {PRIORITY_LABELS[task.priority]}
                    </span>
                  {/if}
                </span>
              {/if}
              {#if task.estimateMinutes || task.tags.length || progress(task)[1] > 0 || (todo.scope.kind !== 'project' && todo.projectOf(task.projectId))}
                <span class="meta rest">
                  {#if todo.scope.kind !== 'project' && todo.projectOf(task.projectId)}
                    {@const home = todo.projectOf(task.projectId)}
                    <span class="chip project" style="--dot: {home?.color}">
                      <span class="pdot"></span>{home?.name}
                    </span>
                  {/if}
                  {#if task.estimateMinutes}
                    <span class="chip">{formatMinutes(task.estimateMinutes)}</span>
                  {/if}
                  {#if progress(task)[1] > 0}
                    <span class="chip">{progress(task)[0]} of {progress(task)[1]}</span>
                  {/if}
                  {#each task.tags.slice(0, 2) as tag (tag)}<span class="chip">#{tag}</span>{/each}
                </span>
              {/if}
            </button>
          </article>
        {/each}
        {#if over?.status === status && over.index >= cards.length && dragging}
          <div class="slot"></div>
        {/if}

        {#if adding === status && phone.on}
          {@render adder(status)}
        {:else if (cards.length === 0 || phone.on) && adding !== status}
          <button class="empty" onclick={() => (adding = status)}>
            <Icon name="plus" size={13} />
            {phone.on ? `Add to ${LABELS[status]}` : 'Add'}
          </button>
        {/if}

        <!-- Ghosts always sit at the foot of the column, after every real
             card -- never part of the column's own count above. -->
        {#each ghostsFor(status) as p (p.id)}
          <div class="ghost-card">
            <TaskGhostRow proposal={p} />
          </div>
        {/each}
      </div>
    </section>
  {/each}
</div>

{#if pendingDelete}
  <ConfirmDialog
    title={'Delete “' + (pendingDelete.title || 'this task') + '”?'}
    detail="Its subtasks and booked time go with it. You can restore them from Recently deleted."
    confirmLabel="Delete task"
    onconfirm={() => {
      const doomed = pendingDelete
      pendingDelete = null
      if (doomed) void todo.remove(doomed.id)
    }}
    oncancel={() => (pendingDelete = null)}
  />
{/if}

<style>
  .board {
    flex: 1;
    display: flex;
    gap: var(--sp-3);
    /* Stretch (the flex default) rather than `flex-start`: every column
       should read as one row of boxes, each as tall as the board itself,
       with its own cards scrolling inside -- not as tall as its own cards,
       which left a short column (one card) and a long one (six cards)
       sitting side by side with ragged bottoms. `.col`'s `max-height: 100%`
       below only does anything once stretch gives it a 100% to be capped
       to. */
    /* A column's own padding brings its heading to the title's left edge. */
    padding: var(--sp-2) calc(var(--sp-4) - var(--sp-1) - 1px) var(--sp-8);
    overflow-x: auto;
  }

  /* The columns share what width there is, so the five of them are all on
     show in a laptop's window; narrower than this a card is a sliver, and the
     board scrolls sideways instead. */
  .col {
    flex: 1 0 196px;
    min-width: 0;
    max-width: 300px;
    display: flex;
    flex-direction: column;
    max-height: 100%;
    padding: var(--sp-1);
    border-radius: var(--radius);
    border: 1px solid transparent;
    transition: border-color var(--fast) var(--ease);
  }
  .col.target {
    border-color: color-mix(in oklab, var(--accent) 45%, transparent);
  }

  .colhead {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) 0 var(--sp-2);
    flex: none;
  }
  /* A full-sized target in a heading no taller for it. */
  .colhead :global(.icon-button) {
    margin-block: -4px;
  }
  .n {
    flex: 1;
    font-size: var(--text-xs);
    font-weight: 500;
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .adder {
    padding: 0 2px var(--sp-2);
  }
  .cards {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    /* `flex: 1` is what makes the column's own scrollbar do the work: with
       the column now stretched to the board's height, the card list is the
       part that has to give, not the column around it. `min-height: 0`
       because a flex child's content-based minimum height otherwise wins
       over `flex: 1` and the scrollbar never appears. */
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }

  .card {
    border-radius: var(--radius);
    background: var(--bg-raised);
    border: 1px solid var(--card-line);
    border-top-color: var(--card-edge);
    cursor: grab;
    /* No resting shadow: a Done column can hold hundreds of cards, and a
       blurred shadow each is what made long lists slow to scroll. The border
       draws the card; hover changes it instead. */
    transition:
      border-color var(--fast) var(--ease),
      background var(--fast) var(--ease),
      opacity var(--fast) var(--ease);
  }
  .card:hover {
    border-color: var(--border-strong);
    background: color-mix(in oklab, var(--bg-raised) 94%, var(--fg));
  }
  .card:active {
    cursor: grabbing;
  }
  /* The card being dragged stays in place, dimmed, so the column does not
     reflow underneath the pointer while the drop target is being chosen. */
  .card.lifted {
    opacity: 0.35;
  }
  /* The copy a finger carries, over everything. */
  :global(.card.carried) {
    position: fixed;
    z-index: 80;
    top: 0;
    left: 0;
    pointer-events: none;
    box-shadow: var(--shadow-lg);
  }
  .card.sel,
  .card.sel:hover {
    border-color: var(--border-strong);
    background: var(--bg-selected);
  }

  .cardbody {
    display: block;
    width: 100%;
    padding: var(--sp-2) var(--sp-3);
    text-align: left;
  }
  .title {
    display: block;
    font-size: var(--text-base);
    line-height: var(--leading-snug);
    color: var(--fg);
  }

  /* The facts as plain text: only what is late or waiting is coloured. When
     it is due and how much it presses on one line, the rest on the next, and
     neither wraps. */
  .meta {
    display: flex;
    gap: 6px;
    margin-top: var(--sp-1);
    overflow: hidden;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .meta.rest {
    margin-top: 1px;
  }
  .chip {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 4px;
    white-space: nowrap;
  }
  .chip + .chip::before {
    content: '·';
    margin-right: 2px;
    color: var(--fg-subtle);
  }
  .chip.due.late,
  .chip.due.urgent {
    color: var(--danger);
  }
  .chip.due.warn,
  .chip.p-high,
  .chip.p-urgent {
    color: var(--warning);
  }
  .pdot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--dot);
  }
  /* Where the card would land. A line, not a gap: a gap would make every
     other card move while you are still deciding. */
  .slot {
    height: 2px;
    margin: -1px 0;
    border-radius: 2px;
    background: var(--accent);
  }

  .empty {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 34px;
    border-radius: var(--radius);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .empty:hover {
    color: var(--fg-muted);
    background: var(--bg-hover);
  }

  .ghost-card {
    display: flex;
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* The board as a strip of columns, one to a screen, that snaps -- six
     columns side by side would each be a sliver -- under a row of tabs that
     say which is showing and go to another. A card is moved to another column
     by its status, in its page or its menu, or held and carried to the side of
     the screen. Each column scrolls by itself, as tall as the board, so a short
     one is not blank for a long one having been scrolled. */
  .colbar {
    display: flex;
    flex: none;
    padding: 0 var(--sp-2) var(--sp-2);
    overflow-x: auto;
    scrollbar-width: none;
    overscroll-behavior-x: contain;
  }
  .colbar::-webkit-scrollbar {
    display: none;
  }
  .coltab {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: var(--sp-1);
    min-height: 40px;
    padding: 0 10px;
    border-radius: var(--radius-pill);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-weight: 500;
    white-space: nowrap;
  }
  .coltab.on {
    background: var(--bg-active);
    color: var(--fg);
  }
  .tabn {
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  :global([data-phone]) .board {
    gap: 0;
    padding: 0;
    overflow-y: hidden;
    scroll-snap-type: x mandatory;
    overscroll-behavior-x: contain;
  }
  /* The margin round a column is a transparent border, so that the snap
     lines up its edge and the one before it is wholly off the screen. */
  :global([data-phone]) .col {
    /* Where the pull-to-refresh arrow is placed from. */
    position: relative;
    flex: 0 0 100%;
    width: 100%;
    max-width: none;
    box-sizing: border-box;
    border: 12px solid transparent;
    border-top-width: 2px;
    border-radius: calc(var(--radius) + 12px);
    background-clip: padding-box;
    scroll-snap-align: start;
    scroll-snap-stop: always;
  }
  :global([data-phone]) .cards {
    padding-bottom: var(--fab-clear);
  }
  /* The lit tab above already says the column's name and count, and adding
     is the row under its last card. */
  :global([data-phone]) .colhead {
    display: none;
  }
  :global([data-phone]) .card {
    cursor: default;
  }
  :global([data-phone]) .meta {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .card:active {
    background: var(--bg-hover);
  }
  :global([data-phone]) .cardbody {
    min-height: 48px;
    padding: var(--sp-3);
  }
  :global([data-phone]) .empty {
    flex: none;
    height: 44px;
  }
</style>
