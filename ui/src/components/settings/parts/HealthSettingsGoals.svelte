<script lang="ts">
  // Settings → Health → Goals: what the person's days are held against.
  // Activity goals draw the meters on Today and Activity, nutrition targets
  // are what a day of eating is measured against (with the choice of which
  // daily values the vitamins and minerals use, since that too is a measure
  // for food), and training targets set the band a muscle's weekly sets
  // should land in and how long the rest timer runs. All of them are the
  // person's own: nobody else's idea of what they should reach.
  //
  // Every control saves as it is changed. A number is read when the field is
  // left, kept inside what makes sense, and shown back as understood.

  import { health } from '../../../lib/health/health.svelte'
  import { clampTo, fromDisplay, toDisplay, unitFor } from '../../../lib/health/health'
  import type {
    ActivityGoals,
    Metric,
    NutritionTargets,
    TrainingSettings,
  } from '../../../lib/types'
  import Loading from '../../ui/Loading.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import NumberRow from '../NumberRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  const settings = $derived(health.settings)

  /** A value for an input: converted for the shown unit, to one decimal at
   *  most. */
  function shown(value: number | null | undefined, metric?: Metric): number | null {
    if (value === null || value === undefined || !settings) return null
    const v = metric ? toDisplay(metric, value, settings.units) : value
    return Math.round(v * 10) / 10
  }

  function unitOf(field: { unit: string; metric?: Metric }): string {
    if (field.metric && settings) return unitFor(field.metric, settings.units, health.catalog)
    return field.unit
  }

  // ── activity goals ────────────────────────────────────────────────────

  interface GoalField {
    key: keyof ActivityGoals
    label: string
    /** A unit that does not change; empty when `metric` names it. */
    unit: string
    /** The metric whose unit and conversion it follows. */
    metric?: Metric
    min: number
    max: number
  }

  const GOALS: GoalField[] = [
    {
      key: 'moveKcal',
      label: 'Active energy',
      unit: '',
      metric: 'active_energy',
      min: 50,
      max: 10000,
    },
    { key: 'exerciseMin', label: 'Exercise', unit: 'min', min: 1, max: 600 },
    { key: 'standHours', label: 'Stand', unit: 'hours', min: 1, max: 24 },
    { key: 'steps', label: 'Steps', unit: 'steps', min: 500, max: 100000 },
    { key: 'sleepHours', label: 'Sleep', unit: 'hours', min: 3, max: 14 },
  ]

  function saveGoal(g: GoalField, n: number | null) {
    const current = health.settings
    if (!current || n === null) return
    const canonical = clampTo(g.metric ? fromDisplay(g.metric, n, current.units) : n, g.min, g.max)
    const next = g.key === 'sleepHours' ? Math.round(canonical * 2) / 2 : Math.round(canonical)
    if (next !== current.goals[g.key]) {
      health.patchSettings({ goals: { ...current.goals, [g.key]: next } })
    }
  }

  // ── nutrition targets ─────────────────────────────────────────────────

  interface TargetField {
    key: Exclude<keyof NutritionTargets, 'dailyValues'>
    label: string
    unit: string
    metric?: Metric
    min: number
    max: number
  }

  const TARGETS: TargetField[] = [
    { key: 'kcal', label: 'Calories', unit: '', metric: 'dietary_energy', min: 500, max: 10000 },
    { key: 'proteinG', label: 'Protein', unit: 'g', min: 5, max: 500 },
    { key: 'carbsG', label: 'Carbs', unit: 'g', min: 5, max: 1000 },
    { key: 'fatG', label: 'Fat', unit: 'g', min: 5, max: 500 },
    { key: 'fiberG', label: 'Fiber', unit: 'g', min: 1, max: 200 },
    { key: 'sodiumMg', label: 'Sodium', unit: 'mg', min: 100, max: 20000 },
    { key: 'carbsPerMealG', label: 'Carbs per meal', unit: 'g', min: 5, max: 500 },
  ]

  function saveTarget(t: TargetField, n: number | null) {
    const current = health.settings
    if (!current) return
    const old = current.nutrition[t.key] ?? null
    // Empty means no target: a day is not measured against anything.
    const next =
      n === null
        ? null
        : Math.round(clampTo(t.metric ? fromDisplay(t.metric, n, current.units) : n, t.min, t.max))
    if (next !== old) health.patchSettings({ nutrition: { ...current.nutrition, [t.key]: next } })
  }

  function setDailyValues(raw: string) {
    const current = health.settings
    if (!current) return
    health.patchSettings({
      nutrition: {
        ...current.nutrition,
        dailyValues: raw === 'label' ? 'label' : null,
      },
    })
  }

  // ── training targets ──────────────────────────────────────────────────

  /** The most sets a week a muscle's band may reach, and the rest timer's
   *  shortest and longest: wide enough to be anyone's, narrow enough that a
   *  slipped digit is caught. */
  const MAX_SETS = 200
  const REST_MIN = 10
  const REST_MAX = 600

  let trainingProblem = $state<string | null>(null)

  function saveSets(which: 'weeklySetsLow' | 'weeklySetsHigh', next: number | null) {
    const current = health.settings
    if (!current || next === null) return
    trainingProblem = null
    const low = which === 'weeklySetsLow' ? next : current.training.weeklySetsLow
    const high = which === 'weeklySetsHigh' ? next : current.training.weeklySetsHigh
    if (high < low) {
      trainingProblem = 'The most must be at least the fewest.'
      return
    }
    if (next !== current.training[which]) {
      health.patchSettings({ training: { ...current.training, [which]: next } })
    }
  }

  function saveWarmup(on: boolean) {
    const current = health.settings
    if (current) health.patchSettings({ training: { ...current.training, warmup: on } })
  }

  function saveRest(next: number | null) {
    const current = health.settings
    if (!current || next === null) return
    trainingProblem = null
    const old: TrainingSettings['restSeconds'] = current.training.restSeconds
    if (next !== old) health.patchSettings({ training: { ...current.training, restSeconds: next } })
  }
