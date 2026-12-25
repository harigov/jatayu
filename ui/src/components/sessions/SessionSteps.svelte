<script lang="ts">
  // Everything a session holds: a line an exercise for a workout, a line a
  // step for anything else.

  import { health } from '../../lib/health/health.svelte'
  import {
    amountWords,
    easedWords,
    stepPlace,
    stepTitle,
    whyWords,
  } from '../../lib/sessions/sessions'
  import type { Exercise, Sitting } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import { durationWords, weightUnit } from './unit'

  let {
    sitting,
    why = false,
    onchange,
  }: {
    sitting: Sitting
    /** Say why each weight is what it is, before starting. */
    why?: boolean
    onchange?: () => void
  } = $props()

  const unit = $derived(weightUnit())
  const current = $derived(sitting.steps.find((s) => s.id === sitting.current))

  function row(exercise: Exercise) {
    const sets = sitting.steps.filter((s) => s.kind === 'set' && s.exercise === exercise.id)
    const amount = (sets.find((s) => s.state === 'waiting') ?? sets.at(-1))?.amount ?? {}
    const each = amount.reps ?? (amount.seconds && durationWords(amount.seconds))
    const heavy = amount.weightKg !== undefined && amountWords({ weightKg: amount.weightKg }, unit)
    const planned = exercise.planned.weightKg
    return {
      value: [each ? `${sets.length} × ${each}` : `${sets.length}`, heavy || null]
        .filter(Boolean)
        .join(' · '),
      was:
        planned !== undefined && amount.weightKg !== undefined && amount.weightKg < planned
          ? health.toDisplay('weight', planned)
          : null,
      done: sets.filter((s) => s.state === 'done').length,
      of: sets.length,
      on: current?.exercise === exercise.id,
    }
  }
</script>

<section class="steps">
  <div class="lead">
    <h3 class="eyebrow">Steps</h3>
    {#if onchange}<button class="link" onclick={onchange}>Change today</button>{/if}
  </div>
  <ul>
    {#if sitting.exercises?.length}
      {#each sitting.exercises as exercise (exercise.id)}
        {@const at = row(exercise)}
        <li class:on={at.on}>
          <span class="name">
            {exercise.name}
            {#if why && exercise.why}<small>{whyWords(exercise, unit)}</small>{/if}
          </span>
          <span class="value"
            >{at.value}
            {#if at.was !== null}<s>{at.was}</s>{/if}</span
          >
          <span class="end">{at.on || at.done > 0 ? `${at.done} of ${at.of}` : ''}</span>
        </li>
      {/each}
    {:else}
      {#each sitting.steps.filter((s) => s.kind !== 'rest') as step (step.id)}
        <li class:on={step.id === sitting.current} class:gone={step.state !== 'waiting'}>
          <span class="name">
            {stepTitle(sitting, step)}
            {#if why && step.how}<small>{step.how}</small>{/if}
          </span>
          <span class="value">
            {[
              step.of > 1 ? stepPlace(sitting, step) : '',
              step.seconds ? durationWords(step.seconds) : '',
            ]
              .filter(Boolean)
              .join(' · ')}
          </span>
          <span class="end">
            {#if step.state === 'done'}<Icon name="tick" size={14} />{/if}
            {#if step.state === 'skipped'}Skipped{/if}
          </span>
        </li>
      {/each}
    {/if}
  </ul>
  {#if sitting.exercises?.some((e) => e.eased)}
    <p class="note">{easedWords(sitting, unit)}</p>
  {/if}
</section>

<style>
  .steps {
    padding: var(--sp-3) var(--sp-5);
  }
  .lead {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: var(--sp-1);
  }
  h3 {
    margin: 0;
  }
  .link {
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) 0;
    border-bottom: 1px solid var(--border);
  }
  .name {
    flex: 1;
    min-width: 0;
  }
  .on .name {
    font-weight: 600;
  }
  .gone .name {
    color: var(--fg-subtle);
  }
  small {
    display: block;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-weight: 400;
  }
  .value {
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  s {
    color: var(--fg-subtle);
  }
  .end {
    min-width: 44px;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    text-align: right;
  }
  .note {
    margin: var(--sp-3) 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
</style>
