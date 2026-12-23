<script lang="ts">
  // What each widget actually draws.
  //
  // One component with a branch per type rather than twenty files. Every one
  // of these is between five and twenty lines of markup over data the store
  // has already fetched, and splitting them would mean twenty imports, twenty
  // prop contracts, and a shape somebody has to learn before adding the
  // twenty-first. The frame, the handles and the menu are `WidgetCard`; this
  // is only the contents.
  //
  // The editorial rule the four fixed panes were built under still holds and
  // is the reason the catalogue is a closed set: nothing is drawn that does
  // not change what somebody does next. Where a widget can be acted on it is
  // -- the habit chips log a reading, the goal meters open the goal in the
  // todo app, the timer stops -- because a number you cannot act on is a
  // number people stop reading.

  import { plural, relativeTime } from '../../lib/format'
  import { overview } from '../../lib/overview/overview.svelte'
  import { proposals } from '../../lib/assistant/proposals.svelte'
  import { app } from '../../lib/state.svelte'
  import { notes as noteStore } from '../../lib/notes/notes.svelte'
  import { addDays, localeWeekStart, startOfWeek } from '../../lib/time'
  import { currentDay } from '../../lib/today.svelte'
  import { formatMoney } from '../../lib/money/money'
  import { rowLine, sessionLine } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import { durationText } from '../../lib/health/health'
  import { formatDuration, itemName } from '../../lib/screentime/screentime'
  import { nowShelf } from '../../lib/boards/dashboard'
  import type { Widget } from '../../lib/boards/dashboard'
  import type { Item, ScreenItem } from '../../lib/types'
  import ColumnChart from '../ui/ColumnChart.svelte'
  import Cover from '../library/Cover.svelte'
  import StatTile from '../ui/StatTile.svelte'
  import Loading from '../ui/Loading.svelte'
  import { rowsInList } from '../../lib/cards/rows'
  import { openItem } from '../../lib/cards/open'
  import { proposedTomorrow } from '../../lib/cards/tomorrow'
  import { OVERVIEW_CARDS } from '../cards/registry'
  import type { Component } from 'svelte'

  const { widget }: { widget: Widget } = $props()

  // A card that declares no props is handed the widget all the same.
  const Card = $derived(OVERVIEW_CARDS[widget.type] as Component<{ widget: Widget }> | undefined)

  // Followed across midnight: an Overview left open overnight counts the
  // week and the streak up to the day it is, not the day it was opened.
  const today = $derived(currentDay())

  const weekStart = localeWeekStart()

  /**
   * Entries per week over the window, oldest first.
   *
   * Bucketed by week rather than by day, because writing is a weekly habit
   * for almost everybody who keeps a journal and a daily column chart of it
   * is a comb: two hundred slots, a dozen of them one high.
   */
  const writing = $derived.by(() => {
    const days = widget.days ?? 90
    const buckets = new Map<string, number>()
    for (let at = startOfWeek(addDays(today, -days), weekStart); at <= today;) {
      buckets.set(at, 0)
      at = addDays(at, 7)
    }
    // Counted from the buckets, not from `overview.entries`. The store
    // fetches the *longest* window any writing card asks for, so two cards
    // set to thirty days and a year read the same array -- and the shorter
    // one would have reported the longer one's totals under the words
    // "in this window", contradicting the chart drawn directly beneath it.
    let entries = 0
    let words = 0
    for (const entry of overview.entries) {
      const bucket = startOfWeek(entry.localDate, weekStart)
      if (!buckets.has(bucket)) continue
      buckets.set(bucket, (buckets.get(bucket) ?? 0) + 1)
      entries += 1
      words += entry.wordCount
    }
    return {
      entries,
      words,
      points: [...buckets].map(([date, value]) => ({
        date,
        value,
        label: plural(value, 'entry', 'entries'),
      })),
    }
  })

  function openNote(id: string) {
    // Not in a window of the Overview alone, which hands Notes to the main
    // window: the note would be opened in a store nothing here draws.
    void app.goTo('notes').then((went) => {
      if (went) void noteStore.openNote(id)
    })
  }

  /** The same Start as the Practice page's own, on the page it starts. */
  async function startPractice() {
    if (await app.goTo('practice')) await practice.startSession(null)
  }

  const tomorrowProposals = $derived(proposedTomorrow())

  /** Rows a list card draws: a few when narrow, a page's worth across. */
  const listRows = $derived(rowsInList(widget.size))

  // The three shelf cards share one branch: which shelf is the only thing
  // that differs, and `nowShelf` answers it by slug.
  const shelfSlug = $derived(nowShelf(widget.type))

  const shelf = $derived(
    shelfSlug ? (overview.goingShelves.find((k) => k.slug === shelfSlug) ?? null) : null,
  )

  const shelfItems = $derived(shelf ? overview.goingItems.filter((i) => i.kindId === shelf.id) : [])

  /**
   * What a shelf card says with nothing on it, naming the shelf -- by its
   * own name when it exists, and by the name the app gives it when it does
   * not, so "Watching now" on a vault with no TV shelf says which shelf it
   * was looking for rather than that nothing is happening.
   */
  const shelfEmpty = $derived.by(() => {
    if (!app.supportsLibrary) return 'The Library isn’t available on this device.'
    if (overview.loading && overview.goingShelves.length === 0) return 'Looking at the shelves…'
    const fallback: Record<string, [string, string]> = {
      book: ['Books', 'Reading'],
      series: ['TV Shows', 'Watching'],
      game: ['Games', 'Playing'],
    }
    const [name, verb]: [string, string] = shelf
      ? [shelf.name, shelf.verbs.active || 'Started']
      : (fallback[shelfSlug ?? ''] ?? ['this shelf', 'Started'])
    if (!shelf && overview.goingShelves.length > 0) {
      return `There is no ${name} shelf in the Library.`
    }
    return `Nothing on ${name} is under way. Mark one “${verb}” and it shows here.`
  })

  /** How far through, as words: "120 of 300 pages", "4 episodes". Null with nothing to say. */
  function progressLine(item: Item): string | null {
    const p = item.progress
    if (!p || p.position <= 0) return null
    if (p.total) {
      return p.unit
        ? `${p.position.toLocaleString()} of ${plural(p.total, p.unit)}`
        : `${p.position.toLocaleString()} of ${p.total.toLocaleString()}`
    }
    return p.unit ? plural(p.position, p.unit) : null
  }

  /** The share done, 0 to 1, where there is a finish line to measure against. */
  function progressShare(item: Item): number | null {
    const p = item.progress
    return p && p.total ? Math.min(Math.max(p.position / p.total, 0), 1) : null
  }

  /** What took the most of the day, whatever order the report listed it in. */
  function mostUsed(items: ScreenItem[]): ScreenItem | null {
    let best: ScreenItem | null = null
    for (const item of items) if (!best || item.secs > best.secs) best = item
    return best
  }

  $effect(() => {
    if (tomorrowProposals.length > 0) void proposals.markSeen(tomorrowProposals)
  })
