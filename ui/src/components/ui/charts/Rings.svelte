<script lang="ts">
  // How far along each of a few goals is, as rings one inside the other: a
  // day's movement, a day's food. Each closes at its goal, and going past it
  // is a closed ring, which is what the shape is for.
  //
  // For goals of one kind that are met together, three or four at most, and
  // always with the list beside it that names each and says its figures: the
  // rings are the glance and the list is the reading. A share of a whole is
  // `ShareBar`, never this.

  interface Ring {
    id: string
    /** `0..=1` of its goal; more is a full ring. */
    value: number
    color: string
  }

  interface Props {
    /** The outermost first. */
    rings: Ring[]
    /** Across, in pixels. */
    size?: number
    /** Read out in place of the picture. */
    label: string
  }

  const { rings, size = 144, label }: Props = $props()

  const uid = $props.id()
  const GAP = 3
  /** The rings take the outer two thirds between them, whatever their number. */
  const width = $derived(Math.min(15, (size * 0.33) / Math.max(1, rings.length) - GAP / 2))
  const drawn = $derived(
    rings.map((ring, i) => {
      const r = size / 2 - width / 2 - i * (width + GAP)
      const round = 2 * Math.PI * r
      return { ...ring, r, round, share: Math.min(1, Math.max(0, ring.value)) }
    }),
  )
</script>

<svg
  class="rings"
  width={size}
  height={size}
  viewBox="0 0 {size} {size}"
  role="img"
  aria-label={label}
>
  {#each drawn as ring, i (ring.id)}
    <g style="--c: {ring.color}" transform="rotate(-90 {size / 2} {size / 2})">
      <defs>
        <linearGradient id="{uid}-{i}" x1="0" y1="0" x2="1" y2="1">
          <stop class="near" offset="0" />
          <stop class="far" offset="1" />
        </linearGradient>
      </defs>
      <circle class="track" cx={size / 2} cy={size / 2} r={ring.r} stroke-width={width} />
      {#if ring.share > 0}
        <circle
          class="fill"
          cx={size / 2}
          cy={size / 2}
          r={ring.r}
          stroke-width={width}
          stroke="url(#{uid}-{i})"
          stroke-dasharray="{ring.share * ring.round} {ring.round}"
          style="--round: {ring.round}"
        />
      {/if}
    </g>
  {/each}
</svg>

<style>
  .rings {
    display: block;
    flex: none;
    max-width: 100%;
  }
  circle {
    fill: none;
  }
  .track {
    stroke: color-mix(in oklab, var(--c) 16%, transparent);
  }
  .fill {
    stroke-linecap: round;
    animation: close 0.9s var(--ease);
  }
  .near {
    stop-color: color-mix(in oklab, var(--c) 82%, #fff);
  }
  .far {
    stop-color: var(--c);
  }
  @keyframes close {
    from {
      stroke-dasharray: 0 var(--round);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .fill {
      animation: none;
    }
  }
</style>
