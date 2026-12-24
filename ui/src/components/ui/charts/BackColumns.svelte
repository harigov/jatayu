<script lang="ts">
  // Days or hours as columns along the foot of a painted card, behind nothing
  // and quieter than its figures: the shape of the last fortnight under the
  // three numbers that say where things stand today. Not a chart to read a
  // value off -- each column says its own on hover, and the card's own chart,
  // or the app's page, is where they are read.

  interface Column {
    id: string
    value: number
    /** Its whole reading, for the tooltip: "Nov 12: 3 stories". */
    title: string
  }

  interface Props {
    columns: Column[]
    /** Of the tallest, in pixels. */
    height?: number
    /** What the columns are, read out: "Mail each day, the last 14 days". */
    label: string
    /** The column that is now, picked out; the last one unless said. A range
     *  with time still to come says which, or null for one that is over. */
    now?: string | null
  }

  const { columns, height = 64, label, now }: Props = $props()

  const lit = $derived(now === undefined ? columns.at(-1)?.id : now)

  const ceiling = $derived(Math.max(1, ...columns.map((c) => c.value)))
</script>

<div class="viz-bleed back" style="--h: {height}px" role="img" aria-label={label}>
  {#each columns as c (c.id)}
    <span class="slot" title={c.title}>
      <span
        class="col"
        class:none={c.value <= 0}
        class:now={c.id === lit}
        style:height={c.value > 0 ? `${Math.max(8, (c.value / ceiling) * 100)}%` : undefined}
      ></span>
    </span>
  {/each}
</div>

<style>
  .back {
    display: flex;
    align-items: flex-end;
    gap: clamp(2px, 0.8%, 8px);
    height: var(--h);
    padding: 0 var(--card-x, 0);
  }
  .slot {
    display: flex;
    flex: 1 1 0;
    align-items: flex-end;
    justify-content: center;
    min-width: 0;
    height: 100%;
  }
  .col {
    width: 100%;
    max-width: 96px;
    border-radius: min(6px, 40%) min(6px, 40%) 0 0;
    background: var(--fg);
    opacity: 0.16;
    transform-origin: bottom;
    animation: viz-rise 0.6s var(--ease);
  }
  .slot:hover .col {
    opacity: 0.32;
  }
  /* Nothing in it: a mark on the line, so the row still reads as time. */
  .col.none {
    height: 3px;
    border-radius: 2px 2px 0 0;
  }
  .col.now {
    opacity: 0.42;
  }
  @media (prefers-reduced-motion: reduce) {
    .col {
      animation: none;
    }
  }
</style>
