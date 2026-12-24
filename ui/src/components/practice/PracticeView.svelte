<script lang="ts">
  // Practice: one page, with no sidebar, like the Overview.
  //
  // The first screen answers one question -- is there something to go over
  // today -- and then lists what is under way and the topics. Everything
  // else is a page over it (a topic, a session, a case or a round), chosen
  // by `practice.place`, or a sheet, chosen by `practice.sheet`. The sheets
  // are all drawn here so that any page can ask for one.

  import { plural } from '../../lib/format'
  import { toTopBar, type ListBarSpec } from '../../lib/ui/list-bar'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { menu } from '../../lib/ui/menu.svelte'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import {
    STARTER_TOPICS,
    gaveUp,
    rowLine,
    sessionLine,
    topicLine,
  } from '../../lib/practice/practice'
  import type { StarterTopic } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import type { PracticeRow, PracticeTopicSummary } from '../../lib/types'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import Loading from '../ui/Loading.svelte'
  import PracticeCardSheet from './PracticeCardSheet.svelte'
  import PracticeImportSheet from './PracticeImportSheet.svelte'
  import PracticeItemPage from './PracticeItemPage.svelte'
  import PracticeSession from './PracticeSession.svelte'
  import PracticeStartSheet from './PracticeStartSheet.svelte'
  import PracticeTopicPage from './PracticeTopicPage.svelte'
  import PracticeTopicSheet from './PracticeTopicSheet.svelte'

  void practice.start()

  // A phone's back button goes up one page, twice from a page opened over a
  // topic. The second is a step: the same page shows what was under it.
  closesOnBack(
    () => practice.depth > 0,
    () => practice.back(),
  )
  closesOnBack(
    () => practice.depth > 1,
    () => practice.back(),
    { step: true },
  )

  const home = $derived(practice.home)
  /** A session over everything, left in the middle. */
  const underWay = $derived(
    practice.session?.topicId === null && practice.sessionCard ? practice.session : null,
  )
  const nothing = $derived(
    !!home && home.topics.length === 0 && home.open.length === 0 && !home.unsortedAny,
  )

  function addMenu(): MenuItem[] {
    return [
      { label: 'Card…', icon: 'plus', run: () => practice.create() },
      {
        label: 'Decision…',
        icon: 'scan',
        run: () => (practice.sheet = { kind: 'case', mode: 'decide', topicId: null }),
      },
      {
        label: 'Conversation…',
        icon: 'people',
        run: () => (practice.sheet = { kind: 'case', mode: 'talk', topicId: null }),
      },
      {
        label: 'Teach it back…',
        icon: 'mic',
        run: () => (practice.sheet = { kind: 'case', mode: 'teach', topicId: null }),
      },
      {
        label: 'Find my gaps…',
        icon: 'target',
        run: () => (practice.sheet = { kind: 'gaps', topicId: null }),
      },
      SEP,
      {
        label: 'Import…',
        icon: 'upload',
        run: () => (practice.sheet = { kind: 'import', topicId: null, fileId: null }),
      },
      { label: 'Topic…', icon: 'folder', run: newTopic },
    ]
  }

  function newTopic() {
    practice.sheet = { kind: 'topic', topic: null }
  }

  const listSpec = $derived<ListBarSpec>({
    title: 'Practice',
    main: { id: 'new', label: 'New', icon: 'plus', menu: addMenu },
    more: () => [{ label: 'Refresh', icon: 'refresh', run: () => void practice.reload() }],
  })

  inTopBar(() => (practice.place.at === 'home' ? toTopBar(listSpec) : null))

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

  function topicMenu({ topic }: PracticeTopicSummary): MenuItem[] {
    return tidyMenu([
      { label: 'Open', icon: 'folder', run: () => practice.openTopic(topic.id) },
      { label: 'Edit…', icon: 'pencil', run: () => (practice.sheet = { kind: 'topic', topic }) },
      {
        label: topic.paused ? 'Resume' : 'Pause',
        icon: topic.paused ? 'play' : 'pause',
        run: () => void practice.saveTopic({ ...topic, paused: !topic.paused }),
      },
      SEP,
      { label: 'Delete…', icon: 'trash', danger: true, run: () => practice.deleteTopic(topic) },
    ])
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

  function closeSheet() {
    practice.problem = null
    practice.closeSheet()
  }
</script>

<div class="practice card-page" style:--tint="var(--app-practice)">
  {#if practice.place.at === 'home'}
    {#if !phone.on}
      <ListBar spec={listSpec} />
    {/if}

    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="scroll body"
      use:pullToRefresh={{ refresh: () => practice.reload() }}
      oncontextmenu={(e) => menu.show(e, addMenu())}
    >
      <div class="column">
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
            {#snippet icon()}<Icon name="target" size={28} />{/snippet}
            {#snippet note()}
              Remember what you learn and rehearse hard talks before they count. Pick a topic below,
              or press New.
            {/snippet}
          </EmptyState>
          <ul class="starters">
            {#each STARTER_TOPICS as starter (starter.name)}
              <li>
                <button class="page-card entry" disabled={starting} onclick={() => begin(starter)}>
                  <span class="name">{starter.name}</span>
                  <span class="line">{starter.aim}</span>
                </button>
              </li>
            {/each}
          </ul>
        {:else}
          <section class="page-card today" aria-label="Due today">
            <h2 class="eyebrow">Due today</h2>
            {#if underWay}
              <p class="count">Card {underWay.at + 1} of {underWay.cards.length}</p>
              <button class="btn btn-primary" onclick={() => void practice.startSession()}>
                Continue
              </button>
            {:else if home.session.cards > 0}
              <p class="count">{sessionLine(home.session)}</p>
              <button class="btn btn-primary" onclick={() => void practice.startSession()}>
                Start
              </button>
            {:else}
              <p class="quiet">{sessionLine(home.session)}</p>
            {/if}
            {#if home.session.full}
              <p class="quiet full">No new cards while you have a backlog.</p>
            {/if}
          </section>

          {#if home.open.length > 0}
            <ul class="page-card stack" aria-label="Under way">
              {#each home.open as row (row.id)}
                <li>
                  {#if row.kind === 'import'}
                    <div
                      class="entry"
                      role="group"
                      aria-label={row.title}
                      oncontextmenu={(e) => {
                        e.stopPropagation()
                        menu.show(e, openMenu(row))
                      }}
                    >
                      <span class="name">{row.title}</span>
                      <span class="line">{rowLine(row)}</span>
                      {#if gaveUp(row)}
                        <span class="again">
                          <button class="btn btn-sm" onclick={() => void practice.retry(row.id)}>
                            Try again
                          </button>
                          <button
                            class="btn btn-sm btn-ghost-danger"
                            onclick={() => void practice.deleteItems([row.id])}
                          >
                            Delete
                          </button>
                        </span>
                      {/if}
                    </div>
                  {:else}
                    <button
                      class="entry"
                      onclick={() => practice.openRow(row)}
                      oncontextmenu={(e) => {
                        e.stopPropagation()
                        menu.show(e, openMenu(row))
                      }}
                    >
                      <span class="head">
                        <span class="name">{row.title}</span>
                        <span class="topic">{practice.topicName(row.topicId)}</span>
                      </span>
                      <span class="line">
                        {#if row.unseen}<span class="state">New</span>{/if}{row.unseen
                          ? ` · ${rowLine(row)}`
                          : rowLine(row)}
                      </span>
                    </button>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}

          <section aria-labelledby="practice-topics">
            <div class="section-head">
              <h2 class="eyebrow" id="practice-topics">Topics</h2>
              <button class="btn btn-sm" onclick={newTopic}>New topic</button>
            </div>
            {#if home.topics.length === 0 && !home.unsortedAny}
              <p class="quiet">No topics yet.</p>
            {:else}
              <ul class="page-card topics">
                {#each home.topics as summary (summary.topic.id)}
                  <li>
                    <button
                      class="list-row topic-row"
                      onclick={() => practice.openTopic(summary.topic.id)}
                      oncontextmenu={(e) => {
                        e.stopPropagation()
                        menu.show(e, topicMenu(summary))
                      }}
                    >
                      <span class="name">{summary.topic.name}</span>
                      <span class="line">{topicLine(summary)}</span>
                    </button>
                  </li>
                {/each}
                {#if home.unsortedAny}
                  <li>
                    <button class="list-row topic-row" onclick={() => practice.openTopic(null)}>
                      <span class="name">No topic</span>
                      <span class="line">
                        {home.unsorted.cards > 0
                          ? plural(home.unsorted.cards, 'card')
                          : 'Without a topic'}
                      </span>
                    </button>
                  </li>
                {/if}
              </ul>
            {/if}
          </section>
        {/if}
      </div>
    </div>
  {:else if practice.place.at === 'topic'}
    {#key practice.place.id}
      <PracticeTopicPage />
    {/key}
  {:else if practice.place.at === 'session'}
    <PracticeSession />
  {:else}
    {#key practice.place.id}
      <PracticeItemPage />
    {/key}
  {/if}
</div>

{#if practice.sheet}
  {@const sheet = practice.sheet}
  {#key sheet}
    {#if sheet.kind === 'card'}
      <PracticeCardSheet item={sheet.item} topicId={sheet.topicId} onclose={closeSheet} />
    {:else if sheet.kind === 'topic'}
      <PracticeTopicSheet topic={sheet.topic} onclose={closeSheet} />
    {:else if sheet.kind === 'case'}
      <PracticeStartSheet
        kind="case"
        mode={sheet.mode}
        topicId={sheet.topicId}
        onclose={closeSheet}
      />
    {:else if sheet.kind === 'gaps'}
      <PracticeStartSheet kind="gaps" topicId={sheet.topicId} onclose={closeSheet} />
    {:else}
      <PracticeImportSheet topicId={sheet.topicId} fileId={sheet.fileId} onclose={closeSheet} />
    {/if}
  {/key}
{/if}

<style>
  .practice {
    /* A stated height, not a stretched one: see `.shell-stage` in app.css. */
    height: 100%;
    display: flex;
    flex: 1;
    min-width: 0;
    flex-direction: column;
  }

  .body {
    flex: 1;
    min-height: 0;
    padding: var(--sp-4) var(--sp-5) var(--fab-clear);
  }
  .column {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    max-width: var(--page-w);
    margin-inline: auto;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  /* What is under way: rows of one card. */
  .stack {
    padding: var(--sp-2);
  }
  .stack li + li {
    border-top: 1px solid var(--border);
  }
  .stack .entry {
    justify-content: center;
    min-height: 56px;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
  }
  .stack button.entry:hover {
    background: var(--bg-hover);
  }
  .starters {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(16rem, 100%), 1fr));
    gap: var(--sp-3);
  }
  .starters .entry {
    height: 100%;
  }

  .today {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
  }
  .today p {
    margin: 0;
  }
  .today h2 {
    flex-basis: 100%;
    margin: 0;
  }
  .count {
    font-size: var(--text-md);
    font-weight: 600;
  }
  .full {
    flex-basis: 100%;
  }
  .quiet {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .entry {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    width: 100%;
    text-align: left;
    color: var(--fg);
  }
  .starters .entry:hover {
    border-color: var(--border-strong);
  }
  .head {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    min-width: 0;
  }
  .name {
    min-width: 0;
    overflow-wrap: anywhere;
    font-weight: 500;
  }
  .starters .name {
    font-weight: 600;
  }
  .topic {
    margin-left: auto;
    flex: none;
    max-width: 40%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .state {
    color: var(--fg-muted);
    font-weight: 500;
  }
  .line {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }
  .again {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
  }

  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    margin-bottom: var(--sp-2);
  }
  .section-head h2 {
    margin: 0;
  }
  .topics {
    padding: var(--sp-2);
  }
  .topic-row {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-1) var(--sp-3);
    /* The card's own padding is the inset: names stand where titles above do. */
    width: 100%;
    margin: 0;
    min-height: 40px;
    padding: var(--sp-2) var(--sp-3);
    text-align: left;
  }

  /* What Practice's sheets share. `Sheet` draws the frame and carries no
     styles for what is inside, so the forms are dressed once here. */
  :global(.practice-sheet .practice-form) {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  :global(.practice-sheet .practice-form label:not(.check-row)) {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  :global(.practice-sheet .practice-form .field) {
    width: 100%;
  }
  :global(.practice-sheet .practice-form textarea) {
    resize: vertical;
  }

  :global([data-phone]) .body {
    padding: var(--sp-3) var(--sp-3) var(--fab-clear);
  }
  :global([data-phone]) .topic {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .topic-row {
    min-height: 52px;
  }
</style>
