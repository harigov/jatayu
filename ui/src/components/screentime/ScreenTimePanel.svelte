<script lang="ts">
  // One of Screen time's own cards, drawn wherever it is placed: on Screen
  // time's summary (`screentimeBoard`) or on the Overview. Which card is
  // `widget.type` -- one of the `WIDGETS` entries whose `panelHost` is
  // 'screentime'. `board.section` is null on the Overview.
  //
  // Four questions, four forms, never a donut:
  //
  //   how much     one large figure, with last range under it in words and the
  //                shape of the range standing quietly along the card's foot
  //   when         columns -- by hour for a day, by day for a week or month --
  //                stacked by category; a day's column opens it on the timeline
  //   of what      the category split, a stacked bar and its keyed list, which
  //                is also the columns' legend; a row narrows everything to it
  //   on what      the top apps and sites, each on a bar for its time and with
  //                its category chip, which is where a wrong category is most
  //                often noticed and so where it can be put right
  //
  // A day's columns are one colour, not stacked: the report sums each hour
  // without splitting it by category. Narrowed to a category, they are that
  // category's colour; otherwise Screen time's own.
  //
  // On the summary the cards draw the page's report, so its bar (the range,
  // the arrows, the devices) and its category filter move all of them at
  // once. On the Overview they draw `screentimeHome`'s: the day, week or month
  // so far, on every device, said on each card because no bar there says it.
  // Pressing something there opens Screen time on what was pressed.

  import { untrack } from 'svelte'
  import type { Board } from '../../lib/boards/board.svelte'
  import type { Widget } from '../../lib/boards/dashboard'
  import { dateFormat, dayNumber, hourLabel, plural, weekdayShort } from '../../lib/format'
  import {
    comparison,
    devicesUsed,
    formatDuration,
    itemName,
    keyText,
    rangeLabel,
    type RangeKind,
    type ScreenColumn,
  } from '../../lib/screentime/screentime'
  import {
    screentime,
    type LabelPatch,
    type ScreenView,
  } from '../../lib/screentime/screentime.svelte'
  import { screentimeHome } from '../../lib/screentime/screentimehome.svelte'
  import { app } from '../../lib/state.svelte'
  import { handedOver } from '../../lib/shell/handed-over'
  import { startOfDay, todayIso } from '../../lib/time'
  import { currentDay } from '../../lib/today.svelte'
  import type { ScreenCategoryId, ScreenItem } from '../../lib/types'
  import BackColumns from '../ui/charts/BackColumns.svelte'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'
  import RankTable from '../ui/RankTable.svelte'
  import ScreenTimeCategoryPicker from './ScreenTimeCategoryPicker.svelte'
  import ScreenTimeColumns from './ScreenTimeColumns.svelte'
  import ScreenTimeShare from './ScreenTimeShare.svelte'
  import StatTile from '../ui/StatTile.svelte'

  const { widget, board }: { widget: Widget; board: Board } = $props()

  const type = $derived(widget.type)
  const onPage = $derived(board.section === 'screentime')
  /** The same hours or days are drawn with a scale by their own card. */
  const chartedBelow = $derived(board.widgets.some((w) => w.type === 'screenWhen'))
  const report = $derived(onPage ? screentime.report : (screentimeHome.data?.report ?? null))
  const range = $derived<RangeKind>(
    onPage ? screentime.range : (screentimeHome.data?.range ?? screentime.range),
  )
  /** The category the page is narrowed to. The Overview's are never narrowed. */
  const filter = $derived(onPage ? screentime.categoryOf(screentime.category) : undefined)
  /** Said on a card off the page: "Today", "3–9 Nov". */
  const which = $derived(
    onPage || !report ? '' : rangeLabel(range, report.from, report.to, todayIso()),
  )

  // The page loads its own report (`screentime.start`); off it, the card asks:
  // as it mounts, and again when what it draws has moved or the day has turned.
  $effect(() => {
    if (onPage) return
    void screentimeHome.moved
    void currentDay()
    untrack(() => void screentimeHome.ensureFresh())
  })

  // ── what pressing something does ─────────────────────────────────────

  /** On the page already, or gone there: the app first, so its view is there
   *  to take the choice, and nothing if leaving this page was refused. */
  async function there(item: string, run: () => void): Promise<void> {
    if (!onPage) {
      if (handedOver('screentime', item)) return
      if (!(await app.goTo('screentime'))) return
    }
    run()
  }

  function pickCategory(category: ScreenCategoryId | null) {
    if (onPage) screentime.setCategory(category)
    else {
      const to = { category }
      void there(`summary:${JSON.stringify(to)}`, () => screentime.showSummary(to))
    }
  }

  function pickDevice(device: string) {
    if (onPage) screentime.setDevices([device])
    else {
      const to = { devices: [device] }
      void there(`summary:${JSON.stringify(to)}`, () => screentime.showSummary(to))
    }
  }

  /** Off the page the card is about every device, so the day it opens is too. */
  const openDay = (date: string) =>
    void there(`day:${date}`, () => screentime.openTimeline(date, onPage ? undefined : []))
  const openPane = (view: ScreenView) => void there(`view:${view}`, () => screentime.setView(view))

  const relabel = (item: ScreenItem, patch: LabelPatch) =>
    void screentime.saveLabel(item.key, item.kind, patch)

  // ── when ─────────────────────────────────────────────────────────────

  /** Where each category sits in a stack: its place in the list, uncategorised last. */
  const order = $derived(new Map(screentime.categories.map((c, i) => [c.id, i])))
  function rank(id: ScreenCategoryId | null): number {
    return id === null ? Number.MAX_SAFE_INTEGER : (order.get(id) ?? Number.MAX_SAFE_INTEGER - 1)
  }

  const dayName = dateFormat({ weekday: 'short', day: 'numeric', month: 'short' })

  const columns = $derived.by((): ScreenColumn[] => {
    if (!report) return []
    if (range === 'day') {
      const color = filter ? screentime.colorOf(filter.id) : 'var(--app-screentime)'
      return report.hours.map((secs, h) => ({
        id: `h${h}`,
        name: `${hourLabel(h)}–${hourLabel((h + 1) % 24)}`,
        tick: h % 6 === 0 ? hourLabel(h) : undefined,
        segments: [{ category: filter?.id ?? null, secs, color }],
      }))
    }
    const today = todayIso()
    return report.days.map((d, i) => {
      const n = Number(dayNumber(d.date))
      return {
        id: d.date,
        name: dayName.format(startOfDay(d.date)),
        tick:
          range === 'week'
            ? weekdayShort(d.date)
            : i === 0 || n === 1 || n % 7 === 1
              ? String(n)
              : undefined,
        segments: [...d.categories]
          .sort((a, b) => rank(a.category) - rank(b.category))
          .map((c) => ({
            category: c.category,
            secs: c.secs,
            color: screentime.colorOf(c.category),
          })),
        onpick: d.date <= today ? () => openDay(d.date) : undefined,
        pickLabel: 'Open on the timeline',
      }
    })
  })

  // ── how much, on what, on which ──────────────────────────────────────

  /** Every hour or day of the range along the glance's foot, so a column's
   *  place is its time, with what is still to come left low. */
  const shape = $derived(
    columns.map((c) => {
      const secs = c.segments.reduce((sum, s) => sum + s.secs, 0)
      return {
        id: c.id,
        value: secs,
        title: `${c.name}: ${secs > 0 ? formatDuration(secs) : 'nothing'}`,
      }
    }),
  )

  /** The column that is now, or none where the range is over. */
  const nowColumn = $derived.by(() => {
    if (range !== 'day') return todayIso()
    return report?.from === todayIso() ? `h${new Date().getHours()}` : null
  })

  /** A range that holds today is not over, and set against a whole one before
   *  it would always look like a fall: nothing is said of the one before. */
  const unfinished = $derived(!!report && report.to >= todayIso())

  /** Days of the range that have begun, for a fair average. */
  const daysSoFar = $derived(report ? report.days.filter((d) => d.date <= todayIso()).length : 0)

  const TOP = 10
  const items = $derived(report ? [...report.items].sort((a, b) => b.secs - a.secs) : [])
  const top = $derived(items.slice(0, TOP))
  const topCeiling = $derived(Math.max(1, ...top.map((i) => i.secs)))

  /** Names two rows share, which only what they are recorded as tells apart. */
  const shared = $derived(
    new Set(top.map(itemName).filter((name, i, all) => all.indexOf(name) !== i)),
  )

  function hint(item: ScreenItem): string {
    if (item.browserRest) return 'Browser, site unknown'
    return keyText(item.key)
  }

  const deviceRows = $derived(
    (report ? devicesUsed(report) : []).map((d) => ({
      id: d.device,
      name: d.device,
      value: d.secs,
      cells: [formatDuration(d.secs)],
      onpick: () => pickDevice(d.device),
      pickLabel: `Show only ${d.device}`,
    })),
  )

  const PREVIOUS: Record<RangeKind, string> = {
    day: 'the day before',
    week: 'the week before',
    month: 'the month before',
  }
