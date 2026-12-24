<script lang="ts">
  // A level over time, as a line with a soft wash under it, and a quieter
  // dashed one to compare it against.
  //
  // The x axis is the date, so a weekend without a price is its own width
  // rather than a kink. Only the highest point and the last are labelled;
  // everything else is read with the crosshair -- pointer, finger or arrow
  // keys. There is no value axis to read: the two labels and the reading are
  // the scale.
  //
  // With `compare`, the x axis covers both series, so one that runs to the
  // month's end draws past where the other has reached.

  import { dateFormat } from '../../../lib/format'
  import { startOfDay } from '../../../lib/time'

  interface Point {
    day: string
    value: number
  }

  interface Props {
    points: Point[]
    color?: string
    height?: number
    format: (v: number) => string
    compare?: Point[]
    compareLabel?: string
    baseline?: 'zero' | 'fit'
    label: string
  }

  const {
    points,
    color = 'var(--app-money)',
    height = 140,
    format,
    compare = [],
    compareLabel = 'Before',
    baseline = 'fit',
    label,
  }: Props = $props()

  const uid = $props.id()
  /** Room for the labels over the line. */
  const TOP = 18
  const PAD = 4

  let width = $state(0)
  let active = $state<string | null>(null)

  const W = $derived(Math.max(120, width || 320))
  const bottom = $derived(TOP + height)

  /** Every day either series has, in order: what the crosshair steps along. */
  const days = $derived([...new Set([...points, ...compare].map((p) => p.day))].sort())
  const mine = $derived(new Map(points.map((p) => [p.day, p.value])))
  const theirs = $derived(new Map(compare.map((p) => [p.day, p.value])))

  const time = (day: string) => startOfDay(day).getTime()
  const from = $derived(days.length ? time(days[0]!) : 0)
  const span = $derived(days.length ? time(days[days.length - 1]!) - from : 0)

  const range = $derived.by(() => {
    const all = [...points, ...compare].map((p) => p.value)
    let lo = all.reduce((a, b) => Math.min(a, b), Infinity)
    let hi = all.reduce((a, b) => Math.max(a, b), -Infinity)
    if (!Number.isFinite(lo)) return { lo: 0, hi: 1 }
    if (baseline === 'zero') {
      lo = Math.min(0, lo)
      hi = Math.max(0, hi)
      return { lo, hi: hi === lo ? lo + 1 : hi }
    }
    // Never stretched over less than a fiftieth of its own level, or a week
    // of a few cents' change would read as a swing.
    const least = Math.max(1, Math.abs(hi) * 0.02)
    if (hi - lo < least) {
      const mid = (lo + hi) / 2
      lo = mid - least / 2
      hi = mid + least / 2
    }
    const pad = (hi - lo) * 0.1
    return { lo: lo - pad, hi: hi + pad }
  })

  const x = (day: string) => (span > 0 ? PAD + ((time(day) - from) / span) * (W - PAD * 2) : W / 2)
  const y = (v: number) => TOP + (1 - (v - range.lo) / (range.hi - range.lo)) * height

  function path(list: Point[]): string {
    return list
      .map((p, i) => `${i ? 'L' : 'M'}${x(p.day).toFixed(1)},${y(p.value).toFixed(1)}`)
      .join('')
  }

  const sorted = $derived([...points].sort((a, b) => a.day.localeCompare(b.day)))
  const line = $derived(path(sorted))
  const other = $derived(path([...compare].sort((a, b) => a.day.localeCompare(b.day))))
  /** Where the wash ends: zero where zero is on the chart, else the floor. */
  const floor = $derived(range.lo < 0 && range.hi > 0 ? y(0) : range.hi <= 0 ? TOP : bottom)
  const area = $derived(
    sorted.length > 1
      ? `${line}L${x(sorted[sorted.length - 1]!.day).toFixed(1)},${floor}L${x(sorted[0]!.day).toFixed(1)},${floor}Z`
      : '',
  )

  const last = $derived(sorted[sorted.length - 1])
  const peak = $derived(
    sorted.reduce<Point | null>((best, p) => (!best || p.value > best.value ? p : best), null),
  )
  /** The peak is named when it says something the last point does not. */
  const namePeak = $derived(
    !!peak && !!last && peak.value !== last.value && Math.abs(x(peak.day) - x(last.day)) > 80,
  )
  const anchor = (px: number) => (px < 50 ? 'start' : px > W - 50 ? 'end' : 'middle')

  const long = $derived(span > 330 * 86_400_000)
  function when(day: string): string {
    return dateFormat({
      day: 'numeric',
      month: 'short',
      ...(long ? { year: 'numeric' as const } : {}),
    }).format(startOfDay(day))
  }

  const reading = $derived.by(() => {
    if (active === null) return null
    const a = mine.get(active)
    const b = theirs.get(active)
    const parts = [when(active)]
    if (a !== undefined) parts.push(format(a))
    if (b !== undefined) parts.push(`${compareLabel}: ${format(b)}`)
    return { day: active, a, b, text: parts.join(' · ') }
  })

  function nearest(e: PointerEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const at = e.clientX - box.left
    let best: string | null = null
    let gap = Infinity
    for (const day of days) {
      const d = Math.abs(x(day) - at)
      if (d < gap) {
        best = day
        gap = d
      }
    }
    active = best
  }

  function key(e: KeyboardEvent) {
    const n = days.length
    if (n === 0) return
    const at = active === null ? n - 1 : days.indexOf(active)
    let next: number
    if (e.key === 'ArrowRight') next = Math.min(n - 1, at + 1)
    else if (e.key === 'ArrowLeft') next = Math.max(0, at - 1)
    else if (e.key === 'Home') next = 0
    else if (e.key === 'End') next = n - 1
    else return
    e.preventDefault()
    active = days[next] ?? null
  }

  function focused(e: FocusEvent) {
    if (active === null && (e.currentTarget as HTMLElement).matches(':focus-visible')) {
      active = last?.day ?? null
    }
  }
