<script lang="ts">
  // The summary after "Finish": how long the session ran, how many sets and
  // how much was lifted, any record broken, the muscles worked, and a way to
  // keep the session as a routine for next time.
  //
  // Shown over the Training pane; Done closes it. Records are read from the
  // training summary the finish refreshed, so a record the vault did not
  // count is not claimed here either.

  import { untrack } from 'svelte'
  import { health } from '../../lib/health/health.svelte'
  import {
    muscleName,
    routineFromWorkout,
    sessionVolumeKg,
    sessionWorkingSets,
  } from '../../lib/health/health'
  import { durationText } from '../../lib/health/health'
  import { dateFormat, formatInstantTime, formatMinutes } from '../../lib/format'
  import { figureRuns } from '../../lib/ui/figure'
  import { minutesBetween } from '../../lib/time'
  import type { Muscle, PersonalRecord } from '../../lib/types'
  import StatTile from '../ui/StatTile.svelte'
  import Icon from '../ui/Icon.svelte'
  import Sheet from '../ui/Sheet.svelte'

  interface Props {
    workout: import('../../lib/types').Workout
  }

  const { workout }: Props = $props()

  const sets = $derived(sessionWorkingSets(workout))
  const volume = $derived(sessionVolumeKg(workout))
  const durationMinutes = $derived(minutesBetween(workout.start, workout.end))
  const duration = $derived(durationMinutes < 1 ? 'Under a minute' : durationText(durationMinutes))
  const when = $derived(
    `${dateFormat({ weekday: 'short', day: 'numeric', month: 'short' }).format(new Date(workout.start))} · ${formatInstantTime(workout.start)}`,
  )

  const records = $derived(
    (health.training?.records ?? []).filter((r) => r.workoutId === workout.id),
  )

  let muscles = $state<Muscle[]>([])
  $effect(() => {
    const current = workout
    let gone = false
    void health.musclesForWorkout(current).then((found) => {
      if (!gone) muscles = found
    })
    return () => {
      gone = true
    }
  })

  function recordKind(kind: PersonalRecord['kind']): string {
    if (kind === 'heaviestWeight') return 'Heaviest weight'
    if (kind === 'bestE1rm') return 'Best one-rep max (estimated)'
    if (kind === 'longestDistance') return 'Longest distance'
    if (kind === 'longestDuration') return 'Longest duration'
    if (kind === 'fastestPace') return 'Fastest pace'
    return 'Most reps'
  }

  function recordValue(record: PersonalRecord): string {
    if (record.kind === 'mostReps') return `${Math.round(record.value)} reps`
    // Distance is held in metres, duration in seconds, pace in seconds a km.
    if (record.kind === 'longestDistance') {
      return `${Math.round(record.value / 10) / 100} km`
    }
    if (record.kind === 'longestDuration') return formatMinutes(Math.round(record.value / 60))
    if (record.kind === 'fastestPace') {
      const secs = Math.round(record.value)
      return `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, '0')} /km`
    }
    return health.showLifted(record.value)
  }

  let routineName = $state(untrack(() => workout.name) || 'Workout')
  let savingRoutine = $state(false)
  let routineSaved = $state('')
  let routineError = $state('')

  async function saveRoutine() {
    if (savingRoutine || routineSaved) return
    routineError = ''
    const name = routineName.trim()
    if (!name) {
      routineError = 'Give the workout a name.'
      return
    }
    const routine = routineFromWorkout(workout, name)
    if (routine.items.length === 0) {
      routineError = 'This workout has no sets to save.'
      return
    }
    savingRoutine = true
    try {
      const saved = await health.saveRoutine(routine)
      if (saved) routineSaved = saved.name
      else routineError = 'Couldn’t save the workout. Try again.'
    } finally {
      savingRoutine = false
    }
  }

  function done() {
    health.dismissSummary()
  }

  function openWorkout() {
    health.dismissSummary()
    health.openWorkout(workout.id)
  }
</script>

<Sheet title="Workout summary" size="medium" onclose={done} onsubmit={done}>
  <p class="when">{when}{workout.name ? ` · ${workout.name}` : ''}</p>

  <div class="tiles">
    <StatTile aligned label="Duration" value={duration} />
    <StatTile aligned label="Working sets" value={String(sets)} />
    <StatTile aligned label="Volume" runs={figureRuns(health.showLifted(volume))} />
  </div>

  {#if records.length > 0}
    <section class="block" aria-labelledby="hws-records">
      <h3 class="eyebrow" id="hws-records">Personal bests</h3>
      <ul class="records">
        {#each records as record, i (i)}
          <li>
            <span class="pr">Best</span>
            <span class="record-name">{record.name}</span>
            <span class="record-value">{recordValue(record)}</span>
            <span class="record-kind">{recordKind(record.kind)}</span>
          </li>
        {/each}
      </ul>
    </section>
  {/if}

  <section class="block" aria-labelledby="hws-muscles">
    <h3 class="eyebrow" id="hws-muscles">Muscles worked</h3>
    {#if muscles.length === 0}
      <p class="quiet">No muscles recorded for these exercises.</p>
    {:else}
      <ul class="muscle-list">
        {#each muscles as muscle (muscle)}
          <li>{muscleName(muscle)}</li>
        {/each}
      </ul>
    {/if}
  </section>

  <section class="block" aria-labelledby="hws-routine">
    <h3 class="eyebrow" id="hws-routine">Save for next time</h3>
    {#if routineSaved}
      <p class="saved" role="status">
        <Icon name="check" size={15} /> Saved as “{routineSaved}”.
      </p>
    {:else}
      <div class="routine-form">
        <label class="field-label" for="hws-routine-name">Name</label>
        <input id="hws-routine-name" class="field" bind:value={routineName} autocomplete="off" />
        <button class="btn" disabled={savingRoutine} onclick={() => void saveRoutine()}>
          {savingRoutine ? 'Saving…' : 'Save for next time'}
        </button>
      </div>
    {/if}
    {#if routineError}<p class="error" role="alert">{routineError}</p>{/if}
  </section>

  {#snippet footer()}
    <button class="btn" onclick={openWorkout}>Open workout</button>
    <span class="spacer"></span>
    <button class="btn btn-primary" onclick={done}>Done</button>
  {/snippet}
</Sheet>

<style>
  .when {
    margin: 0 0 var(--sp-4);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--sp-3) var(--sp-4);
  }
  .block {
    margin-top: var(--sp-5);
  }
  .block .eyebrow {
    margin-bottom: var(--sp-2);
  }
  .quiet {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .records {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .records li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--sp-2);
    font-size: var(--text-sm);
  }
  /* A record: the word, after a dot of the stars' gold. */
  .pr {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .pr::before {
    content: '';
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--star);
  }
  .record-name {
    color: var(--fg);
    font-weight: 500;
  }
  .record-value {
    color: var(--fg);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .record-kind {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .muscle-list {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 0;
    margin: 0;
    padding: 0;
    list-style: none;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .muscle-list li:not(:last-child)::after {
    content: '·';
    margin-inline: var(--sp-2);
  }
  .routine-form {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-2);
  }
  .routine-form .field-label {
    flex: 1 1 100%;
    margin-bottom: 0;
  }
  .routine-form .field {
    flex: 1 1 200px;
    min-width: 0;
  }
  .saved {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin: 0;
    color: var(--success);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .error {
    margin: var(--sp-2) 0 0;
  }

  :global([data-phone]) .tiles {
    grid-template-columns: minmax(0, 1fr);
    gap: var(--sp-3);
  }
</style>
