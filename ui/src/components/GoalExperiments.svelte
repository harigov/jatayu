<script lang="ts">
  // "Does magnesium help my sleep?" -- a change tried on purpose, with a
  // before and an after that the vault counts.
  //
  // Each experiment is a question, what to watch, what is changing and a day
  // to look again. The numbers are worked out by the core, never here: this
  // draws them and says plainly when there are too few to mean anything. The
  // assistant drafts a verdict; the decision to keep the change or drop it is
  // the owner's, and is one tap.

  import { api } from '../lib/api'
  import { agent } from '../lib/agent.svelte'
  import { app } from '../lib/state.svelte'
  import { purpose } from '../lib/purpose.svelte'
  import { tracking } from '../lib/tracking.svelte'
  import { friendlyDate, plural } from '../lib/format'
  import { baselineDays, experimentStatusLabel, formatEffect, outcomeLabel } from '../lib/goal-plan'
  import { isMeasured, isUnknownSource } from '../lib/measures'
  import { formatNumber } from '../lib/tracker'
  import { addDays, todayIso } from '../lib/time'
  import type {
    Baseline,
    Decision,
    Experiment,
    ExperimentChange,
    ExperimentDraft,
    ExperimentNumbers,
    Exposure,
    Goal,
    MeasureComparison,
    Medication,
    Sample,
    Task,
  } from '../lib/types'
  import { experimentMessage, talkAbout } from './goalpage.svelte'
  import ConfirmDialog from './ConfirmDialog.svelte'
  import ExperimentEvents from './ExperimentEvents.svelte'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'
  import Sheet from './Sheet.svelte'

  let { goal }: { goal: Goal } = $props()

  const writable = $derived(app.status?.writable !== false)
  const today = $derived(todayIso())

  const open = $derived(
    (goal.experiments ?? []).filter((x) => x.status === 'collecting' || x.status === 'running'),
  )
  const finished = $derived(
    (goal.experiments ?? [])
      .filter((x) => x.status === 'concluded' || x.status === 'abandoned')
      .sort((a, b) => b.created.localeCompare(a.created)),
  )

  // ── one experiment, opened ───────────────────────────────────────────

  /** `Experiment.id` of the one whose details are showing, if any. */
  let shown = $state<string | null>(null)
  let numbers = $state<ExperimentNumbers | null>(null)
  let loading = $state(false)
  let failed = $state(false)
  let seq = 0

  $effect(() => {
    const id = shown
    const goalId = goal.id
    // The numbers change when the experiment does: its status, its verdict.
    const now = (goal.experiments ?? []).find((x) => x.id === id)
    void now?.status
    void now?.verdict?.on
    const mine = ++seq
    numbers = null
    failed = false
    if (!id) return
    loading = true
    void purpose
      .experimentNumbers(goalId, id)
      .then((n) => {
        if (mine !== seq) return
        numbers = n
        failed = !n
      })
      .finally(() => {
        if (mine === seq) loading = false
      })
  })

  $effect(() => {
    void goal.id
    shown = null
    starting = false
  })

  function toggle(x: Experiment) {
    shown = shown === x.id ? null : x.id
  }

  function nameOf(id: string): string {
    return tracking.tracker(id)?.name ?? 'A stat that is gone'
  }

  /** "7.2 h (14 days)", or that there is nothing to average. */
  function sample(s: Sample, unit: string): string {
    if (s.mean == null) return s.days === 0 ? 'no days' : `${plural(s.days, 'day')}`
    return `${formatNumber(s.mean)}${unit ? ` ${unit}` : ''} · ${plural(s.days, 'day')}`
  }

  function change(m: MeasureComparison): string {
    if (m.change == null) return ''
    const n = Math.abs(m.change)
    const sign = m.change > 0 ? '+' : m.change < 0 ? '−' : ''
    return `${sign}${formatNumber(Math.round(n * 100) / 100)}${m.unit ? ` ${m.unit}` : ''}`
  }

  function span(a: { from: string; to: string }): string {
    return `${friendlyDate(a.from)} to ${friendlyDate(a.to)}`
  }

  function changesWords(x: Experiment): string[] {
    return (x.changes ?? []).map((c) => {
      if (c.kind === 'planVersion') return `A plan change on ${friendlyDate(c.on)}`
      if (c.kind === 'medication') return `A medicine: ${medName(c.id)}`
      return `A to-do: ${taskName(c.id)}`
    })
  }

  // Medicines and to-dos are named from what the start dialog loaded, and
  // fall back to saying what kind of thing they are.
  let meds = $state<Medication[]>([])
  let taskList = $state<Task[]>([])
  const medName = (id: string) => meds.find((m) => m.id === id)?.name ?? 'one you take'
  const taskName = (id: string) => taskList.find((t) => t.id === id)?.title ?? 'one you wrote'

  // ── the owner's call ─────────────────────────────────────────────────

  let busy = $state(false)
  let abandoning = $state<Experiment | null>(null)

  async function decide(x: Experiment, decision: Decision) {
    if (busy) return
    busy = true
    try {
      await purpose.updateExperiment(goal.id, x.id, { decision })
    } finally {
      busy = false
    }
  }

  async function abandon(x: Experiment) {
    abandoning = null
    if (busy) return
    busy = true
    try {
      await purpose.updateExperiment(goal.id, x.id, { status: 'abandoned' })
    } finally {
      busy = false
    }
  }

  // ── starting one ─────────────────────────────────────────────────────

  let starting = $state(false)
  let question = $state('')
  let watch = $state<string[]>([])
  let base = $state<'window' | 'collect'>('collect')
  let from = $state('')
  let to = $state('')
  let days = $state(7)
  let checkBy = $state('')
  let changeKind = $state<'none' | 'plan' | 'medication' | 'task'>('none')
  let medicationId = $state('')
  let taskId = $state('')
  let saving = $state(false)

  /**
   * What an experiment can watch: what the goal counts (or everything, for a
   * goal that counts nothing), and beside it how you speak in meetings, which
   * is watched only when asked for.
   */
  const counted = $derived.by(() => {
    const ids = [...new Set((goal.targets ?? []).map((t) => t.metric))]
    const own = ids.flatMap((id) => tracking.tracker(id) ?? []).filter((t) => !isUnknownSource(t))
    return own.length > 0 ? own : tracking.live.filter((t) => !isUnknownSource(t) && !isMeasured(t))
  })
  const metrics = $derived([
    ...counted,
    ...tracking.live.filter((t) => isMeasured(t) && !counted.some((c) => c.id === t.id)),
  ])

  /** The measure picked to decide the experiment, if one has been. */
  let picked = $state('')
  const deciding = $derived(watch.includes(picked) ? picked : (watch[0] ?? null))

  async function openStart() {
    question = ''
    watch = counted.map((m) => m.id)
    picked = ''
    base = 'collect'
    daysTouched = false
    to = addDays(today, -1)
    from = addDays(today, -14)
    checkBy = addDays(today, 28)
    checkByTouched = false
    changeKind = 'none'
    medicationId = ''
    taskId = ''
    starting = true
    if (app.supportsHealth) {
      meds = await api.listMedications().catch(() => [])
    }
    taskList = await api
      .tasks({ statuses: ['backlog', 'todo', 'doing', 'blocked'], sessions: false, limit: 200 })
      .catch(() => [])
  }

  // The days before follow what decides, until they are set by hand.
  let daysTouched = $state(false)
  const before = $derived.by(() => {
    const tracker = deciding ? tracking.tracker(deciding) : undefined
    return baselineDays(!!tracker && isMeasured(tracker))
  })
  $effect(() => {
    if (starting && !daysTouched) days = before.usual
  })

  // The look-again day follows the baseline, until it is set by hand: a week
  // of collecting and a month of trying is one date, not two to keep in step.
  let checkByTouched = $state(false)
  $effect(() => {
    if (!starting || checkByTouched) return
    const lead = base === 'collect' ? Math.max(1, days) : 0
    checkBy = addDays(today, lead + 21)
  })

  function toggleWatch(id: string) {
    watch = watch.includes(id) ? watch.filter((w) => w !== id) : [...watch, id]
  }

  const hasPlan = $derived(!!goal.plan && goal.plan.prose.trim() !== '')

  const draft = $derived.by((): ExperimentDraft | null => {
    const q = question.trim()
    if (!q || !checkBy || checkBy <= today) return null
    let baseline: Baseline
    if (base === 'window') {
      if (!from || !to || from > to) return null
      baseline = { kind: 'window', from, to }
    } else {
      baseline = { kind: 'collect', days: Math.max(1, Math.round(days) || before.usual) }
    }
    const changes: ExperimentChange[] = []
    let exposure: Exposure | null = null
    if (changeKind === 'plan') {
      changes.push({ kind: 'planVersion', on: today })
      exposure = { kind: 'sessions' }
    } else if (changeKind === 'medication') {
      if (!medicationId) return null
      changes.push({ kind: 'medication', id: medicationId })
      exposure = { kind: 'medication', id: medicationId }
    } else if (changeKind === 'task') {
      if (!taskId) return null
      changes.push({ kind: 'task', id: taskId })
    }
    return { question: q, measures: watch, deciding, exposure, baseline, checkBy, changes }
  })

  async function start() {
    const d = draft
    if (!d || saving) return
    saving = true
    try {
      const made = await purpose.startExperiment(goal.id, $state.snapshot(d))
      if (made) {
        starting = false
        shown = made.id
      }
    } finally {
      saving = false
    }
  }

  const verdictClass = (o: string) => (o === 'helped' ? 'good' : o === 'didNot' ? 'bad' : '')
