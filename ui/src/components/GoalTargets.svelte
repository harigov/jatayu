<script lang="ts">
  // What a goal counts, and how far along each count is.
  //
  // A goal measures itself through its targets, and each target names a
  // metric: a tracker. From here you pick what to count -- time filed under
  // the goal, things finished off a shelf, a stat you already keep, a new
  // one -- and say how much of it, per what. Behind "time on this goal" and
  // "books finished" is a derived tracker the core works out for itself; this
  // section never says so, because from here it is a target, not a tracker.
  //
  // The targets are saved on the goal, whole, on every change that leaves
  // each with a number: a row just added is not dropped by the save before
  // anybody has typed into it.

  import { untrack } from 'svelte'
  import { app } from '../lib/state.svelte'
  import { activityName } from '../lib/health'
  import { WORKOUT_ACTIVITIES, WORKOUT_MEASURES, workoutsName } from '../lib/goal-plan'
  import { library } from '../lib/library.svelte'
  import {
    canAim,
    isMeasured,
    isUnknownSource,
    LOUDNESS,
    UNKNOWN_SOURCE_WORDS,
  } from '../lib/measures'
  import { measures as catalogue } from '../lib/measures.svelte'
  import { purpose } from '../lib/purpose.svelte'
  import { screentime } from '../lib/screentime.svelte'
  import { rowName } from '../lib/screentime'
  import { targets } from '../lib/targets.svelte'
  import { tracking } from '../lib/tracking.svelte'
  import {
    describeProgress,
    HEALTH_MEASURES,
    healthMeasure,
    healthSource,
    isDayReading,
  } from '../lib/tracker'
  import { fromMeasurePreset, offeredMeasurePresets } from '../lib/tracker-presets'
  import type { Activity, Goal, GoalTarget, Tracker, WorkoutMeasure } from '../lib/types'
  import Icon from './Icon.svelte'
  import Meter from './Meter.svelte'
  import TargetEditor from './TargetEditor.svelte'
  import TrackerIcon from './TrackerIcon.svelte'

  let {
    goal,
    request = 0,
  }: {
    goal: Goal
    /** Counts up each time somebody asks, from outside, to add a target. */
    request?: number
  } = $props()

  const writable = $derived(app.status?.writable !== false)
  const mine = $derived(goal.targets ?? [])

  /** The metrics this goal counts, once each, in the order its targets name them. */
  const counted = $derived.by(() => {
    const seen = new Set<string>()
    const out: Tracker[] = []
    for (const t of mine) {
      if (seen.has(t.metric)) continue
      seen.add(t.metric)
      const tracker = tracking.tracker(t.metric)
      if (tracker) out.push(tracker)
    }
    return out
  })
  const measures = $derived(targets.measuresOf(goal.id))

  /** The measure of one target: the same tracker with the same bounds. */
  function measureOf(t: GoalTarget) {
    return measures.find(
      (m) =>
        m.tracker.id === t.metric &&
        m.target.per === t.target.per &&
        m.target.tally === t.target.tally &&
        (m.target.min ?? null) === (t.target.min ?? null) &&
        (m.target.max ?? null) === (t.target.max ?? null),
    )
  }

  /** What the picker offers: every stat that is kept, live and aimable. */
  const metrics = $derived(tracking.live.filter(canAim))

  let editing = $state(false)
  /**
   * What the editor shows: the saved targets plus any still being written.
   * Only the ones with a number are saved.
   */
  let editDraft = $state<GoalTarget[]>([])

  function toggleEditing() {
    if (editing) {
      editing = false
      return
    }
    editDraft = structuredClone($state.snapshot(mine))
    editing = true
  }

  async function saveTargets(next: GoalTarget[]) {
    editDraft = next
    const keep = next.filter(
      (t) => t.metric !== '' && (t.target.min != null || t.target.max != null),
    )
    if (!(await purpose.saveTargets(goal.id, keep))) return
    // A derived tracker exists only to measure, and holds nothing that is not
    // worked out afresh, so when its last target goes it goes with it. One
    // you record by hand keeps its history.
    const still = new Set(keep.map((t) => t.metric))
    for (const old of counted) {
      if (still.has(old.id) || old.source == null || old.source.type === 'manual') continue
      // One a newer version made holds who knows what: not this one's to delete.
      if (isUnknownSource(old)) continue
      if (old.purpose?.type === 'goal' && old.purpose.id === goal.id) {
        await tracking.deleteTracker(old.id)
      }
    }
    await targets.refresh()
  }

  // ── adding one ───────────────────────────────────────────────────────

  /** A shelf in its own words: "Books: read", "Restaurants: been". */
  function shelfWords(shelf: { name: string; verbs: { done: string } }): string {
    return `${shelf.name}: ${shelf.verbs.done.toLowerCase()}`
  }

  /**
   * Trackers not already counted by this goal, to "use one I keep": those kept
   * by hand, and those following how you speak in meetings.
   */
  const reusable = $derived(
    [...tracking.loggable, ...metrics.filter(isMeasured)].filter(
      (t) => !mine.some((g) => g.metric === t.id),
    ),
  )

  /** How you speak in meetings, as something to aim at. Loudness is not one. */
  const speaking = $derived(
    offeredMeasurePresets(catalogue.entries).filter((p) => p.measure !== LOUDNESS),
  )
  const speakingPreset = (m: string) => speaking.find((p) => `measure:${p.measure}` === m)

  /** The apps and sites a goal can be measured by: the most used, by key. */
  const screenItems = $derived(
    app.supportsScreenTime
      ? [...screentime.apps]
          .filter((r) => !r.label?.ignored)
          .sort((a, b) => b.recentSecs - a.recentSecs)
          .slice(0, 15)
      : [],
  )

  /** A screen-time measure's source: `screen`, `screen:cat:<id>`, `screen:item:<key>`. */
  function screenSource(m: string): Extract<Tracker['source'], { type: 'screenTime' }> {
    if (m.startsWith('screen:cat:')) {
      return { type: 'screenTime', category: m.slice('screen:cat:'.length) }
    }
    if (m.startsWith('screen:item:')) {
      return { type: 'screenTime', item: m.slice('screen:item:'.length) }
    }
    return { type: 'screenTime' }
  }

  /** The add form: what to count, and the targets drafted for it. */
  let adding = $state<{
    measure: string
    name: string
    unit: string
    /** For a workouts measure: one activity, or `''` for every one. */
    activity: string
    workout: WorkoutMeasure
    draft: GoalTarget[]
  } | null>(null)

  function startAdding() {
    if (library.kinds.length === 0) void library.refreshKinds()
    if (app.supportsScreenTime) void screentime.ensureLabels()
    void catalogue.load()
    editing = false
    adding = {
      measure: 'time',
      name: '',
      unit: 'min',
      activity: '',
      workout: 'sessions',
      draft: [{ metric: '', target: { min: null, max: null, per: 'week', tally: 'value' } }],
    }
  }

  // Asked for from the goal's action pane, which is not in this component.
  $effect(() => {
    if (request > 0) untrack(startAdding)
  })

  $effect(() => {
    // A new goal selected is a different form.
    void goal.id
    adding = null
    editing = false
  })

  function workoutsSource(): Extract<Tracker['source'], { type: 'workouts' }> {
    return {
      type: 'workouts',
      activity: (adding?.activity || null) as Activity | null,
      measure: adding?.workout ?? 'sessions',
    }
  }

  function workoutUnit(): string {
    return WORKOUT_MEASURES.find((w) => w.id === adding?.workout)?.unit ?? ''
  }

  /** The shape the draft is being written against, for the editor's words. */
  const addingShape = $derived.by((): Pick<Tracker, 'kind' | 'unit' | 'source'> => {
    const m = adding?.measure ?? 'time'
    if (m === 'time') return { kind: 'amount', unit: 'min', source: { type: 'time' } }
    if (m.startsWith('finished:')) return { kind: 'amount', unit: '', source: { type: 'finished' } }
    if (m === 'screen' || m.startsWith('screen:'))
      return { kind: 'amount', unit: 'min', source: screenSource(m) }
    if (m === 'workouts') {
      return { kind: 'amount', unit: workoutUnit(), source: workoutsSource() }
    }
    if (m === 'tasksDone') return { kind: 'amount', unit: '', source: { type: 'tasksDone' } }
    const health = healthMeasure(m)
    if (health) return { kind: 'amount', unit: health.unit, source: healthSource(health) }
    const preset = speakingPreset(m)
    if (preset) {
      return {
        kind: 'amount',
        unit: catalogue.entries.find((e) => e.key === preset.measure)?.unit ?? '',
        source: { type: 'measure', measure: preset.measure, only: [] },
      }
    }
    if (m.startsWith('tracker:')) {
      const t = tracking.tracker(m.slice('tracker:'.length))
      if (t) return t
    }
    return { kind: 'amount', unit: adding?.unit ?? '', source: { type: 'manual' } }
  })

  /**
   * Bring the draft's tallies in line with what is being counted.
   *
   * The editor shows a fixed word for a derived measure or a check, but the
   * draft keeps whatever tally was picked before the switch -- so "days",
   * chosen against a stat kept by hand and then carried onto time filed
   * under the goal, would save as "60 days a week".
   */
  function fitTallies(draft: GoalTarget[], shape: Pick<Tracker, 'kind' | 'source'>): GoalTarget[] {
    const derived = !!shape.source && shape.source.type !== 'manual'
    const tally =
      derived || shape.kind === 'scale' ? 'value' : shape.kind === 'check' ? 'days' : null
    return tally ? draft.map((t) => ({ ...t, target: { ...t.target, tally } })) : draft
  }

  /**
   * Bring the draft's periods in line with what is being counted: a health
   * reading that is a value of its day -- an average, a last reading, a
   * share in range -- is only ever counted "a day", and a week of them does
   * not add up to anything.
   */
  function fitPeriods(draft: GoalTarget[], shape: Pick<Tracker, 'source'>): GoalTarget[] {
    return isDayReading(shape)
      ? draft.map((t) => ({ ...t, target: { ...t.target, per: 'day' as const } }))
      : draft
  }

  const ready = $derived(
    !!adding &&
      adding.draft.some((t) => t.target.min != null || t.target.max != null) &&
      (adding.measure !== 'new' || adding.name.trim() !== ''),
  )

  async function commitAdding() {
    const form = adding
    if (!form || !ready) return
    const drafted = fitPeriods(
      fitTallies(
        form.draft.filter((t) => t.target.min != null || t.target.max != null),
        addingShape,
      ),
      addingShape,
    )
    const health = healthMeasure(form.measure)
    const preset = speakingPreset(form.measure)
    const filed = { type: 'goal' as const, id: goal.id }
    let metric: string

    if (form.measure.startsWith('tracker:')) {
      const existing = tracking.tracker(form.measure.slice('tracker:'.length))
      if (!existing) return
      metric = existing.id
    } else {
      let name: string
      let source: Tracker['source'] = { type: 'manual' }
      let icon = 'target'
      if (form.measure === 'time') {
        name = `Time on ${goal.title}`
        source = { type: 'time' }
        icon = 'clock'
      } else if (form.measure.startsWith('finished:')) {
        const kindId = form.measure.slice('finished:'.length) || null
        const shelf = kindId ? library.kinds.find((k) => k.id === kindId) : null
        name = shelf ? shelfWords(shelf) : 'Things finished'
        source = { type: 'finished', kindId }
        icon = 'trophy'
      } else if (form.measure === 'screen' || form.measure.startsWith('screen:cat:')) {
        const category = screentime.categoryOf(form.measure.slice('screen:cat:'.length) || null)
        name = category ? `Screen time: ${category.name}` : 'Screen time'
        source = screenSource(form.measure)
        icon = 'stopwatch'
      } else if (form.measure.startsWith('screen:item:')) {
        // An app or site is measured by its key, so resetting or deleting
        // its label never changes what the goal counts.
        const key = form.measure.slice('screen:item:'.length)
        const row = screentime.apps.find((r) => r.key === key)
        if (!row) return
        name = `Time on ${rowName(row)}`
        source = { type: 'screenTime', item: key }
        icon = 'stopwatch'
      } else if (form.measure === 'workouts') {
        const source_ = workoutsSource()
        name = workoutsName(source_.activity)
        source = source_
        icon = 'run'
      } else if (form.measure === 'tasksDone') {
        name = `Tasks finished for ${goal.title}`
        source = { type: 'tasksDone' }
        icon = 'check'
      } else if (preset) {
        name = preset.name
      } else if (health) {
        // A metric's day, counted one way: steps summed, resting heart rate
        // averaged, glucose as a share in range.
        name = health.name
        source = healthSource(health)
        icon = health.icon
      } else {
        name = form.name.trim()
      }
      const made = await tracking.addTracker(name, 'amount')
      if (!made) return
      const shaped = preset
        ? fromMeasurePreset($state.snapshot(made), preset, $state.snapshot(catalogue.entries))
        : null
      await tracking.saveTracker({
        ...(shaped ?? {
          ...$state.snapshot(made),
          icon,
          unit:
            form.measure === 'new'
              ? form.unit.trim()
              : form.measure.startsWith('screen')
                ? 'min'
                : form.measure === 'workouts'
                  ? workoutUnit()
                  : health
                    ? health.unit
                    : made.unit,
          source,
        }),
        purpose: filed,
      })
      metric = made.id
    }
    const added = drafted.map((t) => ({ ...t, metric }))
    const ok = await purpose.saveTargets(goal.id, [...$state.snapshot(mine), ...added])
    if (ok) adding = null
    await targets.refresh()
  }
