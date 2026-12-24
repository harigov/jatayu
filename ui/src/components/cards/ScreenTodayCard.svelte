<script lang="ts">
  // How long at a screen so far today, and the shape of the day so far along
  // the card's foot.

  import { hourLabel } from '../../lib/format'
  import { overview } from '../../lib/overview/overview.svelte'
  import { app } from '../../lib/state.svelte'
  import { formatDuration, itemName } from '../../lib/screentime/screentime'
  import type { ScreenItem, ScreenReport } from '../../lib/types'
  import BackColumns from '../ui/charts/BackColumns.svelte'
  import StatTile from '../ui/StatTile.svelte'
  import Loading from '../ui/Loading.svelte'

  /** What took the most of the day, whatever order the report listed it in. */
  function mostUsed(items: ScreenItem[]): ScreenItem | null {
    let best: ScreenItem | null = null
    for (const item of items) if (!best || item.secs > best.secs) best = item
    return best
  }

  /** The whole day, so a column's place along the card is its time of day. */
  function hoursOf(report: ScreenReport) {
    return report.hours.map((secs, hour) => ({
      id: String(hour),
      value: secs,
      title: `${hourLabel(hour)}: ${formatDuration(secs)}`,
    }))
  }
</script>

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
  <!-- "under a minute" is words, not a figure with units to draw small. -->
  <div class="today" data-fill>
    <StatTile
      label="So far today"
      value={formatDuration(r.totalSecs)}
      note={top && r.totalSecs > 0
        ? `Most on ${itemName(top)}, ${formatDuration(top.secs)}`
        : 'No screen time yet today.'}
      units={r.totalSecs === 0 || r.totalSecs >= 30}
      hero
    />
    <button class="card-link foot" onclick={() => void app.goTo('screentime')}>
      Open Screen time
    </button>
    {#if r.totalSecs > 0}
      <BackColumns
        columns={hoursOf(r)}
        now={String(new Date().getHours())}
        height={56}
        label="Screen time in each hour of today"
      />
    {/if}
  </div>
{/if}

<style>
  .today {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
    overflow-wrap: anywhere;
  }

  /* The link under a card's figure: what it opens, in the accent. */
  .card-link.foot {
    align-self: flex-start;
  }
  :global([data-phone]) .card-link.foot {
    min-height: 40px;
  }

  /* The day stands on the card's foot, however tall its neighbour makes it. */
  .today > :global(.viz-bleed) {
    margin-top: auto;
  }

  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
</style>
