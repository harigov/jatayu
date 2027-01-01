<script lang="ts">
  // A topic's cards: searched, kept to a kind, a tag or what they came in
  // with, and picked from. A deck can be ten thousand cards, so they are drawn
  // a hundred at a time and the ones off screen are not laid out.
  //
  // Its bar is the list bar, with a count beside each way of looking. A phone
  // has no bar here, so the same things go in the page's top bar. With cards
  // ticked the action pane is theirs.

  import { plural } from '../../lib/format'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import { gaveUp, rowLine } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import { todayIso } from '../../lib/time'
  import type { PracticeItemId, PracticeRow, PracticeTopicId } from '../../lib/types'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import { filterAction, viewsMenu, type ListBarSpec } from '../../lib/ui/list-bar'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import type { SwipeAction } from '../../lib/ui/swipe'
  import { menu } from '../../lib/ui/menu.svelte'
  import { alsoInTopBar, inTopBar } from '../../lib/ui/topbar.svelte'
  import ActionPane from '../ui/ActionPane.svelte'
  import Icon from '../ui/Icon.svelte'
  import SwipeRow from '../ui/SwipeRow.svelte'
  import ListBar from '../ui/ListBar.svelte'

  const PAGE = 100

  let { rows, topicId }: { rows: PracticeRow[]; topicId: PracticeTopicId | null } = $props()

  // ── What is shown ────────────────────────────────────────────────────

  const KEPT = [
    { id: 'all', label: 'All', is: () => true },
    {
      id: 'due',
      label: 'Due',
      is: (r: PracticeRow) => r.state === 'learning' && !!r.due && r.due <= todayIso(),
    },
    {
      id: 'unstarted',
      label: 'Not started',
      is: (r: PracticeRow) => !r.due && r.state !== 'retired',
    },
    {
      id: 'learning',
      label: 'Learning',
      is: (r: PracticeRow) => r.state === 'learning' && !!r.due,
    },
    { id: 'stuck', label: 'Needs rewriting', is: (r: PracticeRow) => r.state === 'stuck' },
    { id: 'away', label: 'Put away', is: (r: PracticeRow) => r.state === 'retired' },
  ]

  let kept = $state('all')
  let tag = $state<string | null>(null)
  let batch = $state<string | null>(null)
  let words = $state('')
  let limit = $state(PAGE)

  function keep(to: { kept?: string; tag?: string | null; batch?: string | null }) {
    if (to.kept !== undefined) kept = to.kept
    if (to.tag !== undefined) tag = to.tag
    if (to.batch !== undefined) batch = to.batch
    limit = PAGE
  }

  const tags = $derived.by(() => {
    const counts = new Map<string, number>()
    for (const r of rows) for (const t of r.tags) counts.set(t, (counts.get(t) ?? 0) + 1)
    return [...counts].sort(([a], [b]) => a.localeCompare(b))
  })
  const batches = $derived.by(() => {
    const found = new Map<string, { name: string; cards: number }>()
    for (const r of rows) {
      if (!r.batch) continue
      const at = found.get(r.batch) ?? { name: r.from ?? 'Imported cards', cards: 0 }
      at.cards++
      found.set(r.batch, at)
    }
    return found
  })

  /** Within the tag and what they came in with, which the counts are of. */
  const within = $derived(
    rows.filter((r) => (!tag || r.tags.includes(tag)) && (!batch || r.batch === batch)),
  )
  const found = $derived.by(() => {
    const is = KEPT.find((k) => k.id === kept)!.is
    const want = words.trim().toLowerCase()
    return within.filter(
      (r) =>
        is(r) &&
        (!want ||
          r.title.toLowerCase().includes(want) ||
          r.tags.some((t) => t.toLowerCase().includes(want))),
    )
  })
  const shown = $derived(found.slice(0, limit))
  const narrowed = $derived(kept !== 'all' || !!tag || !!batch || !!words.trim())

  const detail = $derived.by(() => {
    if (narrowed) {
      return `${found.length.toLocaleString('en-US')} of ${plural(rows.length, 'card')}`
    }
    const away = rows.filter((r) => r.state === 'retired').length
    const line = plural(rows.length - away, 'card')
    return away > 0 ? `${line} · ${away.toLocaleString('en-US')} put away` : line
  })

  // ── Picking ──────────────────────────────────────────────────────────

  let ticked = $state.raw<ReadonlySet<PracticeItemId>>(new Set())
  /** Picking was asked for, before anything is ticked. */
  let picking = $state(false)
  /** The last one ticked, which a shift-click reaches from. */
  let anchor: PracticeItemId | null = null
  /** Only those still here: one deleted elsewhere is not counted. */
  const picked = $derived(rows.filter((r) => ticked.has(r.id)))
  const pickedIds = $derived(picked.map((r) => r.id))
  const selecting = $derived(picking || picked.length > 0)

  function clear() {
    ticked = new Set()
    picking = false
    anchor = null
  }

  closesOnBack(() => selecting, clear)

  function toggle(id: PracticeItemId) {
    anchor = id
    const next = new Set(ticked)
    if (!next.delete(id)) next.add(id)
    ticked = next
  }

  function press(e: MouseEvent, row: PracticeRow) {
    if (e.shiftKey && anchor) {
      const from = shown.findIndex((r) => r.id === anchor)
      const to = shown.findIndex((r) => r.id === row.id)
      if (from >= 0 && to >= 0) {
        const range = shown.slice(Math.min(from, to), Math.max(from, to) + 1)
        ticked = new Set([...ticked, ...range.map((r) => r.id)])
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
      .filter((t) => t.id !== topicId)
      .map((t) => ({ label: t.name, run: () => void act(() => practice.moveItems(ids, t.id)) }))
  }

  function cardMenu(row: PracticeRow): MenuItem[] {
    // Asked about one of the ticked, the menu is about all of them.
    const ids = ticked.has(row.id) ? pickedIds : [row.id]
    const one = ids.length === 1
    const states = new Set((ticked.has(row.id) ? picked : [row]).map((r) => r.state))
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
      { label: 'Move to…', icon: 'folder', items: moveRows(ids) },
      !ticked.has(row.id) && { label: 'Select', icon: 'tick', run: () => toggle(row.id) },
      SEP,
      {
        label: 'Delete',
        icon: 'trash',
        danger: true,
        run: () => void act(() => practice.deleteItems(ids)),
      },
    ])
  }

  // What a swipe across a card does, as its menu does.
  function awaySwipe(row: PracticeRow): SwipeAction[] {
    const away = row.state === 'retired'
    return [
      {
        label: away ? 'Bring back' : 'Put away',
        icon: away ? 'play' : 'archive',
        color: away ? 'var(--success)' : 'var(--accent)',
        run: () => act(() => practice.setCardState([row.id], away ? 'learning' : 'retired')),
      },
    ]
  }

  function deleteSwipe(row: PracticeRow): SwipeAction[] {
    return [
      {
        label: 'Delete',
        icon: 'trash',
        color: 'var(--danger)',
        goes: true,
        run: () => act(() => practice.deleteItems([row.id])),
      },
    ]
  }

  const pane = $derived<ActionPaneSpec>({
    selected: picked.length,
    back: phone.on ? undefined : { label: 'Clear selection', run: clear },
    actions: [
      {
        id: 'begin',
        label: picked.some((r) => r.state === 'retired') ? 'Bring back' : 'Begin',
        icon: 'play',
        disabled: picked.length === 0,
        run: () => act(() => practice.setCardState(pickedIds, 'learning')),
      },
      {
        id: 'archive',
        label: 'Put away',
        icon: 'archive',
        disabled: picked.length === 0,
        run: () => act(() => practice.setCardState(pickedIds, 'retired')),
      },
      {
        id: 'move',
        label: 'Move to…',
        icon: 'folder',
        disabled: picked.length === 0,
        menu: () => moveRows(pickedIds),
      },
      picked.length < found.length && {
        id: 'tick-all',
        label: 'Select all',
        icon: 'tick',
        run: () => (ticked = new Set(found.map((r) => r.id))),
      },
      {
        id: 'delete',
        label: 'Delete',
        icon: 'trash',
        danger: true,
        disabled: picked.length === 0,
        run: () => act(() => practice.deleteItems(pickedIds)),
      },
    ],
  })

  // ── The bar ──────────────────────────────────────────────────────────

  function filterMenu(): MenuItem[] {
    return tidyMenu([
      tags.length > 0 && {
        label: 'Tag',
        icon: 'tag',
        items: tags.map(([name, count]) => ({
          label: name,
          hint: count.toLocaleString('en-US'),
          checked: tag === name || undefined,
          run: () => keep({ tag: tag === name ? null : name }),
        })),
      },
      batches.size > 1 && {
        label: 'Came in with',
        icon: 'upload',
        items: [...batches].map(([id, b]) => ({
          label: b.name,
          hint: b.cards.toLocaleString('en-US'),
          checked: batch === id || undefined,
          run: (): void => keep({ batch: batch === id ? null : id }),
        })),
      },
    ])
  }

  function pick() {
    picking = true
  }

  /** The rows only ever in the ⋯. */
  const extras = $derived([
    { id: 'select', label: 'Select cards', icon: 'tick' as const, run: pick },
    ...[...batches].map(([id, b]) => ({
      id: `remove-${id}`,
      label: `Remove “${b.name}”…`,
      icon: 'trash' as const,
      danger: true,
      run: (): void => practice.removeBatch(id, { topicId, ...b }),
    })),
  ])

  const spec = $derived<ListBarSpec>({
    title: 'Cards',
    detail,
    viewsLabel: 'Which cards',
    views: KEPT.map((k) => ({ ...k, count: within.filter(k.is).length }))
      .filter((k) => k.id === 'all' || k.id === kept || k.count > 0)
      .map((k) => ({
        id: k.id,
        label: k.label,
        count: k.count.toLocaleString('en-US'),
        on: kept === k.id,
        run: () => keep({ kept: k.id }),
      })),
    filter: tags.length > 0 || batches.size > 1 ? filterMenu : undefined,
    active: [
      ...(tag ? [{ id: 'tag', label: tag, clear: () => keep({ tag: null }) }] : []),
      ...(batch
        ? [
            {
              id: 'batch',
              label: batches.get(batch)?.name ?? 'Imported cards',
              clear: () => keep({ batch: null }),
            },
          ]
        : []),
    ],
    clear: () => keep({ tag: null, batch: null }),
    more: () =>
      tidyMenu(extras.map((a, i) => [i === 1 && SEP, { ...a, run: () => void a.run() }]).flat()),
  })

  // A phone's Filter holds the ways of looking too, which have no chips there.
  alsoInTopBar(() => {
    if (!phone.on || selecting) return []
    const views = () => viewsMenu(spec.views ?? [])
    const filter = filterAction({
      ...spec,
      filter: () => tidyMenu([...views(), SEP, ...(spec.filter?.() ?? [])]),
    })
    return [
      filter && { ...filter, on: kept !== 'all' || filter.on },
      ...extras.map((a) => ({ ...a, tucked: true })),
    ]
  })

  inTopBar(() =>
    phone.on && selecting
      ? { title: `${picked.length} selected`, back: { label: 'Clear selection', run: clear } }
      : null,
  )
