<script lang="ts">
  // One workout: what it was, how it went, where it went, and the words the
  // person has put on it.
  //
  // The route is drawn as a line and nothing else -- no map tiles, so no
  // request leaves this computer to say where somebody ran. Latitude and
  // longitude are projected equirectangularly (longitude scaled by the cosine
  // of the route's middle latitude, so a degree east is as long as a degree
  // north is at that place) and fitted to the box, so the shape is right
  // even if the scale is not marked. A route of thousands of points is thinned
  // to what the eye can follow.
  //
  // Heart rate over the workout is the shared HealthLine on the workout's own
  // minutes. The name and note are the person's; saving writes them back and
  // nothing else about the workout changes.

  import { health } from '../../lib/health/health.svelte'
  import {
    activityName,
    blankSet,
    copySet,
    durationText,
    formatNumber,
    muscleName,
  } from '../../lib/health/health'
  import { dateFormat, formatInstantTime } from '../../lib/format'
  import { minutesBetween } from '../../lib/time'
  import { phone } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { askByVoice } from '../../lib/ui/action-pane.svelte'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import type { ExerciseLog, Muscle, Workout, WorkSet } from '../../lib/types'
  import DetailShell from '../ui/DetailShell.svelte'
  import HealthLine from './HealthLine.svelte'
  import InfoTip from '../ui/InfoTip.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Loading from '../ui/Loading.svelte'
  import ShareBar from '../ui/ShareBar.svelte'
  import StatTile from '../ui/StatTile.svelte'

  // The name is in large type on the page, so a phone's bar holds only the way back.
  inTopBar(() => ({ back: { label: 'Activity', run: () => health.openWorkout(null) } }))

  const HEART = 'oklch(var(--app-lightness) var(--app-chroma) 25)'

  const detail = $derived(health.workout)
  const w = $derived(detail?.workout ?? null)
  const title = $derived(w ? w.name || activityName(w.activity) : '')

  const when = $derived(
    w
      ? `${dateFormat({ weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }).format(new Date(w.start))} · ${formatInstantTime(w.start)} – ${formatInstantTime(w.end)}`
      : '',
  )
  const where = $derived(
    w
      ? [w.source, w.indoor ? 'Indoors' : w.indoor === false ? 'Outdoors' : '']
          .filter(Boolean)
          .join(' · ')
      : '',
  )

  // What can be done with the workout is in the action pane: straight above
  // it beside a pointer, floating at a phone's foot. Beside a pointer that
  // row is its heading too. Its name and note are fields on the page, with
  // their own Save.
  const spec = $derived<ActionPaneSpec>({
    back: phone.on ? undefined : { label: 'Back to activity', run: () => health.openWorkout(null) },
    title,
    detail: [when, where].filter(Boolean).join(' · '),
    voice: askByVoice(),
    actions: [
      w && {
        id: 'delete',
        label: 'Delete workout',
        icon: 'trash',
        danger: true,
        run: () => health.deleteWorkout(w),
      },
    ],
  })

  // The fields start from the workout that is open and stay the person's own
  // until another opens, so a save that comes back does not rewrite what they
  // are in the middle of typing.
  let name = $state('')
  let note = $state('')
  let saving = $state(false)
  let exercises = $state<ExerciseLog[]>([])
  let muscles = $state<Muscle[]>([])
  let seen: string | null = null
  /** The last workout the vault answered for this open detail, so an edit
   *  made while one is saving continues from that rather than a stale copy. */
  let latest: Workout | null = null
  let savingSets = $state(false)
  let setsAgain = false

  function cloneLogs(logs: ExerciseLog[] | undefined): ExerciseLog[] {
    return (logs ?? []).map((log) => ({
      ...log,
      sets: log.sets.map((set) => ({ ...set })),
    }))
  }

  $effect(() => {
    const id = w?.id ?? null
    if (id !== seen) {
      seen = id
      name = w?.name ?? ''
      note = w?.note ?? ''
      exercises = cloneLogs(w?.exercises)
      latest = null
    }
  })

  $effect(() => {
    for (const log of w?.exercises ?? []) {
      if (!health.exerciseFor(log.exercise)) void health.loadExercise(log.exercise, log.name)
    }
  })

  $effect(() => {
    const current = w
    if (!current) {
      muscles = []
      return
    }
    let gone = false
    void health.musclesForWorkout(current).then((found) => {
      if (!gone) muscles = found
    })
    return () => {
      gone = true
    }
  })

  const dirty = $derived(
    !!w &&
      (name.trim() !== w.name ||
        note !== w.note ||
        JSON.stringify($state.snapshot(exercises)) !== JSON.stringify(w.exercises ?? [])),
  )

  async function save() {
    const source = latest ?? w
    if (!source || (name.trim() === source.name && note === source.note) || saving) return
    saving = true
    try {
      const saved = await health.saveWorkout({
        ...$state.snapshot(source),
        name: name.trim(),
        note,
        exercises: $state.snapshot(exercises),
      })
      if (saved) latest = saved
    } finally {
      saving = false
    }
  }

  /** Save the exercises after a change, one save at a time. */
  async function saveSets(change?: () => void) {
    if (!w) return
    if (change) change()
    if (savingSets) {
      setsAgain = true
      return
    }
    savingSets = true
    try {
      do {
        setsAgain = false
        const source = latest ?? w
        if (!source) break
        const saved = await health.saveWorkout({
          ...$state.snapshot(source),
          exercises: $state.snapshot(exercises),
        })
        if (!saved) break
        latest = saved
        if (!setsAgain) exercises = cloneLogs(saved.exercises)
      } while (setsAgain)
    } finally {
      savingSets = false
    }
  }

  function updateSet(
    logIndex: number,
    setIndex: number,
    change: (set: WorkSet) => Partial<WorkSet>,
  ) {
    void saveSets(() => {
      const log = exercises[logIndex]
      const set = log?.sets[setIndex]
      if (!log || !set) return
      log.sets[setIndex] = { ...set, ...change(set) }
    })
  }

  function typedSet(
    field: 'weightKg' | 'reps' | 'seconds' | 'metres' | 'rpe',
    raw: string,
  ): Partial<WorkSet> | null {
    const text = raw.trim().replace(',', '.')
    if (text === '') return { [field]: null }
    const n = Number(text)
    if (!Number.isFinite(n) || n < 0) return null
    if (field === 'weightKg') return { weightKg: health.weightKg(n) }
    if (field === 'reps') return { reps: Math.round(n) }
    if (field === 'rpe') return { rpe: Math.min(10, Math.max(1, n)) }
    if (field === 'seconds') return { seconds: n }
    return { metres: n }
  }

  function setNumber(
    logIndex: number,
    setIndex: number,
    field: 'weightKg' | 'reps' | 'seconds' | 'metres' | 'rpe',
    raw: string,
  ) {
    const patch = typedSet(field, raw)
    if (!patch) return
    updateSet(logIndex, setIndex, () => patch)
  }

  function toggleWarmup(logIndex: number, setIndex: number) {
    updateSet(logIndex, setIndex, (set) => ({
      kind: set.kind === 'warmup' ? 'working' : 'warmup',
    }))
  }

  function addSet(logIndex: number) {
    void saveSets(() => {
      const log = exercises[logIndex]
      if (!log) return
      const last = log.sets[log.sets.length - 1]
      log.sets.push(last ? copySet(last) : blankSet())
    })
  }

  function removeSet(logIndex: number, setIndex: number) {
    void saveSets(() => {
      const log = exercises[logIndex]
      if (!log || !log.sets[setIndex]) return
      log.sets.splice(setIndex, 1)
      if (log.sets.length === 0) exercises.splice(logIndex, 1)
    })
  }

  function removeExercise(logIndex: number) {
    void saveSets(() => {
      if (exercises[logIndex]) exercises.splice(logIndex, 1)
    })
  }

  // ── what it was ────────────────────────────────────────────────────────

  /** Minutes per kilometre or mile, for the ways of going somewhere on foot. */
  const pace = $derived.by((): string | undefined => {
    if (!w || !w.distanceM || w.distanceM <= 0) return undefined
    if (w.activity !== 'walking' && w.activity !== 'running' && w.activity !== 'hiking') {
      return undefined
    }
    const miles = health.settings?.units.distance === 'mi'
    const per = minutesBetween(w.start, w.end) / (w.distanceM / (miles ? 1609.344 : 1000))
    if (!Number.isFinite(per) || per <= 0) return undefined
    let m = Math.floor(per)
    let s = Math.round((per - m) * 60)
    if (s === 60) {
      m += 1
      s = 0
    }
    return `${m}:${String(s).padStart(2, '0')} per ${miles ? 'mile' : 'km'}`
  })

  interface Tile {
    key: string
    label: string
    value: string
    note?: string
  }

  const tiles = $derived.by((): Tile[] => {
    if (!w) return []
    const out: Tile[] = [
      { key: 'time', label: 'Time', value: durationText(minutesBetween(w.start, w.end)) },
    ]
    if (w.distanceM && w.distanceM > 0) {
      out.push({
        key: 'distance',
        label: 'Distance',
        value: health.display('walking_running_distance', w.distanceM),
        note: pace,
      })
    }
    if (w.activeEnergyKcal && w.activeEnergyKcal > 0) {
      out.push({
        key: 'active',
        label: 'Active energy',
        value: health.display('active_energy', w.activeEnergyKcal),
        note:
          w.totalEnergyKcal && w.totalEnergyKcal > 0
            ? `${health.display('active_energy', w.totalEnergyKcal)} including resting`
            : undefined,
      })
    } else if (w.totalEnergyKcal && w.totalEnergyKcal > 0) {
      out.push({
        key: 'energy',
        label: 'Energy',
        value: health.display('active_energy', w.totalEnergyKcal),
      })
    }
    if (w.avgHr && w.avgHr > 0) {
      out.push({
        key: 'avg',
        label: 'Heart rate, average',
        value: health.display('heart_rate', w.avgHr),
      })
    }
    if (w.maxHr && w.maxHr > 0) {
      out.push({
        key: 'max',
        label: 'Heart rate, highest',
        value: health.display('heart_rate', w.maxHr),
      })
    }
    if (w.elevationUpM && w.elevationUpM > 0) {
      const feet = health.settings?.units.distance === 'mi'
      out.push({
        key: 'climb',
        label: 'Climbed',
        value: feet
          ? `${Math.round(w.elevationUpM * 3.28084)} ft`
          : `${Math.round(w.elevationUpM)} m`,
      })
    }
    if (w.effort && w.effort > 0) {
      out.push({ key: 'effort', label: 'Effort', value: `${Math.round(w.effort * 10) / 10} of 10` })
    }
    return out
  })

  // ── heart rate ─────────────────────────────────────────────────────────

  const pulse = $derived(
    (detail?.heartRate ?? []).map((s) => ({
      at: s.start,
      value: health.toDisplay('heart_rate', s.value),
    })),
  )

  // ── heart-rate zones ──────────────────────────────────────────────────

  const ZONE_BOUNDS = ['50–60%', '60–70%', '70–80%', '80–90%', '90%+']
  const ZONE_COLORS = [
    'var(--info)',
    'var(--aqi-1)',
    'var(--star)',
    'var(--warning)',
    'var(--danger)',
  ]
  const zones = $derived(health.workoutZones)
  const zoneSlices = $derived.by(() => {
    if (!zones) return []
    return zones.minutes.map((min, i) => ({
      id: `z${i + 1}`,
      name: `Zone ${i + 1} · ${ZONE_BOUNDS[i] ?? ''}`,
      value: min,
      label: `${formatNumber(min, min >= 10 ? 0 : 1)} min`,
      color: ZONE_COLORS[i] ?? 'var(--info)',
    }))
  })

  // ── the route ──────────────────────────────────────────────────────────

  const MAX_POINTS = 1500
  const FRAME_W = 600
  const FRAME_PAD = 16

  const route = $derived.by(() => {
    const raw = detail?.route ?? []
    if (raw.length < 2) return null
    const stride = Math.max(1, Math.ceil(raw.length / MAX_POINTS))
    const kept = raw.filter((_, i) => i % stride === 0 || i === raw.length - 1)

    const midLat = kept.reduce((sum, p) => sum + p.lat, 0) / kept.length
    const k = Math.cos((midLat * Math.PI) / 180)
    // North is up: the y axis of a drawing runs the other way to latitude.
    const flat = kept.map((p) => ({ x: p.lon * k, y: -p.lat }))

    let minX = Infinity
    let maxX = -Infinity
    let minY = Infinity
    let maxY = -Infinity
    for (const q of flat) {
      minX = Math.min(minX, q.x)
      maxX = Math.max(maxX, q.x)
      minY = Math.min(minY, q.y)
      maxY = Math.max(maxY, q.y)
    }
    const dx = maxX - minX
    const dy = maxY - minY
    if (!(dx > 0) && !(dy > 0)) return null

    const inner = FRAME_W - FRAME_PAD * 2
    const tall = dx > 0 ? (inner * dy) / dx + FRAME_PAD * 2 : 440
    const H = Math.min(440, Math.max(200, tall))
    // A route that runs due north or due east has no width or no height to
    // scale by; the other axis alone sets the scale.
    const scale = Math.min(
      dx > 0 ? inner / dx : Infinity,
      dy > 0 ? (H - FRAME_PAD * 2) / dy : Infinity,
    )
    const ox = (FRAME_W - dx * scale) / 2 - minX * scale
    const oy = (H - dy * scale) / 2 - minY * scale
    const drawn = flat.map((q) => ({ x: q.x * scale + ox, y: q.y * scale + oy }))
    const first = drawn[0]
    const last = drawn[drawn.length - 1]
    if (!first || !last) return null
    return {
      H,
      line: drawn.map((q) => `${q.x.toFixed(1)},${q.y.toFixed(1)}`).join(' '),
      first,
      last,
    }
  })
