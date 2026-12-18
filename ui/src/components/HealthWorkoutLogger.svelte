<script lang="ts">
  // The workout logger: one session, saved through `saveWorkout` after every
  // change, so closing the window loses nothing.
  //
  // The vault can answer a save with a different workout than the one sent:
  // a logged session that overlaps a watch strength workout is moved onto
  // the watch's row and the logged one deleted. The store keeps the workout
  // the vault answered -- its id, times and exercises -- and this component
  // simply reads `health.logger`, so it follows wherever the session went.
  //
  // Each exercise's sets grid follows its measure from the library: weight
  // and reps, reps alone, time, or distance and time. Weight is kept in
  // kilograms and shown in the person's chosen unit. The previous session's
  // numbers are the placeholders. Marking a set done stamps `doneAt` and
  // starts the rest timer; there is no cue sound to reuse, so at zero it
  // vibrates only.

  import { onDestroy } from 'svelte'
  import { api } from '../lib/api'
  import { injuriesMetBy, type LoadingInjury } from '../lib/body'
  import { health } from '../lib/health.svelte'
  import { MUSCLES, blankSet, copySet, formatNumber, measureName, muscleName } from '../lib/health'
  import { trapFocus } from '../lib/focus'
  import { closesOnBack, phone } from '../lib/phone.svelte'
  import { formatInstantTime, plural } from '../lib/format'
  import type {
    ExerciseInfo,
    ExerciseMeasure,
    Muscle,
    TrainingRoutine,
    WorkSet,
  } from '../lib/types'
  import Icon from './Icon.svelte'
  import SwipeRow from './SwipeRow.svelte'

  const MEASURES: ExerciseMeasure[] = ['weightReps', 'reps', 'time', 'distanceTime']

  const session = $derived(health.logger)
  const exercises = $derived(session?.exercises ?? [])
  const weightUnit = $derived(health.displayUnit('weight') || 'kg')

  // Active injuries marked avoid-loading, so an exercise that works their
  // muscles can be flagged before a set is logged.
  let avoidInjuries = $state<LoadingInjury[]>([])

  $effect(() => {
    if (!session) return
    let gone = false
    const load = async () => {
      try {
        const rows = await api.listHealthEntries(undefined, undefined, ['injury'])
        if (gone) return
        avoidInjuries = rows.flatMap((entry) =>
          entry.kind.type === 'injury' && !entry.kind.healed && entry.kind.avoidLoading
            ? [{ region: entry.kind.region, name: entry.kind.name }]
            : [],
        )
      } catch {
        if (!gone) avoidInjuries = []
      }
    }
    void load()
    return () => {
      gone = true
    }
  })

  // Resolve the exercises already in the session, for their measure and
  // primary muscles.
  $effect(() => {
    for (const log of health.logger?.exercises ?? []) {
      if (!health.exerciseFor(log.exercise)) void health.loadExercise(log.exercise, log.name)
    }
  })

  // ── the rest timer ───────────────────────────────────────────────────

  let restLeft = $state<number | null>(null)
  let restTimer: ReturnType<typeof setInterval> | null = null

  function stopTimer() {
    if (restTimer) clearInterval(restTimer)
    restTimer = null
  }

  function stopRest() {
    stopTimer()
    restLeft = null
  }

  function restTick() {
    if (restLeft === null) return
    if (restLeft <= 1) {
      restLeft = 0
      stopTimer()
      navigator.vibrate?.(200)
    } else {
      restLeft -= 1
    }
  }

  function startRest() {
    stopRest()
    const seconds = Math.max(1, Math.round(health.settings?.training?.restSeconds ?? 90))
    restLeft = seconds
    restTimer = setInterval(restTick, 1000)
  }

  function adjustRest(delta: number) {
    if (restLeft === null) return
    const next = Math.max(0, restLeft + delta)
    restLeft = next
    if (next === 0) {
      stopTimer()
      navigator.vibrate?.(200)
    } else if (restTimer === null) {
      restTimer = setInterval(restTick, 1000)
    }
  }

  function clock(seconds: number): string {
    const m = Math.floor(seconds / 60)
    const s = seconds % 60
    return `${m}:${String(s).padStart(2, '0')}`
  }

  onDestroy(stopTimer)

  // ── sets ─────────────────────────────────────────────────────────────

  let extraOpen = $state<Record<string, boolean>>({})
  const extraKey = (exercise: string, index: number) => `${exercise}:${index}`

  function setNumber(
    exercise: string,
    index: number,
    field: 'weightKg' | 'reps' | 'seconds' | 'metres' | 'rpe',
    raw: string,
  ) {
    const text = raw.trim().replace(',', '.')
    if (text === '') {
      void health.updateSetInSession(exercise, index, { [field]: null })
      return
    }
    const n = Number(text)
    if (!Number.isFinite(n) || n < 0) return
    if (field === 'weightKg') {
      void health.updateSetInSession(exercise, index, { weightKg: health.weightKg(n) })
    } else if (field === 'reps') {
      void health.updateSetInSession(exercise, index, { reps: Math.round(n) })
    } else if (field === 'rpe') {
      void health.updateSetInSession(exercise, index, {
        rpe: Math.min(10, Math.max(1, n)),
      })
    } else {
      void health.updateSetInSession(exercise, index, { [field]: n })
    }
  }

  function toggleDone(exercise: string, index: number, set: WorkSet) {
    const done = !set.doneAt
    void health.setSetDone(exercise, index, done)
    if (done) startRest()
  }

  function toggleWarmup(exercise: string, index: number, set: WorkSet) {
    void health.setSetWarmup(exercise, index, set.kind !== 'warmup')
  }

  function toggleExtra(exercise: string, index: number) {
    const key = extraKey(exercise, index)
    extraOpen = { ...extraOpen, [key]: !extraOpen[key] }
  }

  function deleteSet(exercise: string, index: number) {
    const key = extraKey(exercise, index)
    if (extraOpen[key]) {
      const next = { ...extraOpen }
      delete next[key]
      extraOpen = next
    }
    void health.removeSetFromSession(exercise, index)
  }

  function addSet(log: { exercise: string; sets: WorkSet[] }) {
    const last = log.sets[log.sets.length - 1]
    void health.addSetToSession(log.exercise, last ? copySet(last) : blankSet())
  }

  function prevAt(previous: WorkSet[], index: number): WorkSet | undefined {
    return previous[index] ?? previous[previous.length - 1]
  }

  function weightPlaceholder(previous: WorkSet[], index: number): string {
    const w = prevAt(previous, index)?.weightKg
    return w != null ? String(health.toDisplay('weight', w)) : ''
  }

  function repPlaceholder(previous: WorkSet[], index: number): string {
    const reps = prevAt(previous, index)?.reps
    return reps != null ? String(reps) : ''
  }

  function secondsPlaceholder(previous: WorkSet[], index: number): string {
    const seconds = prevAt(previous, index)?.seconds
    return seconds != null ? formatNumber(seconds, 1) : ''
  }

  function metresPlaceholder(previous: WorkSet[], index: number): string {
    const metres = prevAt(previous, index)?.metres
    return metres != null ? formatNumber(metres, 0) : ''
  }

  function setText(measure: ExerciseMeasure, set: WorkSet): string {
    if (measure === 'weightReps') {
      const weight =
        set.weightKg != null
          ? `${formatNumber(health.toDisplay('weight', set.weightKg), 1)} ${weightUnit}`
          : ''
      const reps = set.reps != null ? String(set.reps) : ''
      if (weight && reps) return `${weight} × ${reps}`
      return weight || reps
    }
    if (measure === 'reps') return set.reps != null ? `${set.reps} reps` : ''
    if (measure === 'time') return set.seconds != null ? `${formatNumber(set.seconds, 1)} s` : ''
    const distance = set.metres != null ? `${formatNumber(set.metres, 0)} m` : ''
    const time = set.seconds != null ? `${formatNumber(set.seconds, 1)} s` : ''
    return [distance, time].filter(Boolean).join(' · ')
  }

  function lastTimeText(measure: ExerciseMeasure, previous: WorkSet[]): string {
    if (previous.length === 0) return ''
    const parts = previous
      .slice(0, 3)
      .map((set) => setText(measure, set))
      .filter(Boolean)
    return parts.length > 0 ? `Last time ${parts.join(' · ')}` : ''
  }

  // ── the exercise picker ──────────────────────────────────────────────

  let pickerOpen = $state((health.logger?.exercises?.length ?? 0) === 0)
  let query = $state('')
  let muscle = $state<Muscle | null>(null)
  let commonOnly = $state(false)
  let recentOnly = $state(false)
  let results = $state<ExerciseInfo[]>([])
  let recentList = $state<ExerciseInfo[]>([])
  let searching = $state(false)
  let searched = $state('')
  let searchTicket = 0

  $effect(() => {
    if (!pickerOpen) return
    const q = query.trim()
    const m = muscle
    const common = commonOnly
    const recent = recentOnly
    const ticket = ++searchTicket
    searching = true
    const timer = setTimeout(
      () => {
        void (async () => {
          let found: ExerciseInfo[] = []
          try {
            if (recent) {
              if (recentList.length === 0) recentList = await health.recentExercises()
              const tokens = q
                .toLowerCase()
                .split(/[^a-z0-9]+/)
                .filter(Boolean)
              found = recentList
                .filter((e) => m === null || e.primary.includes(m) || e.secondary.includes(m))
                .filter(
                  (e) =>
                    tokens.length === 0 || tokens.every((t) => e.name.toLowerCase().includes(t)),
                )
            } else {
              found = await health.searchExercises(q, m, common, 40)
            }
          } finally {
            if (ticket === searchTicket) {
              results = found
              searched = q
              searching = false
            }
          }
        })()
      },
      q ? 180 : 0,
    )
    return () => clearTimeout(timer)
  })

  function toggleMuscle(m: Muscle) {
    muscle = muscle === m ? null : m
  }

  function toggleRecent() {
    recentOnly = !recentOnly
    if (recentOnly) commonOnly = false
  }

  function toggleCommon() {
    commonOnly = !commonOnly
    if (commonOnly) recentOnly = false
  }

  function choose(info: ExerciseInfo) {
    void health.addExerciseToSession(info)
    pickerOpen = false
    extraOpen = {}
  }

  // ── creating an own exercise ─────────────────────────────────────────

  let creating = $state(false)
  let createName = $state('')
  let createMuscles = $state<Muscle[]>([])
  let createMeasure = $state<ExerciseMeasure>('weightReps')
  let createBusy = $state(false)
  let createError = $state('')

  function startCreate() {
    creating = true
    createName = query.trim()
    createMuscles = muscle ? [muscle] : []
    createMeasure = 'weightReps'
    createError = ''
  }

  function toggleCreateMuscle(m: Muscle) {
    createMuscles = createMuscles.includes(m)
      ? createMuscles.filter((x) => x !== m)
      : [...createMuscles, m]
  }

  async function createExercise() {
    if (createBusy) return
    const name = createName.trim()
    if (!name) {
      createError = 'Give the exercise a name.'
      return
    }
    if (createMuscles.length === 0) {
      createError = 'Pick at least one muscle.'
      return
    }
    createBusy = true
    createError = ''
    try {
      const saved = await health.saveOwnExercise({
        id: '',
        name,
        primary: [...createMuscles],
        secondary: [],
        measure: createMeasure,
        equipment: '',
      })
      if (!saved) {
        createError = 'The exercise could not be saved. Try again.'
        return
      }
      void health.addExerciseToSession(saved)
      creating = false
      pickerOpen = false
      query = ''
      extraOpen = {}
    } finally {
      createBusy = false
    }
  }

  async function startRoutine(routine: TrainingRoutine) {
    pickerOpen = false
    await health.startSessionFromRoutine(routine)
    extraOpen = {}
  }

  // ── closing and finishing ────────────────────────────────────────────

  let finishing = $state(false)

  async function close() {
    stopRest()
    await health.closeSession()
  }

  async function finish() {
    if (finishing) return
    finishing = true
    stopRest()
    try {
      if (!health.logger) return
      if ((health.logger.exercises?.length ?? 0) === 0) {
        await health.closeSession()
        return
      }
      await health.finishSession()
    } finally {
      finishing = false
    }
  }

  closesOnBack(
    () => phone.on,
    () => {
      if (creating) creating = false
      else if (pickerOpen && exercises.length > 0) pickerOpen = false
      else void close()
    },
  )
