<script lang="ts">
  // The cards that are one figure.

  import { formatMinutes, plural } from '../../lib/format'
  import { calendar } from '../../lib/calendar/calendar.svelte'
  import { overview } from '../../lib/overview/overview.svelte'
  import { purpose } from '../../lib/goals/purpose.svelte'
  import type { Widget } from '../../lib/boards/dashboard'
  import StatTile from '../ui/StatTile.svelte'

  const { widget }: { widget: Widget } = $props()
</script>

<!-- ── On now ────────────────────────────────────────────────────── -->
{#if widget.type === 'onNow'}
  {#if calendar.timer}
    <StatTile
      label={calendar.timer.title || 'Tracking'}
      value={formatMinutes(calendar.runningMinutes)}
      note="Running since {new Date(calendar.timer.since).toLocaleTimeString(undefined, {
        hour: '2-digit',
        minute: '2-digit',
      })}"
    >
      <button class="btn btn-outline btn-sm" onclick={() => calendar.stopTimer()}>Stop</button>
    </StatTile>
  {:else}
    <StatTile value="Nothing" note="No timer is running.">
      <button class="btn btn-outline btn-sm" onclick={() => calendar.startTimer({ type: 'adhoc' })}>
        Start one
      </button>
    </StatTile>
  {/if}
  <!-- ── Due today ─────────────────────────────────────────────────── -->
{:else if widget.type === 'dueToday'}
  <StatTile
    value={plural(overview.taskStats?.dueToday ?? 0, 'task')}
    note={(overview.taskStats?.overdue ?? 0) > 0
      ? `${plural(overview.taskStats?.overdue ?? 0, 'is', 'are')} already overdue`
      : 'Nothing has slipped.'}
    warn={(overview.taskStats?.overdue ?? 0) > 0}
  />
  <!-- ── Recorded today ────────────────────────────────────────────── -->
{:else if widget.type === 'recordedToday'}
  <StatTile
    value={formatMinutes(overview.recordedToday.logged)}
    note="{formatMinutes(overview.recordedToday.planned)} planned"
  />
  <!-- ── Goals, counted ────────────────────────────────────────────── -->
{:else if widget.type === 'goalTally'}
  {@const open = purpose.goals.filter((g) => g.status === 'active' || g.status === 'paused')}
  {@const done = purpose.goals.filter((g) => g.status === 'done')}
  <StatTile
    value={plural(open.length, 'goal')}
    note={done.length > 0 ? `${done.length} finished` : 'Nothing finished yet'}
  />
  <!-- ── Tasks, counted ────────────────────────────────────────────── -->
{:else if widget.type === 'taskTally'}
  <StatTile
    value={plural(overview.taskStats?.openTasks ?? 0, 'task')}
    note="{overview.taskStats?.doneTasks ?? 0} finished · {formatMinutes(
      overview.taskStats?.loggedMinutes ?? 0,
    )} logged"
  />
  <!-- ── On the shelves ────────────────────────────────────────────── -->
{:else if widget.type === 'shelves'}
  <StatTile
    value={plural(overview.libraryStats?.active ?? 0, 'thing')}
    note="under way · {overview.libraryStats?.finishedThisYear ?? 0} finished this year"
  />
{/if}
