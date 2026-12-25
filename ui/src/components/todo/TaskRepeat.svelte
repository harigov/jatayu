<script lang="ts">
  // How a to-do comes back once it is done.
  //
  // Only for something with a real date, like rent: a thing you do on a
  // schedule, or a number of days after you last did it. A habit you want to
  // keep up is a goal with a target, not a repeating to-do -- the hint says so
  // for anybody about to use this for one.
  //
  // It writes `task.repeat`. The core makes the next to-do when this one is
  // marked done, so there is nothing to keep in step here.

  import { todo } from '../../lib/todo/todo.svelte'
  import { repeatLabel } from '../../lib/goals/goal-plan'
  import type { Recurrence, Repeat, Task } from '../../lib/types'
  import RepeatField from '../calendar/RepeatField.svelte'

  let { task, disabled = false }: { task: Task; disabled?: boolean } = $props()

  type Mode = 'none' | 'calendar' | 'sinceLastDone'

  const repeat = $derived(task.repeat ?? null)
  const mode = $derived<Mode>(repeat ? repeat.every.kind : 'none')
  /** The mode picked and not yet written: a schedule needs its rule first. */
  let picked = $state<Mode | null>(null)
  const shown = $derived(picked ?? mode)

  $effect(() => {
    void task.id
    picked = null
  })

  const time = $derived(task.dueTime ?? null)

  function write(next: Repeat | null) {
    todo.patch(task.id, { repeat: next })
  }

  function choose(value: Mode) {
    if (value === 'none') {
      picked = null
      write(null)
    } else if (value === 'sinceLastDone') {
      picked = null
      write({ every: { kind: 'sinceLastDone', days: 7 }, time })
    } else {
      // A schedule is set from its menu, once there is a day to be about.
      picked = 'calendar'
      if (mode !== 'calendar') write(null)
    }
  }

  function setRule(rule: Recurrence | null) {
    picked = null
    write(rule ? { every: { kind: 'calendar', rule }, time } : null)
  }

  function setDays(text: string) {
    const n = Math.round(Number(text))
    if (!Number.isFinite(n) || n < 1) return
    write({ every: { kind: 'sinceLastDone', days: Math.min(n, 3650) }, time })
  }

  const rule = $derived(repeat?.every.kind === 'calendar' ? repeat.every.rule : null)
  const days = $derived(repeat?.every.kind === 'sinceLastDone' ? repeat.every.days : 7)
</script>

<div class="repeat">
  <select
    id="d-repeat"
    class="pick field-quiet"
    aria-label="Repeats"
    {disabled}
    value={shown}
    onchange={(e) => choose(e.currentTarget.value as Mode)}
  >
    <option value="none">Does not repeat</option>
    <option value="calendar">On a schedule</option>
    <option value="sinceLastDone">A while after it’s done</option>
  </select>

  {#if shown === 'calendar'}
    {#if task.dueDate}
      <RepeatField value={rule} start={task.dueDate} {disabled} noCount onchange={setRule} />
    {:else}
      <p class="hint">Add a due date to repeat on a schedule.</p>
    {/if}
  {:else if shown === 'sinceLastDone'}
    <label class="after">
      <input
        class="pick num field-quiet"
        type="number"
        min="1"
        max="3650"
        aria-label="Days after it’s done"
        {disabled}
        value={days}
        onchange={(e) => setDays(e.currentTarget.value)}
      />
      <span>{days === 1 ? 'day' : 'days'} after done</span>
    </label>
  {/if}
  {#if repeat}
    <p class="hint">
      {repeatLabel(repeat)}. The next one appears when you finish this one.
    </p>
  {/if}
</div>

<style>
  .repeat {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
  }
  .pick {
    width: 100%;
    min-width: 0;
  }
  .pick:disabled {
    opacity: 0.45;
  }
  .num {
    width: 5rem;
    flex: none;
  }
  .after {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .hint {
    margin: 0;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    line-height: 1.4;
  }

  :global([data-phone]) .hint {
    font-size: var(--text-sm);
  }
</style>
