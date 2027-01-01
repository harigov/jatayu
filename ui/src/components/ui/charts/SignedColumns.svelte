<script lang="ts">
  // A share that can go either way, a column a month from a zero line: up for
  // kept, down for overspent. Which side of the line says it, so the colour
  // is not the only thing that does.

  import { phone } from '../../../lib/phone/phone.svelte'
  import { scrub } from '../../../lib/ui/scrub'

  interface Column {
    id: string
    label: string
    title: string
    /** `null`: nothing to judge that month. */
    value: number | null
  }

  interface Props {
    columns: Column[]
    format: (v: number) => string
    height?: number
    label: string
  }

  const { columns, format, height = 90, label }: Props = $props()

  const up = $derived(Math.max(0, ...columns.map((c) => c.value ?? 0)))
  const down = $derived(Math.max(0, ...columns.map((c) => -(c.value ?? 0))))
  const span = $derived(up + down || 1)
  /** How far down the zero line sits, in percent. */
  const zero = $derived((up / span) * 100)

  const last = $derived(columns[columns.length - 1])
  let picked = $state<string | null>(null)
  const shown = $derived(columns.find((c) => c.id === picked) ?? last)

  /** The month under a finger that is dragged along the plot. */
  function read(x: number, e: PointerEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const at = Math.floor(((x - box.left) / box.width) * columns.length)
    picked = columns[Math.max(0, Math.min(columns.length - 1, at))]?.id ?? null
  }

  const say = (c: Column) => `${c.title}: ${c.value === null ? 'nothing came in' : format(c.value)}`
</script>

{#if columns.length === 0}
  <p class="none">Nothing to show yet.</p>
{:else}
  <div class="chart">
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
      <span class="zero" style="top: {zero}%"></span>
      {#each columns as c (c.id)}
        <button
          class="slot"
          class:on={picked === c.id}
          aria-label={say(c)}
          onpointerenter={(e) => {
            // A finger passing on its way up or down the page reads nothing.
            if (e.pointerType !== 'touch') picked = c.id
          }}
          onpointerleave={(e) => {
            if (e.pointerType !== 'touch') picked = null
          }}
          onfocus={() => (picked = c.id)}
          onblur={() => (picked = null)}
          onclick={() => (picked = c.id)}
        >
          {#if c.value}
            <span
              class="bar viz-col"
              class:past={c.id !== last?.id}
              class:below={c.value < 0}
              style="{c.value > 0 ? `bottom: ${100 - zero}%` : `top: ${zero}%`}; height: {(Math.abs(
                c.value,
              ) /
                span) *
                100}%"
            ></span>
          {/if}
        </button>
      {/each}
    </div>
    <div class="axis" aria-hidden="true">
      {#each columns as c, i (c.id)}
        <span class:skip={columns.length > 8 && (columns.length - 1 - i) % 2 === 1}>{c.label}</span>
      {/each}
    </div>
    {#if shown}<p class="read" aria-live="polite">{say(shown)}</p>{/if}
  </div>
{/if}

<style>
  .chart {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
  }
  .plot {
    position: relative;
    display: flex;
    gap: 2px;
  }
  .zero {
    position: absolute;
    left: 0;
    right: 0;
    border-top: 1px solid var(--border);
  }
  .slot {
    position: relative;
    flex: 1 1 0;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    cursor: default;
  }
  .slot.on {
    background: var(--bg-hover);
  }
  .bar {
    position: absolute;
    left: 50%;
    translate: -50% 0;
    --c: var(--app-money);
    width: 70%;
    max-width: 38px;
    min-height: 3px;
    border-radius: 7px;
  }
  .bar.below {
    --c: var(--danger);
    transform-origin: top;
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
