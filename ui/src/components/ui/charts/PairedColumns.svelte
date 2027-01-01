<script lang="ts">
  // Two amounts side by side for each month: what came in beside what went
  // out, from one baseline. The first is Money's own colour and the second the
  // neutral one: apart by lightness as well as hue, and always in that order.

  import { phone } from '../../../lib/phone/phone.svelte'
  import { scrub } from '../../../lib/ui/scrub'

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

  /** The month under a finger that is dragged along the plot. */
  function read(x: number, e: PointerEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const at = Math.floor(((x - box.left) / box.width) * groups.length)
    picked = groups[Math.max(0, Math.min(groups.length - 1, at))]?.id ?? null
  }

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
    <div
      class="plot"
      style="height: {height}px"
      role="group"
      aria-label={label}
      use:scrub={{
        read: (x, _y, e) => read(x, e),
        clear: () => (picked = null),
        disabled: !phone.on,
      }}
    >
      {#each groups as g (g.id)}
        <button
          class="slot"
          class:on={picked === g.id}
          aria-label={say(g)}
          onpointerenter={(e) => {
            // A finger passing on its way up or down the page reads nothing.
            if (e.pointerType !== 'touch') picked = g.id
          }}
          onpointerleave={(e) => {
            if (e.pointerType !== 'touch') picked = null
          }}
          onfocus={() => (picked = g.id)}
          onblur={() => (picked = null)}
          onclick={() => (picked = g.id)}
        >
          <span class="bar a viz-col" class:past={g.id !== last?.id} style="height: {tall(g.a)}"
          ></span>
          <span class="bar b viz-col" class:past={g.id !== last?.id} style="height: {tall(g.b)}"
          ></span>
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
    --a: var(--app-money);
    --b: var(--chart-rest);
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
    border-radius: 50%;
  }
  i.a {
    background: var(--a);
  }
  i.b {
    background: var(--b);
  }
  .bar.a {
    --c: var(--a);
  }
  .bar.b {
    --c: var(--b);
  }
  .plot {
    display: flex;
    gap: 2px;
  }
  .slot {
    display: flex;
    flex: 1 1 0;
    justify-content: center;
    align-items: flex-end;
    gap: 3px;
    min-width: 0;
    height: 100%;
    padding: 0 2px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    cursor: default;
  }
  .slot.on {
    background: var(--bg-hover);
  }
  .bar {
    flex: 1 1 0;
    max-width: 20px;
    border-radius: min(6px, 40%);
  }
  .axis {
    display: flex;
    gap: 2px;
    color: var(--fg-subtle);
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
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
</style>
