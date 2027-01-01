<script lang="ts">
  // The tasks of today, ready to tick, and of the week, counted.

  import { formatClock, friendlyDate, plural } from '../../lib/format'
  import { overview } from '../../lib/overview/overview.svelte'
  import { app } from '../../lib/state.svelte'
  import { todo } from '../../lib/todo/todo.svelte'
  import { hasSteps, taskStart, type StartButton } from '../../lib/todo/start'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import { isOpen, type Task } from '../../lib/types'
  import { daysLate, lateLabel } from '../../lib/todo/tasklist'
  import { currentDay } from '../../lib/today.svelte'
  import { tasksForToday } from '../../lib/boards/dashboard'
  import type { Widget } from '../../lib/boards/dashboard'
  import ColumnChart from '../ui/ColumnChart.svelte'
  import Rings from '../ui/charts/Rings.svelte'
  import StatTile from '../ui/StatTile.svelte'
  import Icon from '../ui/Icon.svelte'
  import SwipeRow from '../ui/SwipeRow.svelte'
  import type { SwipeAction } from '../../lib/ui/swipe'
  import { rowsInList } from '../../lib/cards/rows'
  import { handedOver } from '../../lib/shell/handed-over'

  const { widget }: { widget: Widget } = $props()

  // Followed across midnight: an Overview left open overnight counts the
  // week and the streak up to the day it is, not the day it was opened.
  const today = $derived(currentDay())

  /** The week's tasks, and what was finished on each of its days. */
  const weekTasks = $derived.by(() => {
    const rows = overview.weekTasks
    const done = rows.filter((t) => t.status === 'done')
    const perDay = overview.weekDays.map((date) => ({
      date,
      value: done.filter((t) => (t.completedAt ?? '').slice(0, 10) === date).length,
      label: '',
    }))
    for (const point of perDay) point.label = plural(point.value, 'task')
    return { scheduled: rows.length, done: done.length, perDay }
  })

  /** Rows a list card draws: a few when narrow, a page's worth across. */
  const listRows = $derived(rowsInList(widget.size))

  /** "Tasks for today", what slipped first. Ticked rows stay until the next load. */
  const todayRows = $derived(tasksForToday(overview.todayTasks, today))

  /** Start, for a row with something to go through or already under way. */
  function startOf(task: Task): StartButton | null {
    const subtasks = overview.todayTasks.some((t) => t.parentId === task.id && isOpen(t.status))
    const has = sessions.forTask(task.id) || hasSteps(task, subtasks)
    return isOpen(task.status) && has ? taskStart(task, subtasks) : null
  }

  /** The tick, by a swipe to the right. */
  function tickSwipe(task: Task): SwipeAction[] {
    return [
      {
        label: task.status === 'done' ? 'Mark as not done' : 'Mark as done',
        icon: 'check',
        color: 'var(--success)',
        run: () => overview.tickTask(task),
      },
    ]
  }

  async function openTask(id: string) {
    // Today's scope, which is where every one of these is listed: due today
    // or before, and open when the card was drawn.
    if (handedOver('todo', id)) return
    if (!(await app.goTo('todo'))) return
    await todo.setScope({ kind: 'today' })
    await todo.open(id)
  }
</script>

