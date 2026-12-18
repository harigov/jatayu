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

  import { health } from '../lib/health.svelte'
  import { fromDisplay, toDisplay, unitFor } from '../lib/health'
  import type {
    ActivityGoals,
    HealthSettings,
    Metric,
    NutritionTargets,
    TrainingSettings,
  } from '../lib/types'
  import Loading from './Loading.svelte'

  const settings = $derived(health.settings)

  function save(patch: Partial<HealthSettings>) {
    const current = health.settings
    if (!current) return
    void health.saveSettings({ ...$state.snapshot(current), ...patch })
  }

  /** A typed number, or `null` for an empty or unreadable field. */
  function typed(raw: string): number | null {
    const s = raw.trim().replace(',', '.')
    if (s === '') return null
    const n = Number(s)
    return Number.isFinite(n) ? n : null
  }

  function clamp(n: number, min: number, max: number): number {
    return Math.min(max, Math.max(min, n))
  }

  /** A value for an input: converted for the shown unit, to one decimal at
   *  most, with no thousands separators (a field is not a label). */
  function shown(value: number | null | undefined, metric?: Metric): string {
    if (value === null || value === undefined || !settings) return ''
    const v = metric ? toDisplay(metric, value, settings.units) : value
    return String(Math.round(v * 10) / 10)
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
    { key: 'moveKcal', label: 'Move', unit: '', metric: 'active_energy', min: 50, max: 10000 },
    { key: 'exerciseMin', label: 'Exercise', unit: 'min', min: 1, max: 600 },
    { key: 'standHours', label: 'Stand', unit: 'hours', min: 1, max: 24 },
    { key: 'steps', label: 'Steps', unit: 'steps', min: 500, max: 100000 },
    { key: 'sleepHours', label: 'Sleep', unit: 'hours', min: 3, max: 14 },
  ]

  function saveGoal(g: GoalField, input: HTMLInputElement) {
    const current = health.settings
    if (!current) return
    const old = current.goals[g.key]
    const n = typed(input.value)
    if (n === null) {
      input.value = shown(old, g.metric)
      return
    }
    const canonical = clamp(g.metric ? fromDisplay(g.metric, n, current.units) : n, g.min, g.max)
    const next = g.key === 'sleepHours' ? Math.round(canonical * 2) / 2 : Math.round(canonical)
    input.value = shown(next, g.metric)
    if (next !== old) save({ goals: { ...current.goals, [g.key]: next } })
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
    { key: 'kcal', label: 'Energy', unit: '', metric: 'dietary_energy', min: 500, max: 10000 },
    { key: 'proteinG', label: 'Protein', unit: 'g', min: 5, max: 500 },
    { key: 'carbsG', label: 'Carbohydrate', unit: 'g', min: 5, max: 1000 },
    { key: 'fatG', label: 'Fat', unit: 'g', min: 5, max: 500 },
    { key: 'fiberG', label: 'Fibre', unit: 'g', min: 1, max: 200 },
    { key: 'sodiumMg', label: 'Sodium', unit: 'mg', min: 100, max: 20000 },
    { key: 'carbsPerMealG', label: 'Carbohydrate per meal', unit: 'g', min: 5, max: 500 },
  ]

  function saveTarget(t: TargetField, input: HTMLInputElement) {
    const current = health.settings
    if (!current) return
    const old = current.nutrition[t.key] ?? null
    const n = typed(input.value)
    // Empty means no target: a day is not measured against anything.
    if (input.value.trim() === '') {
      input.value = ''
      if (old !== null) save({ nutrition: { ...current.nutrition, [t.key]: null } })
      return
    }
    if (n === null) {
      input.value = shown(old, t.metric)
      return
    }
    const canonical = clamp(t.metric ? fromDisplay(t.metric, n, current.units) : n, t.min, t.max)
    const next = Math.round(canonical)
    input.value = shown(next, t.metric)
    if (next !== old) save({ nutrition: { ...current.nutrition, [t.key]: next } })
  }

  function setDailyValues(raw: string) {
    const current = health.settings
    if (!current) return
    save({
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

  /** A whole number inside `min`..`max`, or `null` when the field is empty or
   *  not a number (the caller then puts the old value back). */
  function wholeNumber(input: HTMLInputElement, min: number, max: number): number | null {
    const n = typed(input.value)
    return n === null ? null : Math.round(clamp(n, min, max))
  }

  function saveSets(which: 'weeklySetsLow' | 'weeklySetsHigh', input: HTMLInputElement) {
    const current = health.settings
    if (!current) return
    trainingProblem = null
    const old = current.training[which]
    const next = wholeNumber(input, 0, MAX_SETS)
    if (next === null) {
      input.value = String(old)
      return
    }
    const low = which === 'weeklySetsLow' ? next : current.training.weeklySetsLow
    const high = which === 'weeklySetsHigh' ? next : current.training.weeklySetsHigh
    if (high < low) {
      trainingProblem = 'The top of the range has to be at least the bottom.'
      input.value = String(old)
      return
    }
    input.value = String(next)
    if (next !== old) save({ training: { ...current.training, [which]: next } })
  }

  function saveRest(input: HTMLInputElement) {
    const current = health.settings
    if (!current) return
    trainingProblem = null
    const old: TrainingSettings['restSeconds'] = current.training.restSeconds
    const next = wholeNumber(input, REST_MIN, REST_MAX)
    if (next === null) {
      input.value = String(old)
      return
    }
    input.value = String(next)
    if (next !== old) save({ training: { ...current.training, restSeconds: next } })
  }
</script>

{#if !settings}
  <Loading />
{:else}
  <div class="stack hs-tab">
    <section aria-labelledby="hs-goals">
      <span class="eyebrow" id="hs-goals">Activity goals</span>
      <p class="hint">
        Your own daily goals, for the meters on Today and Activity. Nothing here is a
        recommendation.
      </p>
      {#each GOALS as g (g.key)}
        <label class="row-setting">
          <span><b>{g.label}</b></span>
          <span class="with-unit">
            <input
              type="number"
              step="any"
              value={shown(settings.goals[g.key], g.metric)}
              onchange={(e) => saveGoal(g, e.currentTarget)}
            />
            {unitOf(g)}
          </span>
        </label>
      {/each}
    </section>

    <section aria-labelledby="hs-nutrition">
      <span class="eyebrow" id="hs-nutrition">Nutrition targets</span>
      <p class="hint">
        What a day of eating is measured against. Leave one empty to have no target for it.
      </p>
      {#each TARGETS as t (t.key)}
        <label class="row-setting">
          <span><b>{t.label}</b></span>
          <span class="with-unit">
            <input
              type="number"
              step="any"
              placeholder="None"
              value={shown(settings.nutrition[t.key], t.metric)}
              onchange={(e) => saveTarget(t, e.currentTarget)}
            />
            {unitOf(t)}
          </span>
        </label>
      {/each}
      <label class="setting">
        <span>Daily nutrient figures</span>
        <select
          value={settings.nutrition.dailyValues === 'label' ? 'label' : ''}
          onchange={(e) => setDailyValues(e.currentTarget.value)}
        >
          <option value="">Automatic (from sex and age)</option>
          <option value="label">Food label Daily Values</option>
        </select>
      </label>
    </section>

    <section aria-labelledby="hs-training">
      <span class="eyebrow" id="hs-training">Training targets</span>
      <p class="hint">
        The band of working sets a week you aim for on each muscle, drawn on Training and on the
        body, and how long the rest timer runs between sets. Nothing here is a recommendation.
      </p>
      <label class="row-setting">
        <span><b>Fewest sets a week, per muscle</b></span>
        <span class="with-unit">
          <input
            type="number"
            min="0"
            max={MAX_SETS}
            step="1"
            value={settings.training.weeklySetsLow}
            onchange={(e) => saveSets('weeklySetsLow', e.currentTarget)}
          />
          sets
        </span>
      </label>
      <label class="row-setting">
        <span><b>Most sets a week, per muscle</b></span>
        <span class="with-unit">
          <input
            type="number"
            min="0"
            max={MAX_SETS}
            step="1"
            value={settings.training.weeklySetsHigh}
            onchange={(e) => saveSets('weeklySetsHigh', e.currentTarget)}
          />
          sets
        </span>
      </label>
      <label class="row-setting">
        <span><b>Rest between sets</b></span>
        <span class="with-unit">
          <input
            type="number"
            min={REST_MIN}
            max={REST_MAX}
            step="1"
            value={settings.training.restSeconds}
            onchange={(e) => saveRest(e.currentTarget)}
          />
          seconds
        </span>
      </label>
      {#if trainingProblem}<p class="error" role="alert">{trainingProblem}</p>{/if}
    </section>
  </div>
{/if}
