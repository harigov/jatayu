<script lang="ts">
  // One topic: what it is aiming at, how well its cards are known and what
  // there is of them today, what has been noticed, what is under way and done,
  // and its cards. With no topic (`place.id` null) it is Unsorted, the same
  // page with only the cards and cases.
  //
  // What can be done with the topic is said once, in the bar over the page.
  // The cards have a list of their own (`PracticeCardList`).

  import { agent } from '../../lib/assistant/agent.svelte'
  import { askAssistant } from '../../lib/goals/plan-actions'
  import { phone } from '../../lib/phone/phone.svelte'
  import { gaveUp, rowLine, todayLine } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import { pinned } from '../../lib/shell/appwindow'
  import type { PracticeRow, PracticeTopic } from '../../lib/types'
  import type { IconName } from '../../lib/icons'
  import { toTopBar, type ListBarSpec } from '../../lib/ui/list-bar'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { menu } from '../../lib/ui/menu.svelte'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import Loading from '../ui/Loading.svelte'
  import PracticeBar from './PracticeBar.svelte'
  import PracticeCardList from './PracticeCardList.svelte'
  import PracticeContentView from './PracticeContentView.svelte'

  const id = $derived(practice.place.at === 'topic' ? practice.place.id : null)
  const summary = $derived(practice.home?.topics.find((t) => t.topic.id === id) ?? null)
  const topic = $derived<PracticeTopic | null>(summary?.topic ?? null)
  /** Deleted, on this device or another, while its page was open. */
  const gone = $derived(id !== null && practice.home !== null && !summary)
  const title = $derived(id === null ? 'No topic' : (topic?.name ?? ''))
  const counts = $derived(id === null ? practice.home?.unsorted : summary?.counts)

  const rows = $derived(practice.rows)
  const cards = $derived(rows?.filter((r) => r.kind === 'card') ?? [])
  const others = $derived(rows?.filter((r) => r.kind !== 'card') ?? [])
  /** Looked at and over with. */
  const isDone = (r: PracticeRow) =>
    !r.unseen && !r.failure && (r.stage === 'added' || r.phase === 'done')
  const groups = $derived(
    [
      { key: 'open', name: 'Under way', rows: others.filter((r) => !isDone(r)) },
      { key: 'done', name: 'Finished', rows: others.filter(isDone) },
    ].filter((g) => g.rows.length > 0),
  )
  const waiting = $derived(cards.filter((r) => r.state === 'waiting').map((r) => r.id))

  const underWay = $derived(
    id !== null && practice.session?.topicId === id && !!practice.sessionCard,
  )
  const today = $derived(summary?.today ?? null)
  const canStart = $derived(underWay || (today?.cards ?? 0) > 0)

  function kindIcon(row: PracticeRow): IconName {
    if (row.kind === 'set') return 'flashcards'
    if (row.kind === 'gaps') return 'target'
    if (row.kind === 'import') return 'upload'
    return row.mode === 'talk' ? 'people' : row.mode === 'teach' ? 'mic' : 'scan'
  }

  function otherMenu(row: PracticeRow): MenuItem[] {
    const to = [...practice.topics, { id: null, name: 'No topic' }].filter((t) => t.id !== id)
    return tidyMenu([
      row.kind !== 'import' && { label: 'Open', run: () => practice.openRow(row) },
      gaveUp(row) && {
        label: 'Try again',
        icon: 'refresh',
        run: () => void practice.retry(row.id),
      },
      {
        label: 'Move to…',
        icon: 'folder',
        items: to.map((t) => ({
          label: t.name,
          run: () => void practice.moveItems([row.id], t.id),
        })),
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

  // ── The topic ────────────────────────────────────────────────────────

  function startCase(mode: 'decide' | 'talk' | 'teach') {
    practice.sheet = { kind: 'case', mode, topicId: id }
  }

  function findGaps() {
    practice.sheet = { kind: 'gaps', topicId: id }
  }

  function newSet() {
    practice.sheet = { kind: 'set', topicId: id, about: '' }
  }

  function bringIn() {
    practice.sheet = { kind: 'import', topicId: id, fileId: null }
  }

  function teachMe(about: PracticeTopic) {
    const aim = about.aim.trim() ? ` What good looks like to me: ${about.aim.trim()}` : ''
    void askAssistant(`Teach me ${about.name}.${aim}`, 'new')
  }

  /** Everything that starts from a topic, under one button. */
  function startMenu(): MenuItem[] {
    return tidyMenu([
      { label: 'Card…', icon: 'plus', run: () => practice.create() },
      { label: 'Set of cards…', icon: 'flashcards', run: newSet },
      { label: 'Import…', icon: 'upload', run: bringIn },
      id !== null && SEP,
      id !== null && { label: 'Decision…', icon: 'scan', run: () => startCase('decide') },
      id !== null && { label: 'Conversation…', icon: 'people', run: () => startCase('talk') },
      id !== null && { label: 'Teach it back…', icon: 'mic', run: () => startCase('teach') },
      id !== null && { label: 'Find my gaps…', icon: 'target', run: findGaps },
    ])
  }

  const spec = $derived.by<ListBarSpec>(() => {
    const about = topic
    return {
      title: title || 'Practice',
      // Neutral while there is something to start: that is the filled one.
      main: { id: 'new', label: 'New', icon: 'plus', menu: startMenu, quiet: canStart },
      actions: [
        // A window of Practice alone has no assistant beside it to answer.
        about &&
          agent.supported &&
          !pinned && {
            id: 'teach',
            label: 'Teach me',
            icon: 'sparkle',
            run: () => teachMe(about),
          },
      ],
      more: about
        ? () => [
            {
              label: 'Edit…',
              icon: 'pencil',
              run: () => (practice.sheet = { kind: 'topic', topic: about }),
            },
            {
              label: about.paused ? 'Resume' : 'Pause',
              icon: about.paused ? 'play' : 'pause',
              run: () => void practice.saveTopic({ ...about, paused: !about.paused }),
            },
            SEP,
            {
              label: 'Delete…',
              icon: 'trash',
              danger: true,
              run: () => practice.deleteTopic(about),
            },
          ]
        : undefined,
    }
  })

  inTopBar(() => {
    const back = { label: 'Back to Practice', run: () => practice.back() }
    return gone ? { title: 'Practice', back } : { ...toTopBar(spec), back }
  })

  // ── What has been noticed ────────────────────────────────────────────

  /** The notes being changed. Null while they are only being read. */
  let draft = $state<string | null>(null)
  let saving = $state(false)

  async function saveNotes() {
    if (!topic || draft === null) return
    saving = true
    const saved = await practice.saveTopic({ ...topic, notes: draft.trim() })
    saving = false
    if (saved) draft = null
  }
</script>

{#if !phone.on && !gone}
  <ListBar {spec} />
{/if}

<div class="scroll topic-page" use:pullToRefresh={{ refresh: () => practice.reload() }}>
  <div class="page-column">
    {#if practice.problem && !practice.sheet}
      <p class="error" role="alert">{practice.problem}</p>
    {/if}

    {#if gone}
      <EmptyState lead="This topic was deleted.">
        {#snippet action()}
          <button class="btn" onclick={() => practice.goHome()}>Back to Practice</button>
        {/snippet}
      </EmptyState>
    {:else}
      {#if topic?.aim || topic?.paused}
        <header>
          {#if topic.aim}<p class="aim">{topic.aim}</p>{/if}
          {#if topic.paused}
            <p class="hint">Paused. These cards are asked only when you start them here.</p>
          {/if}
        </header>
      {/if}

      {#if counts && counts.cards > 0}
        <section class="page-card" aria-label="This topic’s cards">
          <PracticeBar {counts} legend />
          {#if today}
            <div class="today">
              <div class="words" aria-live="polite">
                <p class="count">
                  {#if underWay}
                    You have a session in progress
                  {:else if today.left > 0}
                    {today.left.toLocaleString('en-US')} left today · {todayLine(today)}
                  {:else}
                    Nothing due today
                  {/if}
                </p>
                {#if today.full}
                  <p class="hint">
                    {topic?.pace
                      ? `No new cards today: ${today.due.toLocaleString('en-US')} due`
                      : 'No new cards while you have a backlog.'}
                  </p>
                {/if}
              </div>
              {#if canStart}
                <button class="btn btn-primary" onclick={() => void practice.startSession(id)}>
                  {underWay ? 'Continue' : 'Start'}
                </button>
              {/if}
            </div>
          {/if}
          {#if waiting.length > 0}
            <div class="today">
              <p class="hint">
                {waiting.length === 1
                  ? '1 card is waiting to be begun.'
                  : `${waiting.length.toLocaleString('en-US')} cards are waiting to be begun.`}
              </p>
              <button
                class="btn btn-sm"
                onclick={() => void practice.setCardState(waiting, 'learning')}
              >
                Begin all
              </button>
            </div>
          {/if}
          {#if topic}
            <button class="pace" onclick={() => (practice.sheet = { kind: 'pace', topic })}>
              <span>
                {topic.pace
                  ? `${topic.pace.newADay} new a day, ${topic.pace.mostADay.toLocaleString('en-US')} at most`
                  : 'Five cards a session, two of them new'}
              </span>
              <Icon name="chevron" size={12} />
            </button>
          {/if}
        </section>
      {/if}

      {#if topic && (topic.notes.trim() || rows?.length)}
        <section class="page-card" aria-labelledby="practice-noticed">
          <div class="head">
            <h2 class="eyebrow" id="practice-noticed">Weak spots</h2>
            {#if draft === null}
              <button class="btn btn-sm" onclick={() => (draft = topic.notes)}>Edit</button>
            {/if}
          </div>
          {#if draft !== null}
            <textarea class="field" rows="6" aria-label="Notes on this topic" bind:value={draft}
            ></textarea>
            <div class="buttons">
              <button class="btn btn-sm" disabled={saving} onclick={() => (draft = null)}>
                Cancel
              </button>
              <button class="btn btn-sm btn-primary" disabled={saving} onclick={saveNotes}>
                Save
              </button>
            </div>
          {:else if topic.notes.trim()}
            <PracticeContentView content={{ text: topic.notes }} compact />
          {:else}
            <p class="hint">Weak spots from your rounds and cases appear here.</p>
          {/if}
        </section>
      {/if}

      {#if rows === null}
        <Loading />
      {:else if rows.length === 0}
        <EmptyState lead="Nothing here yet" centred={false}>
          {#snippet note()}
            {id === null
              ? 'Cards without a topic appear here.'
              : 'Make a set of cards, or press New for the other ways to begin.'}
          {/snippet}
          {#snippet action()}
            {#if id === null}
              <button class="btn" onclick={() => practice.create()}>Write a card</button>
            {:else}
              <button class="btn" onclick={newSet}>Set of cards…</button>
            {/if}
          {/snippet}
        </EmptyState>
      {:else}
        {#each groups as group (group.key)}
          <section class="page-card" aria-labelledby="practice-{group.key}">
            <h2 class="eyebrow" id="practice-{group.key}">{group.name}</h2>
            <ul>
              {#each group.rows as row (row.id)}
                <li>
                  <button
                    class="list-row row"
                    onclick={() => practice.openRow(row)}
                    oncontextmenu={(e) => menu.show(e, otherMenu(row))}
                  >
                    <span class="kind" aria-hidden="true">
                      <Icon name={kindIcon(row)} size={18} />
                    </span>
                    <span class="text">
                      <span class="name">{row.title}</span>
                      <span class="line" class:failed={gaveUp(row)}>
                        {#if row.unseen}<span class="state">New</span>{/if}{row.unseen
                          ? ` · ${rowLine(row)}`
                          : rowLine(row)}
                      </span>
                    </span>
                  </button>
                </li>
              {/each}
            </ul>
          </section>
        {/each}

        {#if cards.length > 0}
          <PracticeCardList rows={cards} topicId={id} />
        {/if}
      {/if}
    {/if}
  </div>
</div>

<style>
  .topic-page {
    flex: 1;
    min-height: 0;
  }
  header p {
    max-width: var(--measure);
    margin: 0 0 var(--sp-2);
    line-height: var(--leading-normal);
  }
  .aim {
    color: var(--fg-muted);
  }
  .hint {
    margin: 0;
  }

  .page-card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .page-card h2 {
    margin: 0;
  }
  .today {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
  }
  .words {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .count {
    margin: 0;
    font-size: var(--text-md);
    font-weight: 600;
  }
  .pace {
    display: flex;
    align-self: flex-start;
    align-items: center;
    gap: var(--sp-2);
    min-height: 32px;
    padding: 0;
    text-align: left;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .pace:hover {
    color: var(--fg);
  }
  .head,
  .buttons {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .head {
    justify-content: space-between;
  }
  .buttons {
    justify-content: flex-end;
  }
  li + li {
    border-top: 1px solid var(--border);
  }
  ul {
    margin: 0 calc(var(--sp-2) * -1);
    padding: 0;
    list-style: none;
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    width: 100%;
    min-width: 0;
    min-height: 44px;
    margin: 0;
    padding: var(--sp-2);
    text-align: left;
  }
  .kind {
    display: flex;
    flex: none;
    color: var(--fg-subtle);
  }
  .text {
    display: flex;
    flex: 1;
    min-width: 0;
    flex-direction: column;
    gap: 1px;
  }
  .name {
    font-weight: 500;
  }
  .state {
    color: var(--fg-muted);
    font-weight: 500;
  }
  .name,
  .line {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .line {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .line.failed {
    color: var(--danger);
    white-space: normal;
  }

  :global([data-phone]) .row {
    min-height: 52px;
  }
  :global([data-phone]) .pace {
    min-height: 44px;
  }
</style>