<!-- ── This week, in tasks ───────────────────────────────────────── -->
{#if widget.type === 'weekTasks'}
  {#if weekTasks.scheduled === 0}
    <StatTile value="0 of 0" note="No tasks due this week." />
  {:else}
    <div class="week" data-fill>
      <div class="week-head">
        <Rings
          size={92}
          label="{weekTasks.done} of {weekTasks.scheduled} tasks done"
          rings={[
            { id: 'done', value: weekTasks.done / weekTasks.scheduled, color: 'var(--app-todo)' },
          ]}
        />
        <StatTile
          value="{weekTasks.done} of {weekTasks.scheduled}"
          note="tasks due this week are done"
        />
      </div>
      <div class="foot">
        <ColumnChart points={weekTasks.perDay} height={100} color="var(--app-todo)" />
      </div>
    </div>
  {/if}
  <!-- ── Tasks for today ───────────────────────────────────────────── -->
  <!-- The tick is the todo store's own (`overview.tickTask` hands it on),
       and a ticked row stays, struck through, until the next load -- so the
       same box takes a mistaken tick back. -->
{:else if widget.type === 'todayTasks'}
  {#if !app.supportsTasks}
    <p class="dim">Tasks aren’t available on this device.</p>
  {:else if todayRows.length === 0}
    <p class="dim">
      {overview.loading ? 'Reading the list…' : 'Nothing due today or overdue.'}
    </p>
  {:else}
    <ul class="plain">
      {#each todayRows.slice(0, listRows) as row (row.task.id)}
        {@const done = row.task.status === 'done'}
        {@const title = row.task.title.trim() || 'Untitled task'}
        {@const start = startOf(row.task)}
        <li class="task-row" class:done>
          <SwipeRow toRight={() => tickSwipe(row.task)}>
            <button
              class="tick"
              class:on={done}
              title={done ? 'Mark as not done' : 'Mark as done'}
              aria-label={done ? `Mark ${title} as not done` : `Mark ${title} as done`}
              onclick={() => void overview.tickTask(row.task)}
            >
              <Icon name={done ? 'check' : 'circle'} size={16} weight={1.6} />
            </button>
            <button class="notelink" onclick={() => void openTask(row.task.id)}>
              <span class="nname">{title}</span>
              {#if row.overdue && !done}
                <span class="late" title="Was due {friendlyDate(row.task.dueDate!)}">
                  {lateLabel(daysLate(row.task, today))}
                </span>
              {:else if row.task.dueTime}
                <span class="dim">{formatClock(row.task.dueTime)}</span>
              {/if}
            </button>
            {#if start}
              <button class="btn btn-sm start" onclick={start.run}>
                <Icon name="play" size={12} />
                {start.label}
              </button>
            {/if}
          </SwipeRow>
        </li>
      {/each}
    </ul>
    {#if todayRows.length > listRows}
      <p class="footnote">And {plural(todayRows.length - listRows, 'more task')}.</p>
    {/if}
  {/if}
{/if}

<style>
  .week {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    --figure-size: var(--text-3xl);
  }
  .week-head {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
  }
  .foot {
    margin-top: auto;
  }

  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .footnote {
    margin: var(--sp-3) 0 0;
    color: var(--fg-subtle);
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

  .notelink {
    display: flex;
    align-items: baseline;
    gap: var(--sp-3);
    width: 100%;
    padding: var(--sp-2);
    margin: 0 calc(var(--sp-2) * -1);
    border-radius: var(--radius);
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

  /* Tasks for today: a circle to tick, and the row beside it to open.
     Two buttons rather than one, so a click meant for the title can never
     tick the task by landing a few pixels left. */
  .task-row {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    min-height: var(--ctl-lg);
  }
  .task-row .notelink {
    flex: 1;
    width: auto;
    min-width: 0;
    margin: 0;
  }
  .start {
    flex: none;
    white-space: nowrap;
  }
  /* The todo list's own tick (`TaskRow`), a size smaller for a card. */
  .tick {
    display: flex;
    flex: none;
    /* A 16 px circle is a hard target; the padding makes the button 28 px
       and the negative margin gives the row its height back. */
    padding: 6px;
    margin: -6px;
    color: var(--fg-subtle);
    transition:
      color var(--fast) var(--ease),
      scale var(--fast) var(--ease);
  }
  .tick:hover {
    color: var(--fg);
    scale: 1.08;
  }
  .tick.on {
    color: var(--app-todo);
  }
  .task-row.done .nname {
    color: var(--fg-subtle);
    text-decoration: line-through;
  }
  .late {
    flex: none;
    color: var(--danger);
    font-size: var(--text-sm);
  }

  /* The swipe's two boxes stand between the row and what is in it. */
  :global([data-phone]) .task-row > :global(.swipe) {
    flex: 1;
    min-width: 0;
  }
  :global([data-phone]) .task-row :global(.front) {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  /* A phone: what a card lists is a thing to press, and a pointer's target is
     not a fingertip's. */
  :global([data-phone]) .notelink {
    align-items: center;
    min-height: 40px;
  }
  :global([data-phone]) .tick {
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    margin: 0 -6px 0 -10px;
  }
</style>