</script>

{#if points.length === 0}
  <p class="none">Nothing to show yet.</p>
{:else}
  <div class="chart" style="--c: {color}" bind:clientWidth={width}>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      class="stage"
      role="group"
      tabindex="0"
      aria-label="{label}. {last
        ? `${format(last.value)} on ${when(last.day)}.`
        : ''} Arrow keys read other days."
      onpointerdown={nearest}
      onpointermove={nearest}
      onpointerleave={(e) => {
        // A finger lifting is not a pointer leaving: what it read stays.
        if (e.pointerType !== 'touch') active = null
      }}
      onkeydown={key}
      onfocus={focused}
      onblur={() => (active = null)}
    >
      <svg viewBox="0 0 {W} {bottom + 1}" width="100%" height={bottom + 1} aria-hidden="true">
        <defs>
          <linearGradient id="{uid}-wash" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" style="stop-color: var(--c); stop-opacity: 0.22" />
            <stop offset="1" style="stop-color: var(--c); stop-opacity: 0.02" />
          </linearGradient>
        </defs>
        <line x1="0" x2={W} y1={bottom} y2={bottom} class="axis" />
        {#if range.lo < 0 && range.hi > 0}
          <line x1="0" x2={W} y1={y(0)} y2={y(0)} class="axis" />
        {/if}
        {#if area}<path d={area} class="wash" fill="url(#{uid}-wash)" />{/if}
        {#if other}<path d={other} class="other" />{/if}
        {#if sorted.length > 1}<path d={line} class="trace" pathLength="1" />{/if}

        {#if last}
          <circle cx={x(last.day)} cy={y(last.value)} r="3.5" class="end" />
          {#if active === null}
            <text x={x(last.day)} y={y(last.value) - 8} text-anchor={anchor(x(last.day))}
              >{format(last.value)}</text
            >
          {/if}
        {/if}
        {#if namePeak && peak && active === null}
          <text x={x(peak.day)} y={y(peak.value) - 6} text-anchor={anchor(x(peak.day))}
            >{format(peak.value)}</text
          >
        {/if}

        {#if reading}
          {@const at = x(reading.day)}
          <line x1={at} x2={at} y1={TOP} y2={bottom} class="guide" />
          {#if reading.b !== undefined}
            <circle cx={at} cy={y(reading.b)} r="3.5" class="here there" />
          {/if}
          {#if reading.a !== undefined}
            <circle cx={at} cy={y(reading.a)} r="4.5" class="here" />
          {/if}
        {/if}
      </svg>
    </div>
    <div class="foot">
      {#if reading}
        <span class="read">{reading.text}</span>
      {:else}
        <span>{when(days[0]!)}</span>
        {#if compare.length > 0}
          <span class="key"><i></i>{compareLabel}</span>
        {/if}
        <span>{when(days[days.length - 1]!)}</span>
      {/if}
    </div>
    <span class="sr" aria-live="polite">{reading?.text ?? ''}</span>
  </div>
{/if}

<style>
  .chart {
    position: relative;
    min-width: 0;
  }
  .stage {
    border-radius: var(--radius-sm);
    touch-action: pan-y;
  }
  svg {
    display: block;
    overflow: visible;
  }
  text {
    fill: var(--fg-muted);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .axis {
    stroke: var(--border);
    stroke-width: 1;
  }
  .trace,
  .other {
    fill: none;
    stroke-linejoin: round;
    stroke-linecap: round;
  }
  .trace {
    stroke: var(--c);
    stroke-width: 2;
    stroke-dasharray: 1;
    animation: draw 0.8s var(--ease);
  }
  .other {
    stroke: var(--fg-faint);
    stroke-width: 1.5;
    stroke-dasharray: 4 3;
  }
  .wash {
    animation: appear 0.8s var(--ease);
  }
  .end {
    fill: var(--c);
    stroke: var(--surface);
    stroke-width: 2;
  }
  .guide {
    stroke: var(--fg-faint);
    stroke-width: 1;
  }
  .here {
    fill: var(--surface);
    stroke: var(--c);
    stroke-width: 2;
  }
  .here.there {
    stroke: var(--fg-muted);
  }
  .foot {
    display: flex;
    justify-content: space-between;
    gap: var(--sp-2);
    padding-top: var(--sp-1);
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .read {
    flex: 1;
    color: var(--fg);
    font-weight: 600;
    text-align: center;
  }
  .key {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--fg-subtle);
  }
  .key i {
    width: 14px;
    border-top: 2px dashed var(--fg-faint);
  }
  .none {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  @keyframes draw {
    from {
      stroke-dashoffset: 1;
    }
  }
  @keyframes appear {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .trace,
    .wash {
      animation: none;
    }
  }
</style>
