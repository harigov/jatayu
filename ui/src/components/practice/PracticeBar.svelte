<script lang="ts">
  // One bar of how well a topic's cards are known: known, being learned, not
  // started. Counts of cards, never a score.

  import type { PracticeCardCounts } from '../../lib/types'

  let { counts, legend = false }: { counts: PracticeCardCounts; legend?: boolean } = $props()

  const parts = $derived([
    { id: 'known', label: 'known', value: counts.known },
    { id: 'learning', label: 'learning', value: counts.cards - counts.known - counts.unasked },
    { id: 'unasked', label: 'not started', value: counts.unasked },
  ])
  const words = $derived(
    parts.map((p) => `${p.value.toLocaleString('en-US')} ${p.label}`).join(' · '),
  )
</script>

{#if counts.cards > 0}
  <span class="practice-bar">
    <span class="stack" role="img" aria-label={legend ? undefined : words} aria-hidden={legend}>
      {#each parts as p (p.id)}
        {#if p.value > 0}
          <span class="seg viz-part {p.id}" style:flex={p.value}></span>
        {/if}
      {/each}
    </span>
    {#if legend}
      <span class="key">
        {#each parts as p (p.id)}
          <span class="item">
            <span class="dot {p.id}" aria-hidden="true"></span>
            {p.value.toLocaleString('en-US')}
            {p.label}
          </span>
        {/each}
      </span>
    {/if}
  </span>
{/if}

<style>
  .practice-bar {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    width: 100%;
    min-width: 0;
  }
  .stack {
    display: flex;
    gap: 2px;
    height: 8px;
  }
  .seg {
    min-width: 4px;
    border-radius: var(--radius-pill);
  }
  .known {
    --c: var(--app, var(--accent));
  }
  .learning {
    --c: color-mix(in oklab, var(--app, var(--accent)) 45%, var(--chart-track));
  }
  .unasked {
    --c: var(--chart-track);
  }
  .key {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1) var(--sp-4);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .item {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--c);
  }
</style>
