<script lang="ts">
  // A night as a hypnogram: time runs across, and each stage has a lane, awake
  // at the top and deep at the bottom, so how often the night came up and how
  // far down it went are read from the shape before any figure is.

  import { durationText, SLEEP_STAGE_COLORS, stageName } from '../../lib/health/health'
  import type { SleepStage } from '../../lib/types'

  interface Props {
    /** The stages in order with their minutes, as `sleepStrip` gives them. */
    strip: { stage: SleepStage; min: number }[]
    /** Read out in place of the picture. */
    label: string
  }

  const { strip, label }: Props = $props()

  const HEIGHT = 92
  const BLOCK = 12
  /** A minute awake is still an awakening: never thinner than this. */
  const LEAST = 3

  /** A night with no stages known is only "asleep", drawn where core is. */
  const LANE: Record<SleepStage, number> = {
    inBed: 0,
    awake: 0,
    rem: 1,
    core: 2,
    asleep: 2,
    deep: 3,
  }
  const top = (stage: SleepStage) => (LANE[stage] * (HEIGHT - BLOCK)) / 3

  let width = $state(0)

  const blocks = $derived.by(() => {
    const total = strip.reduce((sum, s) => sum + s.min, 0)
    if (width <= 0 || total <= 0) return []
    let before = 0
    return strip.map((s) => {
      const start = (before / total) * width
      before += s.min
      const wide = Math.max(LEAST, (s.min / total) * width)
      return {
        ...s,
        x: Math.max(0, Math.min(start, width - wide)),
        wide,
        y: top(s.stage),
      }
    })
  })
</script>

<div
  class="hypnogram"
  style="height: {HEIGHT}px"
  role="img"
  aria-label={label}
  bind:clientWidth={width}
>
  <svg {width} height={HEIGHT} viewBox="0 0 {width || 1} {HEIGHT}">
    <!-- The steps first, so the blocks lie over their ends. -->
    {#each blocks as b, i (i)}
      {@const last = blocks[i - 1]}
      {#if last && last.y !== b.y}
        <line x1={b.x} x2={b.x} y1={last.y + BLOCK / 2} y2={b.y + BLOCK / 2} />
      {/if}
    {/each}
    {#each blocks as b, i (i)}
      <g>
        <title>{stageName(b.stage)}: {durationText(b.min)}</title>
        <!-- The whole height answers the pointer: a thin block is hard to hit. -->
        <rect class="hit" x={b.x} y="0" width={b.wide} height={HEIGHT} />
        <rect
          x={b.x}
          y={b.y}
          width={b.wide}
          height={BLOCK}
          rx={Math.min(4, b.wide / 2)}
          style="fill: {SLEEP_STAGE_COLORS[b.stage]}"
        />
      </g>
    {/each}
  </svg>
</div>

<style>
  /* The drawing is out of the flow, so a width once measured never holds the
     card wider than it should be. */
  .hypnogram {
    position: relative;
    width: 100%;
    min-width: 0;
    overflow: hidden;
  }
  svg {
    position: absolute;
    top: 0;
    left: 0;
    display: block;
  }
  line {
    stroke: var(--border-strong);
    stroke-width: 1;
  }
  .hit {
    fill: transparent;
  }
</style>
