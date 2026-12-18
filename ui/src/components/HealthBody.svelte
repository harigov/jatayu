<script lang="ts">
  // The 3D body: a MakeHuman mesh whose shape follows the profile, tinted by
  // the lens selected -- muscles by freshness or weekly sets, recovery by
  // readiness, pain by active injuries and markers. The canvas is lazily
  // loaded with three.js; the collapsible list of every region is always
  // present and is the accessible and no-WebGL way to use the body.

  import { onDestroy, onMount, untrack } from 'svelte'
  import { api } from '../lib/api'
  import {
    MUSCLE_TINT_TABLE,
    readingsFromLatest,
    regionForMuscle,
    shapeFromProfile,
    type BodyReadings,
    type RegionTint,
  } from '../lib/body'
  import type { BodyScene } from '../lib/body-scene'
  import {
    BODY_REGIONS,
    MUSCLES,
    bodyRegionName,
    formatNumber,
    muscleName,
    newId,
    sideName,
  } from '../lib/health'
  import { health } from '../lib/health.svelte'
  import { plural, relativeTime } from '../lib/format'
  import { addDays, todayIso } from '../lib/time'
  import StatTile from './StatTile.svelte'
  import type {
    BodyRegion,
    Freshness,
    HealthEntry,
    Latest,
    Muscle,
    Readiness,
    Side,
    TrainingSummary,
  } from '../lib/types'

  type Lens = 'muscles' | 'recovery' | 'pain'
  type View = 'front' | 'back' | 'left' | 'right'
  type TintState = Freshness | 'untrained'

  interface Props {
    initialLens?: Lens
  }
  let { initialLens = 'muscles' }: Props = $props()

  const DAY = 86_400_000
  const LENSES: { value: Lens; label: string }[] = [
    { value: 'muscles', label: 'Muscles' },
    { value: 'recovery', label: 'Recovery' },
    { value: 'pain', label: 'Pain' },
  ]
  const VIEWS: { value: View; label: string }[] = [
    { value: 'front', label: 'Front' },
    { value: 'back', label: 'Back' },
    { value: 'left', label: 'Left' },
    { value: 'right', label: 'Right' },
  ]
  const STATE_WORDS: Record<TintState, string> = {
    fatigued: 'Fatigued',
    recovering: 'Recovering',
    fresh: 'Fresh',
    untrained: 'Untrained in 14 days',
  }

  let lens = $state<Lens>(untrack(() => initialLens))
  let bySets = $state(false)
  let picked = $state<{ region: BodyRegion; side: Side } | null>(null)
  let listOpen = $state(false)

  // ── data ───────────────────────────────────────────────────────────────

  const today = $derived(todayIso())
  const profile = $derived(health.settings?.profile ?? null)
  const range = $derived(
    health.settings?.training ?? { weeklySetsLow: 10, weeklySetsHigh: 20, restSeconds: 90 },
  )

  let readings = $state<BodyReadings>({})
  let summary = $state<TrainingSummary | null>(null)
  let fortnight = $state<TrainingSummary | null>(null)
  let readiness = $state<Readiness | null>(null)
  let recoveryLatest = $state<Record<string, Latest>>({})
  let entries = $state<HealthEntry[]>([])

  const shape = $derived(shapeFromProfile(profile, readings, today))

  let topExercises = $state<Record<string, { name: string; sets: number }[]>>({})

  $effect(() => {
    if (!health.loaded) return
    const now = today
    // Reading the store's training keeps the local summary fresh after a
    // session is logged on the Training view.
    void health.training
    let gone = false
    void Promise.all([
      api.trainingSummary(addDays(now, -6), now),
      api.trainingSummary(addDays(now, -13), now),
    ])
      .then(([week, recent]) => {
        if (gone) return
        summary = week
        fortnight = recent
      })
      .catch(() => {})
    return () => {
      gone = true
    }
  })

  $effect(() => {
    if (!health.loaded) return
    if (!(profile?.look?.shapeFromWeight ?? false)) {
      readings = {}
      return
    }
    let gone = false
    void api
      .healthLatest(['weight', 'height', 'lean_body_mass', 'bmi'], today)
      .then((rows) => {
        if (!gone) readings = readingsFromLatest(rows)
      })
      .catch(() => {})
    return () => {
      gone = true
    }
  })

  $effect(() => {
    if (!health.loaded || lens !== 'recovery') return
    const now = today
    let gone = false
    void Promise.all([
      api.healthReadiness(now),
      api.healthLatest(['oxygen_saturation', 'respiratory_rate'], now),
    ])
      .then(([ready, latest]) => {
        if (gone) return
        readiness = ready
        recoveryLatest = Object.fromEntries(latest.map((row) => [row.metric, row] as const))
      })
      .catch(() => {})
    return () => {
      gone = true
    }
  })

  async function loadPain() {
    try {
      entries = await api.listHealthEntries(undefined, undefined, ['pain', 'injury'])
    } catch {
      entries = []
    }
  }

  $effect(() => {
    if (!health.loaded || lens !== 'pain') return
    // Store changes happen when the Mind view saves or deletes an entry.
    void health.healthEntries.length
    void loadPain()
  })

  // Loading the exercise details of the week's sessions gives "top
  // exercises" for the picked muscle without another backend call.
  $effect(() => {
    const sessions = summary?.sessions ?? []
    let gone = false
    if (sessions.length === 0) {
      topExercises = {}
      return
    }
    void (async () => {
      const byMuscle = new Map<string, Map<string, number>>()
      const add = (muscle: string, name: string, sets: number) => {
        const map = byMuscle.get(muscle) ?? new Map<string, number>()
        map.set(name, (map.get(name) ?? 0) + sets)
        byMuscle.set(muscle, map)
      }
      for (const workout of sessions) {
        for (const log of workout.exercises ?? []) {
          const info = await untrack(() => health.loadExercise(log.exercise, log.name))
          if (!info) continue
          const sets = log.sets.filter((set) => set.kind !== 'warmup').length
          if (sets <= 0) continue
          const primary = new Set(info.primary)
          for (const muscle of primary) add(muscle, log.name, sets)
          for (const muscle of info.secondary) {
            if (!primary.has(muscle)) add(muscle, log.name, sets * 0.5)
          }
        }
      }
      if (gone) return
      const next: Record<string, { name: string; sets: number }[]> = {}
      for (const [muscle, map] of byMuscle) {
        next[muscle] = [...map.entries()]
          .map(([name, sets]) => ({ name, sets }))
          .sort((a, b) => b.sets - a.sets)
          .slice(0, 3)
      }
      topExercises = next
    })()
    return () => {
      gone = true
    }
  })

  const weekSets = $derived(
    new Map((summary?.volume ?? []).map((row) => [row.muscle, row] as const)),
  )
  const freshness = $derived(
    new Map((summary?.freshness ?? []).map((row) => [row.muscle, row] as const)),
  )
  const lastTrained = $derived(
    new Map((fortnight?.volume ?? []).map((row) => [row.muscle, row.lastTrained ?? null] as const)),
  )
  const muscleRegion = new Map<BodyRegion, Muscle>(
    MUSCLES.map((muscle) => [regionForMuscle(muscle), muscle] as const),
  )

  function stateForMuscle(muscle: Muscle): TintState {
    const last = lastTrained.get(muscle)
    if (!last) return 'untrained'
    return freshness.get(muscle)?.state ?? 'fresh'
  }

  const recentPain = $derived.by(() => {
    const cutoff = Date.now() - 30 * DAY
    return entries
      .filter((entry) => entry.kind.type === 'pain' && Date.parse(entry.at) >= cutoff)
      .sort((a, b) => b.at.localeCompare(a.at))
  })

  // ── lens overlays ──────────────────────────────────────────────────────

  const tints = $derived.by(() => {
    const out: Partial<Record<BodyRegion, RegionTint>> = {}
    if (lens === 'muscles') {
      for (const muscle of MUSCLES) {
        const region = regionForMuscle(muscle)
        if (bySets) {
          const sets = weekSets.get(muscle)?.sets ?? 0
          const low = range.weeklySetsLow
          const high = Math.max(range.weeklySetsHigh, low)
          if (sets <= 0) out[region] = { color: 'var(--warning)', strength: 0.16 }
          else if (sets < low) out[region] = { color: 'var(--warning)', strength: 0.36 }
          else if (sets <= high) out[region] = { color: 'var(--success)', strength: 0.42 }
          else out[region] = { color: 'var(--danger)', strength: 0.38 }
        } else {
          const tint = MUSCLE_TINT_TABLE[stateForMuscle(muscle)]
          if (tint) out[region] = { ...tint }
        }
      }
      return out
    }
    if (lens === 'recovery') {
      const score = readiness?.score
      if (score == null) return out
      const tint: RegionTint =
        score >= 75
          ? { color: 'var(--success)', strength: 0.32 }
          : score >= 50
            ? { color: 'var(--warning)', strength: 0.38 }
            : { color: 'var(--danger)', strength: 0.46 }
      for (const region of BODY_REGIONS) out[region] = { ...tint }
      return out
    }
    for (const entry of entries) {
      if (entry.kind.type !== 'injury' || entry.kind.healed) continue
      const prev = out[entry.kind.region]
      out[entry.kind.region] = {
        color: 'var(--danger)',
        strength: Math.max(prev?.strength ?? 0, entry.kind.avoidLoading ? 0.32 : 0.22),
      }
    }
    return out
  })

  const markers = $derived(
    lens !== 'pain'
      ? []
      : recentPain.flatMap((entry) => {
          if (entry.kind.type !== 'pain') return []
          return [
            {
              region: entry.kind.region,
              side: entry.kind.side ?? 'both',
              size: 0.022 + Math.max(0, Math.min(10, entry.kind.intensity)) * 0.0055,
              label: `${bodyRegionName(entry.kind.region)} ${entry.kind.intensity}/10`,
            },
          ]
        }),
  )

  function regionValue(region: BodyRegion): string {
    if (lens === 'muscles') {
      const muscle = muscleRegion.get(region)
      if (!muscle) return '—'
      const sets = weekSets.get(muscle)?.sets ?? 0
      return `${formatNumber(sets, 1)} ${sets === 1 ? 'set' : 'sets'} this week`
    }
    if (lens === 'recovery') {
      return readiness?.score != null ? `Readiness ${readiness.score}` : 'No readiness score yet'
    }
    const pain = recentPain.filter(
      (entry) => entry.kind.type === 'pain' && entry.kind.region === region,
    ).length
    const injuries = entries.filter(
      (entry) => entry.kind.type === 'injury' && !entry.kind.healed && entry.kind.region === region,
    ).length
    const parts = [
      pain > 0 ? plural(pain, 'pain entry', 'pain entries') : '',
      injuries > 0 ? plural(injuries, 'active injury', 'active injuries') : '',
    ].filter(Boolean)
    return parts.length > 0 ? parts.join(' · ') : 'None'
  }

  function regionState(region: BodyRegion): string {
    if (lens === 'muscles') {
      const muscle = muscleRegion.get(region)
      return muscle ? STATE_WORDS[stateForMuscle(muscle)] : ''
    }
    if (lens === 'recovery') return readinessWord
    const injured = entries.some(
      (entry) => entry.kind.type === 'injury' && !entry.kind.healed && entry.kind.region === region,
    )
    if (injured) return 'Active injury'
    return recentPain.some((entry) => entry.kind.type === 'pain' && entry.kind.region === region)
      ? 'Pain logged'
      : ''
  }

  // ── the side panel: the lens in numbers ────────────────────────────────

  // The sets done, warm-ups aside. Not the sum of `volume`, which counts a
  // set once for each muscle it works (half for a secondary one).
  const totalSets = $derived(
    (summary?.sessions ?? []).reduce(
      (sum, workout) =>
        sum +
        (workout.exercises ?? []).reduce(
          (n, log) => n + log.sets.filter((set) => set.kind !== 'warmup').length,
          0,
        ),
      0,
    ),
  )
  const sessionCount = $derived(summary?.sessions.length ?? 0)
  const musclesWorked = $derived((summary?.volume ?? []).filter((row) => row.sets > 0).length)

  /** The muscles lens's key: what each colour on the body means, and which
   *  muscles are wearing it. */
  interface MuscleGroup {
    key: string
    label: string
    color: string | null
    muscles: Muscle[]
  }

  const muscleGroups = $derived.by((): MuscleGroup[] => {
    if (bySets) {
      const low = range.weeklySetsLow
      const high = Math.max(range.weeklySetsHigh, low)
      const sorted: Record<'over' | 'within' | 'under' | 'none', Muscle[]> = {
        over: [],
        within: [],
        under: [],
        none: [],
      }
      for (const muscle of MUSCLES) {
        const sets = weekSets.get(muscle)?.sets ?? 0
        if (sets <= 0) sorted.none.push(muscle)
        else if (sets < low) sorted.under.push(muscle)
        else if (sets <= high) sorted.within.push(muscle)
        else sorted.over.push(muscle)
      }
      return [
        { key: 'over', label: `Over ${high} sets`, color: 'var(--danger)', muscles: sorted.over },
        {
          key: 'within',
          label: `${low}–${high} sets`,
          color: 'var(--success)',
          muscles: sorted.within,
        },
        {
          key: 'under',
          label: `Under ${low} sets`,
          color: 'var(--warning)',
          muscles: sorted.under,
        },
        { key: 'none', label: 'None this week', color: null, muscles: sorted.none },
      ]
    }
    const sorted: Record<TintState, Muscle[]> = {
      fatigued: [],
      recovering: [],
      fresh: [],
      untrained: [],
    }
    for (const muscle of MUSCLES) sorted[stateForMuscle(muscle)].push(muscle)
    return (['fatigued', 'recovering', 'fresh', 'untrained'] as const).map((state) => ({
      key: state,
      label: STATE_WORDS[state],
      color: MUSCLE_TINT_TABLE[state]?.color ?? null,
      muscles: sorted[state],
    }))
  })

  const mostWorked = $derived(
    (summary?.volume ?? [])
      .filter((row) => row.sets > 0)
      .slice()
      .sort((a, b) => b.sets - a.sets)
      .slice(0, 3),
  )

  const readinessWord = $derived.by(() => {
    const score = readiness?.score
    if (score == null) return ''
    return score >= 75 ? 'Ready' : score >= 50 ? 'Moderate' : 'Take it easy'
  })

  const activeInjuries = $derived(
    entries.filter((entry) => entry.kind.type === 'injury' && !entry.kind.healed),
  )

  const latestPain = $derived(recentPain[0] ?? null)

  // ── the scene ──────────────────────────────────────────────────────────

  let stage = $state<HTMLDivElement | null>(null)
  let canvas = $state<HTMLCanvasElement | null>(null)
  let scene = $state<BodyScene | null>(null)
  let failed = $state(false)
  let buildToken = 0
  let alive = true
  let resizeObserver: ResizeObserver | null = null
  let anchorPoints = $state<Record<string, { x: number; y: number; visible: boolean }>>({})
  let anchorFrame = 0

  function refreshAnchors() {
    if (!scene) {
      anchorPoints = {}
      return
    }
    anchorPoints = scene.anchors()
  }

  function scheduleAnchors() {
    if (anchorFrame) cancelAnimationFrame(anchorFrame)
    anchorFrame = requestAnimationFrame(() => {
      anchorFrame = 0
      refreshAnchors()
    })
  }

  async function buildScene() {
    if (!canvas) return
    const token = ++buildToken
    try {
      const mod = await import('../lib/body-scene')
      if (!alive || !canvas || token !== buildToken) return
      const made = await mod.createBodyScene(canvas)
      if (!alive || token !== buildToken) {
        made.dispose()
        return
      }
      scene?.dispose()
      scene = made
      failed = false
      made.onPick((hit) => {
        picked = hit
        if (hit && lens === 'pain') {
          painIntensity = 3
          painSaved = false
        }
      })
      made.resize()
      made.setShape(shape)
      made.setRegionTints(tints)
      made.setMarkers(markers)
      refreshAnchors()
    } catch {
      if (alive && token === buildToken) failed = true
    }
  }

  onMount(() => {
    alive = true
    void buildScene()
    resizeObserver = new ResizeObserver(() => {
      scene?.resize()
      scheduleAnchors()
    })
    if (stage) resizeObserver.observe(stage)
  })

  onDestroy(() => {
    alive = false
    buildToken += 1
    if (anchorFrame) cancelAnimationFrame(anchorFrame)
    resizeObserver?.disconnect()
    resizeObserver = null
    scene?.dispose()
    scene = null
  })

  $effect(() => {
    const next = shape
    if (scene) {
      scene.setShape(next)
      scheduleAnchors()
    }
  })

  $effect(() => {
    const next = tints
    if (scene) scene.setRegionTints(next)
  })

  $effect(() => {
    const next = markers
    if (scene) scene.setMarkers(next)
  })

  $effect(() => {
    if (failed) listOpen = true
  })

  $effect(() => {
    // A lens switch changes the callouts; let the DOM update first.
    void lens
    scheduleAnchors()
  })

  function snap(view: View) {
    if (!scene) return
    scene.snap(view)
    const until = performance.now() + 320
    const tick = () => {
      refreshAnchors()
      if (performance.now() < until) requestAnimationFrame(tick)
    }
    requestAnimationFrame(tick)
  }

  function zoom(factor: number) {
    if (!scene) return
    scene.zoomBy(factor)
    if (lens === 'recovery') scheduleAnchors()
  }

  const callouts = $derived.by(() => {
    if (lens !== 'recovery') return []
    const parts = new Map((readiness?.parts ?? []).map((part) => [part.key, part] as const))
    const heart: string[] = []
    const lungs: string[] = []
    const rhr = parts.get('resting_hr')
    if (rhr) {
      heart.push(
        `Resting HR ${health.display('resting_heart_rate', rhr.value)} · baseline ${health.display('resting_heart_rate', rhr.baseline)}`,
      )
    }
    const hrv = parts.get('hrv')
    if (hrv) {
      heart.push(
        `HRV ${health.display('heart_rate_variability', hrv.value)} · baseline ${health.display('heart_rate_variability', hrv.baseline)}`,
      )
    }
    const respPart = parts.get('respiratory_rate')
    if (respPart) {
      lungs.push(
        `Breathing ${health.display('respiratory_rate', respPart.value)} · baseline ${health.display('respiratory_rate', respPart.baseline)}`,
      )
    } else if (recoveryLatest.respiratory_rate) {
      lungs.push(
        `Breathing ${health.display('respiratory_rate', recoveryLatest.respiratory_rate.value)}`,
      )
    }
    if (recoveryLatest.oxygen_saturation) {
      lungs.push(
        `Oxygen ${health.display('oxygen_saturation', recoveryLatest.oxygen_saturation.value)}`,
      )
    }
    return [
      { key: 'heart', title: 'Heart', lines: heart },
      { key: 'lungs', title: 'Lungs', lines: lungs },
    ]
      .filter((item) => item.lines.length > 0)
      .map((item) => {
        const anchor = anchorPoints[item.key]
        return {
          ...item,
          x: anchor?.x ?? 0,
          y: anchor?.y ?? 0,
          visible: anchor?.visible ?? false,
        }
      })
  })

  // ── picking, pain logging and the details panel ────────────────────────

  let painIntensity = $state(3)
  let savingPain = $state(false)
  let painSaved = $state(false)

  const pickedMuscle = $derived(picked ? muscleRegion.get(picked.region) : undefined)

  async function logPainHere() {
    if (!picked || savingPain) return
    const now = new Date()
    const stamp = now.toISOString()
    const entry: HealthEntry = {
      id: newId(),
      at: stamp,
      offsetMin: -now.getTimezoneOffset(),
      kind: {
        type: 'pain',
        region: picked.region,
        side: picked.side,
        intensity: Math.round(Math.max(0, Math.min(10, Number(painIntensity) || 0))),
        quality: '',
      },
      note: '',
      createdAt: stamp,
      updatedAt: stamp,
    }
    savingPain = true
    const saved = await health.saveHealthEntry(entry)
    savingPain = false
    if (saved) {
      painSaved = true
      await loadPain()
    }
  }

  function pickRegion(region: BodyRegion) {
    picked = { region, side: 'both' }
    if (lens === 'pain') {
      painIntensity = 3
      painSaved = false
    }
  }

  const pickedEntries = $derived(
    picked
      ? entries
          .filter(
            (entry) =>
              (entry.kind.type === 'pain' || entry.kind.type === 'injury') &&
              entry.kind.region === picked!.region,
          )
          .slice()
          .sort((a, b) => b.at.localeCompare(a.at))
          .slice(0, 4)
      : [],
  )