</script>

{#if !report}
  {#if !onPage && screentimeHome.error}
    <div class="state">
      <p class="quiet">Screen time couldn’t be loaded.</p>
      <button class="btn btn-sm btn-outline" onclick={() => void screentimeHome.refresh()}>
        Try again
      </button>
    </div>
  {:else}
    <Loading label="Loading screen time…" />
  {/if}
{:else}
  <!-- `data-fill`: the glance's columns stay at its foot however tall the card
       beside it is. -->
  <div
    class="panel"
    class:glance={type === 'screenGlance'}
    data-fill={type === 'screenGlance' ? '' : undefined}
  >
    {#if which}<p class="which">{which}</p>{/if}

    {#if type === 'screenGlance'}
      <!-- One figure under a card already named for it needs no label of its
           own, except to say which category it has been narrowed to. -->
      <div class="tiles" class:solo={range === 'day' && !filter}>
        <StatTile
          label={filter ? `Screen time on ${filter.name}` : 'Screen time'}
          value={formatDuration(report.totalSecs)}
          units
          hero
          note={unfinished
            ? undefined
            : comparison(report.totalSecs, report.previousTotalSecs, range) ||
              (report.previousTotalSecs === 0 ? `Nothing recorded ${PREVIOUS[range]}` : undefined)}
        />
        {#if range !== 'day' && daysSoFar > 0}
          <StatTile
            label="A day, on average"
            value={formatDuration(Math.round(report.totalSecs / daysSoFar))}
            units
            note="Over {plural(daysSoFar, 'day')}"
          />
        {/if}
      </div>
      {#if report.totalSecs > 0 && !chartedBelow}
        <div class="along">
          <BackColumns
            columns={shape}
            now={nowColumn}
            label={range === 'day' ? 'Screen time each hour' : 'Screen time each day'}
          />
        </div>
      {/if}
    {:else if type === 'screenWhen'}
      {#if report.totalSecs === 0}
        <p class="quiet">No screen time in this period.</p>
      {:else}
        <ScreenTimeColumns
          {columns}
          label={range === 'day' ? 'Screen time by hour' : 'Screen time by day'}
        />
        {#if range !== 'day'}
          <p class="foot">Select a day to see it on the timeline.</p>
        {/if}
      {/if}
    {:else if type === 'screenCategories'}
      <ScreenTimeShare
        totals={report.categories}
        picked={filter?.id ?? null}
        onpick={pickCategory}
      />
      <div class="links">
        <button class="card-link" onclick={() => openPane('categories')}>Edit categories</button>
      </div>
    {:else if type === 'screenTop'}
      {#if top.length === 0}
        <p class="quiet">No screen time in this period.</p>
      {:else}
        <ol class="top">
          {#each top as item (item.key + (item.browserRest ? ':rest' : ''))}
            {@const name = itemName(item)}
            <li>
              <span class="entry" style:--c={screentime.colorOf(item.category)}>
                <!-- Decorative: the same figure ends the row. -->
                <span class="back" style:--share={item.secs / topCeiling} aria-hidden="true"></span>
                <span class="glyph" aria-hidden="true">
                  <Icon name={item.kind === 'site' ? 'globe' : 'monitor'} size={16} />
                </span>
                <span class="line">
                  <span class="name" title={hint(item) === name ? name : `${name} (${hint(item)})`}
                    >{name}</span
                  >
                  {#if hint(item) !== name && shared.has(name)}
                    <span class="key" title={hint(item)}>{hint(item)}</span>
                  {/if}
                </span>
              </span>
              <span class="picker">
                <ScreenTimeCategoryPicker
                  value={item.category}
                  suggested={item.suggested}
                  suggestion={item.suggested ? item.category : null}
                  itemName={name}
                  align="right"
                  onchange={(patch: LabelPatch) => relabel(item, patch)}
                />
              </span>
              <span class="secs">{formatDuration(item.secs)}</span>
            </li>
          {/each}
        </ol>
        {#if items.length > top.length}
          <p class="foot">and {(items.length - top.length).toLocaleString()} more</p>
        {/if}
      {/if}
      <div class="links">
        <button class="card-link" onclick={() => openPane('apps')}>All apps and sites</button>
      </div>
    {:else if type === 'screenDevices'}
      <RankTable
        head="Device"
        columns={['Time']}
        rows={deviceRows}
        limit={8}
        empty="No screen time in this period."
        color="var(--fg-subtle)"
        figureWidth="7em"
      />
    {/if}
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }

  /* Room round the figure: the glance is what its page opens on. */
  .glance {
    container-type: inline-size;
  }
  .tiles {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-4) var(--sp-6);
  }
  .tiles > :global(:first-child .note) {
    font-size: var(--text-base);
  }
  /* The average, a step down and across a hairline. */
  .tiles > :global(:nth-child(2)) {
    --figure-size: var(--text-2xl);
    padding-left: var(--sp-6);
    border-left: 1px solid var(--border);
  }
  /* Narrow, it goes under the total, so the hairline does too. */
  @container (max-width: 420px) {
    .tiles {
      flex-direction: column;
      align-items: stretch;
      gap: var(--sp-3);
    }
    .tiles > :global(:nth-child(2)) {
      padding: var(--sp-3) 0 0;
      border-top: 1px solid var(--border);
      border-left: 0;
    }
  }
  .along {
    margin-top: auto;
    padding-top: var(--sp-3);
  }

  .tiles.solo :global(.label) {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .state {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-3);
  }

  .quiet,
  .which,
  .foot {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }
  /* At the foot of a card's body: what it opens, not "More". */
  .links {
    display: flex;
    justify-content: flex-end;
  }

  .top {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .top li {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
  }
  /* The name and its icon, on the bar for their time. */
  .entry {
    position: relative;
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
    min-height: 38px;
  }
  /* The time as a line under the row, so it never cuts through the name. */
  .back {
    position: absolute;
    bottom: 0;
    left: 0;
    width: calc(100% * var(--share));
    height: 3px;
    min-width: 4px;
    border-radius: var(--radius-pill);
    background: color-mix(in oklab, var(--c) 55%, transparent);
  }
  .glyph {
    flex: none;
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    color: var(--fg-subtle);
  }
  .line {
    display: flex;
    flex: 1;
    align-items: baseline;
    gap: var(--sp-2);
    min-width: 0;
  }
  .name {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
    font-size: var(--text-base);
  }
  .key {
    flex: 1 1 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  /* Widths that do not depend on what a row says, so the chips and the times
     line up from row to row. No container query: containing the list would
     catch the picker's sheet and popover inside it. */
  .picker {
    flex: none;
    width: 10rem;
    min-width: 0;
  }
  .secs {
    flex: none;
    width: 6em;
    text-align: right;
    white-space: nowrap;
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }

  /* ── A phone ────────────────────────────────────────────────────────
     An app's row as two lines: its name with its time, then the category it
     counts under -- four columns do not fit across. */
  :global([data-phone]) .top li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    column-gap: var(--sp-2);
    row-gap: var(--sp-1);
    padding: var(--sp-1) 0;
  }
  :global([data-phone]) .top .entry {
    grid-column: 1;
    grid-row: 1;
  }
  :global([data-phone]) .top .secs {
    grid-column: 2;
    grid-row: 1;
  }
  /* Under the name: past the row's padding and the icon. */
  :global([data-phone]) .top .picker {
    grid-column: 1 / -1;
    grid-row: 2;
    justify-self: start;
    width: auto;
    max-width: 100%;
    padding-left: calc(16px + var(--sp-2));
  }
  :global([data-phone]) .key {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .card-link {
    display: inline-flex;
    align-items: center;
    min-height: 40px;
    min-width: 40px;
    justify-content: flex-end;
    margin-block: -10px;
  }
</style>
