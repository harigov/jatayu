<script lang="ts">
  // What the assistant changed on its own, newest first, with the reason it
  // gave and a "Put back" for each.
  //
  // Undo is all or nothing, and the service refuses it when anything the
  // change touched has been changed since -- by you, or by a later change.
  // That sentence is shown under the row it is about, where the finger was,
  // rather than as a notice that could belong to anything.

  import { assistant } from '../../lib/assistant/assistant.svelte'
  import { friendlyDate, relativeTime } from '../../lib/format'
  import { isoDate } from '../../lib/time'
  import type { AssistantChange, ChangeArea } from '../../lib/types'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import Choice from '../settings/Choice.svelte'
  import SettingsSection from '../settings/SettingsSection.svelte'

  const AREAS: { value: ChangeArea | null; label: string }[] = [
    { value: null, label: 'All' },
    { value: 'schedule', label: 'Schedule' },
    { value: 'memory', label: 'Memory' },
    { value: 'goal', label: 'Goals' },
  ]

  const area = $derived(assistant.changeArea)
  const shown = $derived(assistant.changes.filter((c) => area === null || c.area === area))

  /** The days present, newest first, each with its changes in order. */
  const days = $derived.by(() => {
    const out: { key: string; label: string; rows: AssistantChange[] }[] = []
    for (const change of shown) {
      // The day here, not the day in UTC: an evening's change belongs to that
      // evening.
      const key = isoDate(new Date(change.at))
      let day = out.find((d) => d.key === key)
      if (!day) {
        day = { key, label: friendlyDate(key), rows: [] }
        out.push(day)
      }
      day.rows.push(change)
    }
    return out
  })

  let errors = $state<Record<string, string>>({})
  let busy = $state<string | null>(null)

  async function putBack(change: AssistantChange) {
    busy = change.id
    delete errors[change.id]
    const refused = await assistant.undoChange(change.id)
    busy = null
    if (refused) errors[change.id] = refused
  }
</script>

<div class="log">
  <p class="lead">
    Put back what you’d rather it had left alone, and it won’t do it again. Kept for 30 days.
  </p>

  <div class="showing">
    <Choice
      label="Show changes to"
      value={area}
      options={AREAS}
      onchange={(v: ChangeArea | null) => (assistant.changeArea = v)}
    />
  </div>

  {#if shown.length === 0}
    <EmptyState lead="Nothing changed on its own">
      {#snippet icon()}<Icon name="tick" size={34} weight={1.4} />{/snippet}
      {#snippet note()}
        When it moves a task, sets time aside or rewrites what it remembers, it turns up here with
        why.
      {/snippet}
    </EmptyState>
  {/if}

  <div>
    {#each days as day (day.key)}
      <SettingsSection title={day.label}>
        {#each day.rows as change (change.id)}
          <div class="set-row" class:undone={!!change.undoneAt}>
            <div class="set-words">
              <span class="summary">{change.summary}</span>
              {#if change.why}<span class="set-hint why">{change.why}</span>{/if}
              {#if errors[change.id]}
                <span class="set-problem" role="alert">{errors[change.id]}</span>
              {/if}
            </div>
            {#if change.undoneAt}
              <span class="dim">Put back {relativeTime(change.undoneAt)}</span>
            {:else}
              <button
                class="btn btn-sm btn-outline"
                disabled={busy === change.id}
                aria-label={'Put back: ' + change.summary}
                onclick={() => void putBack(change)}
              >
                Put back
              </button>
            {/if}
          </div>
        {/each}
      </SettingsSection>
    {/each}
  </div>
</div>

<style>
  .log {
    display: grid;
    gap: var(--sp-3);
    min-width: 0;
  }

  .lead {
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: 1.55;
  }

  /* As wide as its words, as every other segmented control is. */
  .showing {
    justify-self: start;
  }

  .summary {
    color: var(--fg);
    font-size: var(--text-base);
    overflow-wrap: anywhere;
  }

  .why {
    overflow-wrap: anywhere;
  }

  .undone .summary,
  .undone .why {
    color: var(--fg-subtle);
  }

  .undone .summary {
    text-decoration: line-through;
    text-decoration-color: var(--fg-faint);
  }

  .dim {
    flex: none;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }

  :global([data-phone]) .btn {
    min-height: 44px;
  }
</style>
