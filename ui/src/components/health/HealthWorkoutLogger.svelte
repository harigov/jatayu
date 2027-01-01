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
  // kilograms and shown in the unit for lifting, which the heading switches.
  // Warm-up sets are drawn quieter, marked "W" and numbered apart. The previous
  // session's numbers are the placeholders. Marking a set done stamps `doneAt` and
  // starts the rest timer; there is no cue sound to reuse, so at zero it
  // vibrates only.

  import { onDestroy } from 'svelte'
  import { api } from '../../lib/api'
  import { injuriesMetBy, type LoadingInjury } from '../../lib/health/body'
  import { health } from '../../lib/health/health.svelte'
  import {
    MUSCLES,
    blankSet,
    copySet,
    formatNumber,
    measureName,
    muscleName,
    sessionWorkingSets,
    type LoggedExercise,
  } from '../../lib/health/health'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import { formatInstantTime, plural } from '../../lib/format'
  import type { ExerciseInfo, ExerciseMeasure, Muscle, WorkSet } from '../../lib/types'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { menu } from '../../lib/ui/menu.svelte'
  import HowTo from '../sessions/HowTo.svelte'
  import { switchUnit } from '../sessions/unit'
  import InfoTip from '../ui/InfoTip.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Loading from '../ui/Loading.svelte'
  import Sheet from '../ui/Sheet.svelte'
  import SwipeRow from '../ui/SwipeRow.svelte'

  const MEASURES: ExerciseMeasure[] = ['weightReps', 'reps', 'time', 'distanceTime']

  const session = $derived(health.logger)
  const exercises = $derived(session?.exercises ?? [])
  const weightUnit = $derived(health.liftingUnit)
  const switchTo = $derived(weightUnit === 'kg' ? 'Switch to pounds' : 'Switch to kilograms')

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
  //
  // Counted from when it ends, not by ticks: a window left in the background
  // is slowed down, and would come back still resting.

  let restEndsAt = $state<number | null>(null)
  let now = $state(Date.now())
  let restTimer: ReturnType<typeof setInterval> | null = null
  const restLeft = $derived(
    restEndsAt === null ? null : Math.max(0, Math.ceil((restEndsAt - now) / 1000)),
  )

  function stopTimer() {
    if (restTimer) clearInterval(restTimer)
    restTimer = null
  }

  function stopRest() {
    stopTimer()
    restEndsAt = null
  }

  function restTick() {
    now = Date.now()
    if (restEndsAt === null || now < restEndsAt) return
    stopTimer()
    navigator.vibrate?.(200)
  }

  function restUntil(end: number) {
    stopTimer()
    restEndsAt = end
    restTimer = setInterval(restTick, 250)
    restTick()
  }

  function startRest() {
    const seconds = Math.max(1, Math.round(health.settings?.training?.restSeconds ?? 90))
    restUntil(Date.now() + seconds * 1000)
  }

  function adjustRest(delta: number) {
    if (restEndsAt !== null) restUntil(restEndsAt + delta * 1000)
  }

  function clock(seconds: number): string {
    const m = Math.floor(seconds / 60)
    const s = seconds % 60
    return `${m}:${String(s).padStart(2, '0')}`
  }

  onDestroy(stopTimer)

  // ── sets ─────────────────────────────────────────────────────────────

  let extraOpen = $state<Record<string, boolean>>({})
  const extraKey = (which: LoggedExercise, index: number) =>
    `${which.exercise}:${which.nth}:${index}`

  function setNumber(
    which: LoggedExercise,
    index: number,
    field: 'weightKg' | 'reps' | 'seconds' | 'metres' | 'rpe',
    raw: string,
  ) {
    const text = raw.trim().replace(',', '.')
    if (text === '') {
      void health.updateSetInSession(which, index, { [field]: null })
      return
    }
    const n = Number(text)
    if (!Number.isFinite(n) || n < 0) return
    if (field === 'weightKg') {
      void health.updateSetInSession(which, index, { weightKg: health.weightKg(n) })
    } else if (field === 'reps') {
      void health.updateSetInSession(which, index, { reps: Math.round(n) })
    } else if (field === 'rpe') {
      void health.updateSetInSession(which, index, {
        rpe: Math.min(10, Math.max(1, n)),
      })
    } else {
      void health.updateSetInSession(which, index, { [field]: n })
    }
  }

  function toggleDone(which: LoggedExercise, index: number, set: WorkSet) {
    const done = !set.doneAt
    void health.setSetDone(which, index, done)
    if (done) startRest()
  }

  function toggleWarmup(which: LoggedExercise, index: number, set: WorkSet) {
    void health.setSetWarmup(which, index, set.kind !== 'warmup')
  }

  function toggleExtra(which: LoggedExercise, index: number) {
    const key = extraKey(which, index)
    extraOpen = { ...extraOpen, [key]: !extraOpen[key] }
  }

  function deleteSet(which: LoggedExercise, index: number) {
    const key = extraKey(which, index)
    if (extraOpen[key]) {
      const next = { ...extraOpen }
      delete next[key]
      extraOpen = next
    }
    void health.removeSetFromSession(which, index)
  }

  /** A long press or a right click on a set. In its fields the webview's own
   *  menu is kept (`menu.show`). */
  function setMenu(which: LoggedExercise, index: number, set: WorkSet): MenuItem[] {
    return [
      {
        label: 'Warm-up set',
        checked: set.kind === 'warmup',
        run: () => toggleWarmup(which, index, set),
      },
      {
        label: set.doneAt ? 'Mark not done' : 'Mark done',
        icon: 'tick',
        run: () => toggleDone(which, index, set),
      },
      SEP,
      { label: 'Delete set', icon: 'trash', danger: true, run: () => deleteSet(which, index) },
    ]
  }

  function addSet(which: LoggedExercise, sets: WorkSet[]) {
    const last = sets[sets.length - 1]
    // After warm-ups alone, the next one is the first that counts.
    void health.addSetToSession(which, last && last.kind !== 'warmup' ? copySet(last) : blankSet())
  }

  function addWarmup(which: LoggedExercise) {
    // It goes before the sets that count, which moves them along.
    extraOpen = {}
    void health.addWarmupToSession(which)
  }

  /** Each set's place among its own sort: warm-ups are numbered apart. */
  function places(sets: WorkSet[]): number[] {
    let warm = 0
    let work = 0
    return sets.map((set) => (set.kind === 'warmup' ? warm++ : work++))
  }

  // ── how it’s done ────────────────────────────────────────────────────

  let howOpen = $state<Record<string, boolean>>({})

  function exerciseMenu(which: LoggedExercise): MenuItem[] {
    const key = `${which.exercise}:${which.nth}`
    return tidyMenu([
      {
        label: howOpen[key] ? 'Hide how it’s done' : 'How it’s done',
        icon: 'help',
        run: () => (howOpen = { ...howOpen, [key]: !howOpen[key] }),
      },
      SEP,
      {
        label: 'Remove exercise',
        icon: 'trash',
        danger: true,
        run: () => {
          extraOpen = {}
          howOpen = {}
          void health.removeExerciseFromSession(which)
        },
      },
    ])
  }

  /** A weight as its field has it: to one decimal, as weights are read. */
  const shownWeight = (kg: number) => String(Math.round(health.lifted(kg) * 10) / 10)

  /** One of the exercises. The same one can be there twice, heavy and light. */
  function which(at: number): LoggedExercise {
    const { exercise } = exercises[at]!
    const nth = exercises.slice(0, at).filter((log) => log.exercise === exercise).length
    return { exercise, nth }
  }

  function prevAt(previous: WorkSet[], index: number): WorkSet | undefined {
    return previous[index] ?? previous[previous.length - 1]
  }

  function weightPlaceholder(previous: WorkSet[], index: number): string {
    const w = prevAt(previous, index)?.weightKg
    return w != null ? shownWeight(w) : ''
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
      const weight = set.weightKg != null ? health.showLifted(set.weightKg) : ''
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
        createError = 'Couldn’t save the exercise. Try again.'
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

  // Back, on a phone, puts away what is open inside first; the next one is
  // the sheet's own and closes the logger.
  closesOnBack(
    () => phone.on && pickerOpen && exercises.length > 0,
    () => (pickerOpen = false),
  )
  closesOnBack(
    () => phone.on && creating,
    () => (creating = false),
  )
</script>

<!-- Escape puts away what is open inside first. On the way down, so it is
     taken before the sheet hears the same press. -->
<svelte:window
  onkeydowncapture={(e: KeyboardEvent) => {
    if (e.key !== 'Escape' || health.question) return
    if (creating) creating = false
    else if (pickerOpen && exercises.length > 0) pickerOpen = false
    else return
    e.preventDefault()
  }}
/>

<Sheet
  scrimCloses={false}
  title="Workout"
  label="Log a workout"
  size="large"
  onclose={() => void close()}
  onsubmit={() => {
    // In a form inside this one, it is that form's.
    const inner = document.activeElement?.closest('form')
    if (inner) {
      inner.requestSubmit()
      return
    }
    // A field kept on leaving it is left first, as a press on the button would.
    ;(document.activeElement as HTMLElement | null)?.blur()
    void finish()
  }}
>
  <p class="when">
    {#if session}
      Started {formatInstantTime(session.start)} · {plural(sessionWorkingSets(session), 'set')}
    {/if}
  </p>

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

  {#each exercises as log, at (extraKey(which(at), 0))}
    {@const place = which(at)}
    {@const id = `ex-${log.exercise}-${place.nth}`}
    {@const info = health.exerciseFor(log.exercise)}
    {@const measure = info?.measure ?? 'weightReps'}
    {@const previous = health.previousSets(log.exercise)}
    {@const nths = places(log.sets)}
    <section class="exercise" aria-labelledby={id}>
      <div class="ex-head">
        <div class="ex-title">
          <h3 class="ex-name" {id}>{log.name}</h3>
          {#if info && info.primary.length > 0}
            <p class="ex-muscles">{info.primary.map(muscleName).join(', ')}</p>
          {/if}
          {#if info}
            {@const met = injuriesMetBy(info, avoidInjuries)}
            {#if met.length > 0}
              <p class="injury-flag" role="note">
                <Icon name="alert" size={13} />
                Don’t train: {met.map((injury) => injury.name).join(', ')}
              </p>
            {/if}
          {/if}
        </div>
        <IconButton
          icon="more"
          size="small"
          menu
          label="More options for {log.name}"
          onclick={(e: MouseEvent) => menu.show(e, exerciseMenu(place))}
        />
      </div>

      {#if howOpen[`${place.exercise}:${place.nth}`]}
        <HowTo what={log.name} exercise={log.exercise} />
      {/if}

      {#if previous.length > 0}
        <p class="last-time">{lastTimeText(measure, previous)}</p>
      {/if}

      <div class="sets measure-{measure}">
        <div class="set-head">
          <span class="set-num">Set</span>
          {#if measure === 'weightReps'}
            <span class="weight-head">
              Weight
              <button
                type="button"
                class="btn btn-sm unit-switch"
                aria-label={switchTo}
                onclick={switchUnit}>{weightUnit}</button
              >
            </span>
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
          {@const key = extraKey(place, i)}
          {@const warm = set.kind === 'warmup'}
          {@const nth = (nths[i] ?? i) + 1}
          {@const named = warm ? `warm-up ${nth}` : `set ${nth}`}
          <SwipeRow
            toLeft={() => [
              {
                label: 'Delete set',
                icon: 'trash',
                color: 'var(--danger)',
                goes: true,
                run: () => deleteSet(place, i),
              },
            ]}
          >
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
              class="set-wrap"
              class:warm
              oncontextmenu={(e) => menu.show(e, setMenu(place, i, set))}
            >
              <div class="set-row">
                <span class="set-num">
                  {#if warm}
                    <span aria-hidden="true">W</span><span class="sr-only">Warm-up</span>
                  {:else}
                    {nth}
                  {/if}
                </span>
                {#if measure === 'weightReps'}
                  <input
                    class="field cell"
                    type="number"
                    inputmode="decimal"
                    min="0"
                    step="any"
                    aria-label="Weight for {log.name}, {named}"
                    value={set.weightKg != null ? shownWeight(set.weightKg) : ''}
                    placeholder={warm ? '' : weightPlaceholder(previous, nth - 1)}
                    onchange={(e) => setNumber(place, i, 'weightKg', e.currentTarget.value)}
                  />
                  <input
                    class="field cell"
                    type="number"
                    inputmode="numeric"
                    min="0"
                    step="1"
                    aria-label="Reps for {log.name}, {named}"
                    value={set.reps != null ? String(set.reps) : ''}
                    placeholder={warm ? '' : repPlaceholder(previous, nth - 1)}
                    onchange={(e) => setNumber(place, i, 'reps', e.currentTarget.value)}
                  />
                {:else if measure === 'reps'}
                  <input
                    class="field cell"
                    type="number"
                    inputmode="numeric"
                    min="0"
                    step="1"
                    aria-label="Reps for {log.name}, {named}"
                    value={set.reps != null ? String(set.reps) : ''}
                    placeholder={warm ? '' : repPlaceholder(previous, nth - 1)}
                    onchange={(e) => setNumber(place, i, 'reps', e.currentTarget.value)}
                  />
                {:else if measure === 'time'}
                  <input
                    class="field cell"
                    type="number"
                    inputmode="decimal"
                    min="0"
                    step="any"
                    aria-label="Seconds for {log.name}, {named}"
                    value={set.seconds != null ? String(set.seconds) : ''}
                    placeholder={warm ? '' : secondsPlaceholder(previous, nth - 1)}
                    onchange={(e) => setNumber(place, i, 'seconds', e.currentTarget.value)}
                  />
                {:else}
                  <input
                    class="field cell"
                    type="number"
                    inputmode="decimal"
                    min="0"
                    step="any"
                    aria-label="Meters for {log.name}, {named}"
                    value={set.metres != null ? String(set.metres) : ''}
                    placeholder={warm ? '' : metresPlaceholder(previous, nth - 1)}
                    onchange={(e) => setNumber(place, i, 'metres', e.currentTarget.value)}
                  />
                  <input
                    class="field cell"
                    type="number"
                    inputmode="decimal"
                    min="0"
                    step="any"
                    aria-label="Seconds for {log.name}, {named}"
                    value={set.seconds != null ? String(set.seconds) : ''}
                    placeholder={warm ? '' : secondsPlaceholder(previous, nth - 1)}
                    onchange={(e) => setNumber(place, i, 'seconds', e.currentTarget.value)}
                  />
                {/if}
                <span class="set-actions">
                  <IconButton
                    icon="tick"
                    size="small"
                    class="tick"
                    on={!!set.doneAt}
                    label={set.doneAt
                      ? `Mark ${log.name} ${named} not done`
                      : `Mark ${log.name} ${named} done`}
                    onclick={() => toggleDone(place, i, set)}
                  />
                  <IconButton
                    icon="more"
                    size="small"
                    label="More options for {log.name}, {named}"
                    aria-expanded={!!extraOpen[key]}
                    onclick={() => toggleExtra(place, i)}
                  />
                  <IconButton
                    icon="trash"
                    size="small"
                    danger
                    label="Delete {log.name}, {named}"
                    onclick={() => deleteSet(place, i)}
                  />
                </span>
              </div>
              {#if extraOpen[key]}
                <div class="set-extra">
                  <button
                    type="button"
                    class="chip"
                    class:on={warm}
                    aria-label="Warm-up set for {log.name}, {named}"
                    aria-pressed={warm}
                    onclick={() => toggleWarmup(place, i, set)}
                  >
                    Warm-up set
                  </button>
                  <label class="rpe">
                    <span>Effort</span>
                    <input
                      class="field cell rpe-input"
                      type="number"
                      inputmode="decimal"
                      min="1"
                      max="10"
                      step="0.5"
                      placeholder="1–10"
                      aria-label="Effort for {log.name}, {named}"
                      value={set.rpe != null ? String(set.rpe) : ''}
                      onchange={(e) => setNumber(place, i, 'rpe', e.currentTarget.value)}
                    />
                  </label>
                  <InfoTip
                    label="Effort"
                    text="How hard the set felt. 10 means you couldn’t do another rep."
                  />
                  {#if set.doneAt}
                    <span class="done-at">Done {formatInstantTime(set.doneAt)}</span>
                  {/if}
                </div>
              {/if}
            </div>
          </SwipeRow>
        {/each}
      </div>

      <div class="add-sets">
        <button class="btn btn-outline btn-sm" onclick={() => addSet(place, log.sets)}>
          <Icon name="plus" size={13} /> Add set
        </button>
        {#if !log.sets.some((set) => set.kind !== 'warmup' && set.doneAt)}
          <button class="btn btn-sm" onclick={() => addWarmup(place)}>Add warm-up set</button>
        {/if}
      </div>
    </section>
  {/each}

  <div class="picker-toggle">
    <button class="btn btn-outline" onclick={() => (pickerOpen = !pickerOpen)}>
      <Icon name={pickerOpen ? 'close' : 'plus'} size={13} />
      {pickerOpen ? 'Close exercises' : 'Add exercise'}
    </button>
  </div>

  {#if pickerOpen}
    <section class="picker" aria-label="Exercises">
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
        <button class="chip" class:on={recentOnly} aria-pressed={recentOnly} onclick={toggleRecent}
          >Recent</button
        >
        <button class="chip" class:on={commonOnly} aria-pressed={commonOnly} onclick={toggleCommon}
          >Common</button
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
            <span class="field-label">Logged as</span>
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
            <Loading label="Searching…" />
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

  {#snippet footer()}
    <button class="btn" onclick={() => void close()}>Close</button>
    <span class="spacer"></span>
    <button class="btn btn-primary" disabled={finishing} onclick={() => void finish()}>
      {finishing ? 'Saving…' : 'Finish'}
    </button>
  {/snippet}
</Sheet>

<style>
  .when {
    margin: 0 0 var(--sp-3);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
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
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .exercise {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin-top: var(--sp-4);
    padding-top: var(--sp-3);
    border-top: 1px solid var(--border);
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
    font-weight: 600;
  }
  .ex-muscles {
    margin: 2px 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .injury-flag {
    display: flex;
    align-items: center;
    gap: 4px;
    margin: 3px 0 0;
    color: var(--danger);
    font-size: var(--text-xs);
    font-weight: 500;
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
  /* Done is green, not the accent: it is finished, not selected. */
  .set-actions :global(.icon-button.tick.on) {
    color: var(--success);
  }
  /* The heading over the buttons is as wide as they are, so the columns of
     both rows fall in line. */
  .set-actions,
  .set-head > span:last-child {
    width: 90px;
  }
  .weight-head {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
  /* A warm-up is on the way to the sets that count, and quieter than them. */
  .set-wrap.warm .set-num,
  .set-wrap.warm .field.cell {
    color: var(--fg-subtle);
  }
  .set-wrap.warm .field.cell {
    height: 30px;
    font-size: var(--text-xs);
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
  .add-sets {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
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
    background: var(--bg-hover);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 500;
  }
  .chip:hover {
    background: var(--bg-active);
    color: var(--fg);
  }
  .chip.on {
    background: var(--bg-active);
    color: var(--fg);
    font-weight: 500;
  }
  .results {
    display: flex;
    flex-direction: column;
    max-height: 260px;
    overflow-y: auto;
    border-radius: var(--radius-sm);
    background: var(--bg-raised);
  }
  .result {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 2px var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    text-align: left;
  }
  .result + .result {
    border-top: 1px solid var(--border);
  }
  .result:hover {
    background: var(--bg-hover);
  }
  .result-name {
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 500;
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

  :global([data-phone]) .field.cell {
    height: 40px;
  }
  :global([data-phone]) .set-wrap.warm .field.cell {
    height: 40px;
  }
  :global([data-phone]) .set-actions,
  :global([data-phone]) .set-head > span:last-child {
    width: 102px;
  }
  :global([data-phone]) .unit-switch,
  :global([data-phone]) .add-sets .btn {
    min-width: 44px;
    min-height: 44px;
  }
  :global([data-phone]) .chip {
    min-height: 40px;
  }
  :global([data-phone]) .set-head,
  :global([data-phone]) .set-row {
    gap: var(--sp-1);
  }
</style>
