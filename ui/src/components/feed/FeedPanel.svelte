<script lang="ts">
  // One of Feed's own cards, drawn from Feed's store wherever it is placed:
  // on Feed's own page (`feedBoard`) or on the Overview. Which card is
  // `widget.type` -- one of the `WIDGETS` entries whose `panelHost` is
  // 'feed'. `board.section` is null on the Overview.
  //
  // The figures come from `feedHome`, which the first card to mount asks to
  // load: the Overview shows these with the Feed never opened. Pressing
  // something opens the place it counts, which is the Feed's to show -- the
  // app is chosen first, so its view is there to take the choice.

  import { onMount } from 'svelte'
  import type { Board } from '../../lib/boards/board.svelte'
  import { specOf, type Widget } from '../../lib/boards/dashboard'
  import { feed, type FeedScope } from '../../lib/feed/feed.svelte'
  import {
    ACTIVITY_DAYS,
    activitySentence,
    backlogNote,
    weekNote,
    type ActivityDay,
  } from '../../lib/feed/feedhome'
  import { feedHome } from '../../lib/feed/feedhome.svelte'
  import { dateFormat } from '../../lib/format'
  import { app } from '../../lib/state.svelte'
  import Loading from '../ui/Loading.svelte'
  import StatTile from '../ui/StatTile.svelte'

  const { widget, board }: { widget: Widget; board: Board } = $props()

  const data = $derived(feedHome.data)
  const type = $derived(widget.type)
  const now = new Date()

  onMount(() => {
    void feedHome.ensureFresh()
  })

  async function open(scope: FeedScope) {
    if (!(await app.goTo('feed'))) return
    await feed.select(scope)
  }

  // ── the chart ────────────────────────────────────────────────────────

  const days = $derived<ActivityDay[]>(data?.days ?? [])

  function dayTotal(day: ActivityDay): number {
    return day.read + day.heard
  }

  const chart = $derived.by(() => {
    const totals = days.map(dayTotal)
    const ceiling = Math.max(1, ...totals)
    let peakIndex = -1
    for (let i = 0; i < days.length; i++) {
      if (peakIndex < 0 || (totals[i] ?? 0) > (totals[peakIndex] ?? 0)) peakIndex = i
    }
    return {
      ceiling,
      peakIndex,
      peakTotal: peakIndex >= 0 ? (totals[peakIndex] ?? 0) : 0,
      first: days[0],
      last: days.at(-1),
    }
  })

  function shortDate(iso: string): string {
    const at = new Date(`${iso}T00:00:00`)
    return dateFormat({ day: 'numeric', month: 'short' }).format(at)
  }

  function dayTitle(day: ActivityDay): string {
    return `${shortDate(day.date)} — ${day.read} read, ${day.heard} heard`
  }

  function shown(n: number, one: string, many: string): string {
    return `${n.toLocaleString()} ${n === 1 ? one : many}`
  }
</script>

