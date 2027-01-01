<script lang="ts">
  // The list view: a task tree, cut into sections.
  //
  // Grouping is a property of the view rather than of the query, so the same
  // loaded set can be re-cut without another round trip -- which is what
  // makes flipping between "by due date" and "by priority" instant.

  import {
    FILTER_LABELS,
    TASK_FILTERS,
    UPCOMING_DAYS,
    groupChoices,
    todo,
  } from '../../lib/todo/todo.svelte'
  import { plural } from '../../lib/format'
  import { isoDate, todayIso } from '../../lib/time'
  import { dueBucket, purposeKey, type Bucket } from '../../lib/todo/tasklist'
  import { menu } from '../../lib/ui/menu.svelte'
  import { purpose } from '../../lib/goals/purpose.svelte'
  import { proposals, recordAs } from '../../lib/assistant/proposals.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import EmptyState from '../ui/EmptyState.svelte'
  import TaskRow, { rowHold } from './TaskRow.svelte'
  import TaskGhostRow from './TaskGhostRow.svelte'
  import { rovingFocus } from '../../lib/ui/roving'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { holdDrag } from '../../lib/ui/hold-drag'
  import type { TaskNode } from '../../lib/todo/todo.svelte'
  import { priorityRank } from '../../lib/types'
  import type { Proposal, Task } from '../../lib/types'
  import { STATUS_LABELS, PRIORITY_LABELS } from '../../lib/todo/labels'

  interface Group extends Bucket {
    nodes: TaskNode[]
    /** Pending task proposals that would join this section, at its foot. */
    ghosts: Proposal[]
  }

  /** The same bucket a real task's row would fall into, for a ghost's task too. */
  function bucketOf(task: Task, today: string): Bucket {
    // A task just checked off stays where it was until it leaves the list.
    if (todo.groupBy === 'due') {
      return dueBucket({ ...task, status: todo.listedStatus(task) }, today)
    }
    if (todo.groupBy === 'purpose') {
      // The resolved purpose, not the task's own: a task under a filed
      // project belongs in that project's section, which is the whole
      // point of inheritance. Unfiled work sorts last rather than first —
      // there is usually a lot of it, and it is not the answer anyone
      // opened this grouping to see.
      const resolved = task.purpose ?? todo.projectOf(task.projectId)?.purpose ?? null
      const label = purpose.describe(resolved)
      return resolved
        ? { key: purposeKey(resolved), label: label.name, order: 0 }
        : { key: 'none', label: 'No goal or area', order: 9 }
    }
    if (todo.groupBy === 'status') {
      const key = todo.listedStatus(task)
      return {
        key,
        label: STATUS_LABELS[key] ?? key,
        order: ['backlog', 'todo', 'doing', 'blocked', 'done', 'cancelled'].indexOf(key),
      }
    }
    const key = task.priority
    return {
      key,
      label: PRIORITY_LABELS[key] ?? key,
      // Most important first, and "unprioritised" at the bottom rather
      // than at the top where `none` would otherwise sort.
      order: key === 'none' ? 9 : 4 - priorityRank(key),
    }
  }

  const groups = $derived.by((): Group[] => {
    const roots = todo.tree
    const today = todayIso()
    const out = new Map<string, Group>()

    const bucketFor = (task: Task): Bucket =>
      todo.groupBy === 'none' ? { key: 'all', label: '', order: 0 } : bucketOf(task, today)

    for (const node of roots) {
      const bucket = bucketFor(node.task)
      const group = out.get(bucket.key) ?? { ...bucket, nodes: [], ghosts: [] }
      group.nodes.push(node)
      out.set(bucket.key, group)
    }
    // Ghosts join the same section a real task with their fields would --
    // even one with no real task in it yet, such as "Deep work tomorrow"
    // proposed for a day nothing else is due.
    for (const p of todo.ghostTasks) {
      const task = recordAs(p, 'task')
      if (!task) continue
      const bucket = bucketFor(task)
      const group = out.get(bucket.key) ?? { ...bucket, nodes: [], ghosts: [] }
      group.ghosts.push(p)
      out.set(bucket.key, group)
    }
    return [...out.values()].sort((a, b) => a.order - b.order || a.key.localeCompare(b.key))
  })

  /** The `replace` and `delete` ghosts riding on rows that are on screen. */
  const rowGhosts = $derived.by((): Proposal[] => {
    const ids = new Set<string>()
    const collect = (n: TaskNode) => {
      ids.add(n.task.id)
      n.children.forEach(collect)
    }
    for (const g of groups) g.nodes.forEach(collect)
    const out: Proposal[] = []
    for (const id of ids) {
      const r = todo.replaceProposalFor(id)
      if (r) out.push(r)
      const d = todo.deleteProposalFor(id)
      if (d) out.push(d)
    }
    return out
  })

  /** Every ghost drawn on screen, across every section -- what gets marked seen. */
  const shownGhosts = $derived([...groups.flatMap((g) => g.ghosts), ...rowGhosts])
  $effect(() => {
    if (shownGhosts.length > 0) void proposals.markSeen(shownGhosts)
  })

  const GROUPS = $derived(groupChoices(purpose.enabled))

  /** What was ticked off today, for a Today list with nothing left in it. */
  const finishedToday = $derived(
    todo.tasks.filter(
      (t) =>
        t.status === 'done' && !!t.completedAt && isoDate(new Date(t.completedAt)) === todayIso(),
    ).length,
  )

  /**
   * The list itself, where there is no task under the pointer.
   *
   * The same three controls the header carries, within reach of where you
   * are looking rather than at the top of the pane.
   */
  function listMenu(): MenuItem[] {
    return tidyMenu([
      {
        label: 'Add a task',
        icon: 'plus',
        shortcut: 'app:new',
        // The capture line is `TodoView`'s, and this component is inside it
        // rather than around it; `App.svelte` reaches the search field the
        // same way for Ctrl+F.
        run: () => document.querySelector<HTMLInputElement>('.quickadd .field')?.focus(),
      },
      SEP,
      {
        label: 'Group by',
        icon: 'layers',
        items: GROUPS.map((g) => ({
          label: g.label,
          checked: todo.groupBy === g.id,
          run: () => todo.setGroupBy(g.id),
        })),
      },
      {
        label: 'Show',
        icon: 'circle',
        items: TASK_FILTERS.map((f) => ({
          label: FILTER_LABELS[f],
          checked: todo.statusFilter === f,
          run: () => todo.setStatusFilter(f),
        })),
      },
      todo.narrowed && {
        label: 'Clear filters',
        icon: 'close',
        run: () => todo.clearFilters(),
      },
      SEP,
      todo.boardable && {
        label: 'Switch to the board',
        icon: 'board',
        run: () => todo.setView('board'),
      },
    ])
  }