</script>

<div class="bar">
  <button class="btn btn-primary" disabled={!writable} onclick={() => void openStart()}>
    <Icon name="plus" size={13} /> Try something
  </button>
  {#if agent.supported}
    <button class="mini" onclick={() => void talkAbout(experimentMessage(goal))}>
      <Icon name="sparkle" size={12} /> Set one up with the assistant
    </button>
  {/if}
</div>

{#if open.length === 0 && finished.length === 0}
  <p class="about">
    An experiment finds out whether a change helps: magnesium and sleep, a later bedtime and your
    mood. You pick what to watch and when to look again, and the app compares the days before with
    the days after.
  </p>
{/if}

<!-- A measure with a point an event is drawn point by point; a daily one is
     a line in a table of averages. -->
{#snippet compared(list: MeasureComparison[], n: ExperimentNumbers)}
  {#each list.filter((m) => m.events) as m (m.trackerId)}
    <ExperimentEvents
      name={m.name}
      unit={m.unit}
      events={m.events!}
      before={n.before}
      during={n.during}
    />
  {/each}
  {@const daily = list.filter((m) => !m.events)}
  {#if daily.length > 0}
    <table class="nums">
      <thead>
        <tr><th></th><th>Before</th><th>After</th><th>Change</th></tr>
      </thead>
      <tbody>
        {#each daily as m (m.trackerId)}
          <tr>
            <th scope="row">{m.name}</th>
            <td>{sample(m.before, m.unit)}</td>
            <td>{sample(m.during, m.unit)}</td>
            <td>
              {change(m)}
              {#if m.effect != null}<span class="dim"> · {formatEffect(m.effect)}</span>{/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
{/snippet}

{#snippet row(x: Experiment)}
  <li class="exp">
    <button class="head" aria-expanded={shown === x.id} onclick={() => toggle(x)}>
      <span class="pill {x.status}">{experimentStatusLabel(x.status)}</span>
      <span class="q">{x.question}</span>
      <span class="by">
        {#if x.status === 'concluded' && x.decision}
          {x.decision === 'keep' ? 'Kept' : 'Dropped'}
        {:else if x.status === 'collecting' || x.status === 'running'}
          Look again {friendlyDate(x.checkBy)}
        {/if}
      </span>
    </button>

    {#if shown === x.id}
      <div class="body">
        {#if changesWords(x).length > 0}
          <p class="line"><b>Changing:</b> {changesWords(x).join(', ')}</p>
        {/if}
        <p class="line">
          <b>Watching:</b>
          {(x.measures?.length ? x.measures : (goal.targets ?? []).map((t) => t.metric))
            .map(nameOf)
            .join(', ') || 'what this goal counts'}
        </p>
        {#if x.deciding && (x.measures?.length ?? 0) > 1}
          <p class="line"><b>Decided by:</b> {nameOf(x.deciding)}</p>
        {/if}
        {#if x.status === 'collecting'}
          <p class="line dim">
            Collecting the days before the change
            {x.baseline.kind === 'collect' ? `(${plural(x.baseline.days, 'day')})` : ''}.
          </p>
        {/if}

        {#if loading && !numbers}
          <Loading />
        {:else if failed}
          <p class="line dim" role="status">Could not work out the numbers just now.</p>
        {:else if numbers}
          <p class="line dim">
            Before: {span(numbers.before)} · After: {span(numbers.during)}
          </p>
          {@const decides = numbers.measures.filter((m) => m.decides)}
          {#if decides.length > 0}
            {@render compared(decides, numbers)}
            {#if numbers.measures.length > decides.length}
              <p class="line dim">Also looked at</p>
              {@render compared(
                numbers.measures.filter((m) => !m.decides),
                numbers,
              )}
            {/if}
          {:else}
            {@render compared(numbers.measures, numbers)}
          {/if}
          {#if numbers.exposure}
            <p class="line">
              Kept up {numbers.exposure.done} of {numbers.exposure.expected} times ({Math.round(
                numbers.exposure.ratio * 100,
              )}%).
            </p>
          {/if}
          {#if numbers.otherChanges.length > 0}
            <p class="line"><b>Other things that changed meanwhile:</b></p>
            <ul class="others">
              {#each numbers.otherChanges as c (c)}<li>{c}</li>{/each}
            </ul>
          {/if}
          <!-- A measure with a point an event says so under its own chart. -->
          {#if numbers.inconclusiveBecause && !numbers.measures.some((m) => m.events?.tooFew === numbers?.inconclusiveBecause)}
            <p class="line caution" role="status">
              Cannot say yet: {numbers.inconclusiveBecause}.
            </p>
          {/if}
        {/if}

        {#if x.verdict}
          <div class="verdict {verdictClass(x.verdict.outcome)}">
            <p class="line">
              <b>{outcomeLabel(x.verdict.outcome)}</b>
              <span class="dim">· the assistant's read, {friendlyDate(x.verdict.on)}</span>
            </p>
            <p class="line">{x.verdict.text}</p>
          </div>
        {/if}

        {#if x.status === 'concluded' && x.verdict && !x.decision}
          <p class="line">Keep this change, or drop it?</p>
          <div class="foot">
            <button
              class="btn btn-primary"
              disabled={!writable || busy}
              onclick={() => void decide(x, 'keep')}>Keep</button
            >
            <button class="btn" disabled={!writable || busy} onclick={() => void decide(x, 'drop')}
              >Drop</button
            >
          </div>
        {:else if x.decision}
          <p class="line">
            You {x.decision === 'keep' ? 'kept the change' : 'dropped the change'}.
          </p>
        {/if}

        {#if x.status === 'collecting' || x.status === 'running'}
          <button class="linkbtn" disabled={!writable || busy} onclick={() => (abandoning = x)}>
            Stop this experiment
          </button>
        {/if}
      </div>
    {/if}
  </li>
{/snippet}

{#if open.length > 0}
  <ul class="list">
    {#each open as x (x.id)}{@render row(x)}{/each}
  </ul>
{/if}
{#if finished.length > 0}
  <h3>Finished</h3>
  <ul class="list">
    {#each finished as x (x.id)}{@render row(x)}{/each}
  </ul>
{/if}

{#if abandoning}
  <ConfirmDialog
    title="Stop this experiment?"
    detail="It stays in the list as stopped, with what was counted so far. The change itself is not undone."
    confirmLabel="Stop it"
    onconfirm={() => abandoning && void abandon(abandoning)}
    oncancel={() => (abandoning = null)}
  />
{/if}

{#if starting}
  <Sheet label="Try something" onclose={() => (starting = false)}>
    <div class="sheet-scroll">
      <h2 class="sheet-title">Try something</h2>
      <p class="hint">Pick a change and what to watch. The app compares before with after.</p>

      <label class="field-label" for="x-question">What do you want to find out?</label>
      <input
        id="x-question"
        class="field"
        maxlength="300"
        placeholder="Does magnesium help my sleep?"
        bind:value={question}
      />

      {#if metrics.length > 0}
        <span class="field-label gap">What to watch</span>
        <div class="checks">
          {#each metrics as m (m.id)}
            <label class="check">
              <input
                type="checkbox"
                checked={watch.includes(m.id)}
                onchange={() => toggleWatch(m.id)}
              />
              {m.name}
            </label>
          {/each}
        </div>
        {#if watch.length > 1}
          <label class="field-label gap" for="x-decides">Which one decides</label>
          <select
            id="x-decides"
            class="field"
            value={deciding}
            onchange={(e) => (picked = e.currentTarget.value)}
          >
            {#each metrics.filter((m) => watch.includes(m.id)) as m (m.id)}
              <option value={m.id}>{m.name}</option>
            {/each}
          </select>
        {/if}
      {/if}

      <span class="field-label gap" id="x-base">The days before</span>
      <div class="seg-group" role="radiogroup" aria-labelledby="x-base">
        <button
          class="seg-opt"
          class:on={base === 'collect'}
          role="radio"
          aria-checked={base === 'collect'}
          onclick={() => (base = 'collect')}>Collect them first</button
        >
        <button
          class="seg-opt"
          class:on={base === 'window'}
          role="radio"
          aria-checked={base === 'window'}
          onclick={() => (base = 'window')}>Use days I have</button
        >
      </div>
      {#if base === 'collect'}
        <label class="inline">
          Collect for
          <input
            class="field num"
            type="number"
            min={before.least}
            max="60"
            bind:value={days}
            oninput={() => (daysTouched = true)}
          />
          days
        </label>
      {:else}
        <div class="inline">
          <input class="field" type="date" aria-label="From" max={today} bind:value={from} />
          to
          <input class="field" type="date" aria-label="To" max={today} bind:value={to} />
        </div>
      {/if}

      <label class="field-label gap" for="x-by">Look again on</label>
      <input
        id="x-by"
        class="field"
        type="date"
        min={addDays(today, 1)}
        bind:value={checkBy}
        oninput={() => (checkByTouched = true)}
      />

      <label class="field-label gap" for="x-change">What is changing</label>
      <select id="x-change" class="field" bind:value={changeKind}>
        <option value="none">I will say when it starts</option>
        {#if hasPlan}<option value="plan">A change to the plan</option>{/if}
        {#if meds.length > 0}<option value="medication">A medicine or supplement</option>{/if}
        {#if taskList.length > 0}<option value="task">A to-do</option>{/if}
      </select>
      {#if changeKind === 'medication'}
        <select class="field gap-s" aria-label="Which medicine" bind:value={medicationId}>
          <option value="">Pick one…</option>
          {#each meds.filter((m) => m.status === 'active') as m (m.id)}
            <option value={m.id}>{m.name}</option>
          {/each}
        </select>
      {:else if changeKind === 'task'}
        <select class="field gap-s" aria-label="Which to-do" bind:value={taskId}>
          <option value="">Pick one…</option>
          {#each taskList as t (t.id)}
            <option value={t.id}>{t.title}</option>
          {/each}
        </select>
      {/if}

      <div class="sheet-row">
        <span class="spacer"></span>
        <button class="btn" onclick={() => (starting = false)}>Cancel</button>
        <button class="btn btn-primary" disabled={!draft || saving} onclick={() => void start()}>
          Start
        </button>
      </div>
    </div>
  </Sheet>
{/if}

<style>
  h3 {
    margin: var(--sp-5) 0 var(--sp-2);
    color: var(--fg-faint);
    font-size: var(--text-xs);
    font-weight: 650;
    letter-spacing: 0.05em;
    text-transform: uppercase;
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    margin-bottom: var(--sp-3);
  }
  .bar .btn {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .mini {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 2px var(--sp-2);
    border-radius: var(--radius-sm);
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .mini:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .about {
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .exp {
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--sp-2);
    width: 100%;
    padding: var(--sp-2) var(--sp-3);
    text-align: left;
  }
  .q {
    flex: 1 1 10rem;
    min-width: 0;
    font-size: var(--text-sm);
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .by {
    color: var(--fg-faint);
    font-size: var(--text-xs);
  }
  .pill {
    padding: 1px var(--sp-2);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 600;
    white-space: nowrap;
  }
  .pill.running,
  .pill.collecting {
    background: color-mix(in oklab, var(--accent) 16%, var(--bg-hover));
    color: var(--fg);
  }
  .body {
    padding: 0 var(--sp-3) var(--sp-3);
  }
  .line {
    margin: var(--sp-1) 0 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
  .dim {
    color: var(--fg-faint);
  }
  .caution {
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius-sm);
    background: color-mix(in oklab, var(--warning) 14%, var(--bg-sunken));
    color: var(--fg);
  }
  .nums {
    width: 100%;
    margin-top: var(--sp-2);
    border-collapse: collapse;
    font-size: var(--text-xs);
  }
  .nums th,
  .nums td {
    padding: 3px var(--sp-2) 3px 0;
    text-align: left;
    vertical-align: top;
    font-weight: 400;
    color: var(--fg-muted);
  }
  .nums thead th {
    color: var(--fg-faint);
  }
  .nums tbody th {
    color: var(--fg);
    font-weight: 600;
  }
  .others {
    margin: 0 0 0 var(--sp-4);
    padding: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .verdict {
    margin-top: var(--sp-3);
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius-sm);
    background: var(--bg-sunken);
  }
  .verdict.good {
    background: color-mix(in oklab, var(--success) 14%, var(--bg-sunken));
  }
  .verdict.bad {
    background: color-mix(in oklab, var(--danger) 10%, var(--bg-sunken));
  }
  .foot {
    display: flex;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
  }
  .linkbtn {
    margin-top: var(--sp-3);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .linkbtn:hover {
    color: var(--danger);
  }

  /* The start dialog */
  .sheet-title {
    font-size: var(--text-md);
    font-weight: 620;
  }
  .sheet-title + .hint {
    margin: var(--sp-1) 0 var(--sp-3);
  }
  .gap {
    margin-top: var(--sp-3);
  }
  .gap-s {
    margin-top: var(--sp-2);
  }
  .checks {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .check {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
  }
  .inline {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .inline .num {
    width: 5rem;
  }

  :global([data-phone]) .head {
    min-height: 44px;
  }
  :global([data-phone]) .mini,
  :global([data-phone]) .linkbtn {
    min-height: 44px;
  }
</style>
