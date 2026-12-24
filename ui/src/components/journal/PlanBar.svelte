<script lang="ts">
  // What a page in Plans says above itself: the period it is the plan for, how
  // far it has got, and the next step. The marks are the vault's -- a save of
  // the page never sets them -- so each goes through `app.markPlan`.

  import { untrack } from 'svelte'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { askAssistant } from '../../lib/goals/plan-actions'
  import {
    PLAN_MESSAGES,
    PLAN_STATUS_LABELS,
    periodChoices,
    periodText,
    planStatus,
    readyToReview,
    shortDay,
  } from '../../lib/goals/plans'
  import { app } from '../../lib/state.svelte'
  import { todayIso } from '../../lib/time'
  import type { Entry, EntryPlanMark } from '../../lib/types'
  import IconButton from '../ui/IconButton.svelte'

  let { entry }: { entry: Entry } = $props()

  const plan = $derived(entry.plan)
  const status = $derived(plan ? planStatus(plan) : null)
  /** A page not yet in the vault has nothing to mark. */
  const stored = $derived(app.storedEntryId === entry.id)

  // Which buttons a draft gets depends on the assistant being set up, which is
  // not known until its settings have been read.
  let asked = $state(false)
  $effect(() => {
    void untrack(() => agent.loadSettings()).then(() => (asked = true))
  })
  const assistant = $derived(agent.supported && agent.ready)
  const known = $derived(!agent.supported || asked || agent.settings !== null)

  let busy = $state(false)

  async function mark(change: EntryPlanMark) {
    busy = true
    try {
      await app.markPlan(entry.id, change)
    } finally {
      busy = false
    }
  }

  async function ask(message: string) {
    busy = true
    try {
      await askAssistant(message, 'screen')
    } finally {
      busy = false
    }
  }

  function more(e: MouseEvent) {
    const at = (e.currentTarget as HTMLElement).getBoundingClientRect()
    menu.showAt(at.left, at.bottom + 4, [
      ...(status === 'draft'
        ? []
        : [
            {
              label: 'Back to draft',
              icon: 'pencil' as const,
              run: () => void mark({ is: 'draft' }),
            },
          ]),
      { label: 'Not a plan', icon: 'close', run: () => void mark({ is: 'notAPlan' }) },
    ])
  }
</script>

{#if stored}
  <section class="plan" aria-label="Plan">
    {#if plan && status}
      <div class="line">
        <b>Plan for {periodText(plan)}</b>
        <span class="status {status}">{PLAN_STATUS_LABELS[status]}</span>
        <IconButton
          class="plan-more"
          icon="more"
          label="More for this plan"
          size="small"
          menu
          disabled={busy}
          onclick={more}
        />
      </div>

      {#if status === 'agreed' && plan.agreed}
        <p>
          Agreed on {shortDay(plan.agreed)}. Changes you make here don't change your to-dos or
          calendar: ask the assistant to apply them.
        </p>
      {/if}

      <div class="actions">
        {#if status === 'draft' && known}
          {#if assistant}
            <button
              class="btn btn-sm btn-primary"
              disabled={busy || agent.busy}
              onclick={() => void ask(PLAN_MESSAGES.agree)}
            >
              Agree and set it up
            </button>
            <button
              class="btn btn-sm"
              disabled={busy || agent.busy}
              onclick={() => void ask(PLAN_MESSAGES.critique)}
            >
              Critique it
            </button>
          {:else}
            <button
              class="btn btn-sm btn-primary"
              disabled={busy}
              onclick={() => void mark({ is: 'agreed' })}
            >
              Mark agreed
            </button>
          {/if}
        {:else if status === 'agreed' && assistant && readyToReview(plan, todayIso())}
          <button
            class="btn btn-sm btn-primary"
            disabled={busy || agent.busy}
            onclick={() => void ask(PLAN_MESSAGES.review)}
          >
            Look back on it
          </button>
        {/if}
      </div>
    {:else}
      <div class="line" id="plan-which">
        <b>Which period is this the plan for?</b>
      </div>
      <div class="actions" role="group" aria-labelledby="plan-which">
        {#each periodChoices(todayIso()) as c (c.label)}
          <button
            class="btn btn-sm"
            disabled={busy}
            title={periodText({ period: c.period, starts: c.day })}
            onclick={() => void mark({ is: 'for', period: c.period, day: c.day })}
          >
            {c.label}
          </button>
        {/each}
      </div>
    {/if}
  </section>
{/if}

<style>
  .plan {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin-bottom: var(--sp-5);
    padding: var(--sp-3) var(--sp-4);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--bg-sunken);
    font-size: var(--text-sm);
  }
  .line,
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .line {
    flex-wrap: nowrap;
  }
  .line :global(.icon-button.plan-more) {
    margin-left: auto;
  }
  p {
    margin: 0;
    color: var(--fg-muted);
    line-height: var(--leading-normal);
  }
  .status {
    flex: none;
    padding: 1px var(--sp-2);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-pill);
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--fg-muted);
  }
  .actions:empty {
    display: none;
  }
  .status.agreed {
    border-color: var(--accent);
    color: var(--accent);
  }

  :global([data-phone]) .plan {
    padding: var(--sp-3);
  }
  :global([data-phone]) .actions :global(.btn) {
    min-height: 34px;
  }
</style>