</script>

<DetailShell spec={w && spec} label="Actions for this workout">
  <div class="workout scroll">
    <div class="page page-column">
      {#if !w}
        <Loading />
      {:else}
        {#if phone.on}
          <header class="head">
            <h2 class="title">{title}</h2>
            <p class="meta">{when}</p>
            {#if where}<p class="meta">{where}</p>{/if}
          </header>
        {/if}

        <div class="tiles">
          {#each tiles as t (t.key)}
            <StatTile units aligned label={t.label} value={t.value} note={t.note} />
          {/each}
        </div>

        {#if pulse.length > 1}
          <section class="card page-card" aria-labelledby="hw-hr">
            <h2 class="eyebrow" id="hw-hr">Heart rate</h2>
            <HealthLine
              series={pulse}
              unit={health.displayUnit('heart_rate') || 'bpm'}
              color={HEART}
              from={w.start}
              to={w.end}
            />
          </section>
        {/if}

        {#if zones}
          <section class="card page-card" aria-labelledby="hw-zones">
            <div class="named">
              <h2 class="eyebrow" id="hw-zones">Heart-rate zones</h2>
              <InfoTip
                label="Heart-rate zones"
                text="Bands of your maximum heart rate. Zone 1 is easy, zone 5 all out. Add your birth date in Health settings for a closer maximum."
              />
            </div>
            <p class="meta">Based on a maximum of {Math.round(zones.maxHr)} bpm</p>
            <ShareBar
              slices={zoneSlices}
              keepOrder
              empty="No heart rate recorded for this workout."
            />
          </section>
        {/if}

        {#if exercises.length > 0}
          <section class="card page-card" aria-labelledby="hw-exercises">
            <div class="card-head">
              <h2 class="eyebrow" id="hw-exercises">Exercises</h2>
              {#if savingSets}<span class="saving-sets">Saving…</span>{/if}
            </div>
            {#if muscles.length > 0}
              <div class="muscles-worked">
                <span class="field-label">Muscles worked</span>
                <ul class="muscle-list">
                  {#each muscles as muscle (muscle)}
                    <li>{muscleName(muscle)}</li>
                  {/each}
                </ul>
              </div>
            {/if}
            {#each exercises as log, logIndex (`${log.exercise}:${logIndex}`)}
              {@const info = health.exerciseFor(log.exercise)}
              {@const measure = info?.measure ?? 'weightReps'}
              <div class="ex-block">
                <div class="ex-head">
                  <div>
                    <h3 class="ex-name">{log.name}</h3>
                    {#if info && info.primary.length > 0}
                      <p class="ex-muscles">{info.primary.map(muscleName).join(', ')}</p>
                    {/if}
                  </div>
                  <IconButton
                    icon="trash"
                    size="small"
                    danger
                    label="Remove {log.name}"
                    onclick={() => removeExercise(logIndex)}
                  />
                </div>
                <div class="sets measure-{measure}">
                  <div class="set-head">
                    <span>Set</span>
                    {#if measure === 'weightReps'}
                      <span>Weight ({health.displayUnit('weight') || 'kg'})</span>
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
                  {#each log.sets as set, setIndex (setIndex)}
                    <div class="set-row">
                      <span class="set-num">{setIndex + 1}</span>
                      {#if measure === 'weightReps'}
                        <input
                          class="field cell"
                          type="number"
                          inputmode="decimal"
                          min="0"
                          step="any"
                          aria-label="Weight for {log.name}, set {setIndex + 1}"
                          value={set.weightKg != null
                            ? String(health.toDisplay('weight', set.weightKg))
                            : ''}
                          onchange={(e) =>
                            setNumber(logIndex, setIndex, 'weightKg', e.currentTarget.value)}
                        />
                        <input
                          class="field cell"
                          type="number"
                          inputmode="numeric"
                          min="0"
                          step="1"
                          aria-label="Reps for {log.name}, set {setIndex + 1}"
                          value={set.reps != null ? String(set.reps) : ''}
                          onchange={(e) =>
                            setNumber(logIndex, setIndex, 'reps', e.currentTarget.value)}
                        />
                      {:else if measure === 'reps'}
                        <input
                          class="field cell"
                          type="number"
                          inputmode="numeric"
                          min="0"
                          step="1"
                          aria-label="Reps for {log.name}, set {setIndex + 1}"
                          value={set.reps != null ? String(set.reps) : ''}
                          onchange={(e) =>
                            setNumber(logIndex, setIndex, 'reps', e.currentTarget.value)}
                        />
                      {:else if measure === 'time'}
                        <input
                          class="field cell"
                          type="number"
                          inputmode="decimal"
                          min="0"
                          step="any"
                          aria-label="Seconds for {log.name}, set {setIndex + 1}"
                          value={set.seconds != null ? String(set.seconds) : ''}
                          onchange={(e) =>
                            setNumber(logIndex, setIndex, 'seconds', e.currentTarget.value)}
                        />
                      {:else}
                        <input
                          class="field cell"
                          type="number"
                          inputmode="decimal"
                          min="0"
                          step="any"
                          aria-label="Meters for {log.name}, set {setIndex + 1}"
                          value={set.metres != null ? String(set.metres) : ''}
                          onchange={(e) =>
                            setNumber(logIndex, setIndex, 'metres', e.currentTarget.value)}
                        />
                        <input
                          class="field cell"
                          type="number"
                          inputmode="decimal"
                          min="0"
                          step="any"
                          aria-label="Seconds for {log.name}, set {setIndex + 1}"
                          value={set.seconds != null ? String(set.seconds) : ''}
                          onchange={(e) =>
                            setNumber(logIndex, setIndex, 'seconds', e.currentTarget.value)}
                        />
                      {/if}
                      <span class="set-actions">
                        {#if set.doneAt}
                          <span class="done-mark" title="Done at {formatInstantTime(set.doneAt)}">
                            <Icon name="check" size={14} />
                          </span>
                        {/if}
                        <button
                          class="set-btn warm"
                          class:on={set.kind === 'warmup'}
                          aria-label="Warm-up for {log.name}, set {setIndex + 1}"
                          aria-pressed={set.kind === 'warmup'}
                          title="Warm-up"
                          onclick={() => toggleWarmup(logIndex, setIndex)}>W</button
                        >
                        <input
                          class="field cell rpe-cell"
                          type="number"
                          inputmode="decimal"
                          min="1"
                          max="10"
                          step="0.5"
                          placeholder="Effort"
                          aria-label="Effort for {log.name}, set {setIndex + 1}"
                          value={set.rpe != null ? String(set.rpe) : ''}
                          onchange={(e) =>
                            setNumber(logIndex, setIndex, 'rpe', e.currentTarget.value)}
                        />
                        <IconButton
                          icon="trash"
                          size="small"
                          danger
                          label="Delete {log.name}, set {setIndex + 1}"
                          onclick={() => removeSet(logIndex, setIndex)}
                        />
                      </span>
                    </div>
                  {/each}
                </div>
                <button class="btn btn-outline btn-sm add-set" onclick={() => addSet(logIndex)}>
                  <Icon name="plus" size={13} /> Set
                </button>
              </div>
            {/each}
          </section>
        {/if}

        {#if route}
          <section class="card page-card" aria-labelledby="hw-route">
            <h2 class="eyebrow" id="hw-route">Route</h2>
            <svg
              class="route"
              viewBox="0 0 {FRAME_W} {route.H}"
              role="img"
              aria-label="The route, drawn as a line from where it began to where it ended"
            >
              <polyline points={route.line} class="trace" vector-effect="non-scaling-stroke" />
              <circle cx={route.first.x} cy={route.first.y} r="6" class="from">
                <title>Start</title>
              </circle>
              <circle cx={route.last.x} cy={route.last.y} r="6" class="to">
                <title>Finish</title>
              </circle>
            </svg>
            <p class="foot">
              <span class="swatch from"></span> Start
              <span class="swatch to"></span> Finish. The route is drawn without a map.
            </p>
          </section>
        {/if}

        <section class="card page-card" aria-labelledby="hw-edit">
          <h2 class="eyebrow" id="hw-edit">Name and note</h2>
          <div>
            <label class="field-label" for="hw-name">Name</label>
            <input
              id="hw-name"
              class="field"
              bind:value={name}
              placeholder={activityName(w.activity)}
              autocomplete="off"
            />
          </div>
          <div>
            <label class="field-label" for="hw-note">Note</label>
            <textarea id="hw-note" class="field" rows="3" bind:value={note}></textarea>
          </div>
          <div class="actions">
            <button class="btn btn-primary" disabled={!dirty || saving} onclick={() => void save()}>
              {saving ? 'Saving…' : 'Save'}
            </button>
          </div>
        </section>
      {/if}
    </div>
  </div>
</DetailShell>

<style>
  .named {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .workout {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }

  .head {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .title {
    font-size: var(--text-lg);
    font-weight: 600;
    letter-spacing: var(--track-title);
    line-height: var(--leading-tight);
  }
  .meta {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }

  /* Tiles share their lines (`StatTile` `aligned`), with sentence-case
     labels, which are narrower than capitals. */
  .tiles {
    --unit-size: 0.6em;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(10.5rem, 1fr));
    gap: var(--sp-4) var(--sp-5);
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }

  /* The route fits its frame by aspect ratio and is held to a height a pane
     can afford; the stroke keeps its width however the frame is scaled. */
  .route {
    display: block;
    width: 100%;
    height: auto;
    max-height: 380px;
  }
  .trace {
    fill: none;
    stroke: var(--app-health, var(--accent));
    stroke-width: 3;
    stroke-linejoin: round;
    stroke-linecap: round;
  }
  .from {
    fill: var(--success);
    stroke: var(--card);
    stroke-width: 2;
  }
  .to {
    fill: var(--fg);
    stroke: var(--card);
    stroke-width: 2;
  }
  .foot {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--sp-2);
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .swatch {
    display: inline-block;
    width: 9px;
    height: 9px;
    border-radius: 50%;
  }
  .swatch.from {
    background: var(--success);
  }
  .swatch.to {
    background: var(--fg);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }

  .card-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-3);
  }
  .saving-sets {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .muscles-worked {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .muscles-worked .field-label {
    margin: 0;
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
  .ex-block {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding-top: var(--sp-3);
    border-top: 1px solid var(--border);
  }
  .ex-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .ex-name {
    margin: 0;
    font-size: var(--text-base);
    font-weight: 600;
    color: var(--fg);
  }
  .ex-muscles {
    margin: 2px 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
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
  .measure-weightReps .set-row,
  .measure-distanceTime .set-head,
  .measure-distanceTime .set-row {
    grid-template-columns: 1.8em minmax(0, 1fr) minmax(0, 1fr) auto;
  }
  .measure-reps .set-head,
  .measure-reps .set-row,
  .measure-time .set-head,
  .measure-time .set-row {
    grid-template-columns: 1.8em minmax(0, 1fr) auto;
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
  .field.cell {
    height: 34px;
    padding: 0 var(--sp-2);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .field.cell.rpe-cell {
    width: 58px;
  }
  .set-actions {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .done-mark {
    display: grid;
    place-items: center;
    color: var(--success);
  }
  .set-btn {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    background: var(--bg-hover);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .set-btn:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .set-btn.warm.on {
    background: var(--bg-active);
    color: var(--warning);
  }
  .add-set {
    align-self: flex-start;
  }

  /* Two to a row on a phone: in three, the figures were too small to read
     and the longer names wrapped. */
  :global([data-phone]) .tiles {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-3) var(--sp-4);
  }
  :global([data-phone]) .set-head {
    display: none;
  }
  :global([data-phone]) .field.cell {
    height: 40px;
  }
  :global([data-phone]) .field.cell.rpe-cell {
    width: 54px;
  }
  :global([data-phone]) .set-btn {
    width: 40px;
    height: 40px;
  }
</style>
