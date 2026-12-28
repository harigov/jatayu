<script lang="ts">
  // The exercises left of a workout, to lighten, shorten, swap, take out or
  // add to, for this once.

  import { health } from '../../lib/health/health.svelte'
  import { amountWords } from '../../lib/sessions/sessions'
  import { isWorkingSet, MAX_WARMUP_SETS, warmUps } from '../../lib/sessions/sitting'
  import type { Sitting, TodayExercise } from '../../lib/types'
  import { menu } from '../../lib/ui/menu.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import ExercisePick from './ExercisePick.svelte'
  import Stepper from './Stepper.svelte'
  import type { Intent, Picked } from './intent'
  import { durationWords, switchUnit, weightStep, weightUnit } from './unit'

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
      : sitting.steps.filter((s) => s.exercise === id && isWorkingSet(s) && s.state !== 'waiting')
          .length

  /** Lifted, so it can be warmed up for: one added today too. */
  const ramped = (e: TodayExercise) =>
    e.id === undefined
      ? e.measure === 'weightReps'
      : !!sitting.exercises?.find((x) => x.id === e.id)?.ramp

  /** The warm-up sets using the list as it stands would give: what was asked
   *  for, else as many as the weight typed here takes. Once one is gone
   *  through, the ones there are. */
  function warmUpsOf(e: TodayExercise): number {
    if (e.warmupSets !== undefined && e.warmupSets !== null) return e.warmupSets
    if (e.id === undefined) return 0
    const warm = sitting.steps.filter((s) => s.exercise === e.id && s.kind === 'set' && s.warmup)
    const ramp = sitting.exercises?.find((x) => x.id === e.id)?.ramp
    if (!ramp || warm.some((s) => s.state !== 'waiting')) return warm.length
    const amount = { weightKg: e.weightKg, reps: e.reps }
    return warmUps({ ...ramp, pounds: unit === 'lb' }, amount).length
  }

  /** A stretch added today: held once, or once a side. */
  const held = (to: Picked) => ({ sets: to.sides ? 2 : 1, seconds: 30 })

  const isTimed = (to: Picked) => to.measure === 'time' || to.measure === 'distanceTime'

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

  function swap(at: number, to: Picked) {
    const old = exercises[at]!
    // Sets already made stay the old exercise's; the new one gets the others.
    const sets = Math.max(old.sets - made(old.id), 1)
    const amount = isTimed(to) ? { seconds: old.seconds ?? 60 } : { reps: old.reps ?? 8 }
    exercises[at] = to.stretch ? { ...to, ...held(to) } : { ...to, sets, ...amount }
    swapping = -1
    onedit()
  }

  const isStretched = (e: TodayExercise) =>
    e.id === undefined ? !!e.stretch : !!sitting.exercises?.find((x) => x.id === e.id)?.stretch

  function add(to: Picked) {
    // A stretch's one or two holds say nothing about how much to lift.
    const like = exercises.filter((e) => !isStretched(e)).at(-1)
    const usual = {
      sets: like?.sets ?? 3,
      ...(isTimed(to) ? { seconds: like?.seconds ?? 60 } : { reps: like?.reps ?? 8 }),
    }
    exercises.push({ ...to, ...(to.stretch ? held(to) : usual) })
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
        <ExercisePick placeholder="Swap for…" onpick={(to: Picked) => swap(at, to)} />
      {:else}
        <div class="figures">
          {#if exercise.measure === 'weightReps' || exercise.weightKg !== undefined}
            <Stepper
              name="weight"
              {unit}
              step={weightStep()}
              value={exercise.weightKg === undefined ? undefined : health.lifted(exercise.weightKg)}
              onchange={(n: number) => set(at, { weightKg: health.weightKg(n) })}
              onunit={switchUnit}
            />
          {:else if exercise.seconds !== undefined}
            <Stepper
              name="time"
              unit="s"
              step={5}
              min={5}
              value={exercise.seconds}
              onchange={(n: number) => set(at, { seconds: n })}
            />
          {:else if exercise.reps !== undefined}
            <Stepper
              name="reps"
              unit="reps"
              min={1}
              value={exercise.reps}
              onchange={(n: number) => set(at, { reps: n })}
            />
          {/if}
          <Stepper
            name="sets"
            unit="sets"
            min={Math.max(made(exercise.id), 1)}
            max={20}
            value={exercise.sets}
            onchange={(n: number) => set(at, { sets: n })}
          />
        </div>
        <!-- On a line of its own: three would crowd a phone. With a set made
             there is nothing left to warm up for. -->
        {#if ramped(exercise) && !made(exercise.id)}
          <div class="figures warm">
            <Stepper
              name="warm-ups"
              unit="warm-ups"
              max={MAX_WARMUP_SETS}
              value={warmUpsOf(exercise)}
              onchange={(n: number) => set(at, { warmupSets: n })}
            />
          </div>
        {/if}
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
    flex-wrap: wrap;
    gap: var(--sp-2) var(--sp-5);
    margin-top: var(--sp-2);
  }
  .warm {
    --stepper-figure: var(--text-lg);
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
