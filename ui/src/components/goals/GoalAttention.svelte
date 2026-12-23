<script lang="ts">
  // How much the assistant does for a goal, as three plain words.
  //
  // Quiet only counts. Nudge writes sessions from the plan you agreed,
  // reminds you and suggests changes. Push also moves a missed session on its
  // own and chases. Whatever the setting, changing the strategy needs you; the
  // line under the control says what the chosen word means, so nobody has to
  // guess.

  import { purpose } from '../../lib/goals/purpose.svelte'
  import { attentionHelp, attentionLabel } from '../../lib/goals/goal-plan'
  import type { Attention, Goal } from '../../lib/types'

  let { goal, disabled = false }: { goal: Goal; disabled?: boolean } = $props()

  const LEVELS: Attention[] = ['quiet', 'nudge', 'push']
  const now = $derived<Attention>(goal.attention ?? 'quiet')

  let busy = $state(false)

  async function pick(level: Attention) {
    if (busy || level === now) return
    busy = true
    try {
      await purpose.setAttention(goal.id, level)
    } finally {
      busy = false
    }
  }
</script>

<span class="eyebrow lab" id="attention-{goal.id}">How closely the assistant helps</span>
<div
  class="seg-group"
  class:disabled={disabled || busy}
  role="radiogroup"
  aria-labelledby="attention-{goal.id}"
>
  {#each LEVELS as level (level)}
    <button
      class="seg-opt"
      class:on={now === level}
      role="radio"
      aria-checked={now === level}
      disabled={disabled || busy}
      onclick={() => void pick(level)}
    >
      {attentionLabel(level)}
    </button>
  {/each}
</div>
<p class="hint help" role="status">{attentionHelp(now)}</p>

<style>
  .lab {
    display: block;
    margin: var(--sp-3) 0 var(--sp-1);
  }
  .help {
    margin: var(--sp-1) 0 0;
    font-size: var(--text-xs);
    color: var(--fg-faint);
  }
</style>
