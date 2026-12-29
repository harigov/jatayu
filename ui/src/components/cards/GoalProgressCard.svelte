<script lang="ts">
  // How far through each open goal its tasks have got.

  import { formatMinutes, plural } from '../../lib/format'
  import { purpose } from '../../lib/goals/purpose.svelte'
  import { app } from '../../lib/state.svelte'
  import { todo } from '../../lib/todo/todo.svelte'
  import Meter from '../ui/Meter.svelte'
  import { openGoal } from '../../lib/cards/open'
  import { shownColor } from '../../lib/ui/shown-color'
  import { handedOver } from '../../lib/shell/handed-over'

  /** Open goals, freshest first, with how far through their tasks they are. */
  const goalRows = $derived(
    purpose.goals
      .filter((g) => g.status === 'active' || g.status === 'paused')
      .map((goal) => {
        const a = purpose.activity.get(goal.id)
        const total = (a?.openTasks ?? 0) + (a?.doneTasks ?? 0)
        return {
          goal,
          area: purpose.area(goal.areaId),
          done: a?.doneTasks ?? 0,
          total,
          value: total === 0 ? 0 : (a?.doneTasks ?? 0) / total,
          minutes: a?.actualMinutes ?? 0,
        }
      })
      .sort((a, b) => b.total - a.total || a.goal.title.localeCompare(b.goal.title))
      .slice(0, 8),
  )

  /** The Todo app's goals page, for a card that has none to show. */
  async function openGoals() {
    if (handedOver('todo', 'scope:goals')) return
    if (!(await app.goTo('todo'))) return
    await todo.setScope({ kind: 'goals' })
  }
</script>

<!-- ── Goals under way ───────────────────────────────────────────── -->
{#if goalRows.length === 0}
  <p class="dim">No open goals. Add one to see how far along it is.</p>
  <button class="btn btn-outline btn-sm action" onclick={() => void openGoals()}>Open Goals</button>
{:else}
  <div class="goals">
    <div class="meters">
      {#each goalRows as row (row.goal.id)}
        <Meter
          label={row.goal.title}
          value={row.value}
          color={row.area ? shownColor(row.area.color) : 'var(--app-todo)'}
          note={row.total === 0
            ? row.minutes > 0
              ? `${formatMinutes(row.minutes)} logged, no tasks yet`
              : 'Nothing filed under it yet'
            : `${row.done} of ${plural(row.total, 'task')} done`}
          onpick={() => void openGoal(row.goal.id)}
        />
      {/each}
    </div>
  </div>
{/if}

<style>
  /* A card's one action, as a button: a faint footnote link is for the
     second thing on a card, not the only thing on it. */
  .action {
    margin-top: var(--sp-2);
  }

  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .goals {
    container-type: inline-size;
  }

  .meters {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-items: start;
    gap: 14px var(--sp-8);
  }

  @container (min-width: 640px) {
    .meters {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
</style>
