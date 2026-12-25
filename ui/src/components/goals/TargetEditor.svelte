<script lang="ts">
  // A goal's targets, each edited as the sentence it reads as.
  //
  // "At least [3] [days] a [week]", "At most [60] [min] a [day]", "Between
  // [60] and [120] [min] a [week]". The same few controls for every kind of
  // metric, because a target is one shape: a bound, a tally and a period.
  // Each target names the metric it counts -- a tracker -- so a row starts
  // with a picker for it, and ends with what a day of it is worth in Karma.
  //
  // A caller adding a target for a metric that does not exist yet (the goal's
  // "Add a target" form makes the tracker after the numbers are typed) passes
  // `shape` instead of `metrics`: the rows are then worded for that shape and
  // there is no picker.
  //
  // Changes are handed up whole through `onchange` rather than bound: the
  // goal saves on every change, the add form edits a draft, and a target
  // half-typed ("Between 60 and") should not be written by either until the
  // field is left.

  import { defaultKarma, signed } from '../../lib/trackers/karma'
  import {
    canAim,
    isMeasured,
    isUnknownSource,
    UNKNOWN_SOURCE_WORDS,
  } from '../../lib/trackers/measures'
  import { describeTarget, isDayReading } from '../../lib/trackers/tracker'
  import { tracking } from '../../lib/trackers/tracking.svelte'
  import { PERIODS } from '../../lib/types'
  import type { GoalTarget, Period, Target, Tracker } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import InfoTip from '../ui/InfoTip.svelte'
  import Segmented from '../ui/Segmented.svelte'

  type Shape = Pick<Tracker, 'kind' | 'unit' | 'source'>

  let {
    targets,
    metrics = [],
    shape = null,
    onchange,
    addLabel = 'Add a target',
  }: {
    targets: GoalTarget[]
    /** What a target can count, for the picker. */
    metrics?: Tracker[]
    /** Word every row for this shape, with no picker. */
    shape?: Shape | null
    onchange: (next: GoalTarget[]) => void
    addLabel?: string
  } = $props()

  /** Until a metric is chosen, a row reads as a plain amount. */
  const PLAIN: Shape = { kind: 'amount', unit: '', source: { type: 'manual' } }

  /** The metric a row counts, or the shape it is being worded for. */
  function metricOf(row: GoalTarget): Tracker | Shape {
    return (
      shape ?? tracking.tracker(row.metric) ?? metrics.find((m) => m.id === row.metric) ?? PLAIN
    )
  }

  /** What a new row may count: not loudness, which cannot be aimed at, nor a
   *  source this version cannot read. */
  const offered = $derived(metrics.filter(canAim))

  /** The Karma a target can be set to: a few steps either way, and the
   *  value it already has if somebody set an odd one elsewhere. */
  const KARMA_STEPS = [20, 10, 5, 0, -5, -10, -20, -50]
  function karmaChoices(current: number | null | undefined): number[] {
    return current == null || KARMA_STEPS.includes(current)
      ? KARMA_STEPS
      : [...KARMA_STEPS, current].sort((a, b) => b - a)
  }

  /** "Earns 5 a day it is kept", "Costs 20 a day it happens", "No Karma". */
  function karmaChoice(k: number): string {
    if (k > 0) return `Earns ${signed(k)} a day it is kept`
    if (k < 0) return `Costs ${signed(k)} a day it happens`
    return 'No Karma'
  }

  /** What a row earns when it names no Karma of its own. */
  function karmaDefault(row: GoalTarget): number {
    const m = metricOf(row)
    return 'id' in m ? defaultKarma(m, [row]) : 0
  }

  type Bound = 'min' | 'max' | 'range'

  const boundOf = (t: Target): Bound =>
    t.min != null && t.max != null ? 'range' : t.max != null ? 'max' : 'min'

  /**
   * Which bound each row was set to, where that was chosen rather than read
   * off its numbers. "Between" picked before either number is typed has no
   * numbers to be read off, and would otherwise snap back to "At least".
   */
  let modes = $state<(Bound | undefined)[]>([])
  const modeOf = (i: number): Bound => modes[i] ?? boundOf(targets[i]!.target)

  /** A check only ever counts days; a derived tracker only ever its value. */
  function fixedTallyOf(m: Shape): 'days' | 'value' | null {
    return m.kind === 'check'
      ? 'days'
      : m.source && m.source.type !== 'manual'
        ? 'value'
        : m.kind === 'scale'
          ? 'value'
          : null
  }

  /** What a value is counted in, for the tally picker and the label. */
  function valueWordOf(m: Shape): string {
    return m.source?.type === 'finished'
      ? 'done'
      : m.kind === 'scale'
        ? 'average'
        : m.unit || 'total'
  }

  function updateRow(i: number, patch: Partial<GoalTarget>) {
    onchange(targets.map((row, j) => (j === i ? { ...row, ...patch } : row)))
  }

  function update(i: number, patch: Partial<Target>) {
    onchange(
      targets.map((row, j) => {
        if (j !== i) return row
        const next = { ...row.target, ...patch }
        // A tiny version is a fraction of the minimum: with no minimum
        // there is nothing for it to be a fraction of.
        if (next.min == null || (next.tiny != null && next.tiny >= next.min)) delete next.tiny
        return { ...row, target: next }
      }),
    )
  }

  /** Whether a target can have a tiny version: a daily amount with a minimum,
   *  and one that somebody does, not one measured off how they spoke. */
  const canTiny = (m: Shape, t: Target) =>
    !isMeasured(m) && t.min != null && t.per === 'day' && t.tally === 'value'

  /** What was typed in each row's tiny field that was not kept, and why. */
  let tinyProblem = $state<Record<number, string | undefined>>({})

  /** Set a row's tiny version, refusing one that is not below the minimum. */
  function setTiny(i: number, text: string) {
    const t = targets[i]!.target
    const n = number(text)
    if (n === undefined) return
    if (n === null || n === 0) {
      tinyProblem[i] = undefined
      update(i, { tiny: null })
    } else if (t.min != null && n >= t.min) {
      tinyProblem[i] = 'The tiny version has to be less than the minimum.'
    } else {
      tinyProblem[i] = undefined
      update(i, { tiny: n })
    }
  }

  function setBound(i: number, bound: Bound) {
    modes[i] = bound
    const t = targets[i]!.target
    const known = t.min ?? t.max ?? null
    if (bound === 'min') update(i, { min: known, max: null })
    else if (bound === 'max') update(i, { min: null, max: known })
    else update(i, { min: t.min ?? t.max ?? null, max: t.max ?? t.min ?? null })
  }

  /** Counting something else: the tally and period follow what it allows. */
  function setMetric(i: number, id: string) {
    const picked = metrics.find((m) => m.id === id)
    if (!picked) return
    const fixed = fixedTallyOf(picked)
    const row = targets[i]!
    const target = { ...row.target }
    if (fixed) target.tally = fixed
    if (isDayReading(picked)) target.per = 'day'
    delete target.tiny
    onchange(targets.map((r, j) => (j === i ? { ...r, metric: id, target } : r)))
  }

  /** An emptied field is no bound; anything else that is not a number is ignored. */
  function number(text: string): number | null | undefined {
    if (text.trim() === '') return null
    const n = Number(text)
    return Number.isFinite(n) && n >= 0 ? n : undefined
  }

  function add() {
    const first = shape ? null : offered[0]
    const m: Shape = shape ?? first ?? PLAIN
    const tally = fixedTallyOf(m) ?? 'value'
    const per = isDayReading(m) ? 'day' : 'week'
    onchange([
      ...targets,
      { metric: first?.id ?? '', target: { min: null, max: null, per, tally } },
    ])
  }

  function remove(i: number) {
    modes.splice(i, 1)
    onchange(targets.filter((_, j) => j !== i))
  }

  /**
   * The periods a target may be counted over. A reading from Health that is
   * a value of its day -- an average, a last reading, a share in range -- is
   * only ever "a day": the days of a week are not a sum of them. A target
   * that was somehow saved over another period keeps it, so the field never
   * goes blank on what it was set to.
   */
  const periodsFor = (m: Shape, t: Target): readonly Period[] =>
    isDayReading(m) ? PERIODS.filter((p) => p === 'day' || p === t.per) : PERIODS

  const PERIOD_WORDS: Record<Period, string> = {
    day: 'Day',
    week: 'Week',
    month: 'Month',
    quarter: 'Quarter',
    year: 'Year',
  }
