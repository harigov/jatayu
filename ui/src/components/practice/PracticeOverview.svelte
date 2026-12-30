<script lang="ts">
  // Practice's first page: today, painted, then what is under way, then the
  // topics. It answers one question first, which is whether there is something
  // to go over today.

  import { friendlyDate, plural, pluralWord } from '../../lib/format'
  import {
    STARTER_TOPICS,
    gaveUp,
    rowLine,
    setWaits,
    todayLine,
    topicLine,
  } from '../../lib/practice/practice'
  import type { StarterTopic } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import { listedTopics, topicMenu } from '../../lib/practice/topics'
  import { phone } from '../../lib/phone/phone.svelte'
  import type { IconName } from '../../lib/icons'
  import { addDays, todayIso } from '../../lib/time'
  import { toTopBar, type ListBarSpec } from '../../lib/ui/list-bar'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { menu } from '../../lib/ui/menu.svelte'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import type { PracticeRow } from '../../lib/types'
  import BackColumns from '../ui/charts/BackColumns.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import Loading from '../ui/Loading.svelte'
  import PracticeBar from './PracticeBar.svelte'

  const home = $derived(practice.home)
  const topics = $derived(listedTopics())
  /** A session over everything, left in the middle. */
  const underWay = $derived(
    practice.session?.topicId === null && practice.sessionCard ? practice.session : null,
  )
  const toAsk = $derived(!!underWay || (home?.session.cards ?? 0) > 0)
  const nothing = $derived(
    !!home &&
      home.topics.length === 0 &&
      home.open.length === 0 &&
      !home.unsortedAny &&
      !practice.adding,
  )

  // ── What comes due ───────────────────────────────────────────────────

  const days = $derived(
    (home?.ahead ?? []).map((value, i) => {
      const id = addDays(todayIso(), i)
      return { id, value, title: `${friendlyDate(id)}: ${plural(value, 'card')}` }
    }),
  )
  const coming = $derived(days.filter((d) => d.value > 0))
  /** The next day after today with something due. */
  const next = $derived(days.slice(1).find((d) => d.value > 0))

  /** "today", "tomorrow", "Tuesday", "4 January", inside a sentence. */
  function when(iso: string): string {
    const day = friendlyDate(iso)
    return day === 'Today' || day === 'Tomorrow' ? day.toLowerCase() : day
  }

  // ── Under way ────────────────────────────────────────────────────────

  /** Whether it is the person it waits for, and not a model. */
  function waits(row: PracticeRow): boolean {
    if (gaveUp(row)) return true
    if (row.kind === 'set') return !!row.stage && setWaits({ stage: row.stage })
    return row.phase === 'ready' || row.phase === 'open' || row.phase === 'done'
  }
  const open = $derived([...(home?.open ?? [])].sort((a, b) => Number(waits(b)) - Number(waits(a))))

  function rowIcon(row: PracticeRow): IconName {
    if (row.kind === 'set') return 'flashcards'
    if (row.kind === 'gaps') return 'target'
    if (row.kind === 'import') return 'book'
    return row.mode === 'talk' ? 'people' : row.mode === 'teach' ? 'mic' : 'scan'
  }

  function openMenu(row: PracticeRow): MenuItem[] {
    return tidyMenu([
      row.kind !== 'import' && { label: 'Open', run: () => practice.openRow(row) },
      gaveUp(row) && {
        label: 'Try again',
        icon: 'refresh',
        run: () => void practice.retry(row.id),
      },
      SEP,
      {
        label: 'Delete',
        icon: 'trash',
        danger: true,
        run: () => void practice.deleteItems([row.id]),
      },
    ])
  }

  function rowMenu(e: MouseEvent, row: PracticeRow) {
    e.stopPropagation()
    menu.show(e, openMenu(row))
  }

  // ── The bar ──────────────────────────────────────────────────────────

  const sheet = (to: NonNullable<typeof practice.sheet>) => () => (practice.sheet = to)
  const newSet = sheet({ kind: 'set', topicId: null, about: '' })
  const importDeck = sheet({ kind: 'import', topicId: null, fileId: null })

  function addMenu(): MenuItem[] {
    return [
      { label: 'Card…', icon: 'plus', run: () => practice.create() },
      { label: 'Set of cards…', icon: 'flashcards', run: newSet },
      { label: 'Case…', icon: 'scan', run: sheet({ kind: 'case', mode: 'decide', topicId: null }) },
      { label: 'Find my gaps…', icon: 'target', run: sheet({ kind: 'gaps', topicId: null }) },
      SEP,
      { label: 'Topic…', icon: 'folder', run: sheet({ kind: 'topic', topic: null }) },
      { label: 'Import…', icon: 'upload', run: importDeck },
    ]
  }

  const listSpec = $derived<ListBarSpec>({
    title: 'Overview',
    // Neutral while cards are due: Start is what the page is for then.
    main: { id: 'new', label: 'New', icon: 'plus', menu: addMenu, quiet: toAsk },
    more: () => [{ label: 'Refresh', icon: 'refresh', run: () => void practice.reload() }],
  })

  inTopBar(() => toTopBar(listSpec))

  // ── Beginning ────────────────────────────────────────────────────────

  const STARTER_ICONS: Record<string, IconName> = {
    Decisions: 'scan',
    'Hard conversations': 'people',
    'Judging people': 'eye',
    Vocabulary: 'book',
    'Music theory': 'volume',
    Poker: 'layers',
  }

  let starting = $state(false)

  /** Begin with one of the suggested topics, as it is: it is the person's to
   *  change from its page. */
  async function begin(starter: StarterTopic) {
    if (starting) return
    starting = true
    const topic = await practice.newTopic({ ...starter, skills: [...starter.skills] })
    const saved = topic && (await practice.saveTopic(topic))
    starting = false
    if (saved) practice.openTopic(saved.id)
  }