</script>

<div class="head">
  <h3>Targets</h3>
  {#if counted.length > 0 && !adding}
    <button
      class="quiet"
      title="Edit targets"
      aria-label="Edit targets"
      aria-pressed={editing}
      onclick={toggleEditing}
    >
      <Icon name="pencil" size={13} />
    </button>
  {/if}
</div>

{#if mine.length === 0 && !adding}
  <p class="dim small">
    How you would know it is happening: an hour or two a week on it, twelve books this year, no more
    than an hour of TV a day.
  </p>
  {#if tracking.enabled}
    <button class="btn" disabled={!writable} onclick={startAdding}>
      <Icon name="plus" size={13} /> Add a target
    </button>
  {/if}
{/if}

{#each counted as tracker (tracker.id)}
  {@const rows = mine.filter((t) => t.metric === tracker.id)}
  <div class="measure">
    <div class="mhead">
      <TrackerIcon name={tracker.icon} color={tracker.color} size={16} />
      <span class="mname">{tracker.name}</span>
    </div>
    {#if isUnknownSource(tracker)}
      <p class="dim small">{UNKNOWN_SOURCE_WORDS}.</p>
    {/if}
    {#each rows as row, i (i)}
      {@const m = measureOf(row)}
      {#if m}
        {@const words = describeProgress(tracker, m.progress)}
        <Meter
          label={words.meter?.label ?? words.line}
          value={words.ratio}
          color={words.over ? 'var(--danger)' : tracker.color}
          figure={words.meter?.figure}
          note={words.meter?.note ?? words.status ?? undefined}
        />
      {/if}
    {/each}
  </div>
{/each}

{#if editing}
  <div class="edit">
    <TargetEditor
      targets={editDraft}
      {metrics}
      onchange={(next: GoalTarget[]) => void saveTargets(next)}
    />
  </div>
{/if}

{#if adding}
  <div class="adding">
    <label class="eyebrow lab" for="t-measure">Count</label>
    <select
      id="t-measure"
      value={adding.measure}
      onchange={(e) => {
        if (!adding) return
        adding.measure = e.currentTarget.value
        adding.draft = fitPeriods(fitTallies(adding.draft, addingShape), addingShape)
      }}
    >
      <option value="time">Time filed under this goal</option>
      {#each library.kinds as shelf (shelf.id)}
        <option value="finished:{shelf.id}">{shelfWords(shelf)}</option>
      {/each}
      <option value="finished:">Anything finished, on any shelf</option>
      {#if app.supportsScreenTime}
        <option value="screen">Screen time (all)</option>
        {#each screentime.categories as c (c.id)}
          <option value="screen:cat:{c.id}">Screen time: {c.name}</option>
        {/each}
        {#each screenItems as r (r.key)}
          <option value="screen:item:{r.key}">Screen time on {rowName(r)}</option>
        {/each}
      {/if}
      {#if app.supportsHealth}
        <option value="workouts">Workouts from Health</option>
      {/if}
      <option value="tasksDone">Tasks finished</option>
      {#if app.supportsHealth}
        {#each HEALTH_MEASURES as h (h.id)}
          <option value="health:{h.id}">Health: {h.name}</option>
        {/each}
      {/if}
      {#if speaking.length > 0}
        <optgroup label="From your meetings">
          {#each speaking as p (p.measure)}
            <option value="measure:{p.measure}">{p.name}</option>
          {/each}
        </optgroup>
      {/if}
      {#each reusable as t (t.id)}
        <option value="tracker:{t.id}">{t.name}</option>
      {/each}
      <option value="new">Something new…</option>
    </select>
    {#if adding.measure === 'workouts'}
      <label class="eyebrow lab" for="t-activity">Activity</label>
      <select
        id="t-activity"
        value={adding.activity}
        onchange={(e) => {
          if (adding) adding.activity = e.currentTarget.value
        }}
      >
        <option value="">Any workout</option>
        {#each WORKOUT_ACTIVITIES as a (a)}
          <option value={a}>{activityName(a)}</option>
        {/each}
      </select>
      <label class="eyebrow lab" for="t-count">What to count</label>
      <select
        id="t-count"
        value={adding.workout}
        onchange={(e) => {
          if (!adding) return
          adding.workout = e.currentTarget.value as WorkoutMeasure
          adding.draft = fitPeriods(fitTallies(adding.draft, addingShape), addingShape)
        }}
      >
        {#each WORKOUT_MEASURES as w (w.id)}
          <option value={w.id}>{w.label}</option>
        {/each}
      </select>
      <p class="dim small">
        Counted on the day each workout started, from what Health has recorded.
      </p>
    {:else if adding.measure.startsWith('measure:')}
      <p class="dim small">
        Worked out from the notes of recorded meetings. A week or a month is judged on the middle
        value, or the total for minutes.
      </p>
    {:else if adding.measure === 'tasksDone'}
      <p class="dim small">Tasks you finish under this goal, counted on the day you finish them.</p>
    {/if}
    {#if adding.measure === 'new'}
      <div class="pair">
        <input placeholder="What, e.g. TV" aria-label="Name" bind:value={adding.name} />
        <input class="unit" placeholder="min" aria-label="Unit" bind:value={adding.unit} />
      </div>
    {/if}
    {#if adding.measure.startsWith('tracker:')}
      {@const t = tracking.tracker(adding.measure.slice('tracker:'.length))}
      {#if t?.purpose?.type === 'goal' && t.purpose.id !== goal.id}
        <p class="dim small">
          It is filed under “{purpose.label(t.purpose)}” now, and this goal counts it as well.
        </p>
      {/if}
    {/if}
    <div class="draft">
      <TargetEditor
        shape={addingShape}
        targets={adding.draft}
        addLabel="Another target"
        onchange={(next: GoalTarget[]) => {
          if (adding) adding.draft = next
        }}
      />
    </div>
    <div class="formfoot">
      <button class="btn btn-primary" disabled={!ready} onclick={commitAdding}>Add</button>
      <button class="btn" onclick={() => (adding = null)}>Cancel</button>
    </div>
  </div>
{:else if mine.length > 0 && tracking.enabled && !editing}
  <button class="more" disabled={!writable} onclick={startAdding}>
    <Icon name="plus" size={13} /> Add a target
  </button>
{/if}

<style>
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: var(--sp-5) 0 var(--sp-2);
  }
  h3 {
    margin: 0;
    color: var(--fg-faint);
    font-size: var(--text-xs);
    font-weight: 650;
    letter-spacing: 0.05em;
    text-transform: uppercase;
  }
  .quiet {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: var(--radius-sm);
    color: var(--fg-faint);
  }
  .quiet:hover,
  .quiet[aria-pressed='true'] {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .dim {
    color: var(--fg-faint);
  }
  .small {
    margin: 0 0 var(--sp-2);
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
  }
  .measure {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin-bottom: var(--sp-4);
  }
  .mhead {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .mname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .edit,
  .adding {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg);
  }
  .adding {
    margin-bottom: var(--sp-2);
  }
  .lab {
    display: block;
    margin: var(--sp-2) 0 var(--sp-1);
  }
  .adding .lab:first-child {
    margin-top: 0;
  }
  select,
  input {
    width: 100%;
    padding: var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--fg);
    font: inherit;
    font-size: var(--text-base);
  }
  .pair {
    display: flex;
    gap: var(--sp-2);
  }
  .pair .unit {
    width: 5rem;
    flex: none;
  }
  .formfoot {
    display: flex;
    gap: var(--sp-2);
  }
  .more {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .more:hover {
    color: var(--fg);
  }

  :global([data-phone]) .quiet {
    width: 44px;
    height: 44px;
  }
  :global([data-phone]) select,
  :global([data-phone]) input {
    min-height: 44px;
    font-size: max(16px, var(--text-base));
  }
  :global([data-phone]) .more {
    min-height: 44px;
  }
</style>
