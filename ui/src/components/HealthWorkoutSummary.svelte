<script lang="ts">
  // The summary after "Finish": how long the session ran, how many sets and
  // how much was lifted, any record broken, the muscles worked, and a way to
  // keep the session as a routine for next time.
  //
  // Shown over the Training pane; Done closes it. Records are read from the
  // training summary the finish refreshed, so a record the vault did not
  // count is not claimed here either.

  import { untrack } from 'svelte'
  import { health } from '../lib/health.svelte'
  import {
    muscleName,
    routineFromWorkout,
    sessionVolumeKg,
    sessionWorkingSets,
  } from '../lib/health'
  import { durationText } from '../lib/health'
  import { dateFormat, formatInstantTime, formatMinutes } from '../lib/format'
  import { minutesBetween } from '../lib/time'
  import { trapFocus } from '../lib/focus'
  import { closesOnBack, phone } from '../lib/phone.svelte'
  import type { Muscle, PersonalRecord } from '../lib/types'
  import StatTile from './StatTile.svelte'
  import Icon from './Icon.svelte'

  interface Props {
    workout: import('../lib/types').Workout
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
    if (kind === 'bestE1rm') return 'Best estimated 1RM'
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
    return health.display('weight', record.value)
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
      routineError = 'Give the routine a name.'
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
      else routineError = 'The routine could not be saved. Try again.'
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

  closesOnBack(
    () => phone.on,
    () => done(),
  )
</script>

<svelte:window
  onkeydown={(e: KeyboardEvent) => {
    if (e.key === 'Escape' && !health.question) done()
  }}
/>

<button class="scrim" aria-label="Close workout summary" onclick={done}></button>
<div class="sheet wide" role="dialog" aria-modal="true" aria-label="Workout summary" use:trapFocus>
  <div class="sheet-scroll">
    <h2 class="title">Workout summary</h2>
    <p class="when">{when}{workout.name ? ` · ${workout.name}` : ''}</p>

    <div class="tiles">
      <StatTile aligned label="Duration" value={duration} />
      <StatTile aligned label="Working sets" value={String(sets)} />
      <StatTile aligned label="Volume" runs={health.figure('weight', volume)} />
    </div>

    {#if records.length > 0}
      <section class="block" aria-labelledby="hws-records">
        <h3 class="eyebrow" id="hws-records">Records</h3>
        <ul class="records">
          {#each records as record, i (i)}
            <li>
              <span class="pr">PR</span>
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
      <h3 class="eyebrow" id="hws-routine">Save as routine</h3>
      {#if routineSaved}
        <p class="saved" role="status">
          <Icon name="check" size={15} /> Saved as “{routineSaved}”.
        </p>
      {:else}
        <div class="routine-form">
          <label class="field-label" for="hws-routine-name">Routine name</label>
          <input id="hws-routine-name" class="field" bind:value={routineName} autocomplete="off" />
          <button class="btn" disabled={savingRoutine} onclick={() => void saveRoutine()}>
            {savingRoutine ? 'Saving…' : 'Save as routine'}
          </button>
        </div>
      {/if}
      {#if routineError}<p class="error" role="alert">{routineError}</p>{/if}
    </section>
  </div>

  <div class="sheet-row">
    <button class="btn" onclick={openWorkout}>Open workout</button>
    <span class="spacer"></span>
    <button class="btn btn-primary" onclick={done}>Done</button>
  </div>
</div>

<style>
  button.scrim {
    border: 0;
    padding: 0;
    cursor: pointer;
  }
  .sheet.wide {
    top: 8%;
    width: min(560px, calc(100vw - var(--sp-8)));
    max-height: 88vh;
  }
  .title {
    margin: 0;
    font-size: var(--text-md);
    font-weight: 620;
    letter-spacing: -0.008em;
  }
  .when {
    margin: var(--sp-1) 0 var(--sp-4);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .tiles {
    --tile-label-case: none;
    --tile-label-track: 0;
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
  .pr {
    padding: 1px 7px;
    border-radius: var(--radius-pill);
    background: color-mix(in oklab, var(--star) 18%, transparent);
    color: var(--fg);
    font-size: var(--text-xs);
    font-weight: 650;
  }
  .record-name {
    color: var(--fg);
    font-weight: 550;
  }
  .record-value {
    color: var(--fg);
    font-weight: 650;
    font-variant-numeric: tabular-nums;
  }
  .record-kind {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .muscle-list {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .muscle-list li {
    padding: 2px 9px;
    border-radius: var(--radius-pill);
    background: var(--bg-sunken);
    color: var(--fg-muted);
    font-size: var(--text-sm);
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
    font-weight: 550;
  }
  .error {
    margin: var(--sp-2) 0 0;
  }

  :global([data-phone]) .sheet.wide {
    top: calc(var(--safe-top) + var(--sp-3));
    width: calc(100vw - var(--sp-6) - var(--safe-left) - var(--safe-right));
    max-height: calc(
      100dvh - var(--safe-top) - var(--sp-3) - var(--bottombar-h) - var(--safe-bottom) - var(--sp-3)
    );
  }
  :global([data-phone]) .tiles {
    grid-template-columns: minmax(0, 1fr);
    gap: var(--sp-3);
  }
  :global([data-phone]) .sheet-row {
    flex-wrap: wrap;
    justify-content: flex-end;
  }
</style>
