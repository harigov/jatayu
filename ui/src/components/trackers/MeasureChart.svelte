<script lang="ts">
  // Events as dots, each where it happened in time, and a line or two for
  // what they come to.
  //
  // Not `HealthLine`, whose line is the data: here every dot is one meeting
  // with its own conditions and its own note behind it, several can share a
  // day, and the line is a summary handed in as separate runs. Nothing joins
  // one run to the next, which is how a change in the way something was
  // measured shows: as a gap, never a line across. Each run is smoothed
  // without overshooting its readings, and washed underneath.
  //
  // One hue, the subject's own. The dots are quieter than the line and carry a
  // ring of surface where they overlap, the latest end of the line is marked,
  // and the legend says which is which.
  // The point under the pointer is read out below the chart, not in a floating
  // box, so it can be read on a phone, where a first tap chooses a dot and a
  // second opens it, and a finger drawn along the chart reads each in turn.

  import { dateFormat } from '../../lib/format'
  import { formatMeasure, formatChange } from '../../lib/trackers/measures'
  import { curve, underCurve } from '../../lib/ui/curve'
  import { scrub } from '../../lib/ui/scrub'

  export interface ChartDot {
    /** When it was, in milliseconds. */
    t: number
    value: number
    /** When, what and what was true: the whole readout. */
    words: string
    /** Offered as a button and on a click, where there is something to open. */
    open?: () => void
  }

  interface Props {
    dots: ChartDot[]
    runs?: { t: number; value: number }[][]
    /** The window drawn, in milliseconds. */
    from: number
    to: number
    unit?: string
    color?: string
    height?: number
    /** Values are differences from a usual level: draw nought, and sign them. */
    difference?: boolean
    dotName?: string
    lineName?: string
    /** What the whole chart is, for a screen reader. */
    label: string
  }

  const {
    dots,
    runs = [],
    from,
    to,
    unit = '',
    color = 'var(--app-calendar)',
    height = 140,
    difference = false,
    dotName = 'A meeting',
    lineName = '',
    label,
  }: Props = $props()

  const uid = $props.id()
  const PAD = 10
  const AXIS = 20

  let width = $state(480)
  let active = $state<number | null>(null)

  const W = $derived(Math.max(160, width))
  const sorted = $derived([...dots].sort((a, b) => a.t - b.t))
  const span = $derived(Math.max(1, to - from))

  const range = $derived.by(() => {
    const values = [...sorted.map((d) => d.value), ...runs.flatMap((r) => r.map((p) => p.value))]
    if (difference) values.push(0)
    let lo = Math.min(...values)
    let hi = Math.max(...values)
    if (!Number.isFinite(lo)) [lo, hi] = [0, 1]
    // Never stretched over less than a sliver of its own level, or three
    // meetings a word apart would fill the whole height.
    const least = Math.max(Math.abs(lo), Math.abs(hi)) * 0.08 || 1
    if (hi - lo < least) {
      const mid = (lo + hi) / 2
      lo = mid - least / 2
      hi = mid + least / 2
    }
    const pad = (hi - lo) * 0.1
    return { lo: lo - pad, hi: hi + pad }
  })

  const ticks = $derived.by(() => {
    const raw = (range.hi - range.lo) / 3
    const mag = 10 ** Math.floor(Math.log10(raw))
    const step = [1, 2, 5, 10].map((n) => n * mag).find((s) => s >= raw) ?? mag * 10
    const out: number[] = []
    for (let k = Math.ceil(range.lo / step); k * step <= range.hi; k++) out.push(k * step)
    return out
  })

  const say = (v: number) => (difference ? formatChange(v, '') : formatMeasure(v, ''))
  const gutter = $derived(Math.max(1, ...ticks.map((t) => say(t).length)) * 7 + 8)
  const plotW = $derived(Math.max(40, W - gutter - 8))

  const x = (t: number) => gutter + ((t - from) / span) * plotW
  const y = (v: number) => PAD + height * (1 - (v - range.lo) / (range.hi - range.lo))

  const lines = $derived(runs.map((r) => r.map((p) => ({ x: x(p.t), y: y(p.value) }))))
  const long = $derived(lines.filter((r) => r.length > 1))
  const lone = $derived(lines.filter((r) => r.length === 1).map((r) => r[0]!))
  /** Where the line has got to. */
  const end = $derived(lines[lines.length - 1]?.at(-1) ?? null)

  // Over most of a year the two ends read as days apart without their years.
  const day = (t: number) =>
    dateFormat(
      to - from > 300 * 86_400_000
        ? { day: 'numeric', month: 'short', year: 'numeric' }
        : { day: 'numeric', month: 'short' },
    ).format(new Date(t))

  const chosen = $derived(active === null ? null : (sorted[active] ?? null))

  // What was on screen changed under the choice: nothing is chosen.
  $effect(() => {
    void dots
    active = null
  })

  let stage = $state<HTMLElement | null>(null)

  /** The dot nearest the pointer, if it is within reach of one. */
  function nearest(cx: number, cy: number): number | null {
    if (!stage) return null
    const box = stage.getBoundingClientRect()
    const px = cx - box.left
    const py = cy - box.top
    let best: number | null = null
    let reach = 28
    sorted.forEach((d, i) => {
      const away = Math.hypot(x(d.t) - px, y(d.value) - py)
      if (away < reach) {
        best = i
        reach = away
      }
    })
    return best
  }

  /** The dot nearest across, for a finger drawn along the chart. */
  function across(cx: number): number | null {
    if (!stage) return null
    const px = cx - stage.getBoundingClientRect().left
    let best: number | null = null
    let reach = Infinity
    sorted.forEach((d, i) => {
      const away = Math.abs(x(d.t) - px)
      if (away < reach) {
        best = i
        reach = away
      }
    })
    return best
  }

  // A finger has no hover: its first tap on a dot reads it, its second opens.
  let touched = false
  let before: number | null = null

  function down(e: PointerEvent) {
    touched = e.pointerType !== 'mouse'
    before = active
  }

  function read(cx: number, cy: number, e: PointerEvent) {
    // The readout under the chart is not the chart.
    if (!(e.target instanceof Node) || !stage?.contains(e.target)) return
    active = nearest(cx, cy) ?? (e.pointerType === 'touch' ? across(cx) : null)
  }

  /** A press elsewhere puts a finger's reading away. A mouse leaving does not:
   *  what it chose stays, to be opened from under the chart. */
  function clear() {
    if (touched) active = null
  }

  function click(e: MouseEvent) {
    if (active === null) return
    if (touched && (before !== active || nearest(e.clientX, e.clientY) !== active)) return
    sorted[active]?.open?.()
  }

  function key(e: KeyboardEvent) {
    const n = sorted.length
    if (n === 0) return
    // With nothing chosen yet, an arrow starts at the latest.
    if (e.key === 'ArrowRight') active = active === null ? n - 1 : Math.min(n - 1, active + 1)
    else if (e.key === 'ArrowLeft') active = active === null ? n - 1 : Math.max(0, active - 1)
    else if (e.key === 'Home') active = 0
    else if (e.key === 'End') active = n - 1
    else if (e.key === 'Enter' && active !== null) sorted[active]?.open?.()
    else return
    e.preventDefault()
  }