</script>

<svelte:window
  onkeydown={(e: KeyboardEvent) => {
    if (e.key !== 'Escape' || health.question) return
    if (creating) creating = false
    else if (pickerOpen && exercises.length > 0) pickerOpen = false
    else void close()
  }}
/>

<div class="scrim"></div>
<div
  class="sheet wide logger"
  role="dialog"
  aria-modal="true"
  aria-label="Workout logger"
  use:trapFocus
>
  <div class="sheet-scroll">
    <header class="head">
      <div>
        <h2 class="title">Workout</h2>
        <p class="when">
          {#if session}
            Started {formatInstantTime(session.start)} · {plural(
              exercises.reduce((n, log) => n + log.sets.length, 0),
              'set',
            )}
          {/if}
        </p>
      </div>
      <button
        class="icon-btn"
        aria-label="Close workout"
        title="Close"
        onclick={() => void close()}
      >
        <Icon name="close" size={16} />
      </button>
    </header>

    {#if restLeft !== null}
      <div class="rest" role="timer" aria-label="Rest timer">
        <Icon name="clock" size={15} />
        <span class="rest-time">{restLeft > 0 ? clock(restLeft) : 'Rest done'}</span>
        {#if restLeft > 0}
          <button class="btn btn-sm" onclick={() => adjustRest(-15)}>−15 s</button>
          <button class="btn btn-sm" onclick={() => adjustRest(15)}>+15 s</button>
        {/if}
        <button class="btn btn-sm" onclick={stopRest}>
          {restLeft > 0 ? 'Skip' : 'Dismiss'}
        </button>
      </div>
    {/if}

    {#if exercises.length === 0 && !pickerOpen}
      <p class="quiet">No exercises yet. Add one to start logging sets.</p>
    {/if}

    {#each exercises as log (log.exercise)}
      {@const info = health.exerciseFor(log.exercise)}
      {@const measure = info?.measure ?? 'weightReps'}
      {@const previous = health.previousSets(log.exercise)}
      <section class="exercise" aria-labelledby={`ex-${log.exercise}`}>
        <div class="ex-head">
          <div class="ex-title">
            <h3 class="ex-name" id={`ex-${log.exercise}`}>{log.name}</h3>
            {#if info && info.primary.length > 0}
              <p class="ex-muscles">{info.primary.map(muscleName).join(', ')}</p>
            {/if}
            {#if info}
              {@const met = injuriesMetBy(info, avoidInjuries)}
              {#if met.length > 0}
                <p class="injury-flag" role="note">
                  <Icon name="alert" size={13} />
                  Avoid loading: {met.map((injury) => injury.name).join(', ')}
                </p>
              {/if}
            {/if}
          </div>
          <button
            class="icon-btn"
            aria-label="Remove {log.name}"
            title="Remove exercise"
            onclick={() => void health.removeExerciseFromSession(log.exercise)}
          >
            <Icon name="close" size={14} />
          </button>
        </div>

        {#if previous.length > 0}
          <p class="last-time">{lastTimeText(measure, previous)}</p>
        {/if}

        <div class="sets measure-{measure}">
          <div class="set-head">
            <span class="set-num">Set</span>
            {#if measure === 'weightReps'}
              <span>Weight ({weightUnit})</span>
              <span>Reps</span>
            {:else if measure === 'reps'}
              <span>Reps</span>
            {:else if measure === 'time'}
              <span>Time (s)</span>
            {:else}
              <span>Distance (m)</span>
              <span>Time (s)</span>
            {/if}
            <span></span>
          </div>

          {#each log.sets as set, i (i)}
            {@const key = extraKey(log.exercise, i)}
            <SwipeRow
              toLeft={() => [
                {
                  label: 'Delete set',
                  icon: 'trash',
                  color: 'var(--danger)',
                  goes: true,
                  run: () => deleteSet(log.exercise, i),
                },
              ]}
            >
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div
                class="set-wrap"
                oncontextmenu={(e) => {
                  e.preventDefault()
                  deleteSet(log.exercise, i)
                }}
              >
                <div class="set-row">
                  <span class="set-num">{i + 1}</span>
                  {#if measure === 'weightReps'}
                    <input
                      class="field cell"
                      type="number"
                      inputmode="decimal"
                      min="0"
                      step="any"
                      aria-label="Weight for {log.name}, set {i + 1}"
                      value={set.weightKg != null
                        ? String(health.toDisplay('weight', set.weightKg))
                        : ''}
                      placeholder={weightPlaceholder(previous, i)}
                      onchange={(e) =>
                        setNumber(log.exercise, i, 'weightKg', e.currentTarget.value)}
                    />
                    <input
                      class="field cell"
                      type="number"
                      inputmode="numeric"
                      min="0"
                      step="1"
                      aria-label="Reps for {log.name}, set {i + 1}"
                      value={set.reps != null ? String(set.reps) : ''}
                      placeholder={repPlaceholder(previous, i)}
                      onchange={(e) => setNumber(log.exercise, i, 'reps', e.currentTarget.value)}
                    />
                  {:else if measure === 'reps'}
                    <input
                      class="field cell"
                      type="number"
                      inputmode="numeric"
                      min="0"
                      step="1"
                      aria-label="Reps for {log.name}, set {i + 1}"
                      value={set.reps != null ? String(set.reps) : ''}
                      placeholder={repPlaceholder(previous, i)}
                      onchange={(e) => setNumber(log.exercise, i, 'reps', e.currentTarget.value)}
                    />
                  {:else if measure === 'time'}
                    <input
                      class="field cell"
                      type="number"
                      inputmode="decimal"
                      min="0"
                      step="any"
                      aria-label="Seconds for {log.name}, set {i + 1}"
                      value={set.seconds != null ? String(set.seconds) : ''}
                      placeholder={secondsPlaceholder(previous, i)}
                      onchange={(e) => setNumber(log.exercise, i, 'seconds', e.currentTarget.value)}
                    />
                  {:else}
                    <input
                      class="field cell"
                      type="number"
                      inputmode="decimal"
                      min="0"
                      step="any"
                      aria-label="Metres for {log.name}, set {i + 1}"
                      value={set.metres != null ? String(set.metres) : ''}
                      placeholder={metresPlaceholder(previous, i)}
                      onchange={(e) => setNumber(log.exercise, i, 'metres', e.currentTarget.value)}
                    />
                    <input
                      class="field cell"
                      type="number"
                      inputmode="decimal"
                      min="0"
                      step="any"
                      aria-label="Seconds for {log.name}, set {i + 1}"
                      value={set.seconds != null ? String(set.seconds) : ''}
                      placeholder={secondsPlaceholder(previous, i)}
                      onchange={(e) => setNumber(log.exercise, i, 'seconds', e.currentTarget.value)}
                    />
                  {/if}
                  <span class="set-actions">
                    <button
                      class="set-btn tick"
                      class:done={!!set.doneAt}
                      aria-label={set.doneAt
                        ? `Mark ${log.name} set ${i + 1} not done`
                        : `Mark ${log.name} set ${i + 1} done`}
                      aria-pressed={!!set.doneAt}
                      title={set.doneAt ? 'Done' : 'Mark done'}
                      onclick={() => toggleDone(log.exercise, i, set)}
                    >
                      <Icon name="check" size={15} />
                    </button>
                    <button
                      class="set-btn warm"
                      class:on={set.kind === 'warmup'}
                      aria-label="Warm-up for {log.name}, set {i + 1}"
                      aria-pressed={set.kind === 'warmup'}
                      title="Warm-up"
                      onclick={() => toggleWarmup(log.exercise, i, set)}
                    >
                      W
                    </button>
                    <button
                      class="set-btn"
                      aria-label="More options for {log.name}, set {i + 1}"
                      aria-expanded={!!extraOpen[key]}
                      onclick={() => toggleExtra(log.exercise, i)}
                    >
                      …
                    </button>
                    <button
                      class="set-btn danger"
                      aria-label="Delete {log.name}, set {i + 1}"
                      title="Delete set"
                      onclick={() => deleteSet(log.exercise, i)}
                    >
                      <Icon name="trash" size={13} />
                    </button>
                  </span>
                </div>
                {#if extraOpen[key]}
                  <div class="set-extra">
                    <label class="rpe">
                      <span>RPE</span>
                      <input
                        class="field cell rpe-input"
                        type="number"
                        inputmode="decimal"
                        min="1"
                        max="10"
                        step="0.5"
                        placeholder="1–10"
                        aria-label="RPE for {log.name}, set {i + 1}"
                        value={set.rpe != null ? String(set.rpe) : ''}
                        onchange={(e) => setNumber(log.exercise, i, 'rpe', e.currentTarget.value)}
                      />
                    </label>
                    {#if set.doneAt}
                      <span class="done-at">Done {formatInstantTime(set.doneAt)}</span>
                    {/if}
                  </div>
                {/if}
              </div>
            </SwipeRow>
          {/each}
        </div>

        <button class="btn btn-outline btn-sm add-set" onclick={() => addSet(log)}>
          <Icon name="plus" size={13} /> Set
        </button>
      </section>
    {/each}

    <div class="picker-toggle">
      <button class="btn btn-outline" onclick={() => (pickerOpen = !pickerOpen)}>
        <Icon name={pickerOpen ? 'close' : 'plus'} size={13} />
        {pickerOpen ? 'Close exercise picker' : 'Add exercise'}
      </button>
    </div>

    {#if pickerOpen}
      <section class="picker" aria-label="Exercise picker">
        <label class="field-label" for="wlog-search">Search exercises</label>
        <input
          id="wlog-search"
          class="field"
          type="search"
          placeholder="Bench press, squat…"
          autocomplete="off"
          bind:value={query}
        />

        <div class="filters" role="group" aria-label="Filter exercises">
          <button
            class="chip"
            class:on={recentOnly}
            aria-pressed={recentOnly}
            onclick={toggleRecent}>Recent</button
          >
          <button
            class="chip"
            class:on={commonOnly}
            aria-pressed={commonOnly}
            onclick={toggleCommon}>Common</button
          >
          <span class="filter-sep" aria-hidden="true"></span>
          {#each MUSCLES as m (m)}
            <button
              class="chip"
              class:on={muscle === m}
              aria-pressed={muscle === m}
              onclick={() => toggleMuscle(m)}>{muscleName(m)}</button
            >
          {/each}
        </div>

        {#if health.settings && health.settings.routines.length > 0}
          <div class="routine-start">
            <span class="field-label">Start from routine</span>
            <div class="chips-row">
              {#each health.settings.routines as routine (routine.id)}
                <button class="chip outline" onclick={() => void startRoutine(routine)}>
                  {routine.name}
                </button>
              {/each}
            </div>
          </div>
        {/if}

        {#if creating}
          <form
            class="create"
            onsubmit={(e) => {
              e.preventDefault()
              void createExercise()
            }}
          >
            <label class="create-field">
              <span class="field-label">Name</span>
              <input class="field" bind:value={createName} autocomplete="off" />
            </label>
            <div>
              <span class="field-label">Muscles</span>
              <div class="filters" role="group" aria-label="Muscles for the new exercise">
                {#each MUSCLES as m (m)}
                  <button
                    type="button"
                    class="chip"
                    class:on={createMuscles.includes(m)}
                    aria-pressed={createMuscles.includes(m)}
                    onclick={() => toggleCreateMuscle(m)}>{muscleName(m)}</button
                  >
                {/each}
              </div>
            </div>
            <label class="create-field">
              <span class="field-label">Measure</span>
              <select class="field" bind:value={createMeasure}>
                {#each MEASURES as measure (measure)}
                  <option value={measure}>{measureName(measure)}</option>
                {/each}
              </select>
            </label>
            {#if createError}<p class="error" role="alert">{createError}</p>{/if}
            <div class="create-actions">
              <button type="button" class="btn" onclick={() => (creating = false)}>Cancel</button>
              <button type="submit" class="btn btn-primary" disabled={createBusy}>
                {createBusy ? 'Saving…' : 'Create exercise'}
              </button>
            </div>
          </form>
        {:else}
          <div class="results" aria-label="Exercise results">
            {#if searching && results.length === 0}
              <p class="quiet">Searching…</p>
            {:else if results.length === 0}
              <p class="quiet">
                No exercises match{searched ? ` “${searched}”` : ''}. Create it below.
              </p>
            {:else}
              {#each results as info (info.id)}
                <button class="result" onclick={() => choose(info)}>
                  <span class="result-name">{info.name}</span>
                  <span class="result-muscles">
                    {info.primary.length > 0
                      ? info.primary.map(muscleName).join(', ')
                      : 'No muscles listed'}
                  </span>
                  {#if info.own}<span class="result-tag">Yours</span>{/if}
                </button>
              {/each}
            {/if}
          </div>
          <button class="btn btn-outline btn-sm create-open" onclick={startCreate}>
            <Icon name="plus" size={13} /> Create exercise
          </button>
        {/if}
      </section>
    {/if}
  </div>

  <div class="sheet-row">
    <button class="btn" onclick={() => void close()}>Close</button>
    <span class="spacer"></span>
    <button class="btn btn-primary" disabled={finishing} onclick={() => void finish()}>
      {finishing ? 'Saving…' : 'Finish'}
    </button>
  </div>
</div>

<style>
  .sheet.wide {
    top: 4%;
    width: min(760px, calc(100vw - var(--sp-8)));
    max-height: 92vh;
  }
  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-3);
    margin-bottom: var(--sp-3);
  }
  .title {
    margin: 0;
    font-size: var(--text-md);
    font-weight: 620;
    letter-spacing: -0.008em;
  }
  .when {
    margin: 2px 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .icon-btn {
    flex: none;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: var(--radius-sm);
    color: var(--fg-subtle);
  }
  .icon-btn:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .quiet {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }

  .rest {
    position: sticky;
    top: 0;
    z-index: 2;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--sp-2);
    margin-bottom: var(--sp-3);
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    border: 1px solid var(--border);
    background: var(--bg-raised);
    color: var(--fg-muted);
  }
  .rest-time {
    min-width: 3.5em;
    color: var(--fg);
    font-size: var(--text-md);
    font-weight: 650;
    font-variant-numeric: tabular-nums;
  }

  .exercise {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin-top: var(--sp-4);
    padding-top: var(--sp-3);
    border-top: 1px solid color-mix(in oklab, var(--border) 60%, transparent);
  }
  .exercise:first-of-type {
    margin-top: 0;
    padding-top: 0;
    border-top: 0;
  }
  .ex-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .ex-title {
    min-width: 0;
  }
  .ex-name {
    margin: 0;
    color: var(--fg);
    font-size: var(--text-base);
    font-weight: 620;
  }
  .ex-muscles {
    margin: 2px 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .injury-flag {
    display: flex;
    align-items: center;
    gap: 4px;
    margin: 3px 0 0;
    color: var(--danger);
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .last-time {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }

  .sets {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
  }
  .set-head,
  .set-row {
    display: grid;
    align-items: center;
    gap: var(--sp-2);
  }
  .measure-weightReps .set-head,
  .measure-weightReps .set-row {
    grid-template-columns: 1.8em minmax(0, 1fr) minmax(0, 1fr) auto;
  }
  .measure-reps .set-head,
  .measure-reps .set-row,
  .measure-time .set-head,
  .measure-time .set-row {
    grid-template-columns: 1.8em minmax(0, 1fr) auto;
  }
  .measure-distanceTime .set-head,
  .measure-distanceTime .set-row {
    grid-template-columns: 1.8em minmax(0, 1fr) minmax(0, 1fr) auto;
  }
  .set-head {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .set-num {
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .set-wrap {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    border-radius: var(--radius-sm);
    padding-block: 1px;
  }
  .field.cell {
    height: 34px;
    padding: 0 var(--sp-2);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .set-actions {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }
  .set-btn {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--bg-raised);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 650;
  }
  .set-btn:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .set-btn.tick.done {
    color: var(--success);
    border-color: color-mix(in oklab, var(--success) 40%, var(--border));
    background: color-mix(in oklab, var(--success) 12%, var(--bg-raised));
  }
  .set-btn.warm.on {
    color: var(--warning);
    border-color: color-mix(in oklab, var(--warning) 40%, var(--border));
    background: color-mix(in oklab, var(--warning) 12%, var(--bg-raised));
  }
  .set-btn.danger:hover {
    color: var(--danger);
    background: color-mix(in oklab, var(--danger) 12%, transparent);
  }
  .set-extra {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--sp-3);
    padding: 0 0 var(--sp-1) calc(1.8em + var(--sp-2));
  }
  .rpe {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .rpe-input {
    width: 74px;
  }
  .done-at {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .add-set {
    align-self: flex-start;
  }

  .picker-toggle {
    margin-top: var(--sp-5);
  }
  .picker {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    margin-top: var(--sp-3);
    padding: var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-sunken);
    min-width: 0;
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
  }
  .filter-sep {
    width: 1px;
    margin: 2px var(--sp-1);
    background: var(--border);
  }
  .chip {
    display: inline-flex;
    align-items: center;
    min-height: 28px;
    padding: 0 var(--sp-3);
    border-radius: var(--radius-pill);
    border: 1px solid var(--border);
    background: var(--bg-raised);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 550;
  }
  .chip:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .chip.on {
    border-color: var(--accent);
    background: color-mix(in oklab, var(--accent) 14%, var(--bg-raised));
    color: var(--fg);
    font-weight: 650;
  }
  .chip.outline {
    border-color: var(--accent);
    color: var(--accent);
  }
  .chips-row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
  }
  .routine-start .field-label {
    margin-bottom: var(--sp-1);
  }
  .results {
    display: flex;
    flex-direction: column;
    max-height: 260px;
    overflow-y: auto;
    border-radius: var(--radius-sm);
    background: var(--bg-raised);
    border: 1px solid var(--border);
  }
  .result {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 2px var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    text-align: left;
  }
  .result + .result {
    border-top: 1px solid color-mix(in oklab, var(--border) 55%, transparent);
  }
  .result:hover {
    background: var(--bg-hover);
  }
  .result-name {
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 550;
  }
  .result-muscles {
    grid-column: 1;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .result-tag {
    grid-column: 2;
    grid-row: 1 / span 2;
    align-self: center;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .create-open {
    align-self: flex-start;
  }
  .create {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding-top: var(--sp-2);
    border-top: 1px solid var(--border);
  }
  .create-field .field-label {
    margin-bottom: var(--sp-1);
  }
  .create .field-label {
    margin-bottom: var(--sp-1);
  }
  .create-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
  .error {
    margin: 0;
    color: var(--danger);
    font-size: var(--text-sm);
  }

  :global([data-phone]) .sheet.wide {
    top: calc(var(--safe-top) + var(--sp-3));
    width: calc(100vw - var(--sp-6) - var(--safe-left) - var(--safe-right));
    max-height: calc(
      100dvh - var(--safe-top) - var(--sp-3) - var(--bottombar-h) - var(--safe-bottom) - var(--sp-3)
    );
  }
  :global(:root[data-phone][data-keyboard]) .sheet.wide {
    max-height: calc(100dvh - var(--safe-top) - var(--sp-6));
  }
  :global([data-phone]) .field.cell {
    height: 40px;
  }
  :global([data-phone]) .set-btn {
    width: 34px;
    height: 34px;
  }
  :global([data-phone]) .icon-btn {
    width: 40px;
    height: 40px;
  }
  :global([data-phone]) .chip {
    min-height: 34px;
  }
  :global([data-phone]) .set-head {
    display: none;
  }
  :global([data-phone]) .set-row {
    gap: var(--sp-1);
  }
  :global([data-phone]) .sheet-row {
    flex-wrap: wrap;
    justify-content: flex-end;
  }
</style>