</script>

<!-- One tab stop for the whole list, and the arrow keys inside it: see
     `lib/ui/roving.ts`. A task row carries a tick, a title and a disclosure, so
     without this a list of two thousand tasks was six thousand stops between
     the capture line and anything after it. Up and Down move between rows,
     Left and Right between the controls of one. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="scroll list"
  data-key-list
  oncontextmenu={(e) => menu.show(e, listMenu())}
  use:rovingFocus={todo.selectedTask}
  use:pullToRefresh={{ refresh: () => todo.refresh() }}
  use:holdDrag={rowHold}
>
  <!-- `visible` rather than `tasks`: a scope with work in it that the filter
       bar has narrowed to nothing is a different thing to be told than a
       scope that is genuinely empty, and saying "no tasks yet" over a list
       somebody has just filtered is how a filter looks like a bug. -->
  <div class="page-column tasks">
    {#if todo.visible.length === 0 && shownGhosts.length === 0}
      <!-- The two narrowings are told apart, because only one of them can be
         counted. The text filter is applied by the backend, so `tasks` is
         already down to what matched it -- offering "there are 0 tasks here
         in all" over a project of forty was arithmetic on a number that
         means something else. The chips and dropdowns are applied here, so
         over those the total is honest and worth saying. -->
      {#if todo.filter.trim()}
        <EmptyState lead={`Nothing matches “${todo.filter.trim()}”`}>
          {#snippet note()}Try fewer words, or look in another list.{/snippet}
          {#snippet action()}
            <button class="btn" onclick={() => todo.clearFilters()}>Clear filters</button>
          {/snippet}
        </EmptyState>
      {:else if todo.scope.kind === 'today' && finishedToday > 0 && todo.statusFilter === 'open' && !todo.priorityFilter && !todo.tagFilter}
        <EmptyState lead="Done for today.">
          {#snippet note()}You finished {plural(finishedToday, 'task')}.{/snippet}
        </EmptyState>
      {:else if todo.narrowed}
        <EmptyState lead="No tasks match these filters">
          {#snippet note()}
            This list has {plural(todo.tasks.length, 'task')} in all.
          {/snippet}
          {#snippet action()}
            <button class="btn" onclick={() => todo.clearFilters()}>Clear filters</button>
          {/snippet}
        </EmptyState>
      {:else if todo.scope.kind === 'today'}
        <EmptyState lead="Nothing due today">
          {#snippet note()}Tasks due today and overdue ones show here.{/snippet}
        </EmptyState>
      {:else if todo.scope.kind === 'upcoming'}
        <EmptyState lead="Nothing coming up">
          {#snippet note()}Tasks with a date in the next {UPCOMING_DAYS} days will show here.{/snippet}
        </EmptyState>
      {:else if todo.scope.kind === 'inbox'}
        <EmptyState lead="The inbox is empty">
          {#snippet note()}Tasks with no project wait here until you sort them.{/snippet}
        </EmptyState>
      {:else}
        <EmptyState lead="No tasks yet">
          {#snippet note()}
            Type one above, like <code>Buy milk @tomorrow !high</code>. Bring tasks in from Settings
            → Import & export, as a zip with a tasks folder of Markdown.
          {/snippet}
        </EmptyState>
      {/if}
    {:else}
      {#each groups as group (group.key)}
        {#if group.label}
          <div class="grouphead">
            <span class="eyebrow" class:late={group.key === 'overdue'}>{group.label}</span>
            <span class="n">{group.nodes.length}</span>
          </div>
        {/if}
        {#each group.nodes as node (node.task.id)}
          <TaskRow {node} section={group.key} />
        {/each}
        <!-- Ghosts never count toward the group total above, and always sit
           at the foot -- never counted, never reordered, never mistaken for
           real work. -->
        {#each group.ghosts as p (p.id)}
          <TaskGhostRow proposal={p} />
        {/each}
      {/each}
    {/if}
  </div>
</div>

<style>
  .list {
    flex: 1;
    display: flex;
    flex-direction: column;
  }
  /* Rows hang 8px outside the column, so a ring stands on the title's left
     edge and the hover fill reaches past it. */
  .page-column.tasks {
    flex: 1 0 auto;
    gap: 0;
    padding-top: 0;
    padding-left: calc(var(--page-side) - var(--sp-2));
    padding-right: calc(var(--page-side) - var(--scrollbar-w) - var(--sp-2));
  }
  .tasks > :global(*) {
    flex-shrink: 0;
  }
  /* A proposal stands as a row does: its spark where the ring is. */
  .tasks > :global(.ghost:not(.compact)) {
    gap: 10px;
    padding-inline: var(--sp-2);
  }
  .tasks > :global(.ghost:not(.compact) > .spark) {
    justify-content: center;
    width: 18px;
  }

  .grouphead {
    display: flex;
    align-items: baseline;
    gap: 6px;
    padding: var(--sp-6) var(--sp-2) var(--sp-1);
  }
  .eyebrow.late {
    color: var(--danger);
  }
  .n {
    font-size: var(--text-xs);
    font-weight: 500;
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }

  code {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    padding: 1px 5px;
    border-radius: var(--radius-sm);
    background: var(--bg-sunken);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  :global([data-phone]) .grouphead {
    padding-top: var(--sp-4);
  }
  :global([data-phone]) .page-column.tasks {
    padding-inline: var(--sp-2);
  }
  /* The finger-sized ring stands a little further in. */
  :global([data-phone]) .tasks > :global(.ghost:not(.compact)) {
    gap: 15px;
    padding-left: 11px;
  }
</style>