</script>

<div class="targets">
  {#each targets as row, i (i)}
    {@const t = row.target}
    {@const m = metricOf(row)}
    {@const bound = modeOf(i)}
    {@const fixedTally = fixedTallyOf(m)}
    {@const valueWord = valueWordOf(m)}
    <div class="target">
      {#if isUnknownSource(m)}
        <span class="first word">{tracking.tracker(row.metric)?.name ?? 'A tracker'}</span>
        <IconButton
          class="drop"
          size="small"
          icon="close"
          label="Remove this target"
          onclick={() => remove(i)}
        />
        <p class="reads">{UNKNOWN_SOURCE_WORDS}.</p>
      {:else}
        {#if !shape}
          <select
            class="field first"
            aria-label="What it counts"
            value={row.metric}
            onchange={(e) => setMetric(i, e.currentTarget.value)}
          >
            {#if !offered.some((x) => x.id === row.metric)}
              <option value={row.metric} disabled={row.metric !== ''}>
                {row.metric === ''
                  ? 'Pick what to count'
                  : (tracking.tracker(row.metric)?.name ?? 'A deleted tracker')}
              </option>
            {/if}
            {#each offered as x (x.id)}<option value={x.id}>{x.name}</option>{/each}
          </select>
        {/if}
        <div class="amount" class:first={shape} class:range={bound === 'range'}>
          <select
            class="field"
            aria-label="Bound"
            value={bound}
            onchange={(e) => setBound(i, e.currentTarget.value as Bound)}
          >
            <option value="min">At least</option>
            <option value="max">At most</option>
            <option value="range">Between</option>
          </select>
          {#if bound !== 'max'}
            <input
              class="field num"
              type="number"
              min="0"
              step="any"
              aria-label={bound === 'range' ? 'At least' : 'Amount'}
              value={t.min ?? ''}
              onchange={(e) => {
                const n = number(e.currentTarget.value)
                if (n !== undefined) update(i, { min: n })
              }}
            />
          {/if}
          {#if bound === 'range'}<span class="word">and</span>{/if}
          {#if bound !== 'min'}
            <input
              class="field num"
              type="number"
              min="0"
              step="any"
              aria-label={bound === 'range' ? 'At most' : 'Amount'}
              value={t.max ?? ''}
              onchange={(e) => {
                const n = number(e.currentTarget.value)
                if (n !== undefined) update(i, { max: n })
              }}
            />
          {/if}
          {#if fixedTally}
            <span class="word">{fixedTally === 'days' ? 'days' : valueWord}</span>
          {:else}
            <select
              class="field"
              aria-label="Counted in"
              value={t.tally}
              onchange={(e) => update(i, { tally: e.currentTarget.value as Target['tally'] })}
            >
              <option value="value">{valueWord}</option>
              <option value="days">days</option>
            </select>
          {/if}
        </div>
        <IconButton
          class="drop"
          size="small"
          icon="close"
          label="Remove this target"
          onclick={() => remove(i)}
        />
        <Segmented
          label="Period"
          type="button"
          keys
          value={t.per}
          options={periodsFor(m, t).map((p) => ({ value: p, label: PERIOD_WORDS[p] }))}
          onchange={(per: Period) => update(i, { per })}
          class="period"
        />
        {#if canTiny(m, t)}
          <label class="tiny">
            <span class="word">Tiny version</span>
            <input
              class="field num"
              type="number"
              min="0"
              step="any"
              aria-label="Tiny version"
              aria-describedby="tiny-hint-{i}"
              aria-invalid={tinyProblem[i] ? 'true' : undefined}
              value={t.tiny ?? ''}
              onchange={(e) => setTiny(i, e.currentTarget.value)}
            />
            <span class="word">{m.unit}</span>
          </label>
          <p class="reads" id="tiny-hint-{i}">
            {tinyProblem[i] ??
              'Counts as kept on a hard day: 5 minutes of a 30-minute walk. Optional.'}
          </p>
        {/if}
        <!-- What a day of it is worth. A habit being built earns on a day it is
           kept; one being broken -- a drink, a cigarette -- costs on a day it
           happens, or with a daily limit, a day over it. -->
        <div class="karma">
          <span class="word">Karma</span>
          <select
            class="field"
            aria-label="Karma"
            value={row.karma == null ? '' : String(row.karma)}
            onchange={(e) => {
              const v = e.currentTarget.value
              updateRow(i, { karma: v === '' ? null : Number(v) })
            }}
          >
            <option value="">Usual ({karmaChoice(karmaDefault(row))})</option>
            {#each karmaChoices(row.karma) as k (k)}
              <option value={String(k)}>{karmaChoice(k)}</option>
            {/each}
          </select>
          <InfoTip
            label="Karma for this target"
            text="What a day you keep this earns. A minus number is what a slip costs. Usual uses Jatayu’s default."
          />
        </div>
        <!-- The sentence it will be read back as, with time in hours: typing
           "90" into a minutes field is easy to get wrong by a factor. -->
        <p class="reads">
          {#if t.min == null && t.max == null}
            Give it a number.
          {:else}
            Reads as “{describeTarget(m, t)}”.
          {/if}
        </p>
      {/if}
    </div>
  {/each}
  {#if shape || offered.length > 0}
    <button class="btn btn-sm add" type="button" onclick={add}>
      <Icon name="plus" size={13} />
      {addLabel}
    </button>
  {/if}
</div>

<style>
  .targets {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }

  /* One fixed shape whatever is chosen: what is counted, how much, over what
     time, what it is worth. Remove stands at the right of the first line. */
  .target {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: var(--sp-2);
  }
  .target > :global(*) {
    grid-column: 1 / -1;
  }
  .target > .first {
    grid-column: 1;
    grid-row: 1;
    min-width: 0;
  }
  .target :global(.drop) {
    grid-column: 2;
    grid-row: 1;
  }
  .target + .target {
    padding-top: var(--sp-3);
    border-top: 1px solid var(--border);
  }
  .target .field {
    height: var(--ctl);
    min-width: 0;
    font-size: var(--text-sm);
  }

  .amount {
    display: grid;
    grid-template-columns: auto minmax(3rem, 1fr) auto;
    align-items: center;
    gap: var(--sp-1);
  }
  .amount.range {
    grid-template-columns: auto minmax(0, 1fr) auto minmax(0, 1fr) auto;
  }
  .amount .field {
    width: 100%;
    padding-left: var(--sp-2);
  }
  .num {
    padding-right: var(--sp-2);
    font-variant-numeric: tabular-nums;
  }
  .target :global(.period .seg-opt) {
    padding: 0 var(--sp-1);
  }

  .tiny,
  .karma {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .tiny .field {
    width: 6rem;
  }
  .karma .field {
    flex: 1;
    width: auto;
  }

  .word {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }

  .reads {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }

  .add {
    align-self: flex-start;
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  :global([data-phone]) .target .field {
    height: 44px;
    font-size: var(--text-md);
  }
  :global([data-phone]) .target :global(.seg-opt) {
    min-height: 40px;
  }
  :global([data-phone]) .add {
    min-height: 44px;
  }
  :global([data-phone]) .word,
  :global([data-phone]) .reads {
    font-size: var(--text-sm);
  }
</style>
