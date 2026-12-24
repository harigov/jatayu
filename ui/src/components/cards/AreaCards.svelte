<script lang="ts">
  // Where the hours of the week went, by area.

  import { formatMinutes } from '../../lib/format'
  import { overview } from '../../lib/overview/overview.svelte'
  import type { Widget } from '../../lib/boards/dashboard'
  import BalanceBars from '../overview/BalanceBars.svelte'
  import ShareBar from '../ui/ShareBar.svelte'

  const { widget }: { widget: Widget } = $props()

  /** Areas as slices, meetings counted beside your own record. */
  const areaSlices = $derived(
    overview.areas.map((r) => ({
      id: r.areaId ?? 'none',
      name: r.name,
      color: r.color,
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
    The bar is what you recorded; the hairline under it is what you planned. Meetings from
    subscribed calendars are the paler segment, counted beside your own record rather than added to
    it.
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
          <span class="dot" style="background: {row.area.color}"></span>
          <span class="qname">{row.area.name}</span>
          <span class="dim">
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
    gap: var(--sp-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* ── Rows ───────────────────────────────────────────────────────── */

  .quiet-row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-base);
    color: var(--fg-muted);
  }

  .dot {
    flex: none;
    width: 8px;
    height: 8px;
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
</style>
