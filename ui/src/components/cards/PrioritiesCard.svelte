<script lang="ts">
  // What matters this month, this week and today, changed where it is read.

  import { friendlyDate } from '../../lib/format'
  import { overview } from '../../lib/overview/overview.svelte'
  import type { PriorityHorizon } from '../../lib/types'

  // ── Priorities ───────────────────────────────────────────────────────

  const HORIZONS: { key: PriorityHorizon; label: string; blank: string }[] = [
    { key: 'month', label: 'This month', blank: 'What matters most this month?' },
    { key: 'week', label: 'This week', blank: 'What matters most this week?' },
    { key: 'day', label: 'Today', blank: 'What is today for?' },
  ]

  /** The priority being written, and the words so far. */
  let editingPriority = $state<PriorityHorizon | null>(null)

  let priorityDraft = $state('')

  function editPriority(horizon: PriorityHorizon) {
    editingPriority = horizon
    priorityDraft = overview.priorities[horizon]?.text ?? ''
  }

  /** Save what was written -- unless nothing changed -- and close the field. */
  async function savePriority() {
    const horizon = editingPriority
    if (!horizon) return
    // Closed first: Enter and the blur it causes must not save twice.
    editingPriority = null
    if (priorityDraft.trim() === (overview.priorities[horizon]?.text ?? '')) return
    await overview.setPriority(horizon, priorityDraft)
  }

  /** Focus the field the moment it appears. */
  function focusOnMount(node: HTMLInputElement) {
    node.focus()
    node.select()
  }
</script>

<!-- ── Priorities ────────────────────────────────────────────────── -->
<ul class="plain priorities">
  {#each HORIZONS as h (h.key)}
    {@const p = overview.priorities[h.key]}
    <li class="priority">
      <span class="priority-when">{h.label}</span>
      {#if editingPriority === h.key}
        <input
          class="priority-input"
          aria-label="{h.label}: what matters"
          placeholder={h.blank}
          bind:value={priorityDraft}
          use:focusOnMount
          onblur={() => void savePriority()}
          onkeydown={(e) => {
            if (e.key === 'Enter') void savePriority()
            else if (e.key === 'Escape') editingPriority = null
          }}
        />
      {:else}
        <button
          class="priority-text"
          class:blank={!p}
          title="Click to change"
          onclick={() => editPriority(h.key)}
        >
          {p ? p.text : h.key === 'day' ? 'Set today’s priority' : h.blank}
        </button>
        {#if p && !p.fresh}
          <span class="priority-old">left over from {friendlyDate(p.setOn)}</span>
        {/if}
      {/if}
    </li>
  {/each}
</ul>

<style>
  /* Priorities: a label, and the words, which are a button that opens a field. */
  .priority {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--sp-1) var(--sp-3);
    padding: var(--sp-1) 0;
  }
  .priority-when {
    flex: none;
    width: 5.5rem;
    color: var(--fg-faint);
    font-size: var(--text-xs);
    font-weight: 650;
    letter-spacing: 0.05em;
    text-transform: uppercase;
  }
  .priority-text {
    flex: 1;
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    color: var(--fg);
    font-size: var(--text-base);
    text-align: left;
    cursor: text;
  }
  .priority-text.blank {
    color: var(--fg-subtle);
  }
  .priority-input {
    flex: 1;
    min-width: 0;
    font-size: var(--text-base);
  }
  .priority-old {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }

  .plain {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }
</style>
