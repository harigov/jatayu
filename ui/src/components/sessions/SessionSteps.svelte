<script lang="ts">
  // Everything a session holds: a line an exercise for a workout, a line a
  // step for anything else. A line opens how it is done.

  import { health } from '../../lib/health/health.svelte'
  import {
    amountWords,
    easedWords,
    stepPlace,
    stepTitle,
    whyWords,
  } from '../../lib/sessions/sessions'
  import { isWorkingSet } from '../../lib/sessions/sitting'
  import type { Exercise, Sitting, Step } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import HowTo from './HowTo.svelte'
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

  /** The exercise or the step whose "How it's done" is open. */
  let open = $state<number | null>(null)
  const toggle = (id: number) => (open = open === id ? null : id)

  function row(exercise: Exercise) {
    const mine = sitting.steps.filter((s) => s.exercise === exercise.id)
    const sets = mine.filter(isWorkingSet)
    const warm = mine.filter((s) => s.kind === 'set' && s.warmup).length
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
          ? Math.round(health.lifted(planned) * 10) / 10
          : null,
      warm: warm ? `${warm} warm-up${warm === 1 ? '' : 's'}` : '',
      done: sets.filter((s) => s.state === 'done').length,
      of: sets.length,
      on: current?.exercise === exercise.id,
    }
  }
</script>

{#snippet said(step: Step)}
  <span class="name">
    {stepTitle(sitting, step)}
    {#if why && step.how}<small>{step.how}</small>{/if}
  </span>
  <span class="value">
    {[step.of > 1 ? stepPlace(sitting, step) : '', step.seconds ? durationWords(step.seconds) : '']
      .filter(Boolean)
      .join(' · ')}
  </span>
  <span class="end">
    {#if step.state === 'done'}<Icon name="tick" size={14} />{/if}
    {#if step.state === 'skipped'}Skipped{/if}
  </span>
{/snippet}

<section class="steps">
  <div class="lead">
    <h3 class="eyebrow">Steps</h3>
    {#if onchange}<button class="link" onclick={onchange}>Change today</button>{/if}
  </div>
  <ul>
    {#if sitting.exercises?.length}
      {#each sitting.exercises as exercise (exercise.id)}
        {@const at = row(exercise)}
        <li class="opens" class:on={at.on}>
          <button
            type="button"
            class="line"
            aria-expanded={open === exercise.id}
            onclick={() => toggle(exercise.id)}
          >
            <span class="name">
              {exercise.name}
              {#if at.warm}<small>{at.warm}</small>{/if}
              {#if why && exercise.why}<small>{whyWords(exercise, unit)}</small>{/if}
            </span>
            <span class="value"
              >{at.value}
              {#if at.was !== null}<s>{at.was}</s>{/if}</span
            >
            <span class="end">{at.on || at.done > 0 ? `${at.done} of ${at.of}` : ''}</span>
          </button>
          {#if open === exercise.id}
            <div class="how-under">
              <HowTo what={exercise.name} exercise={exercise.exercise ?? ''} />
            </div>
          {/if}
        </li>
      {/each}
    {:else}
      {#each sitting.steps.filter((s) => s.kind !== 'rest') as step (step.id)}
        {@const opens = step.kind === 'do'}
        <li
          class:opens
          class:on={step.id === sitting.current}
          class:gone={step.state !== 'waiting'}
        >
          {#if opens}
            <button
              type="button"
              class="line"
              aria-expanded={open === step.id}
              onclick={() => toggle(step.id)}
            >
              {@render said(step)}
            </button>
            {#if open === step.id}
              <div class="how-under"><HowTo what={step.what} exercise={null} /></div>
            {/if}
          {:else}
            {@render said(step)}
          {/if}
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
  li.opens {
    display: block;
    padding: 0;
  }
  .line {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    width: 100%;
    padding: var(--sp-2) 0;
    text-align: left;
  }
  .line:hover {
    background: var(--bg-hover);
  }
  .how-under {
    padding-bottom: var(--sp-3);
  }
  :global([data-phone]) .line {
    min-height: 44px;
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