</script>

<section class="card page-card body-card" aria-labelledby="body-title">
  <div class="card-head">
    <h2 class="eyebrow" id="body-title">Body</h2>
    <div class="lenses" role="group" aria-label="Body lens">
      {#each LENSES as item (item.value)}
        <button
          type="button"
          class="lens"
          class:on={lens === item.value}
          aria-pressed={lens === item.value}
          onclick={() => {
            lens = item.value
            picked = null
          }}
        >
          {item.label}
        </button>
      {/each}
    </div>
  </div>

  <div class="layout">
    <div class="viewer">
      <div class="stage" bind:this={stage}>
        {#if !failed}
          <canvas
            bind:this={canvas}
            class="body-canvas"
            aria-label="3D body for the selected lens"
            onpointermove={() => {
              if (lens === 'recovery') scheduleAnchors()
            }}
            onpointerup={() => {
              if (lens === 'recovery') scheduleAnchors()
            }}
          ></canvas>
          {#if lens === 'recovery'}
            {#each callouts as callout (callout.key)}
              <div
                class="callout"
                class:out-left={callout.key === 'heart'}
                class:out-right={callout.key !== 'heart'}
                class:hidden={!callout.visible}
                style="left: {callout.x}px; top: {callout.y}px"
                aria-hidden={!callout.visible}
              >
                <b>{callout.title}</b>
                {#each callout.lines as line, i (i)}
                  <span>{line}</span>
                {/each}
              </div>
            {/each}
          {/if}
        {:else}
          <p class="fallback">The 3D view is not available here. Every region is listed below.</p>
        {/if}
      </div>

      {#if !failed}
        <div class="views">
          <div class="view-group" role="group" aria-label="Body view">
            {#each VIEWS as view (view.value)}
              <button type="button" class="view-btn" onclick={() => snap(view.value)}>
                {view.label}
              </button>
            {/each}
          </div>
          <div class="view-group" role="group" aria-label="Zoom">
            <button
              type="button"
              class="view-btn"
              aria-label="Zoom out"
              title="Zoom out"
              onclick={() => zoom(1 / 1.25)}>−</button
            >
            <button
              type="button"
              class="view-btn"
              aria-label="Zoom in"
              title="Zoom in"
              onclick={() => zoom(1.25)}>+</button
            >
          </div>
        </div>
      {/if}
    </div>

    <div class="side">
      {#if lens === 'muscles'}
        <div class="tiles">
          <StatTile
            label="Sets this week"
            value={`${totalSets}`}
            note={sessionCount > 0
              ? `in ${plural(sessionCount, 'session', 'sessions')}`
              : 'No sessions yet'}
          />
          <StatTile
            label="Muscles worked"
            value={`${musclesWorked}`}
            note={`of ${MUSCLES.length} this week`}
          />
        </div>
        <div class="lens-bar">
          <label class="toggle">
            <input type="checkbox" bind:checked={bySets} />
            <span>Colour by weekly sets</span>
          </label>
          <span class="quiet">Target {range.weeklySetsLow}–{range.weeklySetsHigh} a week</span>
        </div>
        <ul class="key" aria-label="What the colours mean">
          {#each muscleGroups as group (group.key)}
            <li>
              <span
                class="swatch"
                class:empty={!group.color}
                style={group.color ? `background: ${group.color}` : undefined}
              ></span>
              <span class="key-label">{group.label}</span>
              <span class="key-count">{group.muscles.length}</span>
              {#if group.muscles.length > 0}
                <span class="key-muscles">
                  {#each group.muscles as muscle (muscle)}
                    <button
                      type="button"
                      class="muscle-link"
                      onclick={() => pickRegion(regionForMuscle(muscle))}
                    >
                      {muscleName(muscle)}
                    </button>
                  {/each}
                </span>
              {/if}
            </li>
          {/each}
        </ul>
        {#if mostWorked.length > 0}
          <p class="quiet">
            Most worked:
            {mostWorked
              .map((row) => `${muscleName(row.muscle)} ${formatNumber(row.sets, 1)}`)
              .join(' · ')}
          </p>
        {/if}
      {:else if lens === 'recovery'}
        <div class="tiles">
          <StatTile
            label="Readiness"
            value={readiness?.score != null ? `${readiness.score}` : '—'}
            unit={readiness?.score != null ? '/ 100' : undefined}
            note={readinessWord || 'Not enough readings yet'}
          />
          {#if recoveryLatest.oxygen_saturation}
            <StatTile
              label="Oxygen"
              value={health.display('oxygen_saturation', recoveryLatest.oxygen_saturation.value)}
              units
              note="Latest reading"
            />
          {/if}
        </div>
        {#if (readiness?.parts ?? []).length > 0}
          <ul class="parts" aria-label="What readiness is made of">
            {#each readiness?.parts ?? [] as part (part.key)}
              <li>
                <span>{part.label}</span>
                <span class="part-value"
                  >{formatNumber(part.value, 1)}{part.unit === 'score' ? '' : ` ${part.unit}`}</span
                >
                <span class="part-base">baseline {formatNumber(part.baseline, 1)}</span>
              </li>
            {/each}
          </ul>
        {/if}
      {:else}
        <div class="tiles">
          <StatTile
            label="Pain, last 30 days"
            value={`${recentPain.length}`}
            note={latestPain && latestPain.kind.type === 'pain'
              ? `Latest ${bodyRegionName(latestPain.kind.region)} ${latestPain.kind.intensity}/10, ${relativeTime(latestPain.at)}`
              : 'None logged'}
          />
          <StatTile
            label="Active injuries"
            value={`${activeInjuries.length}`}
            note={activeInjuries.length > 0 ? 'Shown in red on the body' : 'None'}
          />
        </div>
        {#if activeInjuries.length > 0}
          <ul class="key" aria-label="Active injuries">
            {#each activeInjuries as entry (entry.id)}
              {#if entry.kind.type === 'injury'}
                {@const region = entry.kind.region}
                <li>
                  <span class="swatch" style="background: var(--danger)"></span>
                  <span class="key-label">{entry.kind.name}</span>
                  <span class="key-count"></span>
                  <span class="key-muscles">
                    <button type="button" class="muscle-link" onclick={() => pickRegion(region)}>
                      {bodyRegionName(region)}
                    </button>
                    {#if entry.kind.avoidLoading}<span class="quiet">avoid loading</span>{/if}
                  </span>
                </li>
              {/if}
            {/each}
          </ul>
        {/if}
      {/if}

      <div class="details" aria-live="polite">
        {#if !picked}
          <p class="quiet">Pick a region on the body or in the list to see it here.</p>
        {:else if lens === 'muscles'}
          <div class="detail-head">
            <b>{bodyRegionName(picked.region)}</b>
            <span class="chip">{sideName(picked.side)}</span>
          </div>
          {#if pickedMuscle}
            <p class="detail-line">
              {STATE_WORDS[stateForMuscle(pickedMuscle)]}
              {#if lastTrained.get(pickedMuscle)}
                · last trained {relativeTime(lastTrained.get(pickedMuscle)!)}
              {/if}
            </p>
            <p class="detail-line">
              {formatNumber(weekSets.get(pickedMuscle)?.sets ?? 0, 1)}
              {(weekSets.get(pickedMuscle)?.sets ?? 0) === 1 ? 'set' : 'sets'} this week
            </p>
            {#if (topExercises[pickedMuscle] ?? []).length > 0}
              <p class="detail-line">
                Top exercises:
                {(topExercises[pickedMuscle] ?? [])
                  .map((item) => `${item.name} (${formatNumber(item.sets, 1)})`)
                  .join(', ')}
              </p>
            {:else}
              <p class="detail-line quiet">No exercises logged for it this week.</p>
            {/if}
            <button class="btn btn-primary" onclick={() => void health.startSession()}>
              Log a workout
            </button>
          {:else}
            <p class="detail-line quiet">This region has no training muscles.</p>
          {/if}
        {:else if lens === 'recovery'}
          <div class="detail-head">
            <b>{bodyRegionName(picked.region)}</b>
            <span class="chip">{sideName(picked.side)}</span>
          </div>
          <p class="detail-line">
            Readiness is for the whole body; no region has a score of its own.
          </p>
        {:else}
          <div class="detail-head">
            <b>{bodyRegionName(picked.region)}</b>
            <span class="chip">{sideName(picked.side)}</span>
          </div>
          {#if pickedEntries.length > 0}
            <ul class="picked-entries">
              {#each pickedEntries as entry (entry.id)}
                <li>
                  {#if entry.kind.type === 'pain'}
                    Pain {entry.kind.intensity}/10 · {sideName(entry.kind.side)}
                  {:else if entry.kind.type === 'injury'}
                    {entry.kind.name} · {sideName(entry.kind.side)}
                    {#if entry.kind.healed}· healed{:else}· active{/if}
                    {#if entry.kind.avoidLoading}· avoid loading{/if}
                  {/if}
                </li>
              {/each}
            </ul>
          {:else}
            <p class="detail-line quiet">Nothing logged in this region.</p>
          {/if}
          <form
            class="log-pain"
            onsubmit={(e) => {
              e.preventDefault()
              void logPainHere()
            }}
          >
            <h3 class="eyebrow">Log pain here</h3>
            <p class="detail-line">
              {bodyRegionName(picked.region)} · {sideName(picked.side)}
            </p>
            <label class="form-row small">
              <span>Intensity (0–10)</span>
              <input
                class="field"
                type="number"
                min="0"
                max="10"
                step="1"
                bind:value={painIntensity}
              />
            </label>
            <button class="btn btn-primary" disabled={savingPain}>
              {savingPain ? 'Saving…' : 'Log pain here'}
            </button>
            {#if painSaved}
              <span class="saved" role="status">Pain logged.</span>
            {/if}
          </form>
        {/if}
      </div>
    </div>
  </div>

  <details class="regions" bind:open={listOpen}>
    <summary>All body regions</summary>
    <ul>
      {#each BODY_REGIONS as region (region)}
        <li>
          <button
            type="button"
            class="region-row"
            class:on={picked?.region === region}
            onclick={() => pickRegion(region)}
          >
            <span class="region-name">{bodyRegionName(region)}</span>
            <span class="region-value">{regionValue(region)}</span>
            <span class="region-state">{regionState(region)}</span>
          </button>
        </li>
      {/each}
    </ul>
  </details>
</section>

<style>
  .body-card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
    container: body-card / inline-size;
  }
  /* The body takes a column of its own, the lens's numbers the rest; on a
     narrow card they stack. */
  .layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--sp-4);
  }
  @container body-card (min-width: 680px) {
    .layout {
      grid-template-columns: minmax(280px, 400px) minmax(0, 1fr);
      align-items: start;
    }
  }
  .viewer {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(9rem, 1fr));
    gap: var(--sp-3);
  }
  .key {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .key li {
    display: grid;
    grid-template-columns: 10px minmax(0, 1fr) auto;
    align-items: center;
    gap: 2px var(--sp-2);
  }
  .swatch {
    width: 10px;
    height: 10px;
    border-radius: 50%;
  }
  .swatch.empty {
    box-shadow: inset 0 0 0 1.5px var(--border-strong);
  }
  .key-label {
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 550;
  }
  .key-count {
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .key-muscles {
    grid-column: 2 / span 2;
    display: flex;
    flex-wrap: wrap;
    gap: 2px 10px;
  }
  .muscle-link {
    padding: 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .muscle-link:hover {
    color: var(--fg);
    text-decoration: underline;
  }
  .card-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2) var(--sp-3);
  }
  .lenses {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
  }
  .lens,
  .view-btn {
    padding: 4px 10px;
    border-radius: var(--radius-pill);
    background: var(--bg-sunken);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .lens.on {
    background: color-mix(in oklab, var(--app-health, var(--accent)) 18%, transparent);
    color: var(--fg);
  }
  /* The glass body's stage: deep navy in either theme, the light gathered
     behind the figure. */
  .stage {
    position: relative;
    width: 100%;
    height: min(62vh, 520px);
    min-height: 340px;
    border-radius: var(--radius-md);
    background: radial-gradient(90% 70% at 50% 32%, #1e3352 0%, #0d1726 62%, #070c15 100%);
    overflow: hidden;
  }
  .body-canvas {
    display: block;
    width: 100%;
    height: 100%;
    touch-action: none;
    cursor: grab;
  }
  .body-canvas:active {
    cursor: grabbing;
  }
  .views {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .view-group {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .view-btn:hover {
    color: var(--fg);
  }
  .callout {
    position: absolute;
    transform: translate(-50%, -100%);
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-width: 160px;
    padding: 6px 9px;
    border-radius: var(--radius-sm);
    background: var(--card);
    border: 1px solid var(--border);
    box-shadow: 0 2px 8px rgb(0 0 0 / 12%);
    font-size: var(--text-xs);
    color: var(--fg-muted);
    pointer-events: none;
  }
  /* The heart and the lungs sit a hand apart in the chest: their callouts
     go out to either side, a hairline back to the point, so neither covers
     the other or the face. */
  .callout.out-left {
    transform: translate(calc(-100% - 28px), -50%);
  }
  .callout.out-right {
    transform: translate(28px, -50%);
  }
  .callout::after {
    content: '';
    position: absolute;
    top: 50%;
    width: 28px;
    border-top: 1px solid rgb(191 224 255 / 0.45);
  }
  .callout.out-left::after {
    left: 100%;
  }
  .callout.out-right::after {
    right: 100%;
  }
  .callout b {
    color: var(--fg);
  }
  .callout.hidden {
    display: none;
  }
  .fallback {
    margin: 0;
    padding: var(--sp-5);
    color: rgb(255 255 255 / 0.72);
    font-size: var(--text-sm);
  }
  .lens-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-3);
  }
  .toggle {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    font-size: var(--text-sm);
    color: var(--fg);
  }
  .quiet {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .details {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-2);
    min-width: 0;
  }
  .detail-head {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    color: var(--fg);
  }
  .chip {
    border-radius: var(--radius-pill);
    padding: 2px 8px;
    font-size: var(--text-xs);
    font-weight: 600;
    background: var(--bg-sunken);
    color: var(--fg-muted);
  }
  .detail-line {
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }
  .parts,
  .picked-entries,
  .regions ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .parts {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .parts li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto;
    gap: var(--sp-3);
  }
  .part-value {
    color: var(--fg);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .part-base {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    align-self: center;
  }
  .log-pain {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-2) var(--sp-3);
    padding-top: var(--sp-2);
    border-top: 1px solid color-mix(in oklab, var(--border) 55%, transparent);
  }
  .log-pain .eyebrow {
    width: 100%;
    margin: 0;
  }
  .form-row.small {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .form-row input {
    width: 80px;
    padding: 5px 7px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--bg);
    color: var(--fg);
  }
  .saved {
    color: var(--success);
    font-size: var(--text-sm);
  }
  .regions {
    border-top: 1px solid color-mix(in oklab, var(--border) 55%, transparent);
    padding-top: var(--sp-2);
  }
  .regions summary {
    cursor: pointer;
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 550;
    padding: 4px 0;
  }
  .regions ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr));
    gap: 2px var(--sp-3);
    margin-top: var(--sp-2);
  }
  .region-row {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 0 8px;
    width: 100%;
    padding: 5px 7px;
    text-align: left;
    border-radius: var(--radius-sm);
    color: var(--fg);
  }
  .region-row:hover,
  .region-row.on {
    background: var(--bg-hover);
  }
  .region-name {
    font-size: var(--text-sm);
    font-weight: 550;
  }
  .region-value {
    grid-column: 1;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .region-state {
    grid-column: 2;
    grid-row: 1 / span 2;
    align-self: center;
    color: var(--fg-muted);
    font-size: var(--text-xs);
    text-align: right;
  }
  @media (max-width: 560px) {
    .stage {
      height: 60vh;
      min-height: 300px;
    }
  }
</style>
