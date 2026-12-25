<script lang="ts">
  // A clock drawn as a ring that empties.

  let {
    left,
    color,
    figure,
    note = '',
  }: {
    /** How much of the time is left, 0 to 1. */
    left: number
    color: string
    figure: string
    note?: string
  } = $props()

  const R = 122
  const AROUND = 2 * Math.PI * R
</script>

<div class="ring" role="timer">
  <svg viewBox="0 0 260 260" aria-hidden="true">
    <circle class="track" cx="130" cy="130" r={R} />
    {#if left > 0}
      <circle
        cx="130"
        cy="130"
        r={R}
        stroke={color}
        stroke-linecap="round"
        stroke-dasharray="{AROUND * Math.min(left, 1)} {AROUND}"
      />
    {/if}
  </svg>
  <div class="in">
    <b>{figure}</b>
    {#if note}<small>{note}</small>{/if}
  </div>
</div>

<style>
  .ring {
    position: relative;
    width: min(220px, 100%);
    aspect-ratio: 1;
    margin: var(--sp-4) auto;
  }
  :global([data-phone]) .ring {
    width: min(260px, 100%);
    margin-block: auto;
  }
  svg {
    display: block;
    width: 100%;
    rotate: -90deg;
  }
  circle {
    fill: none;
    stroke-width: 10;
  }
  .track {
    stroke: var(--bg-active);
  }
  .in {
    position: absolute;
    inset: 0;
    display: grid;
    place-content: center;
    text-align: center;
  }
  b {
    font-size: 60px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.02em;
    line-height: var(--leading-tight);
  }
  small {
    color: var(--fg-subtle);
    font-size: var(--text-base);
  }
</style>
