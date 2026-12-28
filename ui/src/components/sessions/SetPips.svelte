<script lang="ts">
  // An exercise's sets as a row of dots, each with its reps: filled once made,
  // ringed for the one on now. Warm-ups come first, smaller and quieter, on a
  // row of their own: in one row a phone would leave the last set by itself.

  import type { Step } from '../../lib/types'

  let {
    sets,
    current,
    resting = false,
  }: {
    sets: Step[]
    current: number | undefined
    /** The one ringed is still to come, so it is ringed quietly. */
    resting?: boolean
  } = $props()
</script>

<ol aria-label="Sets">
  {#each sets as set, at (set.id)}
    {#if !set.warmup && sets[at - 1]?.warmup}<li class="turn" aria-hidden="true"></li>{/if}
    <li
      class={[
        set.state,
        set.warmup && 'warm',
        set.id === current && 'current',
        resting && 'resting',
      ]}
    >
      {#if set.warmup}<span class="sr-only">Warm-up, </span>{/if}
      {set.did?.reps ?? set.amount?.reps ?? set.n}
    </li>
  {/each}
</ol>

<style>
  ol {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    align-items: center;
    gap: var(--sp-2);
    margin: var(--sp-3) 0 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    background: var(--bg-hover);
    color: var(--fg-faint);
    font-size: var(--text-sm);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  li.turn {
    flex-basis: 100%;
    height: 0;
  }
  .done {
    background: var(--fg-muted);
    color: var(--stage);
  }
  .warm {
    width: 24px;
    height: 24px;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .warm.done {
    background: var(--bg-active);
    color: var(--fg-muted);
  }
  .current {
    background: none;
    box-shadow: inset 0 0 0 2px var(--accent);
    color: var(--fg);
    font-weight: 600;
  }
  .current.resting {
    box-shadow: inset 0 0 0 1px var(--border-strong);
  }
  :global([data-phone]) li:not(.turn) {
    width: 40px;
    height: 40px;
    font-size: var(--text-base);
  }
  :global([data-phone]) li.warm {
    width: 30px;
    height: 30px;
    font-size: var(--text-sm);
  }
</style>
