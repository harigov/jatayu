<!--
  A meeting's next steps that were not suggested as tasks, because of
  something Jatayu has learned: one quiet folded line, and under it each step
  in the notes' words, why, and a press to make it a task after all. Nothing
  at all when there are none.
-->
<script lang="ts">
  import { leftHeading } from '../../lib/meetings/left-out'
  import { leftOut } from '../../lib/meetings/left-out.svelte'
  import { openRecord } from '../../lib/shell/open-record'
  import { errorMessage } from '../../lib/state.svelte'
  import type { LeftOutStep, NoteId } from '../../lib/types'
  import { notify } from '../../lib/ui/notify.svelte'
  import Icon from '../ui/Icon.svelte'

  let { noteId }: { noteId: NoteId } = $props()

  let open = $state(false)
  const steps = $derived(leftOut.of(noteId))
  const heading = $derived(leftHeading(steps))

  leftOut.start()

  // Folded again on another note.
  $effect(() => {
    void noteId
    open = false
  })

  $effect(() => {
    void leftOut.revision
    void leftOut.load(noteId)
  })

  async function make(step: LeftOutStep) {
    try {
      const task = await leftOut.make(noteId, step.id)
      notify.success('Added. Jatayu will learn from it.', {
        action: { label: 'Open task', run: () => void openRecord('todo', task.id) },
      })
    } catch (e) {
      notify.error('Couldn’t make the task', { body: errorMessage(e) })
    }
  }
</script>

{#if heading}
  <section class="left">
    <button class="head" aria-expanded={open} onclick={() => (open = !open)}>
      <span class="turn" class:open><Icon name="chevron" size={14} weight={1.6} /></span>
      {heading}
    </button>
    {#if open}
      <ul>
        {#each steps as step (step.id)}
          <li>
            <span class="what">
              <span class="words">{step.words}</span>
              {#if step.lineText}<span class="why">{step.lineText}</span>{/if}
            </span>
            <button
              class="btn btn-sm"
              disabled={leftOut.making(noteId, step.id)}
              aria-label="Make a task: {step.words}"
              onclick={() => void make(step)}
            >
              Make a task
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
{/if}

<style>
  .left {
    min-width: 0;
    margin-top: var(--sp-3);
  }

  .head {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) 0;
    border: 0;
    background: none;
    font: inherit;
    font-size: var(--text-sm);
    color: var(--fg-muted);
    cursor: pointer;
  }

  :global([data-phone]) .head {
    min-height: 44px;
  }

  .turn {
    display: inline-flex;
    transition: rotate var(--fast) var(--ease);
  }

  .turn.open {
    rotate: 90deg;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) 0;
  }

  li + li {
    border-top: 1px solid var(--border);
  }

  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow-wrap: anywhere;
  }

  .words {
    font-size: var(--text-sm);
  }

  .why {
    font-size: var(--text-xs);
    color: var(--fg-muted);
  }
</style>
