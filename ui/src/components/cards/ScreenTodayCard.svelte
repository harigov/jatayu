<script lang="ts">
  // How long at a screen so far today.

  import { overview } from '../../lib/overview/overview.svelte'
  import { app } from '../../lib/state.svelte'
  import { formatDuration, itemName } from '../../lib/screentime/screentime'
  import type { ScreenItem } from '../../lib/types'
  import StatTile from '../ui/StatTile.svelte'
  import Loading from '../ui/Loading.svelte'

  /** What took the most of the day, whatever order the report listed it in. */
  function mostUsed(items: ScreenItem[]): ScreenItem | null {
    let best: ScreenItem | null = null
    for (const item of items) if (!best || item.secs > best.secs) best = item
    return best
  }
</script>

<!-- ── Screen time today ─────────────────────────────────────────── -->
{#if !app.supportsScreenTime}
  <p class="dim">Screen time isn’t available on this device.</p>
{:else if !overview.screenToday}
  {#if overview.loading}
    <Loading label="Adding up today…" />
  {:else}
    <p class="dim">Nothing to show for today yet.</p>
  {/if}
{:else}
  {@const r = overview.screenToday}
  {@const top = mostUsed(r.items)}
  <StatTile
    label="So far today"
    value={formatDuration(r.totalSecs)}
    note={top && r.totalSecs > 0
      ? `Most on ${itemName(top)}, ${formatDuration(top.secs)}`
      : 'Nothing recorded yet.'}
  >
    <button class="card-link foot" onclick={() => void app.goTo('screentime')}>
      Open Screen time
    </button>
  </StatTile>
{/if}

<style>
  /* The link under a card's figure: what it opens, in the accent. */
  .card-link.foot {
    align-self: flex-start;
    margin-top: var(--sp-2);
  }

  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
</style>
