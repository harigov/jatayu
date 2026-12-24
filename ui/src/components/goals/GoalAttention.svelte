<script lang="ts">
  // How much the assistant does for a goal, as three plain words.
  //
  // Quiet only counts. Nudge writes sessions from the plan you agreed,
  // reminds you and suggests changes. Push also moves a missed session on its
  // own and chases. Whatever the setting, changing the strategy needs you; the
  // line under the control says what the chosen word means, so nobody has to
  // guess.

  import { purpose } from '../../lib/goals/purpose.svelte'
  import Segmented from '../ui/Segmented.svelte'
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
<Segmented
  value={now}
  options={LEVELS.map((level) => ({ value: level, label: attentionLabel(level) }))}
  onchange={(level: Attention) => void pick(level)}
  labelledby="attention-{goal.id}"
  disabled={disabled || busy}
/>
<p class="hint help" role="status">{attentionHelp(now)}</p>

<style>
  .lab {
    display: block;
    margin: var(--sp-3) 0 var(--sp-1);
  }
  .help {
    margin: var(--sp-1) 0 0;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  :global([data-phone]) .help {
    font-size: var(--text-sm);
  }
</style>
