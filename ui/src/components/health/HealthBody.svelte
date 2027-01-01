<script lang="ts">
  // The 3D body: a MakeHuman mesh whose shape follows the profile, tinted by
  // the lens selected -- muscles by freshness or weekly sets, recovery by
  // readiness, pain by active injuries and markers, growth by what changed
  // between check-ins, composition by waist-to-height on the abdominals (the
  // figures themselves are in its panels). The canvas is lazily loaded with three.js; the
  // collapsible list of every region is always present and is the accessible
  // and no-WebGL way to use the body.

  import { onDestroy, onMount, untrack } from 'svelte'
  import { api, fileUrl } from '../../lib/api'
  import {
    GROWTH_PERIODS,
    MUSCLE_TINT_TABLE,
    checkinOn,
    groupChange,
    growthSpan,
    readingsFromLatest,
    regionForMuscle,
    shapeFromProfile,
    type BodyReadings,
    type GrowthPeriod,
    type RegionTint,
  } from '../../lib/health/body'
  import type { BodyScene } from '../../lib/health/body-scene'
  import {
    dayLabel,
    formatEnergy,
    formatFigure,
    formatGrams,
    gapsLine,
    meterOf,
    sourceLine,
    standingTone,
    standingWord,
    targetsPatch,
    trendOf,
    type RangedKey,
    type Tone,
  } from '../../lib/health/composition'
  import {
    BODY_REGIONS,
    DEFAULT_UNITS,
    MUSCLES,
    SIZE_GROUP_REGIONS,
    SIZE_GROUPS,
    bodyRegionName,
    formatNumber,
    muscleName,
    newId,
    sideName,
  } from '../../lib/health/health'
  import { health } from '../../lib/health/health.svelte'
  import { dateFormat, plural, relativeTime } from '../../lib/format'
  import { addDays, todayIso } from '../../lib/time'
  import { portal } from '../../lib/ui/portal'
  import Figure from '../ui/Figure.svelte'
  import { pinch } from '../../lib/ui/zoom'
  import HealthCompareDialog from './HealthCompareDialog.svelte'
  import InfoTip from '../ui/InfoTip.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Segmented from '../ui/Segmented.svelte'
  import type {
    BodyCheckin,
    BodyComposition,
    BodyRegion,
    Freshness,
    HealthEntry,
    Latest,
    Metric,
    Muscle,
    Readiness,
    Side,
    SizeGroup,
    Standing,
    TrainingSummary,
  } from '../../lib/types'

  type Lens = 'muscles' | 'recovery' | 'pain' | 'growth' | 'composition'
  type View = 'front' | 'back' | 'left' | 'right'
  type TintState = Freshness | 'untrained'

  interface Props {
    initialLens?: Lens
  }
  let { initialLens = 'muscles' }: Props = $props()

  const DAY = 86_400_000
  const LENSES: { value: Lens; label: string }[] = [
    { value: 'muscles', label: 'Muscles' },
    { value: 'recovery', label: 'Readiness' },
    { value: 'pain', label: 'Pain' },
    { value: 'growth', label: 'Growth' },
    { value: 'composition', label: 'Body fat' },
  ]
  const GROWTH_GIRTHS: { metric: Metric; label: string }[] = [
    { metric: 'upper_arm_circumference', label: 'Arm' },
    { metric: 'waist_circumference', label: 'Waist' },
    { metric: 'thigh_circumference', label: 'Thigh' },
    { metric: 'forearm_circumference', label: 'Forearm' },
    { metric: 'calf_circumference', label: 'Calf' },
    { metric: 'chest_circumference', label: 'Chest' },
    { metric: 'neck_circumference', label: 'Neck' },
    { metric: 'hip_circumference', label: 'Hips' },
  ]
  const VIEWS: { value: View; label: string }[] = [
    { value: 'front', label: 'Front' },
    { value: 'back', label: 'Back' },
    { value: 'left', label: 'Left' },
    { value: 'right', label: 'Right' },
  ]
  const STATE_WORDS: Record<TintState, string> = {
    fatigued: 'Tired',
    recovering: 'Recovering',
    fresh: 'Fresh',
    untrained: 'Not trained in 14 days',
  }

  const startLens = untrack(() => initialLens)
  let lens = $state<Lens>(startLens)
  let lastInitial: Lens = startLens
  let bySets = $state(false)
  let picked = $state<{ region: BodyRegion; side: Side } | null>(null)
  let listOpen = $state(false)

  $effect(() => {
    // The dashboard opens on Growth once a fresh check-in lands, such as one
    // just saved from the dialog over the same card.
    if (initialLens === lastInitial) return
    lastInitial = initialLens
    if (initialLens === 'growth') {
      lens = 'growth'
      picked = null
    }
  })

  // ── data ───────────────────────────────────────────────────────────────

  const today = $derived(todayIso())
  const profile = $derived(health.settings?.profile ?? null)
  const range = $derived(
    health.settings?.training ?? {
      weeklySetsLow: 10,
      weeklySetsHigh: 20,
      restSeconds: 90,
      warmup: true,
    },
  )

  let readings = $state<BodyReadings>({})
  let summary = $state<TrainingSummary | null>(null)
  let fortnight = $state<TrainingSummary | null>(null)
  let readiness = $state<Readiness | null>(null)
  let recoveryLatest = $state<Record<string, Latest>>({})
  let entries = $state<HealthEntry[]>([])
  let growthPeriod = $state<GrowthPeriod>('3m')
  let growthNowId = $state<string | null>(null)
  let compareOpen = $state(false)
  let growthAtThen = $state<Record<string, Latest>>({})
  let growthAtNow = $state<Record<string, Latest>>({})

  const growth = $derived(growthSpan(health.bodyCheckins, growthPeriod, growthNowId))
  const checkin = $derived(lens === 'growth' ? growth.now : checkinOn(health.bodyCheckins, today))
  const shape = $derived(
    lens === 'growth' && growth.now
      ? shapeFromProfile(profile, null, today, growth.now)
      : shapeFromProfile(profile, readings, today, checkin),
  )
  const ghostShape = $derived(
    lens === 'growth' && growth.then ? shapeFromProfile(profile, null, today, growth.then) : null,
  )

  let topExercises = $state<Record<string, { name: string; sets: number }[]>>({})

  function checkinDay(checkin: BodyCheckin): string {
    const ms = Date.parse(checkin.at)
    if (!Number.isFinite(ms)) return today
    const offset = Number.isFinite(checkin.offsetMin) ? checkin.offsetMin : 0
    return new Date(ms + offset * 60_000).toISOString().slice(0, 10)
  }

  function checkinDateLabel(checkin: BodyCheckin): string {
    const day = checkinDay(checkin)
    return dateFormat({
      day: 'numeric',
      month: 'short',
      year: day.slice(0, 4) === today.slice(0, 4) ? undefined : 'numeric',
    }).format(new Date(`${day}T12:00:00`))
  }

  /** A change in points: "+1.4 points", "-1.5 points", "±0 points". */
  function signedPoints(delta: number): string {
    if (!Number.isFinite(delta)) return ''
    const rounded = Math.round(delta * 10) / 10
    if (rounded === 0) return '±0 points'
    const word = Math.abs(rounded) === 1 ? 'point' : 'points'
    return `${rounded > 0 ? '+' : '-'}${formatNumber(Math.abs(rounded), 1)} ${word}`
  }

  /** A change in a metric's shown unit: "+1.2 cm", "-0.8 kg". */
  function metricDelta(metric: Metric, delta: number): string {
    if (!Number.isFinite(delta)) return ''
    const magnitude = health.display(metric, Math.abs(delta))
    if (!magnitude) return ''
    if (magnitude === health.display(metric, 0)) return `±${magnitude}`
    return `${delta > 0 ? '+' : '-'}${magnitude}`
  }

  function frontPhoto(checkin: BodyCheckin | null | undefined) {
    return checkin?.photos?.find((photo) => photo.view === 'front') ?? null
  }

  function thumbPhoto(checkin: BodyCheckin) {
    return frontPhoto(checkin) ?? checkin.photos?.[0] ?? null
  }

  function growthGroupForRegion(region: BodyRegion): SizeGroup | null {
    return (
      SIZE_GROUPS.find((group) => SIZE_GROUP_REGIONS[group.value].includes(region))?.value ?? null
    )
  }

  const growthGroups = $derived(
    SIZE_GROUPS.map((group) => ({
      ...group,
      change: groupChange(group.value, growth.then?.sizes, growth.now?.sizes),
    })),
  )

  const growthFacts = $derived.by(() => {
    const then = growth.then
    const now = growth.now
    const fatThen =
      then?.bodyFatPct != null && Number.isFinite(then.bodyFatPct) ? then.bodyFatPct : null
    const fatNow =
      now?.bodyFatPct != null && Number.isFinite(now.bodyFatPct) ? now.bodyFatPct : null
    const fatDelta = fatThen !== null && fatNow !== null ? fatNow - fatThen : null
    // The same reading at both ends (none taken between) is no change.
    const weightPair =
      growthAtThen.weight && growthAtNow.weight && growthAtThen.weight.at !== growthAtNow.weight.at
    const weightThen = weightPair ? growthAtThen.weight!.value : null
    const weightNow = weightPair ? growthAtNow.weight!.value : null
    const weightDelta = weightThen !== null && weightNow !== null ? weightNow - weightThen : null
    return {
      fatDelta,
      fatText: fatDelta !== null ? signedPoints(fatDelta) : '—',
      fatFrom:
        fatThen !== null && fatNow !== null
          ? `${formatNumber(fatThen, 1)} → ${formatNumber(fatNow, 1)} %`
          : '',
      weightDelta,
      weightText: weightDelta !== null ? metricDelta('weight', weightDelta) : '—',
      weightFrom:
        weightThen !== null && weightNow !== null
          ? `${health.display('weight', weightThen)} → ${health.display('weight', weightNow)}`
          : '',
    }
  })

  const girthChanges = $derived.by(() => {
    if (!growth.then || !growth.now) return []
    const rows: { metric: Metric; label: string; delta: number; text: string }[] = []
    for (const item of GROWTH_GIRTHS) {
      const before = growthAtThen[item.metric]
      const after = growthAtNow[item.metric]
      if (!before || !after || before.at === after.at) continue
      const delta = after.value - before.value
      if (!Number.isFinite(delta)) continue
      rows.push({ ...item, delta, text: metricDelta(item.metric, delta) })
    }
    return rows
  })

  const historyRows = $derived(
    [...health.bodyCheckins].sort((a, b) => {
      const at = Date.parse(a.at)
      const bt = Date.parse(b.at)
      return (Number.isFinite(bt) ? bt : 0) - (Number.isFinite(at) ? at : 0)
    }),
  )

  const anyPhotos = $derived(health.bodyCheckins.some((checkin) => thumbPhoto(checkin) !== null))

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
      .healthLatest(['weight', 'height', 'lean_body_mass', 'bmi', 'body_fat'], today)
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

  $effect(() => {
    if (!health.loaded || lens !== 'growth' || !growth.then || !growth.now) {
      growthAtThen = {}
      growthAtNow = {}
      return
    }
    const metrics: Metric[] = ['weight', ...GROWTH_GIRTHS.map((item) => item.metric)]
    const thenDay = checkinDay(growth.then)
    const nowDay = checkinDay(growth.now)
    let gone = false
    void Promise.all([api.healthLatest(metrics, thenDay), api.healthLatest(metrics, nowDay)])
      .then(([thenRows, nowRows]) => {
        if (gone || !growth.then || !growth.now) return
        growthAtThen = nearCheckin(thenRows, growth.then)
        growthAtNow = nearCheckin(nowRows, growth.now)
      })
      .catch(() => {
        if (gone) return
        growthAtThen = {}
        growthAtNow = {}
      })
    return () => {
      gone = true
    }
  })

  /** How long before a check-in a reading still describes that body. */
  const READING_NEAR_MS = 14 * 86_400_000

  /** The readings taken in the fortnight up to a check-in's day, by metric:
   *  an older one says nothing about the body at that check-in. */
  function nearCheckin(rows: Latest[], checkin: BodyCheckin): Record<string, Latest> {
    const from = Date.parse(checkin.at) - READING_NEAR_MS
    return Object.fromEntries(
      rows.filter((row) => Date.parse(row.at) >= from).map((row) => [row.metric, row] as const),
    )
  }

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

  // ── composition ────────────────────────────────────────────────────────

  type Fig = NonNullable<BodyComposition['bodyFat']>

  let composition = $state<BodyComposition | null>(null)
  let compositionFailed = $state(false)

  $effect(() => {
    if (!health.loaded || lens !== 'composition') return
    const now = today
    // Readings typed or filed, results accepted, a check-in and the profile
    // all move these figures; the store replaces each of these when one does.
    void health.latest
    void health.labs
    void health.dashboard
    void health.bodyCheckins
    void health.settings?.profile
    let gone = false
    void api
      .healthComposition(now)
      .then((made) => {
        if (gone) return
        composition = made
        compositionFailed = false
      })
      .catch(() => {
        if (!gone) compositionFailed = true
      })
    return () => {
      gone = true
    }
  })

  const units = $derived(health.settings?.units ?? DEFAULT_UNITS)

  const TONE_COLORS: Record<Tone, string> = {
    good: 'var(--success)',
    caution: 'var(--warning)',
    warn: 'var(--danger)',
  }

  /** The abdominals' tint by waist-to-height; the recovery lens's colours,
   *  so green, amber and red mean here what they mean there. */
  const WAIST_TINTS: Record<Standing, RegionTint> = {
    below: { color: 'var(--success)', strength: 0.32 },
    within: { color: 'var(--success)', strength: 0.32 },
    above: { color: 'var(--warning)', strength: 0.38 },
    wellAbove: { color: 'var(--danger)', strength: 0.46 },
  }

  /** The three figures that have a range: each with its words, colour and
   *  meter, ready to draw. */
  const compRows = $derived.by(() => {
    const c = composition
    if (!c) return []
    const defs: { key: RangedKey; label: string; figure: Fig | null | undefined }[] = [
      { key: 'bodyFat', label: 'Body fat', figure: c.bodyFat },
      { key: 'leanMassIndex', label: 'Lean mass index', figure: c.leanMassIndex },
      { key: 'waistToHeight', label: 'Waist-to-height', figure: c.waistToHeight },
    ]
    return defs.flatMap(({ key, label, figure }) => {
      if (!figure) return []
      const word = standingWord(key, figure.standing)
      return [
        {
          key,
          label,
          value: formatFigure(key, figure.value, units),
          word,
          color: TONE_COLORS[standingTone(key, figure.standing)],
          meter: meterOf(figure.bands, figure.value),
          source: sourceLine(key, figure, today),
          trend: trendOf(key, figure.value, figure.previous, units),
          basis: figure.bands?.basis ?? '',
        },
      ]
    })
  })

  const waistRow = $derived(compRows.find((row) => row.key === 'waistToHeight'))

  /** Who the ranges are for, from the first figure that names them: "Ranges
   *  for men 40–59". */
  const rangesBasis = $derived.by(() => {
    const basis = compRows.find((row) => row.basis !== '')?.basis ?? ''
    return basis ? `Ranges for ${basis.charAt(0).toLowerCase()}${basis.slice(1)}` : ''
  })

  const compositionGaps = $derived(composition ? gapsLine(composition) : null)

  /** The last scan's figures, each with its value, trend and source. */
  const scanRows = $derived.by(() => {
    const c = composition
    if (!c) return []
    const defs: {
      key: 'leanMass' | 'visceralFat' | 'boneDensity'
      label: string
      figure: Fig | null | undefined
    }[] = [
      { key: 'leanMass', label: 'Lean mass', figure: c.leanMass },
      { key: 'visceralFat', label: 'Visceral fat', figure: c.visceralFat },
      { key: 'boneDensity', label: 'Bone density', figure: c.boneDensity },
    ]
    const scanDay = dayLabel(c.lastScan, today)
    return defs.flatMap(({ key, label, figure }) => {
      if (!figure) return []
      // The heading already gives the scan's date; a row says where it came
      // from only when that is somewhere else (a scale's lean mass since).
      const fromThatScan = figure.source === 'scan' && dayLabel(figure.at, today) === scanDay
      return [
        {
          key,
          label,
          value: formatFigure(key, figure.value, units),
          source: fromThatScan ? '' : sourceLine(key, figure, today),
          trend: trendOf(key, figure.value, figure.previous, units),
        },
      ]
    })
  })

  const lastScanLabel = $derived(dayLabel(composition?.lastScan, today))

  /** Resting and active energy and the suggested daily targets, beside the
   *  person's own; `null` when there is nothing to say about energy. */
  const energy = $derived.by(() => {
    const c = composition
    if (!c) return null
    const resting = c.restingEnergy
    const active = c.activeEnergy
    const { kcal, proteinG } = c.suggested
    if (!resting && active == null && kcal == null && proteinG == null) return null
    const current = health.settings?.nutrition ?? null
    return {
      resting: resting ? formatEnergy(resting.value, units) : '',
      restingSource: resting ? sourceLine('restingEnergy', resting, today, c.restingMethod) : '',
      active: active != null && active > 0 ? formatEnergy(active, units) : '',
      kcal: kcal != null ? formatEnergy(kcal, units) : '',
      protein: proteinG != null ? formatGrams(proteinG) : '',
      nowKcal: current?.kcal != null ? `now ${formatEnergy(current.kcal, units)}` : 'no target yet',
      nowProtein:
        current?.proteinG != null ? `now ${formatGrams(current.proteinG)}` : 'no target yet',
      patch: current ? targetsPatch(current, c.suggested) : null,
    }
  })

  function useSuggested() {
    const patch = energy?.patch
    if (patch?.changes) health.patchSettings({ nutrition: patch.targets })
  }

  let scanPicker = $state<HTMLInputElement | null>(null)
  let scanBusy = $state(false)
  let scanProblem = $state<string | null>(null)

  /** Add a scan report as a Health document, read it, and open it where its
   *  results are checked -- the same steps as adding one in Records. */
  async function addScanReport(files: File[]) {
    if (scanBusy || files.length === 0) return
    scanBusy = true
    scanProblem = null
    try {
      const made = await health.addDocument(files, 'Body scan', 'imaging')
      if (!made) {
        scanProblem = 'Couldn’t add the report. Try again.'
        return
      }
      await health.extractDocument(made.id)
      health.openDocument(made.id)
    } catch {
      scanProblem = 'Couldn’t add the report. Try again.'
    } finally {
      scanBusy = false
    }
  }

  function onScanPicked(e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const files = Array.from(input.files ?? [])
    // Cleared so choosing the same file again still fires a change.
    input.value = ''
    void addScanReport(files)
  }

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
    if (lens === 'composition') {
      const standing = composition?.waistToHeight?.standing
      if (standing) out.abdominals = { ...WAIST_TINTS[standing] }
      return out
    }
    if (lens === 'growth') {
      if (!growth.then || !growth.now) return out
      for (const group of growthGroups) {
        if (!group.change.tint) continue
        for (const region of SIZE_GROUP_REGIONS[group.value]) {
          out[region] = { ...group.change.tint }
        }
      }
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
    if (lens === 'composition') {
      if (region !== 'abdominals' || !waistRow) return '—'
      return `Waist-to-height ${waistRow.value}`
    }
    if (lens === 'growth') {
      const group = growthGroupForRegion(region)
      if (!group) return '—'
      if (!growth.then || !growth.now) return 'No comparison yet'
      const change = groupChange(group, growth.then.sizes, growth.now.sizes)
      if (change.delta === null) return 'No size'
      if (change.word === 'same') return 'Same'
      return `${change.delta > 0 ? '+' : '-'}${formatNumber(Math.abs(change.delta), 2)} · ${change.word}`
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
    if (lens === 'growth') return growthGroupForRegion(region) ? 'Growth' : ''
    if (lens === 'composition') return region === 'abdominals' ? (waistRow?.word ?? '') : ''
    const injured = entries.some(
      (entry) => entry.kind.type === 'injury' && !entry.kind.healed && entry.kind.region === region,
    )
    if (injured) return 'Active injury'
    return recentPain.some((entry) => entry.kind.type === 'pain' && entry.kind.region === region)
      ? 'Pain logged'
      : ''
  }

  // ── the console: the lens in numbers, round the body ──────────────────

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
        { key: 'over', label: `Over ${high}`, color: 'var(--danger)', muscles: sorted.over },
        {
          key: 'within',
          label: `${low}–${high}`,
          color: 'var(--success)',
          muscles: sorted.within,
        },
        { key: 'under', label: `Under ${low}`, color: 'var(--warning)', muscles: sorted.under },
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

  /** Each muscle's colour and word on the body, as the key gives them. */
  const muscleKey = $derived(
    new Map(
      muscleGroups.flatMap((group) =>
        group.muscles.map(
          (muscle) => [muscle, { color: group.color, label: group.label }] as const,
        ),
      ),
    ),
  )

  /** The muscles worked this week, most sets first; the rest are named once
   *  under the list rather than drawn as empty bars. */
  const rankedSets = $derived(
    MUSCLES.map((muscle) => ({ muscle, sets: weekSets.get(muscle)?.sets ?? 0 }))
      .filter((row) => row.sets > 0)
      .sort((a, b) => b.sets - a.sets),
  )
  const unworked = $derived(MUSCLES.filter((muscle) => (weekSets.get(muscle)?.sets ?? 0) <= 0))
  const setsScale = $derived(
    Math.max(range.weeklySetsHigh * 1.25, ...rankedSets.map((row) => row.sets), 1),
  )

  function percent(value: number, whole: number): number {
    return whole > 0 ? Math.max(0, Math.min(100, (value / whole) * 100)) : 0
  }

  function targetWord(sets: number): string {
    if (sets < range.weeklySetsLow) return 'under target'
    return sets <= Math.max(range.weeklySetsHigh, range.weeklySetsLow) ? 'on target' : 'over target'
  }

  /** A 0..100 score's colour: good, middling, poor. */
  function tone(score: number): string {
    return score >= 75 ? 'var(--success)' : score >= 50 ? 'var(--warning)' : 'var(--danger)'
  }

  const readinessWord = $derived.by(() => {
    const score = readiness?.score
    if (score == null) return ''
    return score >= 75 ? 'Ready' : score >= 50 ? 'Go steady' : 'Take it easy'
  })

  /** The readiness ring's circumference, for its dash. */
  const RING = 2 * Math.PI * 40

  /** A reading against its usual level: "+4 ms", "−2 bpm", "±0". */
  function against(value: number, baseline: number, unit: string): string {
    const gap = value - baseline
    const shown = formatNumber(Math.abs(gap), 1)
    const sign = Math.abs(gap) < 0.05 ? '±' : gap > 0 ? '+' : '−'
    return `${sign}${shown}${unit && unit !== 'score' ? ` ${unit}` : ''}`
  }

  const activeInjuries = $derived(
    entries.filter((entry) => entry.kind.type === 'injury' && !entry.kind.healed),
  )

  const painAverage = $derived.by(() => {
    const levels = recentPain.flatMap((entry) =>
      entry.kind.type === 'pain' ? [entry.kind.intensity] : [],
    )
    return levels.length > 0 ? levels.reduce((sum, n) => sum + n, 0) / levels.length : null
  })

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

  // At this width and over the panels sit beside the body, inside its stage;
  // narrower, they stack under it. The same number is in the container
  // query in the styles.
  const WIDE = 800
  let consoleEl = $state<HTMLDivElement | null>(null)
  const vitalEls: Record<string, HTMLElement | null> = $state({})
  /** Hairlines from the heart and lungs cards to their places in the chest. */
  let leaders = $state<{ key: string; d: string; x: number; y: number }[]>([])

  function refreshAnchors() {
    if (!scene) {
      anchorPoints = {}
      leaders = []
      return
    }
    anchorPoints = scene.anchors()
    leaders = leaderLines()
  }

  function leaderLines(): { key: string; d: string; x: number; y: number }[] {
    if (lens !== 'recovery' || !stage || !consoleEl || consoleEl.clientWidth < WIDE) return []
    const box = stage.getBoundingClientRect()
    const out: { key: string; d: string; x: number; y: number }[] = []
    for (const vital of vitals) {
      const card = vitalEls[vital.key]
      const anchor = anchorPoints[vital.key]
      if (!card || !anchor?.visible) continue
      const rect = card.getBoundingClientRect()
      const fromRight = rect.left - box.left > anchor.x
      const x0 = fromRight ? rect.left - box.left : rect.right - box.left
      const y0 = rect.top - box.top + rect.height / 2
      const knee = fromRight ? x0 - 18 : x0 + 18
      out.push({
        key: vital.key,
        d: `M ${x0} ${y0} H ${knee} L ${anchor.x} ${anchor.y}`,
        x: anchor.x,
        y: anchor.y,
      })
    }
    return out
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
      const mod = await import('../../lib/health/body-scene')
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
      made.setGhost(ghostShape)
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
    const next = ghostShape
    if (scene) scene.setGhost(next)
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
    // A lens switch changes the hairlines; let the DOM update first.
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

  interface VitalRow {
    label: string
    value: string
    usual?: string
  }

  /** The recovery lens's readings, by the organ they are drawn to. */
  const vitals = $derived.by(() => {
    if (lens !== 'recovery') return []
    const parts = new Map((readiness?.parts ?? []).map((part) => [part.key, part] as const))
    const heart: VitalRow[] = []
    const lungs: VitalRow[] = []
    const rhr = parts.get('resting_hr')
    if (rhr) {
      heart.push({
        label: 'Resting HR',
        value: health.display('resting_heart_rate', rhr.value),
        usual: health.display('resting_heart_rate', rhr.baseline),
      })
    }
    const hrv = parts.get('hrv')
    if (hrv) {
      heart.push({
        label: 'HRV',
        value: health.display('heart_rate_variability', hrv.value),
        usual: health.display('heart_rate_variability', hrv.baseline),
      })
    }
    const breathing = parts.get('respiratory_rate')
    if (breathing) {
      lungs.push({
        label: 'Breathing',
        value: health.display('respiratory_rate', breathing.value),
        usual: health.display('respiratory_rate', breathing.baseline),
      })
    } else if (recoveryLatest.respiratory_rate) {
      lungs.push({
        label: 'Breathing',
        value: health.display('respiratory_rate', recoveryLatest.respiratory_rate.value),
      })
    }
    if (recoveryLatest.oxygen_saturation) {
      lungs.push({
        label: 'Blood oxygen',
        value: health.display('oxygen_saturation', recoveryLatest.oxygen_saturation.value),
      })
    }
    // Lungs first: they sit higher in the chest, so the two hairlines do not
    // cross.
    return [
      { key: 'lungs', title: 'Lungs', rows: lungs },
      { key: 'heart', title: 'Heart', rows: heart },
    ].filter((item) => item.rows.length > 0)
  })

  $effect(() => {
    // New readings, and the picked region's card opening or closing above
    // them, move the cards; draw the hairlines once they have moved.
    void vitals
    void picked
    scheduleAnchors()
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
    <div class="head-actions">
      <Segmented
        class="lenses"
        optionClass="lens"
        label="What the body shows"
        value={lens}
        options={LENSES}
        onchange={(l: Lens) => {
          lens = l
          picked = null
        }}
      />
      <button
        type="button"
        class="btn btn-sm checkin-btn"
        onclick={() => (health.checkinOpen = true)}
      >
        Add photos
      </button>
    </div>
  </div>

  <!-- One dark console: the body in the middle, what the lens is showing in
       panels either side of it; on a narrow card the panels stack under it. -->
  <div class="console" bind:this={consoleEl}>
    <!-- The scene zooms by its own two fingers: `pinch` only keeps the page
         from scrolling under them. -->
    <div
      class="stage"
      bind:this={stage}
      use:pinch={{ start: () => {}, move: () => {}, end: () => {} }}
    >
      {#if !failed}
        <canvas
          bind:this={canvas}
          class="body-canvas"
          aria-label="3D body"
          data-sideways
          onpointermove={() => {
            if (lens === 'recovery') scheduleAnchors()
          }}
          onpointerup={() => {
            if (lens === 'recovery') scheduleAnchors()
          }}
        ></canvas>
        {#if leaders.length > 0}
          <svg class="leaders" aria-hidden="true">
            {#each leaders as line (line.key)}
              <path d={line.d} />
              <circle cx={line.x} cy={line.y} r="4" />
            {/each}
          </svg>
        {/if}
      {:else}
        <p class="fallback">The 3D view isn’t available here. Every body part is listed below.</p>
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
            onclick={() => zoom(1 / 1.25)}>−</button
          >
          <button type="button" class="view-btn" aria-label="Zoom in" onclick={() => zoom(1.25)}
            >+</button
          >
        </div>
      </div>
    {/if}

    <div class="hud">
      <div class="column" onscroll={scheduleAnchors}>
        {#if lens === 'growth'}
          {#if health.bodyCheckins.length === 0}
            <section class="panel growth-empty" aria-labelledby="body-growth-empty">
              <h3 class="panel-title" id="body-growth-empty">Growth</h3>
              <p class="growth-empty-text">
                Take a front photo every few weeks to see how your body changes.
              </p>
              <button
                type="button"
                class="btn btn-outline btn-sm growth-action"
                onclick={() => (health.checkinOpen = true)}
              >
                Add photos
              </button>
            </section>
          {:else}
            <section class="panel" aria-labelledby="body-since">
              <h3 class="panel-title" id="body-since">
                {growth.then ? `Since ${checkinDateLabel(growth.then)}` : 'Growth'}
              </h3>
              {#if health.bodyCheckins.length > 1}
                <div class="mode-switch growth-switch" role="group" aria-label="Growth period">
                  {#each GROWTH_PERIODS as item (item.value)}
                    <button
                      type="button"
                      class:on={growthPeriod === item.value}
                      aria-pressed={growthPeriod === item.value}
                      onclick={() => (growthPeriod = item.value)}
                    >
                      {item.label}
                    </button>
                  {/each}
                </div>
              {/if}
              {#if health.bodyCheckins.length === 1}
                <p class="panel-note">Add photos again in a few weeks to see what changed.</p>
              {:else if !growth.then}
                <p class="panel-note">
                  There’s nothing earlier to compare with. Pick a later check-in.
                </p>
              {:else}
                <div class="vital-rows">
                  {#if growthFacts.fatDelta !== null}
                    <div class="vital-row">
                      <span class="vital-label">
                        Body fat
                        <small>{growthFacts.fatFrom}</small>
                      </span>
                      <span class="vital-value">{growthFacts.fatText}</span>
                    </div>
                  {/if}
                  {#if growthFacts.weightDelta !== null}
                    <div class="vital-row">
                      <span class="vital-label">
                        Weight
                        <small>{growthFacts.weightFrom}</small>
                      </span>
                      <span class="vital-value">{growthFacts.weightText}</span>
                    </div>
                  {/if}
                  <div class="vital-row">
                    <span class="vital-label">Check-ins</span>
                    <span class="vital-value">{growth.count}</span>
                  </div>
                </div>
              {/if}
              {#if growth.now?.summary}
                <blockquote class="growth-quote">“{growth.now.summary}”</blockquote>
              {/if}
              {#if anyPhotos}
                <div class="growth-actions">
                  <button
                    type="button"
                    class="btn btn-sm btn-outline"
                    onclick={() => (compareOpen = true)}
                  >
                    Compare photos
                  </button>
                </div>
              {/if}
            </section>

            <section class="panel" aria-labelledby="body-history">
              <h3 class="panel-title" id="body-history">History</h3>
              <ul class="growth-history">
                {#each historyRows as item (item.id)}
                  {@const thumb = thumbPhoto(item)}
                  <li class:on={growth.now?.id === item.id}>
                    <button
                      type="button"
                      class="history-pick"
                      aria-pressed={growth.now?.id === item.id}
                      onclick={() => (growthNowId = item.id)}
                    >
                      {#if thumb}
                        <img
                          class="history-thumb"
                          src={fileUrl(thumb.file)}
                          alt=""
                          loading="lazy"
                        />
                      {:else}
                        <span class="history-thumb placeholder" aria-hidden="true">
                          <Icon name="image" size={12} />
                        </span>
                      {/if}
                      <span class="history-words">
                        <span class="history-date">{checkinDateLabel(item)}</span>
                        <small>{item.source === 'photos' ? 'Photos' : 'By hand'}</small>
                      </span>
                    </button>
                    <IconButton
                      icon="trash"
                      size="small"
                      class="history-delete"
                      label={`Delete check-in from ${checkinDateLabel(item)}`}
                      onclick={() => health.deleteCheckin(item)}
                    />
                  </li>
                {/each}
              </ul>
            </section>
          {/if}
        {:else if lens === 'muscles'}
          <section class="panel" aria-labelledby="body-week">
            <h3 class="panel-title" id="body-week">This week</h3>
            <div class="figures">
              <div class="figure">
                <span class="figure-value">{totalSets}</span>
                <span class="figure-label">{totalSets === 1 ? 'set' : 'sets'}</span>
                <span class="figure-note">
                  {sessionCount > 0
                    ? `in ${plural(sessionCount, 'workout', 'workouts')}`
                    : 'No workouts yet'}
                </span>
              </div>
              <div class="figure">
                <span class="figure-value"
                  >{musclesWorked}<span class="figure-of">/{MUSCLES.length}</span></span
                >
                <span class="figure-label">muscles worked</span>
                <span
                  class="meter"
                  role="img"
                  aria-label={`${musclesWorked} of ${MUSCLES.length} muscles worked`}
                >
                  <span
                    style="width: {percent(
                      musclesWorked,
                      MUSCLES.length,
                    )}%; background: var(--hud-accent)"
                  ></span>
                </span>
              </div>
            </div>
          </section>

          <section class="panel" aria-labelledby="body-key">
            <div class="panel-head">
              <div class="panel-named">
                <h3 class="panel-title" id="body-key">
                  {bySets ? 'Sets this week' : 'Muscles'}
                </h3>
                {#if !bySets}
                  <InfoTip
                    label="Muscle recovery"
                    text="A rough guess from the sets you logged and how hard they were. Big muscles take longer to recover."
                  />
                {/if}
              </div>
              <div class="mode-switch" role="group" aria-label="Color the body by">
                <button
                  type="button"
                  class:on={!bySets}
                  aria-pressed={!bySets}
                  onclick={() => (bySets = false)}>Recovery</button
                >
                <button
                  type="button"
                  class:on={bySets}
                  aria-pressed={bySets}
                  onclick={() => (bySets = true)}>Sets</button
                >
              </div>
            </div>
            <div
              class="segments"
              role="img"
              aria-label={muscleGroups
                .map((group) => `${group.label} ${group.muscles.length}`)
                .join(', ')}
            >
              {#each muscleGroups as group (group.key)}
                {#if group.muscles.length > 0}
                  <span
                    style="flex: {group.muscles.length}; background: {group.color ??
                      'var(--hud-none)'}"
                  ></span>
                {/if}
              {/each}
            </div>
            <ul class="legend">
              {#each muscleGroups as group (group.key)}
                <li class:none={group.muscles.length === 0}>
                  <span
                    class="dot"
                    class:hollow={!group.color}
                    style={group.color ? `background: ${group.color}` : undefined}
                  ></span>
                  <span class="legend-label">{group.label}</span>
                  <span class="legend-count">{group.muscles.length}</span>
                </li>
              {/each}
            </ul>
          </section>
        {:else if lens === 'recovery'}
          <section class="panel" aria-labelledby="body-readiness">
            <div class="panel-head">
              <h3 class="panel-title" id="body-readiness">Readiness</h3>
              <InfoTip
                label="Readiness"
                text="Out of 100: how recovered you look today. It compares heart rate variability, resting heart rate, sleep, wrist temperature and breathing with your last 30 days."
              />
            </div>
            <div class="readiness">
              <div class="ring">
                <svg viewBox="0 0 96 96" aria-hidden="true">
                  <circle class="ring-track" cx="48" cy="48" r="40" />
                  {#if readiness?.score != null}
                    <circle
                      class="ring-fill"
                      cx="48"
                      cy="48"
                      r="40"
                      stroke={tone(readiness.score)}
                      stroke-dasharray="{(RING * readiness.score) / 100} {RING}"
                      transform="rotate(-90 48 48)"
                    />
                  {/if}
                </svg>
                <span class="ring-value">{readiness?.score ?? '—'}</span>
              </div>
              <div class="readiness-words">
                <b>{readinessWord || 'No score yet'}</b>
                <span
                  >{readiness?.score != null
                    ? 'out of 100 today'
                    : 'Needs a week of heart and sleep data'}</span
                >
              </div>
            </div>
            {#if (readiness?.parts ?? []).length > 0}
              <ul class="parts" aria-label="What readiness is made of">
                {#each readiness?.parts ?? [] as part (part.key)}
                  <li
                    title={`${part.label}: ${formatNumber(part.value, 1)}, usually ${formatNumber(part.baseline, 1)}`}
                  >
                    <span class="part-label">{part.label}</span>
                    <span class="part-gap">{against(part.value, part.baseline, part.unit)}</span>
                    <span class="meter">
                      <span style="width: {part.score}%; background: {tone(part.score)}"></span>
                    </span>
                  </li>
                {/each}
              </ul>
            {/if}
          </section>
        {:else if lens === 'composition'}
          <section class="panel" aria-labelledby="body-composition">
            <h3 class="panel-title" id="body-composition">Body fat</h3>
            {#if compRows.length > 0}
              <ul class="comp-rows">
                {#each compRows as row (row.key)}
                  <li class="comp-row">
                    <div class="comp-line">
                      <span class="comp-label">{row.label}</span>
                      {#if row.word}
                        <span class="comp-word" style="color: {row.color}">{row.word}</span>
                      {/if}
                    </div>
                    <div class="comp-line">
                      <span class="comp-value">{row.value}</span>
                      {#if row.trend}
                        <span
                          class="comp-trend"
                          class:good={row.trend.good === true}
                          class:bad={row.trend.good === false}>{row.trend.text}</span
                        >
                      {/if}
                    </div>
                    {#if row.meter}
                      <span
                        class="band-meter"
                        role="img"
                        aria-label={`${row.label} ${row.value}${row.word ? `, ${row.word}` : ''}`}
                      >
                        <span
                          class="band-healthy"
                          style="left: {row.meter.healthyLeft}%; width: {row.meter.healthyWidth}%"
                        ></span>
                        {#if row.meter.raisedLeft !== null}
                          <span
                            class="band-raised"
                            style="left: {row.meter.raisedLeft}%; width: {row.meter.raisedWidth}%"
                          ></span>
                        {/if}
                        <span
                          class="band-marker"
                          style="left: {row.meter.markerLeft}%; background: {row.color}"
                        ></span>
                      </span>
                    {/if}
                    <small class="comp-source">{row.source}</small>
                  </li>
                {/each}
              </ul>
              {#if rangesBasis}
                <p class="panel-note">{rangesBasis}.</p>
              {/if}
            {:else if composition}
              <p class="panel-note">
                No body figures yet. A scan report or a check-in fills this in.
              </p>
            {:else if compositionFailed}
              <p class="panel-note">
                Can’t show your body figures. Close Health and open it again.
              </p>
            {:else}
              <p class="panel-note">Reading your body figures…</p>
            {/if}
            {#if compositionGaps}
              <p class="panel-note">{compositionGaps}</p>
            {/if}
          </section>
        {:else}
          <section class="panel" aria-labelledby="body-pain">
            <h3 class="panel-title" id="body-pain">Last 30 days</h3>
            <div class="figures">
              <div class="figure">
                <span class="figure-value">{recentPain.length}</span>
                <span class="figure-label">{recentPain.length === 1 ? 'ache' : 'aches'} logged</span
                >
              </div>
              <div class="figure">
                <span class="figure-value"
                  >{painAverage != null ? formatNumber(painAverage, 1) : '—'}<span class="figure-of"
                    >/10</span
                  ></span
                >
                <span class="figure-label">average</span>
              </div>
            </div>
            {#if recentPain.length > 0}
              <ul class="rows">
                {#each recentPain.slice(0, 5) as entry (entry.id)}
                  {#if entry.kind.type === 'pain'}
                    {@const region = entry.kind.region}
                    <li>
                      <button
                        type="button"
                        class="row pain-row"
                        class:on={picked?.region === region}
                        onclick={() => pickRegion(region)}
                      >
                        <span class="row-name">
                          {bodyRegionName(region)}
                          <small>{relativeTime(entry.at)}</small>
                        </span>
                        <span class="meter">
                          <span
                            style="width: {entry.kind.intensity * 10}%; background: var(--danger)"
                          ></span>
                        </span>
                        <span class="row-value">{entry.kind.intensity}</span>
                      </button>
                    </li>
                  {/if}
                {/each}
              </ul>
            {:else}
              <p class="panel-note">No aches logged. Pick a body part to log one.</p>
            {/if}
          </section>
        {/if}
      </div>

      <div class="column" onscroll={scheduleAnchors}>
        <div class="details-slot" aria-live="polite">
          {#if picked}
            <section class="panel details" aria-labelledby="body-picked">
              <div class="panel-head">
                <h3 class="details-title" id="body-picked">
                  {bodyRegionName(picked.region)}
                  <span class="chip">{sideName(picked.side)}</span>
                </h3>
                <IconButton
                  icon="close"
                  size="small"
                  label="Close"
                  onclick={() => (picked = null)}
                />
              </div>
              {#if lens === 'muscles'}
                {#if pickedMuscle}
                  {@const state = stateForMuscle(pickedMuscle)}
                  {@const stateColour = MUSCLE_TINT_TABLE[state]?.color}
                  <p class="detail-state">
                    <span
                      class="dot"
                      class:hollow={!stateColour}
                      style={stateColour ? `background: ${stateColour}` : undefined}
                    ></span>
                    {STATE_WORDS[state]}
                    {#if lastTrained.get(pickedMuscle)}
                      <span class="muted">· {relativeTime(lastTrained.get(pickedMuscle)!)}</span>
                    {/if}
                  </p>
                  <p class="detail-figure">
                    <b>{formatNumber(weekSets.get(pickedMuscle)?.sets ?? 0, 1)}</b>
                    {(weekSets.get(pickedMuscle)?.sets ?? 0) === 1 ? 'set' : 'sets'} this week
                    <span class="muted">· {targetWord(weekSets.get(pickedMuscle)?.sets ?? 0)}</span>
                  </p>
                  {#if (topExercises[pickedMuscle] ?? []).length > 0}
                    <ul class="exercises">
                      {#each topExercises[pickedMuscle] ?? [] as item (item.name)}
                        <li>
                          <span>{item.name}</span>
                          <span class="muted">{formatNumber(item.sets, 1)}</span>
                        </li>
                      {/each}
                    </ul>
                  {:else}
                    <p class="panel-note">No exercises logged for it this week.</p>
                  {/if}
                  <button class="btn btn-outline btn-sm" onclick={() => void health.startSession()}>
                    Log a workout
                  </button>
                {:else}
                  <p class="panel-note">No muscles to train here.</p>
                {/if}
              {:else if lens === 'recovery'}
                <p class="panel-note">Readiness is one score for your whole body.</p>
              {:else if lens === 'growth'}
                <p class="panel-note">
                  Growth compares your check-ins. The numbers are under “By group”.
                </p>
              {:else if lens === 'composition'}
                {#if picked.region === 'abdominals' && waistRow}
                  <p class="detail-figure">
                    <b>{waistRow.value}</b> waist-to-height
                    {#if waistRow.word}<span class="muted">· {waistRow.word}</span>{/if}
                  </p>
                  <p class="panel-note">
                    The belly is colored by your waist compared with your height, a simple sign of
                    fat around the organs.
                  </p>
                {:else}
                  <p class="panel-note">
                    These figures are for your whole body. Only the belly is colored, by
                    waist-to-height.
                  </p>
                {/if}
              {:else}
                {#if pickedEntries.length > 0}
                  <ul class="history">
                    {#each pickedEntries as entry (entry.id)}
                      <li>
                        {#if entry.kind.type === 'pain'}
                          <span>Pain {entry.kind.intensity}/10 · {sideName(entry.kind.side)}</span>
                        {:else if entry.kind.type === 'injury'}
                          <span>
                            {entry.kind.name} · {entry.kind.healed ? 'healed' : 'active'}
                            {#if entry.kind.avoidLoading}· don’t train{/if}
                          </span>
                        {/if}
                        <span class="muted">{relativeTime(entry.at)}</span>
                      </li>
                    {/each}
                  </ul>
                {:else}
                  <p class="panel-note">Nothing logged here.</p>
                {/if}
                <form
                  class="log-pain"
                  onsubmit={(e) => {
                    e.preventDefault()
                    void logPainHere()
                  }}
                >
                  <label class="intensity">
                    <span>Pain now <b>{painIntensity}/10</b></span>
                    <input type="range" min="0" max="10" step="1" bind:value={painIntensity} />
                  </label>
                  <div class="log-row">
                    <button class="btn btn-outline btn-sm" disabled={savingPain}>
                      {savingPain ? 'Saving…' : 'Log pain'}
                    </button>
                    {#if painSaved}
                      <span class="saved" role="status">Logged.</span>
                    {/if}
                  </div>
                </form>
              {/if}
            </section>
          {/if}
        </div>

        {#if lens === 'growth'}
          {#if health.bodyCheckins.length > 0}
            <section class="panel" aria-labelledby="body-groups">
              <h3 class="panel-title" id="body-groups">By group</h3>
              {#if growth.then && growth.now}
                <ul class="growth-groups">
                  {#each growthGroups as group (group.value)}
                    {@const change = group.change}
                    <li class="growth-group-row">
                      <span class="row-name">{group.label}</span>
                      <span
                        class="growth-bar"
                        role="img"
                        aria-label={`${group.label}: ${change.word}`}
                      >
                        <span class="growth-mid" aria-hidden="true"></span>
                        {#if change.delta !== null && change.intensity > 0}
                          <span
                            class="growth-fill {change.delta > 0 ? 'right' : 'left'} {change.good
                              ? 'good'
                              : 'bad'}"
                            style="width: {change.intensity * 50}%"
                          ></span>
                        {/if}
                      </span>
                      <span class="growth-word"
                        >{change.word === 'unknown' ? '—' : change.word}</span
                      >
                    </li>
                  {/each}
                </ul>
                {#if girthChanges.length > 0}
                  <div class="growth-girths">
                    <h4 class="panel-subtitle">Girths</h4>
                    <ul class="girth-list">
                      {#each girthChanges as row (row.metric)}
                        <li>
                          <span>{row.label}</span>
                          <span class="girth-value">{row.text}</span>
                        </li>
                      {/each}
                    </ul>
                  </div>
                {/if}
              {:else}
                <p class="panel-note">No earlier check-in to compare with this one.</p>
              {/if}
            </section>
          {/if}
        {:else if lens === 'muscles'}
          <section class="panel" aria-labelledby="body-sets">
            <div class="panel-head">
              <h3 class="panel-title" id="body-sets">Weekly sets</h3>
              <span class="target-key">
                <span class="band-swatch"></span>
                Target {range.weeklySetsLow}–{range.weeklySetsHigh}
              </span>
            </div>
            {#if rankedSets.length > 0}
              <ul class="rows">
                {#each rankedSets as row (row.muscle)}
                  {@const key = muscleKey.get(row.muscle)}
                  <li>
                    <button
                      type="button"
                      class="row"
                      class:on={picked?.region === regionForMuscle(row.muscle)}
                      title={`${muscleName(row.muscle)}: ${formatNumber(row.sets, 1)} sets this week · ${key?.label ?? ''}`}
                      onclick={() => pickRegion(regionForMuscle(row.muscle))}
                    >
                      <span
                        class="dot"
                        class:hollow={!key?.color}
                        style={key?.color ? `background: ${key.color}` : undefined}
                      ></span>
                      <span class="row-name">{muscleName(row.muscle)}</span>
                      <span class="meter sets">
                        <span
                          class="band"
                          style="left: {percent(range.weeklySetsLow, setsScale)}%; width: {percent(
                            range.weeklySetsHigh - range.weeklySetsLow,
                            setsScale,
                          )}%"
                        ></span>
                        <span style="width: {percent(row.sets, setsScale)}%"></span>
                      </span>
                      <span class="row-value">{formatNumber(row.sets, 1)}</span>
                    </button>
                  </li>
                {/each}
              </ul>
            {:else}
              <p class="panel-note">No sets logged this week.</p>
            {/if}
            {#if unworked.length > 0 && rankedSets.length > 0}
              <p class="panel-note">
                Not this week: {unworked.map((muscle) => muscleName(muscle)).join(', ')}
              </p>
            {/if}
          </section>
        {:else if lens === 'recovery'}
          {#each vitals as vital (vital.key)}
            <section
              class="panel vital"
              aria-labelledby={`body-${vital.key}`}
              bind:this={vitalEls[vital.key]}
            >
              <h3 class="panel-title" id={`body-${vital.key}`}>{vital.title}</h3>
              <div class="vital-rows">
                {#each vital.rows as row (row.label)}
                  <div class="vital-row">
                    <span class="vital-label">
                      {row.label}
                      {#if row.usual}<small>usual {row.usual}</small>{/if}
                    </span>
                    <span class="vital-value"><Figure text={row.value} /></span>
                  </div>
                {/each}
              </div>
            </section>
          {/each}
        {:else if lens === 'composition'}
          <section class="panel" aria-labelledby="body-scan">
            <div class="panel-head">
              <h3 class="panel-title" id="body-scan">Last scan</h3>
              <span class="muted scan-date">{lastScanLabel || 'No scan yet'}</span>
            </div>
            {#if scanRows.length > 0}
              <div class="vital-rows">
                {#each scanRows as row (row.key)}
                  <div class="vital-row">
                    <span class="vital-label">
                      {row.label}
                      {#if row.source}<small>{row.source}</small>{/if}
                      {#if row.trend}
                        <small
                          class="comp-trend"
                          class:good={row.trend.good === true}
                          class:bad={row.trend.good === false}>{row.trend.text}</small
                        >
                      {/if}
                    </span>
                    <span class="vital-value"><Figure text={row.value} /></span>
                  </div>
                {/each}
              </div>
            {:else}
              <p class="panel-note">
                Add a DEXA or other body scan report to see lean mass, visceral fat and bone
                density.
              </p>
            {/if}
            <input
              bind:this={scanPicker}
              type="file"
              multiple
              accept="application/pdf,image/*"
              hidden
              onchange={onScanPicked}
            />
            <button
              type="button"
              class="btn btn-outline btn-sm scan-action"
              disabled={scanBusy}
              onclick={() => scanPicker?.click()}
            >
              <Icon name="upload" size={13} />
              {scanBusy ? 'Reading the report…' : 'Add a scan report'}
            </button>
            <p class="panel-note">Jatayu reads the report with your AI provider.</p>
            {#if scanProblem}
              <p class="scan-problem" role="alert">{scanProblem}</p>
            {/if}
          </section>

          {#if energy}
            <section class="panel" aria-labelledby="body-energy">
              <h3 class="panel-title" id="body-energy">Energy</h3>
              {#if energy.resting || energy.active}
                <div class="vital-rows">
                  {#if energy.resting}
                    <div class="vital-row">
                      <span class="vital-label">
                        Burned at rest
                        <small>{energy.restingSource}</small>
                      </span>
                      <span class="vital-value"><Figure text={energy.resting} /></span>
                    </div>
                  {/if}
                  {#if energy.active}
                    <div class="vital-row">
                      <span class="vital-label">
                        Burned moving
                        <small>14-day average</small>
                      </span>
                      <span class="vital-value"><Figure text={energy.active} /></span>
                    </div>
                  {/if}
                </div>
              {/if}
              {#if energy.kcal || energy.protein}
                <div class="suggest">
                  <div class="suggest-head">
                    <span class="suggest-title">
                      Suggested daily targets
                      <small>To keep your weight steady</small>
                    </span>
                    {#if energy.patch?.changes}
                      <button type="button" class="btn btn-outline btn-sm" onclick={useSuggested}>
                        Use these
                      </button>
                    {/if}
                  </div>
                  {#if energy.kcal}
                    <div class="suggest-row">
                      <span class="suggest-label">Calories</span>
                      <span class="suggest-value">
                        {energy.kcal}
                        <small>{energy.nowKcal}</small>
                      </span>
                    </div>
                  {/if}
                  {#if energy.protein}
                    <div class="suggest-row">
                      <span class="suggest-label">Protein</span>
                      <span class="suggest-value">
                        {energy.protein}
                        <small>{energy.nowProtein}</small>
                      </span>
                    </div>
                  {/if}
                </div>
              {/if}
            </section>
          {/if}
        {:else}
          <section class="panel" aria-labelledby="body-injuries">
            <h3 class="panel-title" id="body-injuries">Active injuries</h3>
            {#if activeInjuries.length > 0}
              <ul class="rows">
                {#each activeInjuries as entry (entry.id)}
                  {#if entry.kind.type === 'injury'}
                    {@const region = entry.kind.region}
                    <li>
                      <button
                        type="button"
                        class="row injury-row"
                        class:on={picked?.region === region}
                        onclick={() => pickRegion(region)}
                      >
                        <span class="dot" style="background: var(--danger)"></span>
                        <span class="row-name">
                          {entry.kind.name}
                          <small>
                            {bodyRegionName(region)} · since {relativeTime(entry.at)}
                          </small>
                        </span>
                        {#if entry.kind.avoidLoading}<span class="chip warn">Don’t train</span>{/if}
                      </button>
                    </li>
                  {/if}
                {/each}
              </ul>
            {:else}
              <p class="panel-note">None. An injury logged in Mind shows here and on the body.</p>
            {/if}
          </section>
        {/if}
      </div>
    </div>
  </div>

  <details class="regions" bind:open={listOpen}>
    <summary>All body parts</summary>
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

{#if compareOpen}
  <!-- Out of the card, which is painted dark: the dialog is the theme's. -->
  <div class="portal" use:portal>
    <HealthCompareDialog
      checkins={health.bodyCheckins}
      thenId={growth.then?.id ?? null}
      nowId={growth.now?.id ?? null}
      onclose={() => (compareOpen = false)}
    />
  </div>
{/if}

<style>
  .portal {
    display: contents;
  }
  .body-card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
    container: body-card / inline-size;
  }
  .card-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2) var(--sp-3);
  }
  .head-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
  }
  .head-actions :global(.lenses) {
    flex-wrap: wrap;
  }
  .head-actions :global(.lens) {
    white-space: nowrap;
  }
  /* An act of its own, so it stands apart from the choice of lens. */
  .checkin-btn {
    flex: none;
    margin-left: var(--sp-2);
    white-space: nowrap;
  }
  /* A narrow card: the lenses have a line to themselves. */
  @container body-card (max-width: 620px) {
    .head-actions {
      display: contents;
    }
    .head-actions :global(.lenses) {
      order: 1;
      flex: 1 0 100%;
      flex-wrap: nowrap;
    }
    .head-actions :global(.lens) {
      flex: 1 1 auto;
      padding-inline: var(--sp-2);
    }
  }
  /* A phone: the lenses are one row that scrolls, with Check in beside the
     card's name, so the body is not pushed down the screen. */
  :global([data-phone]) .head-actions {
    display: contents;
  }
  :global([data-phone]) .head-actions :global(.lenses) {
    order: 1;
    flex-wrap: nowrap;
    width: 100%;
    overflow-x: auto;
    scrollbar-width: none;
  }
  :global([data-phone]) .head-actions :global(.lens) {
    flex: 1 0 auto;
    min-height: 40px;
    padding: 0 5px;
  }

  /* ── the console ─────────────────────────────────────────────────────
     Deep navy in either theme, the light gathered behind the figure. It is
     always dark, so it carries its own text and status colours: the dark
     theme's, which the body's tints read from here too. In a card that is
     painted that same dark, it gives up its own (below). */
  .console {
    --fg: #eaf2ff;
    --fg-muted: rgb(214 226 245 / 0.8);
    --fg-subtle: rgb(196 213 238 / 0.68);
    --fg-faint: rgb(170 192 225 / 0.55);
    --border: rgb(191 224 255 / 0.14);
    --bg-sunken: rgb(255 255 255 / 0.07);
    --bg-hover: rgb(255 255 255 / 0.09);
    --bg-active: rgb(255 255 255 / 0.13);
    --danger: #f87171;
    --warning: #fbbf24;
    --success: #4ade80;
    --hud-accent: #8ec5ff;
    --hud-none: rgb(255 255 255 / 0.16);
    --hud-track: rgb(142 197 255 / 0.14);
    --panel: rgb(17 29 50 / 0.72);
    position: relative;
    display: flex;
    flex-direction: column;
    border-radius: var(--radius-lg);
    background: radial-gradient(60% 75% at 50% 34%, #1e3352 0%, #0d1726 62%, #070c15 100%);
    color: var(--fg);
    overflow: hidden;
  }
  .stage {
    position: relative;
    width: 100%;
    height: min(60vh, 480px);
    min-height: 320px;
  }
  .body-canvas {
    display: block;
    width: 100%;
    height: 100%;
    touch-action: none;
    cursor: grab;
  }
  /* Up and down scroll the page; sideways turns the figure. */
  :global([data-phone]) .body-canvas {
    touch-action: pan-y;
  }
  .body-canvas:active {
    cursor: grabbing;
  }
  .fallback {
    margin: 0;
    padding: var(--sp-5);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .leaders {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    overflow: visible;
  }
  .leaders path {
    fill: none;
    stroke: rgb(191 224 255 / 0.5);
    stroke-width: 1;
  }
  .leaders circle {
    fill: var(--hud-accent);
    stroke: #0d1726;
    stroke-width: 2;
  }
  /* Under the canvas, never over the figure: a tap on the feet is a tap on
     the feet. */
  .views {
    display: flex;
    justify-content: center;
    gap: 6px;
    padding: 2px 12px 12px;
    white-space: nowrap;
  }
  .view-group {
    display: flex;
    gap: 2px;
    padding: 3px;
    border-radius: var(--radius-pill);
    background: rgb(8 15 28 / 0.6);
  }
  .view-btn {
    padding: 3px 9px;
    border-radius: var(--radius-pill);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 500;
  }
  .view-btn:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }

  /* Narrow: the panels under the body, a picked region's card first so a
     tap on the body answers right under it; two columns when there is
     room. */
  .hud {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 0 12px 12px;
  }
  .column {
    display: contents;
  }
  .details-slot {
    order: -1;
  }
  @container body-card (min-width: 520px) {
    .hud {
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .column {
      display: flex;
      flex-direction: column;
      gap: 10px;
      min-width: 0;
    }
    .details-slot {
      order: 0;
    }
  }
  /* Wide: the body fills the console and the panels float either side of
     it, the middle left clear for the figure. */
  @container body-card (min-width: 800px) {
    .console {
      height: 560px;
    }
    .stage {
      position: absolute;
      inset: 0 0 46px;
      height: auto;
    }
    .views {
      position: absolute;
      left: 50%;
      bottom: 12px;
      transform: translateX(-50%);
      padding: 0;
    }
    /* Between the panels, where the body would be. */
    .fallback {
      position: absolute;
      top: 50%;
      left: 50%;
      width: calc(100% - 560px);
      transform: translate(-50%, -50%);
      text-align: center;
    }
    .hud {
      position: absolute;
      inset: 0;
      grid-template-columns: minmax(210px, 250px) minmax(0, 1fr) minmax(210px, 250px);
      padding: 14px;
      pointer-events: none;
    }
    .column {
      overflow-y: auto;
      scrollbar-width: none;
      padding-bottom: 28px;
      mask-image: linear-gradient(to bottom, #000 calc(100% - 28px), transparent);
    }
    .column:last-child {
      grid-column: 3;
    }
    .panel {
      pointer-events: auto;
    }
  }

  /* A painted card is the console already: no second dark box inside it, and
     the figure and panels have the card's whole width, the panels standing
     in line with its name. */
  :global([data-scene='console']) .console {
    margin-inline: calc(-1 * var(--card-x, 0px));
    border-radius: 0;
    background: none;
  }
  :global([data-scene='console']) .hud {
    padding-inline: var(--card-x, 12px);
  }
  /* The list's summary is the last line of the card: less room under it. */
  :global([data-scene='console']) .regions {
    margin-bottom: calc(var(--sp-3) - var(--card-b, var(--sp-3)));
  }
  /* The lens on show is lit, not cut darker out of the dark. */
  :global([data-scene='console']) .head-actions :global(.seg-opt.on) {
    background: var(--bg-active);
  }

  /* ── panels ───────────────────────────────────────────────────────── */
  .panel {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 14px;
    border-radius: var(--radius-lg);
    background: var(--panel);
    border: 1px solid var(--border);
  }
  .panel-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .panel-named {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .panel-title {
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .panel-note {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    line-height: 1.45;
  }
  .muted {
    color: var(--fg-subtle);
  }

  .figures {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }
  .figure {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .figure-value {
    font-size: var(--text-2xl);
    font-weight: 600;
    line-height: 1.05;
    letter-spacing: -0.01em;
    font-variant-numeric: tabular-nums;
  }
  .figure-of {
    margin-left: 1px;
    color: var(--fg-subtle);
    font-size: var(--text-base);
    font-weight: 600;
  }
  .figure-label {
    color: var(--fg-muted);
    font-size: var(--text-xs);
  }
  .figure-note {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .figure .meter {
    margin-top: 4px;
  }

  /* A thin meter: the track a light step of the fill's own blue. */
  .meter {
    position: relative;
    display: block;
    height: 5px;
    border-radius: 3px;
    background: var(--hud-track);
    overflow: hidden;
  }
  .meter > span:last-child {
    position: absolute;
    inset: 0 auto 0 0;
    border-radius: 0 3px 3px 0;
    background: var(--hud-accent);
  }
  .meter.sets {
    overflow: visible;
  }
  .meter .band {
    position: absolute;
    top: -3px;
    bottom: -3px;
    border-inline: 1px solid rgb(255 255 255 / 0.35);
    background: rgb(255 255 255 / 0.07);
  }

  .mode-switch {
    display: flex;
    gap: 2px;
    padding: 2px;
    border-radius: var(--radius-pill);
    background: var(--bg-sunken);
  }
  .mode-switch button {
    padding: 2px 9px;
    border-radius: var(--radius-pill);
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .mode-switch button.on {
    background: rgb(255 255 255 / 0.14);
    color: var(--fg);
  }

  /* One whole split into the key's parts, a surface gap between them. */
  .segments {
    display: flex;
    gap: 2px;
    height: 8px;
  }
  .segments span {
    border-radius: 4px;
  }
  .legend {
    display: grid;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .legend li {
    display: grid;
    grid-template-columns: 10px minmax(0, 1fr) auto;
    align-items: center;
    gap: 8px;
    font-size: var(--text-sm);
  }
  .legend li.none,
  .legend li.none .legend-count {
    color: var(--fg-subtle);
  }
  .legend-count {
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex: none;
  }
  .dot.hollow {
    box-shadow: inset 0 0 0 1.5px rgb(255 255 255 / 0.4);
  }

  /* Rows: a name, a bar and a figure, the bars aligned. */
  .rows {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 0 -6px;
    padding: 0;
    list-style: none;
  }
  .row {
    display: grid;
    grid-template-columns: 8px minmax(0, 1fr) minmax(0, 1fr) 2.2em;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 4px 6px;
    border-radius: 7px;
    color: var(--fg);
    text-align: left;
    font-size: var(--text-sm);
  }
  .row:hover,
  .row.on {
    background: var(--bg-hover);
  }
  .row.on {
    box-shadow: inset 0 0 0 1px var(--border);
  }
  .pain-row {
    grid-template-columns: minmax(0, 1fr) minmax(0, 0.8fr) 1.4em;
  }
  .injury-row {
    grid-template-columns: 8px minmax(0, 1fr) auto;
  }
  .row-name {
    display: flex;
    flex-direction: column;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 500;
  }
  .row-name small {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-weight: 400;
  }
  .row-value {
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
    text-align: right;
  }
  .target-key {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .band-swatch {
    width: 12px;
    height: 9px;
    border-inline: 1px solid rgb(255 255 255 / 0.35);
    background: rgb(255 255 255 / 0.1);
  }

  .readiness {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .ring {
    position: relative;
    width: 84px;
    height: 84px;
    flex: none;
  }
  .ring svg {
    width: 100%;
    height: 100%;
  }
  .ring-track,
  .ring-fill {
    fill: none;
    stroke-width: 7;
  }
  .ring-track {
    stroke: var(--hud-track);
  }
  .ring-fill {
    stroke-linecap: round;
  }
  .ring-value {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    font-size: var(--text-2xl);
    font-weight: 600;
  }
  .readiness-words {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .readiness-words b {
    color: var(--fg);
    font-size: var(--text-md);
    font-weight: 600;
  }
  .parts {
    display: flex;
    flex-direction: column;
    gap: 9px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .parts li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 4px 8px;
    font-size: var(--text-xs);
  }
  .part-label {
    color: var(--fg-muted);
  }
  .part-gap {
    color: var(--fg);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  .parts .meter {
    grid-column: 1 / -1;
  }

  .vital-rows {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .vital-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 10px;
  }
  .vital-label {
    display: flex;
    flex-direction: column;
    color: var(--fg-muted);
    font-size: var(--text-xs);
  }
  .vital-label small {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .vital-value {
    font-size: var(--text-lg);
    font-weight: 600;
    line-height: 1.2;
    text-align: right;
    --unit-size: 0.6em;
  }

  /* ── Composition ──────────────────────────────────────────────────── */
  .comp-rows {
    display: flex;
    flex-direction: column;
    gap: 14px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .comp-row {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .comp-line {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .comp-label {
    color: var(--fg-muted);
    font-size: var(--text-xs);
  }
  .comp-word {
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .comp-value {
    font-size: var(--text-xl);
    font-weight: 600;
    line-height: 1.1;
    letter-spacing: -0.01em;
    font-variant-numeric: tabular-nums;
  }
  .comp-trend {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .comp-trend.good {
    color: var(--success);
  }
  .comp-trend.bad {
    color: var(--warning);
  }
  .comp-source {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    line-height: 1.35;
  }
  /* A thin track with the healthy band drawn taller across it, the raised
     stretch after it in amber, and the value as a marker. Not clipped, so
     the band and marker stand proud of the track. */
  .band-meter {
    position: relative;
    display: block;
    height: 5px;
    margin: 5px 0 3px;
    border-radius: 3px;
    background: var(--hud-track);
  }
  .band-healthy {
    position: absolute;
    top: -2px;
    bottom: -2px;
    border-radius: 3px;
    background: color-mix(in oklab, var(--success) 38%, transparent);
    border-inline: 1px solid rgb(255 255 255 / 0.3);
  }
  .band-raised {
    position: absolute;
    top: 0;
    bottom: 0;
    background: color-mix(in oklab, var(--warning) 34%, transparent);
  }
  .band-marker {
    position: absolute;
    top: -3px;
    width: 3px;
    height: 11px;
    margin-left: -1.5px;
    border-radius: 2px;
    box-shadow: 0 0 0 1.5px #0d1726;
  }
  .scan-date {
    font-size: var(--text-xs);
  }
  .scan-action {
    align-self: flex-start;
  }
  .scan-problem {
    margin: 0;
    color: var(--danger);
    font-size: var(--text-xs);
  }
  .suggest {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 10px;
    border-top: 1px solid var(--border);
  }
  .suggest-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .suggest-title {
    display: flex;
    flex-direction: column;
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .suggest-title small {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-weight: 400;
  }
  .suggest-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: baseline;
    gap: 10px;
  }
  .suggest-label {
    color: var(--fg-muted);
    font-size: var(--text-xs);
  }
  .suggest-value {
    font-size: var(--text-md);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .suggest-value small {
    display: block;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-weight: 500;
  }

  /* ── Growth ───────────────────────────────────────────────────────── */
  .growth-switch {
    margin-bottom: 2px;
  }
  .growth-switch button {
    flex: 1;
    padding: 2px 4px;
    white-space: nowrap;
  }
  .growth-empty-text {
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: 1.45;
  }
  .growth-action {
    align-self: flex-start;
  }
  .growth-quote {
    margin: 0;
    padding-left: 10px;
    border-left: 2px solid var(--border);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    line-height: 1.5;
  }
  .growth-actions {
    display: flex;
  }
  .growth-groups {
    display: flex;
    flex-direction: column;
    gap: 7px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .growth-group-row {
    display: grid;
    grid-template-columns: minmax(0, 5.5em) minmax(0, 1fr) 3.2em;
    align-items: center;
    gap: 8px;
    font-size: var(--text-xs);
  }
  .growth-bar {
    position: relative;
    display: block;
    height: 5px;
    border-radius: 3px;
    background: var(--hud-track);
  }
  .growth-mid {
    position: absolute;
    left: 50%;
    top: -2px;
    bottom: -2px;
    width: 1px;
    transform: translateX(-0.5px);
    background: rgb(255 255 255 / 0.3);
  }
  .growth-fill {
    position: absolute;
    top: 0;
    bottom: 0;
  }
  .growth-fill.right {
    left: 50%;
    border-radius: 0 3px 3px 0;
  }
  .growth-fill.left {
    right: 50%;
    border-radius: 3px 0 0 3px;
  }
  .growth-fill.good {
    background: var(--success);
  }
  .growth-fill.bad {
    background: color-mix(in oklab, var(--warning) 42%, transparent);
  }
  .growth-word {
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 500;
    text-align: right;
  }
  .growth-girths {
    padding-top: 10px;
    border-top: 1px solid var(--border);
  }
  .panel-subtitle {
    margin: 0 0 6px;
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .girth-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--text-xs);
  }
  .girth-list li {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .girth-list li > span:first-child {
    color: var(--fg-muted);
  }
  .girth-value {
    color: var(--fg);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  .growth-history {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0 -6px;
    padding: 0;
    list-style: none;
  }
  .growth-history li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 2px;
    border-radius: 7px;
  }
  .growth-history li:hover,
  .growth-history li.on {
    background: var(--bg-hover);
  }
  .growth-history li.on {
    box-shadow: inset 0 0 0 1px var(--border);
  }
  .history-pick {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 4px 6px;
    border-radius: 7px;
    color: var(--fg);
    text-align: left;
  }
  .history-thumb {
    width: 28px;
    height: 34px;
    flex: none;
    border: 1px solid var(--border);
    border-radius: 5px;
    background: var(--bg-sunken);
    object-fit: cover;
  }
  .history-thumb.placeholder {
    display: grid;
    place-items: center;
    color: var(--fg-subtle);
  }
  .history-words {
    display: flex;
    flex-direction: column;
    min-width: 0;
    font-size: var(--text-xs);
    font-weight: 500;
  }
  .history-words small {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-weight: 400;
  }
  .panel :global(.icon-button.history-delete) {
    margin-right: 2px;
    color: var(--fg-subtle);
  }
  .panel :global(.icon-button.history-delete:hover) {
    background: var(--bg-hover);
    color: var(--fg);
  }

  .details-slot:empty {
    display: none;
  }
  .details {
    border-color: rgb(142 197 255 / 0.32);
  }
  .details-title {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    font-size: var(--text-md);
    font-weight: 600;
  }
  .chip {
    border-radius: var(--radius-pill);
    padding: 1px 7px;
    background: var(--bg-sunken);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 500;
  }
  .chip.warn {
    color: var(--warning);
  }
  .details :global(.icon-button) {
    color: var(--fg-subtle);
  }
  .details :global(.icon-button:hover) {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .detail-state {
    display: flex;
    align-items: center;
    gap: 7px;
    margin: 0;
    font-size: var(--text-sm);
  }
  .detail-figure {
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .detail-figure b {
    color: var(--fg);
    font-size: var(--text-lg);
    font-weight: 600;
  }
  .exercises,
  .history {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--text-xs);
  }
  .exercises li,
  .history li {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .details :global(.btn) {
    align-self: flex-start;
  }
  .log-pain {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--border);
  }
  .intensity {
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--fg-muted);
    font-size: var(--text-xs);
  }
  .intensity b {
    color: var(--fg);
  }
  .intensity input {
    width: 100%;
    accent-color: var(--danger);
  }
  .log-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .saved {
    color: var(--success);
    font-size: var(--text-xs);
  }

  :global([data-phone]) .view-btn,
  :global([data-phone]) .mode-switch button {
    min-width: 40px;
    min-height: 40px;
    font-size: var(--text-sm);
  }
  /* Six view buttons and their two wells have to fit the narrowest phone. */
  :global([data-phone]) .views {
    flex-wrap: wrap;
  }

  /* ── every region, the list under the console ─────────────────────── */
  .regions {
    border-top: 1px solid var(--border);
    padding-top: var(--sp-2);
  }
  .regions summary {
    cursor: pointer;
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 500;
    padding: 4px 0;
  }
  .regions ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr));
    gap: 2px var(--sp-3);
    margin: var(--sp-2) 0 0;
    padding: 0;
    list-style: none;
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
    font-weight: 500;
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
</style>
