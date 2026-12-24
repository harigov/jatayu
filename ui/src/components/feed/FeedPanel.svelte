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
  import { dateFormat, weekdayNarrow } from '../../lib/format'
  import { app } from '../../lib/state.svelte'
  import BackColumns from '../ui/charts/BackColumns.svelte'
  import StackedColumns from '../ui/charts/StackedColumns.svelte'
  import Loading from '../ui/Loading.svelte'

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

  const quietFortnight = $derived(days.every((day) => dayTotal(day) === 0))

  /** The two parts of a day, as they stack from the baseline. */
  const ACTIVITY_KEYS = [
    { id: 'read', name: 'Read', color: 'var(--app-feed)' },
    { id: 'heard', name: 'Heard or watched', color: 'var(--chart-rest)' },
  ]

  function shortDate(iso: string): string {
    const at = new Date(`${iso}T00:00:00`)
    return dateFormat({ day: 'numeric', month: 'short' }).format(at)
  }

  function dayTitle(day: ActivityDay): string {
    return `${shortDate(day.date)} — ${day.read} read, ${day.heard} heard`
  }

  const activity = $derived(
    days.map((day) => {
      const at = new Date(`${day.date}T00:00:00`)
      return {
        id: day.date,
        label: weekdayNarrow(at),
        title: dateFormat({ weekday: 'short', month: 'short', day: 'numeric' }).format(at),
        segments: [
          { id: 'read', value: day.read },
          { id: 'heard', value: day.heard },
        ],
      }
    }),
  )

  function shown(n: number, one: string, many: string): string {
    return `${n.toLocaleString()} ${n === 1 ? one : many}`
  }
</script>

{#snippet figure(value: number, label: string, pick: () => void, note = '')}
  <button class="fig" onclick={pick}>
    <span class="num">{value.toLocaleString()}</span>
    <span class="label">{label}</span>
    {#if note}<span class="label">{note}</span>{/if}
  </button>
{/snippet}

<!-- How much of the first row this one is. -->
{#snippet bar(share: number)}
  <span class="back viz-back" style="width: {share * 100}%" aria-hidden="true"></span>
{/snippet}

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
  <div class="glance" data-fill>
    <div class="figures">
      <div class="quad">
        {@render figure(data.unread, 'Unread', () => void open({ kind: 'all' }))}
        {@render figure(data.upNext, 'Up next', () => void open({ kind: 'upnext' }))}
        {@render figure(data.inProgress, 'In progress', () => void open({ kind: 'inprogress' }))}
        {@render figure(
          data.readThisWeek,
          'Read this week',
          () => void open({ kind: 'history' }),
          weekNote(data.readThisWeek, data.readLastWeek),
        )}
      </div>
    </div>
    <BackColumns
      columns={days.map((day) => ({ id: day.date, value: dayTotal(day), title: dayTitle(day) }))}
      height={56}
      label="Stories read and episodes heard each day for the last {ACTIVITY_DAYS} days"
    />
  </div>
{:else if type === 'feedActivity'}
  <div class="activity">
    {#if !quietFortnight}
      <p class="sentence">{activitySentence(days)}</p>
    {/if}
    <StackedColumns
      columns={activity}
      keys={ACTIVITY_KEYS}
      format={(v: number) => v.toLocaleString()}
      height={120}
      label="Stories read and episodes heard each day for the last {ACTIVITY_DAYS} days"
      empty={activitySentence(days)}
    />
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
            {@const most = (data.top[0]?.read ?? 0) + (data.top[0]?.heard ?? 0)}
            {@render bar((row.read + row.heard) / Math.max(1, most))}
            <span class="name"><span class="title" title={row.title}>{row.title}</span></span>
            <span class="count">
              {#if row.read > 0}
                <span class="part">{shown(row.read, 'story', 'stories')} read</span>
              {/if}
              {#if row.read > 0 && row.heard > 0}
                ·
              {/if}
              {#if row.heard > 0}
                <span class="part">{shown(row.heard, 'episode', 'episodes')} heard</span>
              {/if}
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
            {@render bar(row.unread / Math.max(1, data.backlog[0]?.unread ?? 0))}
            <span class="name">
              <span class="title" title={row.title}>{row.title}</span>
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
  /* The four figures, and the fortnight behind them along the foot. */
  .glance {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    min-width: 0;
  }
  .glance > :global(.viz-bleed) {
    margin-top: auto;
  }
  .figures {
    container-type: inline-size;
  }
  .quad {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
  }
  .fig {
    display: flex;
    flex-direction: column;
    justify-content: flex-start;
    align-items: flex-start;
    gap: 2px;
    min-width: 0;
    padding: 0 var(--sp-4);
    border: 0;
    border-left: 1px solid var(--border);
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .fig:first-child {
    padding-left: 0;
    border-left: 0;
  }
  .fig:hover,
  .fig:focus-visible {
    background: var(--bg-hover);
  }
  .num {
    color: var(--fg);
    font-size: var(--text-3xl);
    font-weight: 600;
    line-height: 1.1;
    letter-spacing: -0.02em;
    white-space: nowrap;
  }
  .label {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }
  /* Two and two: never one left over by itself. */
  @container (max-width: 439px) {
    .quad {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .fig:nth-child(odd) {
      padding-left: 0;
      border-left: 0;
    }
    .fig:nth-child(-n + 2) {
      padding-bottom: var(--sp-3);
    }
    .fig:nth-child(n + 3) {
      padding-top: var(--sp-3);
      border-top: 1px solid var(--border);
    }
  }

  .activity {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .sentence {
    margin: 0;
    color: var(--fg);
    font-size: var(--text-md);
    line-height: var(--leading-snug);
  }

  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .row {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    width: 100%;
    min-height: 36px;
    padding: var(--sp-1) var(--sp-3);
    border: 0;
    border-radius: var(--radius);
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }
  .back {
    --c: var(--app-feed);
    position: absolute;
    inset: 0 auto 0 0;
    min-width: var(--sp-2);
    border-radius: var(--radius);
  }
  .row.pressable {
    cursor: pointer;
  }
  .row.pressable:hover,
  .row.pressable:focus-visible {
    background: var(--bg-hover);
  }
  .row.pressable:hover .title,
  .row.pressable:focus-visible .title {
    text-decoration: underline;
  }
  /* The words are positioned so they are painted over the bar. */
  .name {
    position: relative;
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 500;
  }
  .name small {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  /* Both halves of a long count may stand one over the other, never break
     inside, so the name keeps some room in a narrow card. */
  .count {
    position: relative;
    flex: 0 1 auto;
    max-width: 60%;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .part {
    white-space: nowrap;
  }
  :global([data-phone]) .row {
    min-height: 40px;
  }
</style>