</script>

<section class="cards" aria-label="Cards">
  {#if phone.on}
    <div class="heading">
      <h2 class="eyebrow">Cards</h2>
      <p class="hint" role="status">
        {[kept === 'all' ? '' : KEPT.find((k) => k.id === kept)!.label, tag, detail]
          .filter(Boolean)
          .join(' · ')}
      </p>
    </div>
  {:else}
    <ListBar {spec} />
  {/if}

  {#if selecting}
    <div class="picked">
      <ActionPane spec={pane} label="Actions for these cards" />
    </div>
  {/if}

  <div class="page-card list">
    <input
      class="field"
      type="search"
      aria-label="Find a card"
      placeholder="Find a card"
      autocomplete="off"
      bind:value={words}
      oninput={() => (limit = PAGE)}
    />
    {#if found.length === 0}
      <p class="hint">
        {words.trim() ? `No card matches “${words.trim()}”.` : 'No card here.'}
      </p>
    {/if}
    <ul>
      {#each shown as row (row.id)}
        {@const on = ticked.has(row.id)}
        <li class="card-row">
          <SwipeRow
            toRight={() => awaySwipe(row)}
            toLeft={() => deleteSwipe(row)}
            disabled={selecting}
          >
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
          </SwipeRow>
        </li>
      {/each}
    </ul>
    {#if found.length > shown.length}
      <button class="btn btn-outline more" onclick={() => (limit += PAGE)}>Show 100 more</button>
    {/if}
  </div>
</section>

<style>
  /* The bar and the pane stand on the column's own edges. */
  .cards {
    --page-pad: 0px;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .heading {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .heading h2,
  .hint {
    margin: 0;
  }
  /* Held at the top while a long list is picked from. A phone's floats at the
     foot by itself. */
  :global(:root:not([data-phone])) .picked {
    position: sticky;
    top: 0;
    z-index: 1;
    background: var(--stage);
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  ul {
    margin: 0 calc(var(--sp-2) * -1);
    padding: 0;
    list-style: none;
  }
  li + li {
    border-top: 1px solid var(--border);
  }
  .card-row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    /* What is off screen is not laid out, which is what keeps a deck quick to
       scroll. */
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
  /* The swipe's two boxes stand between the card's row and what is in it. */
  :global([data-phone]) .card-row > :global(.swipe) {
    flex: 1;
    min-width: 0;
  }
  :global([data-phone]) .card-row :global(.front) {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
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
