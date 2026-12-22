<script lang="ts">
  // Two amounts side by side for each month: what came in beside what went
  // out, from one baseline. The first is the theme's green and the second the
  // neutral text colour, as Money's reports draw them: apart by lightness as
  // well as hue, and always in that order.

  interface Group {
    id: string
    /** Under the columns. Short. */
    label: string
    /** In the reading: "November 2026". */
    title: string
    a: number
    b: number
  }

  interface Props {
    groups: Group[]
    aLabel: string
    bLabel: string
    format: (v: number) => string
    height?: number
    label: string
  }

  const { groups, aLabel, bLabel, format, height = 110, label }: Props = $props()

  const ceiling = $derived(Math.max(1, ...groups.flatMap((g) => [g.a, g.b])))
  const last = $derived(groups[groups.length - 1])
  let picked = $state<string | null>(null)
  const shown = $derived(groups.find((g) => g.id === picked) ?? last)

  const tall = (v: number) => (v > 0 ? `max(2px, ${(v / ceiling) * 100}%)` : '0')
  const say = (g: Group) =>
    `${g.title}: ${aLabel.toLowerCase()} ${format(g.a)}, ${bLabel.toLowerCase()} ${format(g.b)}`
</script>

{#if groups.length === 0}
  <p class="none">Nothing to show yet.</p>
{:else}
  <div class="chart">
    <div class="legend" aria-hidden="true">
      <span><i class="a"></i>{aLabel}</span>
      <span><i class="b"></i>{bLabel}</span>
    </div>
    <div class="plot" style="height: {height}px" role="group" aria-label={label}>
      {#each groups as g (g.id)}
        <button
          class="slot"
          class:on={picked === g.id}
          aria-label={say(g)}
          title={say(g)}
          onpointerenter={() => (picked = g.id)}
          onpointerleave={(e) => {
            if (e.pointerType !== 'touch') picked = null
          }}
          onfocus={() => (picked = g.id)}
          onblur={() => (picked = null)}
          onclick={() => (picked = g.id)}
        >
          <span class="bar a" style="height: {tall(g.a)}"></span>
          <span class="bar b" style="height: {tall(g.b)}"></span>
        </button>
      {/each}
    </div>
    <div class="axis" aria-hidden="true">
      {#each groups as g, i (g.id)}
        <!-- Every other month is named where twelve would run together. -->
        <span class:skip={groups.length > 8 && (groups.length - 1 - i) % 2 === 1}>{g.label}</span>
      {/each}
    </div>
    {#if shown}<p class="read" aria-live="polite">{say(shown)}</p>{/if}
  </div>
{/if}

<style>
  .chart {
    --a: color-mix(in oklab, var(--aqi-1) 82%, var(--fg));
    --b: var(--fg-muted);
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
  }
  .legend {
    display: flex;
    gap: var(--sp-3);
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .legend span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  i {
    width: 8px;
    height: 8px;
    border-radius: 2px;
  }
  i.a,
  .bar.a {
    background: var(--a);
  }
  i.b,
  .bar.b {
    background: var(--b);
  }
  .plot {
    display: flex;
    gap: 2px;
    border-bottom: 1px solid var(--border);
  }
  .slot {
    display: flex;
    flex: 1 1 0;
    justify-content: center;
    align-items: flex-end;
    gap: 2px;
    min-width: 0;
    height: 100%;
    padding: 0 1px;
    border: 0;
    background: none;
    cursor: default;
  }
  .slot.on {
    background: var(--bg-hover);
  }
  .bar {
    flex: 1 1 0;
    max-width: 10px;
    border-radius: 4px 4px 0 0;
    animation: rise 0.5s var(--ease);
    transform-origin: bottom;
  }
  .axis {
    display: flex;
    gap: 2px;
    color: var(--fg-faint);
    font-size: var(--text-xs);
  }
  .axis span {
    flex: 1 1 0;
    min-width: 0;
    text-align: center;
    white-space: nowrap;
  }
  .axis .skip {
    visibility: hidden;
  }
  .read {
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .none {
    margin: 0;
    color: var(--fg-faint);
    font-size: var(--text-sm);
  }
  @keyframes rise {
    from {
      transform: scaleY(0);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .bar {
      animation: none;
    }
  }
</style>