</script>

<!-- `scrub` is on the whole of it, not the plot alone, so that pressing “Open
     its note” is not a press elsewhere that takes the note away. -->
<div class="chart" style="--c: {color}" bind:clientWidth={width} use:scrub={{ read, clear }}>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="stage"
    bind:this={stage}
    class:pointing={!!chosen?.open}
    role="group"
    tabindex="0"
    aria-label="{label}. {sorted.length} shown, arrow keys move between them, Enter opens one"
    onpointerdown={down}
    onclick={click}
    onkeydown={key}
  >
    <svg
      viewBox="0 0 {W} {PAD + height + AXIS}"
      width="100%"
      height={PAD + height + AXIS}
      aria-hidden="true"
      focusable="false"
    >
      <defs>
        <linearGradient
          id="{uid}-wash"
          gradientUnits="userSpaceOnUse"
          x1="0"
          y1={PAD}
          x2="0"
          y2={PAD + height}
        >
          <stop class="near" offset="0" />
          <stop class="far" offset="1" />
        </linearGradient>
      </defs>
      {#each ticks as t (t)}
        <line x1={gutter} x2={gutter + plotW} y1={y(t)} y2={y(t)} class="grid" />
        <text x={gutter - 6} y={y(t) + 4} text-anchor="end" class="t">{say(t)}</text>
      {/each}
      {#if difference}
        <line x1={gutter} x2={gutter + plotW} y1={y(0)} y2={y(0)} class="usual" />
      {/if}

      {#each long as run, i (i)}
        <path d={underCurve(run, PAD + height)} fill="url(#{uid}-wash)" />
      {/each}
      {#each sorted as d, i (i)}
        <circle cx={x(d.t)} cy={y(d.value)} r="3" class="dot" />
      {/each}
      {#each long as run, i (i)}<path d={curve(run)} class="viz-line" />{/each}
      {#each lone as p, i (i)}
        <line x1={p.x - 5} x2={p.x + 5} y1={p.y} y2={p.y} class="viz-line" />
      {/each}
      {#if end}
        <circle cx={end.x} cy={end.y} r="9" class="viz-glow" />
        <circle cx={end.x} cy={end.y} r="4.5" class="viz-end" />
      {/if}
      {#if chosen}
        <circle cx={x(chosen.t)} cy={y(chosen.value)} r="6" class="here" />
      {/if}

      <text x={gutter} y={PAD + height + 15} class="t">{day(from)}</text>
      <text x={gutter + plotW} y={PAD + height + 15} text-anchor="end" class="t">
        {day(to - 1)}
      </text>
    </svg>
  </div>

  <div class="readout" aria-live="polite">
    {#if chosen}
      <span>{chosen.words}</span>
      {#if chosen.open}
        <button class="open" onclick={() => chosen.open?.()}>Open its note</button>
      {/if}
    {:else}
      <span class="legend"><i class="key dotkey"></i>{dotName}</span>
      {#if lineName}
        <span class="legend"><i class="key linekey"></i>{lineName}</span>
      {/if}
      {#if difference}
        <span class="legend">{unit} from your usual</span>
      {:else if unit}
        <span class="legend">in {unit}</span>
      {/if}
    {/if}
  </div>
</div>

<style>
  .chart {
    min-width: 0;
  }
  .stage {
    border-radius: var(--radius-sm);
  }
  .stage.pointing {
    cursor: pointer;
  }
  svg {
    display: block;
    width: 100%;
    overflow: visible;
  }
  .t {
    fill: var(--fg-subtle);
    font-size: var(--text-2xs);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  .grid {
    stroke: var(--border);
    stroke-width: 1;
  }
  .usual {
    stroke: var(--border-strong);
    stroke-width: 1;
    stroke-dasharray: 4 3;
  }
  .near {
    stop-color: var(--c);
    stop-opacity: 0.22;
  }
  .far {
    stop-color: var(--c);
    stop-opacity: 0;
  }
  .dot {
    fill: color-mix(in oklab, var(--c) 42%, var(--card));
    stroke: var(--card);
    stroke-width: 1;
  }
  .here {
    fill: var(--c);
    stroke: var(--card);
    stroke-width: 2;
  }
  .readout {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1) var(--sp-3);
    min-height: 2.4em;
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .legend {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    color: var(--fg-subtle);
  }
  .key {
    display: inline-block;
  }
  .dotkey {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: color-mix(in oklab, var(--c) 42%, var(--card));
  }
  .linekey {
    width: 14px;
    height: 2.5px;
    border-radius: var(--radius-pill);
    background: var(--c);
  }
  .open {
    color: var(--fg);
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  /* Room for the two or three lines a chosen dot takes, so that choosing one
     hardly moves what is below. The button's target reaches past its line. */
  :global([data-phone]) .readout {
    min-height: 4.5em;
    align-content: flex-start;
    font-size: var(--text-sm);
  }
  :global([data-phone]) .open {
    min-height: 44px;
    margin-block: -12px;
  }
</style>