{#if !data}
  {#if feedHome.error}
    <div class="state">
      <p class="quiet">The Feed's figures could not be read.</p>
      <button class="btn btn-sm btn-outline" onclick={() => void feedHome.refresh()}>
        Try again
      </button>
    </div>
  {:else}
    <Loading label="Reading the Feed…" />
  {/if}
{:else if type === 'feedGlance'}
  <div class="tiles">
    <StatTile
      label="Unread"
      value={data.unread.toLocaleString()}
      onpick={() => void open({ kind: 'all' })}
    />
    <StatTile
      label="Up next"
      value={data.upNext.toLocaleString()}
      onpick={() => void open({ kind: 'upnext' })}
    />
    <StatTile
      label="In progress"
      value={data.inProgress.toLocaleString()}
      onpick={() => void open({ kind: 'inprogress' })}
    />
    <StatTile
      label="Read this week"
      value={data.readThisWeek.toLocaleString()}
      note={weekNote(data.readThisWeek, data.readLastWeek)}
      onpick={() => void open({ kind: 'history' })}
    />
  </div>
{:else if type === 'feedActivity'}
  <div class="activity">
    <div class="legend" aria-hidden="true">
      <span class="key"><i class="swatch read"></i>Read</span>
      <span class="key"><i class="swatch heard"></i>Heard or watched</span>
    </div>
    <div class="chart">
      <div
        class="plot"
        role="img"
        aria-label="Stories read and episodes heard each day for the last {ACTIVITY_DAYS} days"
      >
        {#each days as day (day.date)}
          {@const total = dayTotal(day)}
          {@const pct = total > 0 ? Math.max(3, (total / chart.ceiling) * 100) : 0}
          <div class="slot" title={dayTitle(day)}>
            {#if total > 0}
              <div class="col-stack" style="height: {pct}%">
                {#if day.heard > 0}
                  <span class="seg heard" style="flex: {day.heard} 1 0"></span>
                {/if}
                {#if day.read > 0}
                  <span class="seg read" style="flex: {day.read} 1 0"></span>
                {/if}
              </div>
            {/if}
          </div>
        {/each}
      </div>
      <div class="axis">
        <span>{chart.first ? shortDate(chart.first.date) : ''}</span>
        <span class="cap">
          {#if chart.peakTotal > 0}
            {chart.peakTotal.toLocaleString()} at most
          {:else}
            Nothing yet
          {/if}
        </span>
        <span>{chart.last ? shortDate(chart.last.date) : ''}</span>
      </div>
    </div>
    <p class="sentence">{activitySentence(days)}</p>
  </div>
{:else if type === 'feedTopSources'}
  {#if data.top.length === 0}
    <p class="quiet">Nothing read or heard in the last month.</p>
  {:else}
    <ul class="rows">
      {#each data.top as row (row.title)}
        {@const sourceId = row.id}
        <li>
          {#snippet topRow()}
            <span class="name">{row.title}</span>
            <span class="count">
              {#if row.read > 0}{shown(row.read, 'story', 'stories')} read{/if}
              {#if row.read > 0 && row.heard > 0}
                ·
              {/if}
              {#if row.heard > 0}{shown(row.heard, 'episode', 'episodes')} heard{/if}
            </span>
          {/snippet}
          {#if sourceId}
            <button
              class="row pressable"
              title="Open this source"
              onclick={() => void open({ kind: 'source', id: sourceId })}
            >
              {@render topRow()}
            </button>
          {:else}
            <div class="row">{@render topRow()}</div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
{:else if type === 'feedBacklog'}
  {#if data.backlog.length === 0}
    <p class="quiet">Nothing unread. You are all caught up.</p>
  {:else}
    <ul class="rows">
      {#each data.backlog as row (row.id)}
        {@const note = backlogNote(row, now)}
        <li>
          <button
            class="row pressable"
            title="Open this source"
            onclick={() => void open({ kind: 'source', id: row.id })}
          >
            <span class="name">
              {row.title}
              {#if note}<small>{note}</small>{/if}
            </span>
            <span class="count">{row.unread.toLocaleString()} unread</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
{:else}
  <p class="quiet" data-board={board.id}>{specOf(widget.type).label}</p>
{/if}

<style>
  .state {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-3);
  }
  .tiles {
    --tile: 120px;
    display: grid;
    /* All four in a line, or two and two: never one left over by itself. */
    grid-template-columns: repeat(
      auto-fit,
      minmax(
        max(
          var(--tile),
          min(50% - var(--sp-5) / 2 - 1px, (4 * var(--tile) + 3 * var(--sp-5) - 100%) * 999)
        ),
        1fr
      )
    );
    gap: var(--sp-4) var(--sp-5);
  }

  .activity {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .legend {
    display: flex;
    gap: var(--sp-4);
    flex-wrap: wrap;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .key {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .swatch {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 2px;
  }
  .swatch.read,
  .seg.read {
    background: var(--app-feed);
  }
  .swatch.heard,
  .seg.heard {
    background: var(--fg-faint);
  }
  .chart {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .plot {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    height: 96px;
  }
  .slot {
    flex: 1 1 0;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: flex-end;
  }
  .col-stack {
    display: flex;
    flex-direction: column-reverse;
    gap: 2px;
    width: 100%;
    max-width: 20px;
    margin: 0 auto;
  }
  .seg {
    display: block;
    width: 100%;
    min-height: 2px;
  }
  .seg:last-child {
    border-radius: 4px 4px 0 0;
  }
  .axis {
    display: flex;
    justify-content: space-between;
    gap: var(--sp-2);
    padding-top: var(--sp-1);
    border-top: 1px solid var(--border);
    color: var(--fg-subtle);
    font-size: var(--text-2xs);
    font-variant-numeric: tabular-nums;
  }
  .sentence {
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }

  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }
  .rows li + li {
    border-top: 1px solid var(--border);
  }
  .row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-3);
    width: 100%;
    padding: var(--sp-2) 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }
  .row.pressable {
    cursor: pointer;
    border-radius: var(--radius-sm);
  }
  .row.pressable:hover .name,
  .row.pressable:focus-visible .name {
    text-decoration: underline;
  }
  .name {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    font-weight: 500;
    overflow-wrap: anywhere;
  }
  .name small {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-weight: 400;
  }
  .count {
    flex: none;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
</style>