</script>

{#if Card}
  <Card {widget} />
  <!-- ── Reading, watching, playing now ────────────────────────────── -->
{:else if shelfSlug !== null}
  {#if shelfItems.length === 0}
    <p class="dim">{shelfEmpty}</p>
  {:else}
    <ul class="plain shelf-list">
      {#each shelfItems.slice(0, listRows) as item (item.id)}
        {@const line = progressLine(item)}
        {@const share = progressShare(item)}
        {@const tint = shelf?.color ?? 'var(--accent)'}
        <li>
          <button class="shelf-row" onclick={() => void openItem(item.id)}>
            <span class="shelf-cover">
              <Cover
                blob={item.cover}
                title={item.title}
                icon={shelf?.icon ?? ''}
                color={tint}
                drawn={52}
              />
            </span>
            <span class="shelf-text">
              <span class="nname">{item.title}</span>
              {#if item.creator}<span class="shelf-by">{item.creator}</span>{/if}
              {#if share !== null}
                <span class="shelf-bar" aria-hidden="true">
                  <span style="width: {share * 100}%; background: {tint}"></span>
                </span>
              {/if}
              {#if line && widget.size !== 'small'}<span class="shelf-by">{line}</span>{/if}
            </span>
          </button>
        </li>
      {/each}
    </ul>
    {#if shelfItems.length > listRows}
      <p class="footnote">
        And {(shelfItems.length - listRows).toLocaleString()} more on {shelf?.name}.
      </p>
    {/if}
  {/if}
  <!-- ── What you have written ─────────────────────────────────────── -->
{:else if widget.type === 'writing'}
  <StatTile
    value={plural(writing.entries, 'entry', 'entries')}
    note="{writing.words.toLocaleString()} words in this window"
  />
  <ColumnChart points={writing.points} height={64} />
  <!-- ── Notes you touched last ────────────────────────────────────── -->
  <!-- ── Money this month ──────────────────────────────────────────── -->
{:else if widget.type === 'moneyMonth'}
  {#if !app.supportsMoney}
    <p class="dim">Money isn’t available on this device.</p>
  {:else if !overview.moneyMonth}
    {#if overview.loading}
      <Loading label="Adding up the month…" />
    {:else}
      <p class="dim">Nothing to show for this month yet.</p>
    {/if}
  {:else}
    {@const m = overview.moneyMonth}
    <StatTile
      label="Left over"
      value={formatMoney(m.net, m.currency)}
      note={m.income === 0 && m.spending === 0
        ? 'Nothing recorded this month yet.'
        : `${formatMoney(m.income, m.currency)} in · ${formatMoney(m.spending, m.currency)} out`}
      warn={m.net < 0}
    >
      <button class="card-link foot" onclick={() => void app.goTo('money')}>Open Money</button>
    </StatTile>
  {/if}
  <!-- ── Practice ──────────────────────────────────────────────────── -->
{:else if widget.type === 'practice'}
  {#if !app.supportsPractice}
    <p class="dim">Practice isn’t available on this device.</p>
  {:else if !app.canShow('practice')}
    <p class="dim">Practice is turned off.</p>
  {:else if !overview.practiceHome}
    {#if overview.loading}
      <Loading label="Looking at what is due…" />
    {:else}
      <p class="dim">Nothing to show for today yet.</p>
    {/if}
  {:else}
    {@const home = overview.practiceHome}
    {@const cases = home.open.filter((row) => row.kind === 'case').slice(0, 2)}
    <p class="words">{sessionLine(home.session)}</p>
    {#if cases.length > 0}
      <ul class="plain cases">
        {#each cases as row (row.id)}
          <li>
            <button class="case" onclick={() => void practice.reveal(row.id)}>
              <span class="case-title">{row.title}</span>
              <span class="case-line">{rowLine(row)}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if home.session.cards > 0}
      <button class="btn btn-sm btn-primary action start" onclick={() => void startPractice()}>
        Start
      </button>
    {:else}
      <button class="card-link foot" onclick={() => void app.goTo('practice')}>Open Practice</button
      >
    {/if}
  {/if}
  <!-- ── Health today ──────────────────────────────────────────────── -->
{:else if widget.type === 'healthToday'}
  {#if !app.supportsHealth}
    <p class="dim">Health isn’t available on this device.</p>
  {:else if !overview.healthDay}
    {#if overview.loading}
      <Loading label="Reading today…" />
    {:else}
      <p class="dim">Nothing to show for today yet.</p>
    {/if}
  {:else}
    {@const day = overview.healthDay}
    {@const late = day.dosesDue.filter((d) => d.overdue).length}
    <dl class="facts">
      <div>
        <dt>Doses due</dt>
        <dd>
          {day.dosesDue.length === 0 ? 'None' : plural(day.dosesDue.length, 'dose')}
          {#if late > 0}<span class="late">· {late} overdue</span>{/if}
        </dd>
      </div>
      <div>
        <dt>Steps</dt>
        <dd>{day.activity.steps.toLocaleString()}</dd>
      </div>
      <div>
        <dt>Last night</dt>
        <dd>{day.sleep ? durationText(day.sleep.asleepMin) : 'Not recorded'}</dd>
      </div>
    </dl>
    <button class="card-link foot" onclick={() => void app.goTo('health')}>Open Health</button>
  {/if}
  <!-- ── Screen time today ─────────────────────────────────────────── -->
{:else if widget.type === 'screenToday'}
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
  <!-- ── Notes you touched last ────────────────────────────────────── -->
{:else if widget.type === 'recentNotes'}
  {#if overview.notes.length === 0}
    <p class="dim">No notes yet.</p>
  {:else}
    <ul class="plain">
      {#each overview.notes as note (note.id)}
        <li>
          <button class="notelink" onclick={() => void openNote(note.id)}>
            <span class="nname">{note.title || 'Untitled note'}</span>
            <span class="dim">{relativeTime(note.updatedAt)}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  <!-- Nothing after this: a type with no card draws nothing rather
       than somebody else's notes. -->
{/if}

<style>
  .words {
    margin: 0;
    color: var(--fg);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  /* The link under a card's figure: what it opens, in the accent. */
  .card-link.foot {
    align-self: flex-start;
    margin-top: var(--sp-2);
  }

  /* Health today: a label and its figure per line, the figures lined up. */
  .facts {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--sp-2) var(--sp-4);
    margin: 0;
  }
  .facts > div {
    display: contents;
  }
  .facts dt {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .facts dd {
    margin: 0;
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .facts + .card-link.foot {
    margin-top: var(--sp-3);
  }

  /* Practice: a case left open, its name over where it has got to. */
  .cases {
    margin-top: var(--sp-2);
  }
  .case {
    display: flex;
    flex-direction: column;
    width: 100%;
    padding: var(--sp-1) 0;
    text-align: left;
    overflow-wrap: anywhere;
  }
  .case-title {
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .case:hover .case-title {
    color: var(--accent);
  }
  .case-line {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .start {
    align-self: flex-start;
  }
  :global([data-phone]) .case {
    min-height: 44px;
    justify-content: center;
  }

  /* A card's one action, as a button: a faint footnote link is for the
     second thing on a card, not the only thing on it. */
  .action {
    margin-top: var(--sp-2);
  }

  .dim {
    margin: 0;
    color: var(--fg-faint);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .footnote {
    margin: var(--sp-3) 0 0;
    color: var(--fg-faint);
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

  .notelink {
    display: flex;
    align-items: baseline;
    gap: var(--sp-3);
    width: 100%;
    padding: var(--sp-1) var(--sp-2);
    margin: 0 calc(var(--sp-2) * -1);
    border-radius: var(--radius-sm);
    text-align: left;
    color: var(--fg-muted);
    font-size: var(--text-base);
  }
  .notelink:hover {
    background: var(--bg-hover);
  }
  .nname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
  }
  .late {
    flex: none;
    color: var(--danger);
    font-size: var(--text-sm);
  }

  /* The shelf cards: a small cover, the title and who made it, and how far
     in, as a hairline in the shelf's own colour. */
  .shelf-list {
    gap: var(--sp-2);
  }
  .shelf-row {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    width: 100%;
    padding: var(--sp-1) var(--sp-2);
    margin: 0 calc(var(--sp-2) * -1);
    border-radius: var(--radius-sm);
    text-align: left;
    color: var(--fg-muted);
    font-size: var(--text-base);
  }
  .shelf-row:hover {
    background: var(--bg-hover);
  }
  .shelf-cover {
    flex: none;
    width: 34px;
  }
  .shelf-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .shelf-text .nname {
    flex: none;
  }
  .shelf-by {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-faint);
    font-size: var(--text-xs);
  }
  .shelf-bar {
    display: block;
    height: 3px;
    margin-top: 2px;
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    overflow: hidden;
  }
  .shelf-bar span {
    display: block;
    height: 100%;
  }

  /* ── A phone ────────────────────────────────────────────────────────
     The rows a card lists are things to press, and a pointer's row is not a
     fingertip's: each is at least 40 px tall, the tick's circle has a hit
     area well past its 16 px, and the names under "What's going on" are
     chips a thumb can land on. */
  :global([data-phone]) .notelink,
  :global([data-phone]) .shelf-row {
    min-height: 40px;
  }
  :global([data-phone]) .notelink:not(.mail-row),
  :global([data-phone]) .shelf-row {
    align-items: center;
  }
</style>
