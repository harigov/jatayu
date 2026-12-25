<script lang="ts">
  // One topic: what it is aiming at, what has been noticed, and everything in
  // it. With no topic (`place.id` null) it is Unsorted, the same page with
  // only the cards and cases.
  //
  // What can be done with the topic is in the action pane, as with anything
  // else that is open; with cards ticked the pane is theirs instead. A book
  // brought in can be hundreds of cards, so they are drawn a hundred at a
  // time and the ones off screen are not laid out.

  import { agent } from '../../lib/assistant/agent.svelte'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import { pinned } from '../../lib/shell/appwindow'
  import { plural } from '../../lib/format'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { menu } from '../../lib/ui/menu.svelte'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import { askAssistant } from '../../lib/goals/plan-actions'
  import { gaveUp, rowLine } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { todayIso } from '../../lib/time'
  import type { PracticeItemId, PracticeRow, PracticeTopic, PracticeTopicId } from '../../lib/types'
  import ActionPane from '../ui/ActionPane.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'
  import PracticeContentView from './PracticeContentView.svelte'

  const PAGE = 100

  const id = $derived(practice.place.at === 'topic' ? practice.place.id : null)
  const summary = $derived(practice.home?.topics.find((t) => t.topic.id === id) ?? null)
  const topic = $derived<PracticeTopic | null>(summary?.topic ?? null)
  /** Deleted, on this device or another, while its page was open. */
  const gone = $derived(id !== null && practice.home !== null && !summary)
  const title = $derived(id === null ? 'No topic' : (topic?.name ?? ''))

  const rows = $derived(practice.rows)
  const cards = $derived(rows?.filter((r) => r.kind === 'card') ?? [])
  const others = $derived(rows?.filter((r) => r.kind !== 'card') ?? [])
  /** Counted as Practice's first page counts them, and the rest beside it. */
  const cardsLine = $derived.by(() => {
    const away = cards.filter((r) => r.state === 'retired').length
    const line = plural(cards.length - away, 'card')
    return away > 0 ? `${line} · ${away} put away` : line
  })

  let filter = $state('')
  let limit = $state(PAGE)
  const found = $derived.by(() => {
    const words = filter.trim().toLowerCase()
    return words ? cards.filter((c) => c.title.toLowerCase().includes(words)) : cards
  })
  const shown = $derived(found.slice(0, limit))

  /** Cards in no topic are asked with all the others, from the first page. One
   *  never asked waits while a full week is due. */
  const toGoOver = $derived(
    id !== null &&
      cards.some(
        (c) =>
          c.state === 'learning' && (c.due ? c.due <= todayIso() : !practice.home?.session.full),
      ),
  )
  const underWay = $derived(
    id !== null && practice.session?.topicId === id && !!practice.sessionCard,
  )

  // ── Ticked cards ─────────────────────────────────────────────────────

  let ticked = $state.raw<PracticeItemId[]>([])
  /** The last one ticked, which a shift-click reaches from. */
  let anchor: PracticeItemId | null = null
  /** Only those still here: one deleted elsewhere is not counted. */
  const picked = $derived(cards.filter((c) => ticked.includes(c.id)))
  const pickedIds = $derived(picked.map((c) => c.id))
  const selecting = $derived(picked.length > 0)

  function clear() {
    ticked = []
    anchor = null
  }

  closesOnBack(() => selecting, clear)

  function toggle(rowId: PracticeItemId) {
    anchor = rowId
    ticked = ticked.includes(rowId) ? ticked.filter((t) => t !== rowId) : [...ticked, rowId]
  }

  function press(e: MouseEvent, row: PracticeRow) {
    if (e.shiftKey && anchor) {
      const from = shown.findIndex((c) => c.id === anchor)
      const to = shown.findIndex((c) => c.id === row.id)
      if (from >= 0 && to >= 0) {
        const range = shown.slice(Math.min(from, to), Math.max(from, to) + 1).map((c) => c.id)
        ticked = [...new Set([...ticked, ...range])]
        return
      }
    }
    if (selecting || e.metaKey || e.ctrlKey) toggle(row.id)
    else practice.openRow(row)
  }

  async function act(run: () => Promise<boolean>) {
    if (await run()) clear()
  }

  function moveRows(ids: PracticeItemId[]): MenuItem[] {
    const to: { id: PracticeTopicId | null; name: string }[] = [
      ...practice.topics,
      { id: null, name: 'No topic' },
    ]
    return to
      .filter((t) => t.id !== id)
      .map((t) => ({ label: t.name, run: () => void act(() => practice.moveItems(ids, t.id)) }))
  }

  function cardMenu(row: PracticeRow): MenuItem[] {
    // Asked about one of the ticked, the menu is about all of them.
    const ids = pickedIds.includes(row.id) ? pickedIds : [row.id]
    const one = ids.length === 1
    const states = new Set(cards.filter((c) => ids.includes(c.id)).map((c) => c.state))
    return tidyMenu([
      one && { label: 'Edit…', icon: 'pencil', run: () => practice.openRow(row) },
      one &&
        gaveUp(row) && {
          label: 'Try again',
          icon: 'refresh',
          run: () => void practice.retry(row.id),
        },
      (states.has('waiting') || states.has('retired') || states.has('stuck')) && {
        label: states.has('retired') ? 'Bring back' : 'Begin',
        icon: 'play',
        run: () => void act(() => practice.setCardState(ids, 'learning')),
      },
      (states.has('learning') || states.has('waiting') || states.has('stuck')) && {
        label: 'Put away',
        icon: 'archive',
        run: () => void act(() => practice.setCardState(ids, 'retired')),
      },
      { label: 'Move to', icon: 'folder', items: moveRows(ids) },
      !pickedIds.includes(row.id) && { label: 'Select', icon: 'tick', run: () => toggle(row.id) },
      SEP,
      {
        label: 'Delete',
        icon: 'trash',
        danger: true,
        run: () => void act(() => practice.deleteItems(ids)),
      },
    ])
  }

  function otherMenu(row: PracticeRow): MenuItem[] {
    return tidyMenu([
      row.kind !== 'import' && { label: 'Open', run: () => practice.openRow(row) },
      gaveUp(row) && {
        label: 'Try again',
        icon: 'refresh',
        run: () => void practice.retry(row.id),
      },
      { label: 'Move to', icon: 'folder', items: moveRows([row.id]) },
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

  function bringIn() {
    practice.sheet = { kind: 'import', topicId: id, fileId: null }
  }

  function teachMe(about: PracticeTopic) {
    const aim = about.aim.trim() ? ` What good looks like to me: ${about.aim.trim()}` : ''
    void askAssistant(`Teach me ${about.name}.${aim}`, 'new')
  }

  const pane = $derived.by<ActionPaneSpec | null>(() => {
    const back = phone.on ? undefined : { label: 'Back to Practice', run: () => practice.back() }
    if (selecting) {
      return {
        selected: picked.length,
        back: phone.on ? undefined : { label: 'Clear selection', run: clear },
        actions: [
          {
            id: 'begin',
            label: 'Begin',
            icon: 'play',
            run: () => act(() => practice.setCardState(pickedIds, 'learning')),
          },
          {
            id: 'archive',
            label: 'Put away',
            icon: 'archive',
            run: () => act(() => practice.setCardState(pickedIds, 'retired')),
          },
          { id: 'move', label: 'Move to', icon: 'folder', menu: () => moveRows(pickedIds) },
          {
            id: 'delete',
            label: 'Delete',
            icon: 'trash',
            danger: true,
            run: () => act(() => practice.deleteItems(pickedIds)),
          },
        ],
      }
    }
    if (id === null) {
      return {
        back,
        title,
        main: { id: 'new', label: 'New card', icon: 'plus', run: () => practice.create() },
        actions: [{ id: 'import', label: 'Import', icon: 'upload', run: bringIn }],
      }
    }
    if (!topic) return null
    const about = topic
    return {
      back,
      title,
      main: { id: 'card', label: 'New card', icon: 'plus', run: () => practice.create() },
      actions: [
        // A window of Practice alone has no assistant beside it to answer.
        agent.supported &&
          !pinned && {
            id: 'teach',
            label: 'Teach me',
            icon: 'sparkle',
            run: () => teachMe(about),
          },
      ],
      more: () => [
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
        { label: 'Delete…', icon: 'trash', danger: true, run: () => practice.deleteTopic(about) },
      ],
    }
  })

  /** Everything that starts from a topic, under one button. */
  function startMenu(): MenuItem[] {
    return [
      { label: 'New card', icon: 'plus', run: () => practice.create() },
      SEP,
      { label: 'Decision…', icon: 'scan', run: () => startCase('decide') },
      { label: 'Conversation…', icon: 'people', run: () => startCase('talk') },
      { label: 'Teach it back…', icon: 'mic', run: () => startCase('teach') },
      { label: 'Find my gaps…', icon: 'target', run: findGaps },
      SEP,
      { label: 'Import…', icon: 'upload', run: bringIn },
    ]
  }

  inTopBar(() =>
    selecting
      ? { title: `${picked.length} selected`, back: { label: 'Clear selection', run: clear } }
      : {
          title: title || 'Practice',
          back: { label: 'Back to Practice', run: () => practice.back() },
        },
  )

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

{#if pane && !gone}
  <ActionPane
    spec={pane}
    label={selecting ? 'Actions for these cards' : 'Actions for this topic'}
  />
{/if}

<div class="scroll topic-page" use:pullToRefresh={{ refresh: () => practice.reload() }}>
  <div class="page-column narrow">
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
      {#if topic?.aim || topic?.paused || (topic && !selecting)}
        <header>
          {#if topic?.aim}<p class="aim">{topic.aim}</p>{/if}
          {#if topic?.paused}
            <p class="quiet">Paused. These cards are asked only when you start them here.</p>
          {/if}
          {#if topic && !selecting}
            <div class="buttons">
              <button
                class="btn btn-sm btn-outline start"
                aria-haspopup="menu"
                onclick={(e) => menu.show(e, startMenu())}
              >
                New
                <Icon name="chevron" size={12} />
              </button>
            </div>
          {/if}
        </header>
      {/if}

      {#if underWay || toGoOver}
        <section class="page-card today" aria-label="This topic’s cards">
          <p>{underWay ? 'You have a session in progress.' : 'Cards are due.'}</p>
          <button class="btn btn-primary" onclick={() => void practice.startSession(id)}>
            {underWay ? 'Continue' : 'Start'}
          </button>
        </section>
      {/if}

      {#if topic}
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
            <p class="quiet">Weak spots from your rounds and cases appear here.</p>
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
              : 'Find my gaps asks a few questions and makes cards for what’s shaky.'}
          {/snippet}
          {#snippet action()}
            {#if id === null}
              <button class="btn" onclick={() => practice.create()}>Write a card</button>
            {:else}
              <button class="btn" onclick={findGaps}>Find my gaps</button>
            {/if}
          {/snippet}
        </EmptyState>
      {:else}
        {#if others.length > 0}
          <section class="page-card" aria-labelledby="practice-cases">
            <h2 class="eyebrow" id="practice-cases">Cases and gap checks</h2>
            <ul>
              {#each others as row (row.id)}
                <li>
                  <button
                    class="list-row row"
                    onclick={() => practice.openRow(row)}
                    oncontextmenu={(e) => menu.show(e, otherMenu(row))}
                  >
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
        {/if}

        {#if cards.length > 0}
          <section class="page-card" aria-labelledby="practice-cards">
            <h2 class="eyebrow" id="practice-cards">{cardsLine}</h2>
            {#if cards.length > 6 || filter}
              <input
                class="field"
                type="search"
                aria-label="Find a card"
                placeholder="Find a card"
                autocomplete="off"
                bind:value={filter}
                oninput={() => (limit = PAGE)}
              />
            {/if}
            {#if found.length === 0}
              <p class="quiet">No card matches “{filter.trim()}”.</p>
            {/if}
            <ul>
              {#each shown as row (row.id)}
                {@const on = ticked.includes(row.id)}
                <li class="card-row">
                  <button
                    class="list-row row"
                    class:sel={on}
                    aria-pressed={selecting ? on : undefined}
                    onclick={(e) => press(e, row)}
                    oncontextmenu={(e) => menu.show(e, cardMenu(row))}
                  >
                    {#if selecting}
                      <span class="tick" class:on aria-hidden="true">
                        {#if on}<Icon name="tick" size={12} weight={2.2} />{/if}
                      </span>
                    {/if}
                    <span class="text">
                      <span class="name">{row.title}</span>
                      <span class="line" class:failed={gaveUp(row)}>{rowLine(row)}</span>
                    </span>
                  </button>
                  {#if row.state === 'waiting' && !selecting}
                    <button
                      class="btn btn-sm"
                      aria-label="Begin {row.title}"
                      onclick={() => void practice.setCardState([row.id], 'learning')}
                    >
                      Begin
                    </button>
                  {/if}
                </li>
              {/each}
            </ul>
            {#if found.length > shown.length}
              <button class="btn btn-outline more" onclick={() => (limit += PAGE)}>
                Show more
              </button>
            {/if}
          </section>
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
  .quiet {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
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
    flex-direction: row;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
  }
  .today p {
    margin: 0;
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
  header .buttons {
    justify-content: flex-start;
    margin-top: var(--sp-1);
  }
  .start :global(svg) {
    rotate: 90deg;
  }
  li + li {
    border-top: 1px solid var(--border);
  }
  ul {
    margin: 0 calc(var(--sp-2) * -1);
    padding: 0;
    list-style: none;
  }
  .card-row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    /* What is off screen is not laid out, which is what keeps a book's worth
       of cards quick to scroll. */
    content-visibility: auto;
    contain-intrinsic-size: auto 52px;
  }
  .row {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--sp-3);
    width: 100%;
    min-width: 0;
    min-height: 44px;
    margin: 0;
    padding: var(--sp-2);
    text-align: left;
    user-select: none;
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
  .tick {
    display: grid;
    flex: none;
    place-items: center;
    width: 20px;
    height: 20px;
    border: 1.5px solid var(--border-strong);
    border-radius: var(--radius-sm);
    color: var(--fg-on-accent);
  }
  .tick.on {
    border-color: var(--accent);
    background: var(--accent);
  }
  .more {
    align-self: center;
  }

  :global([data-phone]) .row {
    min-height: 52px;
  }
  /* A card is one sentence, and its end is often what tells two apart. */
  :global([data-phone]) .card-row .name {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    white-space: normal;
  }
</style>
