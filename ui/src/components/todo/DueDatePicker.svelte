<script lang="ts">
  // "Custom date…" from a task's Due menu: the app's date field in a small
  // sheet, its calendar already out and the task's own date in it. Opened
  // through `todo.wantsDue`, drawn once by `TodoView`, so a row, a board card
  // and the detail pane all reach it the same way (see `taskMenu`). Choosing a
  // day sets it, beside a pointer. A phone's own picker tells of every month
  // its wheels go past, so there the day is set with a button.

  import { phone } from '../../lib/phone/phone.svelte'
  import { onMount } from 'svelte'
  import { todo } from '../../lib/todo/todo.svelte'
  import type { TaskId } from '../../lib/types'
  import DateField from '../ui/DateField.svelte'
  import Sheet from '../ui/Sheet.svelte'

  let { taskId, onclose }: { taskId: TaskId; onclose: () => void } = $props()

  const task = $derived(todo.tasks.find((t) => t.id === taskId))

  /** On a phone: the day picked so far. */
  let picked = $state('')

  // Out once the field is there to hang it from.
  let open = $state(false)
  onMount(() => {
    open = true
  })

  function choose(date: string) {
    if (!task || !date) return
    // A time of day stays with the date it was on, as the menu's other
    // choices leave it.
    todo.patch(task.id, { dueDate: date })
    onclose()
  }
</script>

<Sheet title="Set a due date" {onclose}>
  {#if task}<p class="of">{task.title}</p>{/if}
  <div class="custom">
    <DateField
      label="Due date"
      required
      value={task?.dueDate ?? ''}
      bind:open
      onchange={(day: string) => (phone.on ? (picked = day) : choose(day))}
    />
  </div>
  {#snippet footer()}
    <span class="spacer"></span>
    <button class="btn" onclick={onclose}>Cancel</button>
    {#if phone.on}
      <button class="btn btn-primary" disabled={!picked} onclick={() => choose(picked)}>
        Set date
      </button>
    {/if}
  {/snippet}
</Sheet>

<style>
  .of {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--fg-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .custom {
    margin-top: var(--sp-3);
  }
  .custom :global(.datefield) {
    width: 100%;
  }
</style>