</script>

{#if !phone.on}
  <ListBar spec={listSpec} />
{/if}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="scroll body"
  use:pullToRefresh={{ refresh: () => practice.reload() }}
  oncontextmenu={(e) => menu.show(e, addMenu())}
>
  <div class="page-column">
    {#if practice.problem && !practice.sheet}
      <p class="error" role="alert">{practice.problem}</p>
    {/if}

    {#if !home}
      {#if practice.loading}
        <Loading centred />
      {:else}
        <EmptyState lead="Practice couldn’t be loaded">
          {#snippet action()}
            <button class="btn" onclick={() => void practice.reload()}>Try again</button>
          {/snippet}
        </EmptyState>
      {/if}
    {:else if nothing}
      <EmptyState lead="Nothing to practice yet" centred={false}>
        {#snippet note()}
          Remember what you learn and rehearse hard talks before they count.
        {/snippet}
      </EmptyState>
      <ul class="tiles">
        {@render tile('flashcards', 'Set of cards', 'Say what you want to learn.', newSet)}
        {@render tile('upload', 'Import a deck', 'From Anki, a spreadsheet or a list.', importDeck)}
        {@render tile('pencil', 'Write a card', 'One idea to remember.', () => practice.create())}
      </ul>
      <section aria-labelledby="practice-starters">
        <h2 class="eyebrow" id="practice-starters">Topics to begin with</h2>
        <ul class="tiles">
          {#each STARTER_TOPICS as starter (starter.name)}
            {@render tile(
              STARTER_ICONS[starter.name] ?? 'folder',
              starter.name,
              starter.aim,
              () => begin(starter),
              starting,
            )}
          {/each}
        </ul>
      </section>
    {:else}
      <section
        class="page-card today"
        data-scene="hue"
        data-app="practice"
        aria-labelledby="practice-today"
      >
        <h2 class="eyebrow" id="practice-today">Today</h2>
        {#if toAsk}
          <div class="lead">
            <p class="figure">
              <span class="viz-hero">{home.session.left.toLocaleString('en-US')}</span>
              {pluralWord(home.session.left, 'card')} today
            </p>
            <p class="quiet">
              {todayLine(home.session)} ·
              {#if home.session.full}
                No new cards today: {home.session.due.toLocaleString('en-US')} due
              {:else}
                {home.session.due.toLocaleString('en-US')} due
              {/if}
            </p>
            {#if underWay}
              <p class="quiet">Card {underWay.at + 1} of {underWay.cards.length}</p>
            {/if}
          </div>
          <button class="btn btn-primary go" onclick={() => void practice.startSession()}>
            {underWay ? 'Continue' : `Start ${plural(home.session.cards, 'card')}`}
          </button>
        {:else}
          <div class="lead">
            <p class="calm">Nothing more to practice today</p>
            {#if next}
              <p class="quiet">{plural(next.value, 'card')} due {when(next.id)}.</p>
            {/if}
          </div>
          <button class="btn btn-outline go" onclick={(e) => menu.show(e, addMenu())}>New…</button>
        {/if}
        {#if coming.length > 0}
          <div class="ahead">
            <p class="quiet">Due in the next {days.length} days</p>
            <BackColumns
              columns={days}
              label="Cards due in the next {days.length} days. {coming
                .map((d) => d.title)
                .join(', ')}"
              now={todayIso()}
            />
          </div>
        {/if}
      </section>

      {#if open.length > 0 || practice.adding}
        <section aria-labelledby="practice-open">
          <h2 class="eyebrow" id="practice-open">Under way</h2>
          <ul class="page-card stack">
            {#if practice.adding}
              {@const { name, progress } = practice.adding}
              <li>
                <div class="entry">
                  <span class="mark"><Icon name="upload" size={18} /></span>
                  <span class="what">
                    <span class="name">{name}</span>
                    <span class="line">
                      <span aria-live="polite">
                        {progress.stage === 'media' ? 'Keeping pictures and sound' : 'Adding cards'}
                      </span>
                      {#if progress.of > 0}
                        · {progress.done.toLocaleString('en-US')} of {progress.of.toLocaleString(
                          'en-US',
                        )}
                      {/if}
                    </span>
                    {@render meter(progress.done, progress.of, `Adding ${name}`)}
                  </span>
                </div>
              </li>
            {/if}
            {#each open as row (row.id)}
              <li>
                {#if row.kind === 'import'}
                  <div
                    class="entry"
                    role="group"
                    aria-label={row.title}
                    oncontextmenu={(e) => rowMenu(e, row)}
                  >
                    {@render rowBody(row)}
                  </div>
                {:else}
                  <button
                    class="entry pressable"
                    onclick={() => practice.openRow(row)}
                    oncontextmenu={(e) => rowMenu(e, row)}
                  >
                    {@render rowBody(row)}
                  </button>
                {/if}
                {#if gaveUp(row)}
                  <button
                    class="btn btn-sm btn-outline"
                    onclick={() => void practice.retry(row.id)}
                  >
                    Try again
                  </button>
                {/if}
                {#if row.kind === 'import'}
                  <IconButton
                    icon="more"
                    label="More"
                    onclick={(e: MouseEvent) => menu.show(e, openMenu(row))}
                  />
                {/if}
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      <section aria-labelledby="practice-topics">
        <h2 class="eyebrow" id="practice-topics">Topics</h2>
        {#if topics.length === 0 && !home.unsortedAny}
          <p class="quiet">No topics yet.</p>
        {:else}
          <ul class="page-card stack">
            {#each topics as summary (summary.topic.id)}
              <li>
                <button
                  class="entry pressable topic-row"
                  class:paused={summary.topic.paused}
                  onclick={() => practice.openTopic(summary.topic.id)}
                  oncontextmenu={(e) => {
                    e.stopPropagation()
                    menu.show(e, topicMenu(summary))
                  }}
                >
                  <span class="what">
                    <span class="name">{summary.topic.name}</span>
                    <span class="line">{topicLine(summary)}</span>
                  </span>
                  <span class="known"><PracticeBar counts={summary.counts} /></span>
                  <span class="due">
                    {!summary.topic.paused && summary.today.left > 0
                      ? `${summary.today.left.toLocaleString('en-US')} today`
                      : ''}
                  </span>
                </button>
              </li>
            {/each}
            {#if home.unsortedAny}
              <li>
                <button class="entry pressable topic-row" onclick={() => practice.openTopic(null)}>
                  <span class="what">
                    <span class="name">No topic</span>
                    <span class="line">
                      {home.unsorted.cards > 0
                        ? plural(home.unsorted.cards, 'card')
                        : 'Without a topic'}
                    </span>
                  </span>
                  <span class="known"><PracticeBar counts={home.unsorted} /></span>
                  <span class="due"></span>
                </button>
              </li>
            {/if}
          </ul>
        {/if}
      </section>
    {/if}
  </div>
</div>

{#snippet rowBody(row: PracticeRow)}
  <span class="mark"><Icon name={rowIcon(row)} size={18} /></span>
  <span class="what">
    <span class="name">{row.title}</span>
    <span class="line">
      {#if row.unseen}<span class="state">New</span>{/if}{row.unseen
        ? ` · ${rowLine(row)}`
        : rowLine(row)}
    </span>
    {#if row.kind === 'set' && row.stage === 'write' && row.planned > 0}
      {@render meter(row.written, row.planned)}
    {/if}
  </span>
  <span class="topic">{practice.topicName(row.topicId)}</span>
{/snippet}

{#snippet tile(icon: IconName, name: string, line: string, run: () => unknown, disabled = false)}
  <li>
    <button class="page-card tile" {disabled} onclick={() => run()}>
      <span class="mark"><Icon name={icon} size={22} /></span>
      <span class="name">{name}</span>
      <span class="line">{line}</span>
    </button>
  </li>
{/snippet}

<!-- How far along something is. Its words stand over it, so it is named only
     where they do not say the same. -->
{#snippet meter(done: number, of: number, label?: string)}
  <span
    class="meter viz-track"
    role={label ? 'progressbar' : undefined}
    aria-label={label}
    aria-valuemin={label ? 0 : undefined}
    aria-valuemax={label ? of : undefined}
    aria-valuenow={label ? done : undefined}
    aria-hidden={!label}
  >
    <span class="viz-bar" style:width="{of > 0 ? Math.min(100, (done / of) * 100) : 0}%"></span>
  </span>
{/snippet}

<style>
  .body {
    flex: 1;
    min-height: 0;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  p {
    margin: 0;
  }
  h2.eyebrow {
    margin: 0 0 var(--sp-2);
  }
  .quiet {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  /* ── Today, painted (`styles/scenes.css`) ───────────────────────────── */

  .today {
    --card-x: var(--sp-5);
    --card-b: var(--sp-5);
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: var(--sp-3);
    border-color: transparent;
    background: var(--scene);
    background-origin: border-box;
  }
  .today h2 {
    flex-basis: 100%;
    margin: 0;
    color: var(--fg);
    font-size: var(--text-base);
  }
  .lead {
    min-width: 0;
  }
  .figure {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 var(--sp-2);
    color: var(--fg-muted);
  }
  .calm {
    font-size: var(--text-lg);
    font-weight: 600;
  }
  .ahead {
    flex-basis: 100%;
    min-width: 0;
  }
  .ahead p {
    margin-bottom: var(--sp-2);
  }

  /* ── Rows of one card ──────────────────────────────────────────────── */

  .stack {
    padding: var(--sp-2);
  }
  .stack li {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .stack li + li {
    border-top: 1px solid var(--border);
  }
  .entry {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--sp-3);
    min-width: 0;
    min-height: 56px;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    color: var(--fg);
    text-align: left;
  }
  .pressable:hover {
    background: var(--bg-hover);
  }
  .mark {
    display: grid;
    flex: none;
    place-items: center;
    color: var(--app, var(--fg-subtle));
  }
  .what {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .name {
    min-width: 0;
    overflow-wrap: anywhere;
    font-weight: 500;
  }
  .line {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
    overflow-wrap: anywhere;
  }
  .state {
    color: var(--fg-muted);
    font-weight: 500;
  }
  .topic {
    flex: none;
    max-width: 30%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .meter {
    display: block;
    max-width: 24rem;
    height: 4px;
    margin-top: var(--sp-1);
    overflow: hidden;
    border-radius: var(--radius-pill);
  }
  .meter .viz-bar {
    --c: var(--app, var(--accent));
    display: block;
    height: 100%;
  }

  .known {
    display: flex;
    flex: 0 1 16rem;
    min-width: 0;
  }
  .due {
    flex: none;
    min-width: 5.5rem;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .paused .name {
    color: var(--fg-subtle);
  }

  /* ── Beginning ─────────────────────────────────────────────────────── */

  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(16rem, 100%), 1fr));
    gap: var(--sp-3);
  }
  .tile {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    width: 100%;
    height: 100%;
    color: var(--fg);
    text-align: left;
  }
  .tile:hover {
    border-color: var(--border-strong);
  }

  /* ── A phone ───────────────────────────────────────────────────────── */

  :global([data-phone]) .today {
    --card-x: var(--sp-4);
    --card-b: var(--sp-4);
    padding: var(--sp-4);
  }
  :global([data-phone]) .go {
    min-height: 44px;
  }
  :global([data-phone]) .topic {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .topic-row {
    flex-wrap: wrap;
    gap: var(--sp-1) var(--sp-3);
  }
  :global([data-phone]) .topic-row .known {
    order: 1;
    flex-basis: 100%;
  }
</style>