</script>

{#if !settings}
  <Loading />
{:else}
  <SettingsSection
    title="Activity goals"
    note="Shown on the Overview and Activity. Set what suits you."
  >
    {#each GOALS as g (g.key)}
      <NumberRow
        label={g.label}
        value={shown(settings.goals[g.key], g.metric)}
        step="any"
        unit={unitOf(g)}
        onchange={(n: number | null) => saveGoal(g, n)}
      />
    {/each}
  </SettingsSection>

  <SettingsSection
    title="Nutrition targets"
    note="What a day of eating is measured against. Leave one empty for no target."
  >
    {#each TARGETS as t (t.key)}
      <NumberRow
        label={t.label}
        value={shown(settings.nutrition[t.key], t.metric)}
        step="any"
        clearable
        placeholder="None"
        unit={unitOf(t)}
        onchange={(n: number | null) => saveTarget(t, n)}
      />
    {/each}
    <ChoiceRow
      label="Compare nutrients with"
      value={settings.nutrition.dailyValues === 'label' ? 'label' : ''}
      options={[
        { value: '', label: 'Amounts for your sex and age' },
        { value: 'label', label: 'Food label amounts' },
      ]}
      onchange={setDailyValues}
    />
  </SettingsSection>

  <SettingsSection
    title="Training targets"
    note="Set what suits you."
    info="Weekly sets to aim for on each muscle, shown in Training and on the body, and how long the rest timer runs."
  >
    <NumberRow
      label="Fewest sets a week, per muscle"
      value={settings.training.weeklySetsLow}
      min={0}
      max={MAX_SETS}
      unit="sets"
      onchange={(n: number | null) => saveSets('weeklySetsLow', n)}
    />
    <NumberRow
      label="Most sets a week, per muscle"
      value={settings.training.weeklySetsHigh}
      min={0}
      max={MAX_SETS}
      unit="sets"
      onchange={(n: number | null) => saveSets('weeklySetsHigh', n)}
    />
    <NumberRow
      label="Rest between sets"
      value={settings.training.restSeconds}
      min={REST_MIN}
      max={REST_MAX}
      unit="seconds"
      onchange={saveRest}
    />
    <SwitchRow
      label="Warm-up sets"
      hint="Light sets before a heavy barbell exercise in a session."
      checked={settings.training.warmup}
      onchange={saveWarmup}
    />
    {#if trainingProblem}<p class="set-pad set-problem" role="alert">{trainingProblem}</p>{/if}
  </SettingsSection>
{/if}
