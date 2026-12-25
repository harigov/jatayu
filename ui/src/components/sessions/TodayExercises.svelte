<script lang="ts">
  // The exercises left of a workout, to lighten, shorten, swap, take out or
  // add to, for this once.

  import { health } from '../../lib/health/health.svelte'
  import { amountWords } from '../../lib/sessions/sessions'
  import type { Sitting, TodayExercise } from '../../lib/types'
  import { menu } from '../../lib/ui/menu.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import ExercisePick from './ExercisePick.svelte'
  import Stepper from './Stepper.svelte'
  import type { Intent } from './intent'
  import { durationWords, weightStep, weightUnit } from './unit'

  let {
    sitting,
    exercises = $bindable(),
    intent,
    onedit,
  }: {
    sitting: Sitting
    exercises: TodayExercise[]
    intent: Intent
    /** Something was changed by hand. */
    onedit: () => void
  } = $props()

  const unit = $derived(weightUnit())

  // svelte-ignore state_referenced_locally
  let swapping = $state(
    intent?.type === 'swap' ? exercises.findIndex((e) => e.id === intent.exercise) : -1,
  )
  // svelte-ignore state_referenced_locally
  let adding = $state(intent?.type === 'add')

  const made = (id: number | undefined) =>
    id === undefined
      ? 0
      : sitting.steps.filter((s) => s.exercise === id && s.kind === 'set' && s.state !== 'waiting')
          .length

  function planned(id: number | undefined): string {
    const plan = sitting.exercises?.find((e) => e.id === id)?.planned
    if (!plan) return 'Added today'
    const each = plan.reps ?? (plan.seconds && durationWords(plan.seconds))
    const sets = each ? `${plan.sets} × ${each}` : `${plan.sets}`
    if (plan.weightKg === undefined) return `Planned: ${sets}`
    return `Planned: ${sets} at ${amountWords({ weightKg: plan.weightKg }, unit)}`
  }

  function set(at: number, more: Partial<TodayExercise>) {
    exercises[at] = { ...exercises[at]!, ...more }
    onedit()
  }

  function takeOut(at: number) {
    exercises.splice(at, 1)
    swapping = -1
    onedit()
  }

  function swap(at: number, to: Pick<TodayExercise, 'name' | 'exercise' | 'measure'>) {
    const old = exercises[at]!
    // Sets already made stay the old exercise's; the new one gets the others.
    const sets = Math.max(old.sets - made(old.id), 1)
    exercises[at] = { ...to, sets, reps: old.reps, seconds: old.seconds }
    swapping = -1
    onedit()
  }

  function add(to: Pick<TodayExercise, 'name' | 'exercise' | 'measure'>) {
    const like = exercises.at(-1)
    const timed = to.measure === 'time' || to.measure === 'distanceTime'
    exercises.push({
      ...to,
      sets: like?.sets ?? 3,
      ...(timed ? { seconds: like?.seconds ?? 60 } : { reps: like?.reps ?? 8 }),
    })
    adding = false
    onedit()
  }

  function more(e: MouseEvent, at: number) {
    menu.show(e, [
      { label: 'Swap exercise', icon: 'refresh', run: () => (swapping = at) },
      { label: 'Take out today', icon: 'close', run: () => takeOut(at) },
    ])
  }
</script>

<ul>
  {#each exercises as exercise, at (exercise.id ?? `new-${at}`)}
    <li>
      <div class="lead">
        <div class="words">
          <b>{exercise.name}</b>
          <small>{planned(exercise.id)}</small>
        </div>
        <IconButton
          icon="more"
          label="More for {exercise.name}"
          size="small"
          menu
          data-menu-trigger
          onclick={(e: MouseEvent) => more(e, at)}
        />
      </div>
      {#if swapping === at}
        <ExercisePick placeholder="Swap for…" onpick={(to) => swap(at, to)} />
      {:else}
        <div class="figures">
          {#if exercise.measure === 'weightReps' || exercise.weightKg !== undefined}
            <Stepper
              name="weight"
              {unit}
              step={weightStep()}
              value={exercise.weightKg === undefined
                ? undefined
                : health.toDisplay('weight', exercise.weightKg)}
              onchange={(n) => set(at, { weightKg: health.weightKg(n) })}
            />
          {:else if exercise.seconds !== undefined}
            <Stepper
              name="time"
              unit="s"
              step={5}
              min={5}
              value={exercise.seconds}
              onchange={(n) => set(at, { seconds: n })}
            />
          {:else if exercise.reps !== undefined}
            <Stepper
              name="reps"
              unit="reps"
              min={1}
              value={exercise.reps}
              onchange={(n) => set(at, { reps: n })}
            />
          {/if}
          <Stepper
            name="sets"
            unit="sets"
            min={Math.max(made(exercise.id), 1)}
            max={20}
            value={exercise.sets}
            onchange={(n) => set(at, { sets: n })}
          />
        </div>
      {/if}
    </li>
  {/each}
</ul>

{#if adding}
  <ExercisePick placeholder="Add an exercise…" onpick={add} />
{:else}
  <button class="add" onclick={() => (adding = true)}>
    <Icon name="plus" size={14} />Add an exercise
  </button>
{/if}

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    padding: var(--sp-3) 0;
    border-bottom: 1px solid var(--border);
  }
  .lead {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-1);
  }
  .words {
    flex: 1;
    min-width: 0;
  }
  b {
    display: block;
    font-weight: 500;
  }
  small {
    display: block;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .figures {
    --stepper-figure: var(--text-xl);
    display: flex;
    gap: var(--sp-5);
    margin-top: var(--sp-2);
  }
  .add {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    padding-top: var(--sp-3);
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  :global([data-phone]) .figures {
    gap: var(--sp-3);
  }
  :global([data-phone]) .add {
    min-height: 44px;
  }
</style>
