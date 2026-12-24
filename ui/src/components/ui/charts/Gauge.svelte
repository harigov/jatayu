<script lang="ts">
  // One score out of a known whole, as three quarters of a circle with the
  // figure in the middle: readiness, a sleep score. For the one score a card
  // is about; several of them side by side are `StatTile`s.

  interface Props {
    /** `0..=1`, or null where there is nothing to say yet. */
    value: number | null
    /** Written in the middle: "68". */
    figure: string
    /** Under it: "Readiness". */
    label?: string
    color?: string
    /** Across, in pixels. */
    size?: number
  }

  const { value, figure, label, color = 'var(--fg)', size = 128 }: Props = $props()

  const WIDTH = 11
  const r = $derived(size / 2 - WIDTH / 2 - 1)
  const round = $derived(2 * Math.PI * r)
  const share = $derived(Math.min(1, Math.max(0, value ?? 0)))

  /** The largest step of the type the figure fits inside the ring at: a digit
   *  is about six tenths of its size wide. */
  const STEPS = [
    ['3xl', 34],
    ['2xl', 28],
    ['xl', 24],
    ['lg', 20],
  ] as const
  const room = $derived((size - 2 * WIDTH - 12) / (figure.length * 0.6))
  const step = $derived(STEPS.find(([, px]) => px <= room)?.[0] ?? 'md')
</script>

<span class="gauge" style="--c: {color}; width: {size}px; height: {size}px">
  <svg width={size} height={size} viewBox="0 0 {size} {size}" aria-hidden="true">
    <g transform="rotate(135 {size / 2} {size / 2})">
      <circle
        class="track"
        cx={size / 2}
        cy={size / 2}
        {r}
        stroke-width={WIDTH}
        stroke-dasharray="{round * 0.75} {round}"
      />
      {#if share > 0}
        <circle
          class="fill"
          cx={size / 2}
          cy={size / 2}
          {r}
          stroke-width={WIDTH}
          stroke-dasharray="{round * 0.75 * share} {round}"
        />
      {/if}
    </g>
  </svg>
  <span class="words">
    <span class="figure" style="font-size: var(--text-{step})">{figure}</span>
    {#if label}<span class="label">{label}</span>{/if}
  </span>
</span>

<style>
  .gauge {
    position: relative;
    display: inline-grid;
    flex: none;
    place-items: center;
  }
  svg {
    position: absolute;
    inset: 0;
  }
  circle {
    fill: none;
    stroke-linecap: round;
  }
  .track {
    stroke: var(--chart-track);
  }
  .fill {
    stroke: var(--c);
  }
  .words {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
  }
  .figure {
    color: var(--fg);
    font-weight: 600;
    line-height: 1.1;
    letter-spacing: -0.02em;
  }
  .label {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
</style>
