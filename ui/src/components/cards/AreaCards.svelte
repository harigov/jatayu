<script lang="ts">
  // Where the hours of the week went, by area.

  import { formatMinutes } from '../../lib/format'
  import { overview } from '../../lib/overview/overview.svelte'
  import type { Widget } from '../../lib/boards/dashboard'
  import { shownColor } from '../../lib/ui/shown-color'
  import BalanceBars from '../overview/BalanceBars.svelte'
  import ShareBar from '../ui/ShareBar.svelte'

  const { widget }: { widget: Widget } = $props()

  /** Areas as slices, meetings counted beside your own record. */
  const areaSlices = $derived(
    overview.areas.map((r) => ({
      id: r.areaId ?? 'none',
      name: r.name,
      color: shownColor(r.color),
      icon: r.icon,
      value: r.actualMinutes + r.eventMinutes,
      label: formatMinutes(r.actualMinutes + r.eventMinutes),
    })),
  )
</script>

<!-- ── Where the week went ───────────────────────────────────────── -->
{#if widget.type === 'areaBalance'}
  <BalanceBars rows={overview.areas} />
  <p class="footnote">
    The bar is what you recorded; the upright mark is what you planned. Meetings from subscribed
    calendars are the paler part, counted beside your own record rather than added to it.
  </p>
  <!-- ── Share of your week ────────────────────────────────────────── -->
{:else if widget.type === 'areaShare'}
  <ShareBar slices={areaSlices} empty="No hours recorded in this week yet." />
  <!-- ── Gone quiet ────────────────────────────────────────────────── -->
{:else if widget.type === 'neglected'}
  {#if overview.neglectedAreas.length === 0}
    <p class="dim">Every area with a goal open has had something recorded against it.</p>
  {:else}
    <ul class="plain">
      {#each overview.neglectedAreas as row (row.area.id)}
        <li class="quiet-row">
          <span class="dot" style="background: {shownColor(row.area.color)}"></span>
          <span class="qname">{row.area.name}</span>
          <span class="howlong">
            {row.days === null ? 'nothing ever recorded' : `${row.days} days`}
          </span>
        </li>
      {/each}
    </ul>
  {/if}
{/if}

<style>
  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .footnote {
    margin: var(--sp-3) 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
  }

  .plain {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* ── Rows ───────────────────────────────────────────────────────── */

  .quiet-row {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: var(--ctl-lg);
    font-size: var(--text-base);
  }

  .dot {
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 50%;
  }

  .qname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
  }

  .howlong {
    flex: none;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
</style>
