<script lang="ts">
  // The library app's main pane: the list bar, the panel to add by that its
  // + opens, and the shelf itself as covers or as a list.
  //
  // Covers by default, and that is the editorial point of the app. A shelf
  // people recognise at a glance is one they browse; a table of titles is one
  // they only ever search. The list is one keystroke away for when a shelf has
  // grown past the point where pictures help. A phone's list rows swipe.

  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { untrack } from 'svelte'
  import { article, plural } from '../../lib/format'
  import { FILTERS, coverRatio, library, type Filter } from '../../lib/library/library.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import { sidebar } from '../../lib/shell/sidebar.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { toTopBar, type ListBarSpec } from '../../lib/ui/list-bar'
  import { itemMenu } from '../../lib/shell/menus'
  import { isContactShelf, lateness, unchosen } from '../../lib/library/keepintouch'
  import { mobileShell } from '../../lib/api'
  import { looksThingsUp } from '../../lib/library/websearch'
  import type { Item, ItemSort, KindInfo } from '../../lib/types'
  import AddItem from './AddItem.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import Cover from './Cover.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import FilePicker from '../files/FilePicker.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import Popover from '../ui/Popover.svelte'
  import Sheet from '../ui/Sheet.svelte'
  import ItemCard from './ItemCard.svelte'
  import PeoplePicker from './PeoplePicker.svelte'
  import PhoneContactsRow from './PhoneContactsRow.svelte'
  import { phoneContacts } from '../../lib/phone/phone-contacts.svelte'
  import { rovingFocus } from '../../lib/ui/roving'
  import {
    CARD_MIN,
    CARD_MIN_PHONE,
    CARD_TEXT_H,
    ROW_H,
    ROW_H_PHONE,
    frameHeight,
    gridMetrics,
    keepLine,
    lineTop,
    shelfLines,
    shelfWindow,
  } from '../../lib/library/library-grid'
  import { scrollFor } from '../../lib/files/photos'
  import { proposals } from '../../lib/assistant/proposals.svelte'
  import ProposalGhost from '../assistant/ProposalGhost.svelte'
  import ItemDetail from './ItemDetail.svelte'
  import { ratingLabel, ratingTitle } from '../../lib/ui/rating'
  import type { FileEntry } from '../../lib/types'
  import SwipeRow from '../ui/SwipeRow.svelte'
  import type { SwipeAction } from '../../lib/ui/swipe'

  // Loaded when the view appears rather than when the store is imported, so
  // a vault whose owner never opens this app never reads a shelf. Coming back
  // keeps what was drawn, or refreshes it, instead of blanking the grid.
  void library.start()

  const SORTS: { id: ItemSort; label: string }[] = [
    { id: 'addedDesc', label: 'Recently added' },
    { id: 'titleAsc', label: 'Title' },
    { id: 'ratingDesc', label: 'Your rating' },
    { id: 'finishedDesc', label: 'Recently finished' },
    { id: 'yearDesc', label: 'Newest first' },
    { id: 'yearAsc', label: 'Oldest first' },
  ]

  const shelf = $derived(library.kind)
  const target = $derived(library.defaultShelf)
  const item = $derived(library.item)

  // ── On a phone ───────────────────────────────────────────────────────
  //
  // An item opened from the shelf is a page over it, with a way back
  // (in the top bar, from `ItemDetail`) and Android's back button to the
  // same end. Judged by the item rather than by a flag set where a card is
  // pressed, since a shelf also opens an item that was just made from a file,
  // or found by the search bar, or asked for by the assistant. The shelf stays
  // where it is underneath, scrolled to the same place.
  const layered = $derived(phone.on && item !== null)
  closesOnBack(
    () => layered,
    () => library.close(),
  )

  /** What a filter tab says, in the open shelf's own language. */
  function filterLabel(filter: Filter): string {
    if (filter === 'ahead') return 'To do'
    if (filter === 'all') return 'All'
    return library.label(shelf, filter)
  }

  let pendingDelete = $state<Item | null>(null)

  /** A card or a row: the same menu, built in one place. */
  function rowMenu(row: Item): MenuItem[] {
    return itemMenu(row, { onDelete: () => (pendingDelete = row) })
  }

  // A phone's swipes over a row of the list, each one a row of its menu:
  // finished (in the shelf's own word) and favorite one way, delete -- which
  // asks first -- the other.

  function swipeRight(row: Item): SwipeAction[] {
    const kind = library.kindOf(row)
    const favourite: SwipeAction = {
      label: row.favourite ? 'Remove from favorites' : 'Add to favorites',
      icon: 'star',
      color: 'var(--warning)',
      run: () => library.toggleFavourite(row.id),
    }
    // A person is not finished with.
    if (row.status === 'done' || isContactShelf(kind)) return [favourite]
    return [
      {
        label: library.label(kind, 'done'),
        icon: 'check',
        color: 'var(--success)',
        run: () => library.setStatus(row.id, 'done'),
      },
      favourite,
    ]
  }

  function swipeLeft(row: Item): SwipeAction[] {
    return [
      {
        label: 'Delete',
        icon: 'trash',
        color: 'var(--danger)',
        run: () => (pendingDelete = row),
      },
    ]
  }

  /**
   * The grid itself, where there is no card under the pointer.
   *
   * The same three controls the bar above carries, within reach of where the
   * pointer already is rather than at the top of a long shelf.
   */
  function shelfMenu(): MenuItem[] {
    return tidyMenu([
      target && {
        label: `Add ${article(target.singular)} ${target.singular.toLowerCase()}`,
        icon: 'plus',
        shortcut: 'app:new',
        run: () => library.focusCapture(),
      },
      SEP,
      {
        label: 'Show',
        icon: 'grid',
        items: [
          { label: 'Covers', checked: library.view === 'grid', run: () => library.setView('grid') },
          { label: 'List', checked: library.view === 'list', run: () => library.setView('list') },
        ],
      },
      {
        label: 'Sort by',
        icon: 'sort',
        items: SORTS.map((s) => ({
          label: s.label,
          checked: library.sort === s.id,
          run: () => library.setSort(s.id),
        })),
      },
      {
        label: 'Status',
        icon: 'circle',
        items: FILTERS.map((f) => ({
          label: filterLabel(f),
          checked: library.filter === f,
          run: () => library.setFilter(f),
        })),
      },
      {
        label: 'Favorites only',
        icon: 'star',
        checked: library.favouritesOnly,
        run: () => library.setFavouritesOnly(!library.favouritesOnly),
      },
      library.narrowed && {
        label: 'Clear the filters',
        icon: 'close',
        run: () => library.clearFilters(),
      },
      SEP,
      ...contactsMenu(),
    ])
  }

  // ── The contacts on this phone ───────────────────────────────────────

  if (mobileShell) void phoneContacts.load()
  /** The offer, over a shelf that has people on it already. */
  let offeringContacts = $state(false)
  const contactsMenu = (): MenuItem[] =>
    isContactShelf(shelf) &&
    phoneContacts.available &&
    !phoneContacts.status?.on &&
    library.items.length > 0
      ? [{ label: 'Add contacts from this phone…', run: () => (offeringContacts = true) }]
      : []

  /**
   * How many are shown, and of how many when something narrows them.
   *
   * "0 of 1 item" says something is being left out; the bare count of the
   * filtered list read as the size of the shelf. Which filter it is, the bar
   * says itself. The total is the open shelf's own count, or the whole
   * library in the everything view.
   */
  const countLine = $derived.by(() => {
    const shown = library.items.length
    const total = library.favouritesOnly
      ? null
      : shelf
        ? shelf.items
        : (library.stats?.items ?? null)
    if (total !== null && total > shown) {
      return `${shown} of ${plural(total, 'item')}`
    }
    // The sidebar's number beside a shelf is what is not finished, so the
    // page says it too: two counts with nothing to tell them apart read as
    // one of them being wrong.
    const open =
      library.filter !== 'all' || library.favouritesOnly
        ? 0
        : shelf
          ? openOn(shelf.id)
          : (library.stats?.byKind.reduce((sum, c) => sum + c.open, 0) ?? 0)
    const ahead = open > 0 && open < shown ? ` · ${open} to go` : ''
    return `${plural(shown, 'item')}${ahead}`
  })

  /**
   * Catch-ups the assistant read out of the journal, waiting to be told who
   * with. Drawn at the top of the Contacts shelf, where the accepted row
   * would be, and nowhere a person is not what is being looked at.
   */
  const catchUps = $derived(
    proposals.enabled && isContactShelf(shelf) ? proposals.forKind('log') : [],
  )

  /** Somebody on screen has no circle yet, so the way to choose is offered. */
  const toChoose = $derived(isContactShelf(shelf) && unchosen(library.items).length > 0)
  let choosingPeople = $state(false)

  /** What is still ahead on a shelf: the number the sidebar shows beside it. */
  function openOn(id: string): number {
    return library.stats?.byKind.find((c) => c.kindId === id)?.open ?? 0
  }

  const heading = $derived(library.favouritesOnly ? 'Favorites' : (shelf?.name ?? 'Everything'))

  // ── Adding a thing ───────────────────────────────────────────────────
  //
  // The + opens the line to add by: a panel under it beside a pointer, a
  // sheet on a phone. It stays open after an add, so a run of titles is a
  // run of Enters.

  let adding = $state(false)
  let adder = $state<{ focus: () => void } | null>(null)
  /** The shelf menu is out from the line: a press in it is not one away. */
  let choosing = $state(false)
  /** The shelf a file is being picked for. */
  let picking = $state<KindInfo | null>(null)

  // Where "add one of these" from anywhere else lands (the sidebar, the
  // command bar, the shortcut).
  $effect(() => {
    library.bindCapture(() => {
      untrack(() => {
        adding = true
        adder?.focus()
      })
    })
    return () => library.bindCapture(null)
  })

  async function addFromFile(picked: FileEntry[]) {
    const kind = picking
    picking = null
    const file = picked[0]
    // The store opens what it makes, so that what the file said about itself
    // can be seen and put right.
    if (file && kind) await library.createFromFile(file.id, kind.id)
  }

  const addLabel = $derived(
    target ? `Add ${article(target.singular)} ${target.singular.toLowerCase()}` : '',
  )

  // ── The list bar ─────────────────────────────────────────────────────
  //
  // One spec for what is over the shelf: beside a pointer it is drawn by
  // `ListBar`, on a phone it is the top bar. The shelf is the title and the
  // shelves are its views.

  const filterMenu = (): MenuItem[] => [
    {
      label: 'Favorites only',
      icon: 'star',
      checked: library.favouritesOnly,
      run: () => library.setFavouritesOnly(!library.favouritesOnly),
    },
    SEP,
    ...FILTERS.map((f) => ({
      label: filterLabel(f),
      checked: library.filter === f,
      run: () => library.setFilter(f),
    })),
  ]

  const dueFirst = $derived(library.dueFirst && isContactShelf(shelf))

  const sortMenu = (): MenuItem[] => [
    ...(isContactShelf(shelf)
      ? [{ label: 'Due to get in touch', checked: dueFirst, run: () => library.setDueFirst() }]
      : []),
    ...SORTS.map((s) => ({
      label: s.label,
      checked: !dueFirst && library.sort === s.id,
      run: () => library.setSort(s.id),
    })),
  ]

  const listSpec = $derived<ListBarSpec>({
    title: heading,
    detail: library.loading ? `${countLine} · loading…` : countLine,
    // The sidebar lists the shelves: the bar has them where it is not on show.
    views:
      (phone.on || sidebar.folded('library')) && library.visibleKinds.length > 1
        ? [
            {
              id: 'everything',
              label: 'Everything',
              on: shelf === null,
              run: () => void library.selectShelf(null),
            },
            ...library.visibleKinds.map((k) => ({
              id: k.id,
              label: k.name,
              dot: k.color,
              count: openOn(k.id),
              on: shelf?.id === k.id,
              run: () => void library.selectShelf(k.id),
            })),
          ]
        : undefined,
    viewsLabel: 'Shelves',
    filter: filterMenu,
    active: [
      library.filter !== 'all' && {
        id: 'status',
        label: filterLabel(library.filter),
        clear: () => library.setFilter('all'),
      },
      library.favouritesOnly && {
        id: 'favourites',
        label: 'Favorites',
        clear: () => library.setFavouritesOnly(false),
      },
    ].filter((a) => !!a),
    clear: () => library.clearFilters(),
    more: contactsMenu().length > 0 ? contactsMenu : undefined,
    sort: {
      label: dueFirst
        ? 'Due to get in touch'
        : (SORTS.find((s) => s.id === library.sort)?.label ?? ''),
      menu: sortMenu,
    },
    layout: {
      id: 'layout',
      label: library.view === 'grid' ? 'Show as a list' : 'Show as covers',
      icon: library.view === 'grid' ? 'list' : 'grid',
      run: () => library.setView(library.view === 'grid' ? 'list' : 'grid'),
    },
    main: target
      ? {
          id: 'add',
          label: addLabel,
          icon: 'plus',
          run: () => library.focusCapture(),
        }
      : undefined,
  })

  inTopBar(() => toTopBar(listSpec))
  // One frame for the whole grid; see `coverRatio` for why that beats one
  // frame per card. The everything view has no shelf, so it gets portrait.
  const ratio = $derived(coverRatio(library.favouritesOnly ? null : shelf))

  // ── Drawing a window of the shelf ────────────────────────────────────
  //
  // Only the lines near the viewport are drawn; padding stands for the rest
  // (see `library-grid.ts`). What that is cut from is measured here: where
  // the shelf sits against the pane that scrolls it, how tall that pane is,
  // how wide the shelf is and the gaps between cards, and how tall a card or
  // a row turned out to be. Scrolling is heard with a passive listener on the
  // pane and never with a wheel listener, which would take WebKitGTK's
  // scrolling off its own thread.

  let mainEl = $state<HTMLElement | null>(null)
  let bodyEl = $state<HTMLElement | null>(null)
  let shelfEl = $state<HTMLElement | null>(null)

  /** The pane that scrolls: the body, or on a phone held sideways, where the
   *  heading and the bars scroll away too, the whole column. */
  let scroller: HTMLElement | null = null
  /** The top of the scrolling pane's viewport, against the window. */
  let viewportTop = 0
  let view = $state.raw({ top: 0, height: 0, width: 0, colGap: 0, rowGap: 0 })

  /** Read where things are. `full` also reads what only a layout change
   *  moves: which pane scrolls, its place, the shelf's width and gaps. */
  function measure(full = false) {
    const shelfNode = shelfEl
    const body = bodyEl
    const main = mainEl
    if (!shelfNode || !body || !main) return
    let { width, colGap, rowGap } = view
    if (full || !scroller) {
      scroller = getComputedStyle(body).overflowY === 'visible' ? main : body
      viewportTop = scroller.getBoundingClientRect().top + scroller.clientTop
      const style = getComputedStyle(shelfNode)
      width = shelfNode.clientWidth
      colGap = parseFloat(style.columnGap) || 0
      rowGap = parseFloat(style.rowGap) || 0
    }
    const top = viewportTop - shelfNode.getBoundingClientRect().top
    const height = scroller.clientHeight
    const was = view
    if (
      top !== was.top ||
      height !== was.height ||
      width !== was.width ||
      colGap !== was.colGap ||
      rowGap !== was.rowGap
    ) {
      view = { top, height, width, colGap, rowGap }
    }
  }

  // The panes' sizes -- the window, the detail panel opening beside the
  // shelf -- and their scrolling.
  $effect(() => {
    const main = mainEl
    const body = bodyEl
    if (!main || !body) return
    const resized = new ResizeObserver(() => measure(true))
    resized.observe(main)
    resized.observe(body)
    const scrolled = () => measure()
    main.addEventListener('scroll', scrolled, { passive: true })
    body.addEventListener('scroll', scrolled, { passive: true })
    return () => {
      resized.disconnect()
      main.removeEventListener('scroll', scrolled)
      body.removeEventListener('scroll', scrolled)
    }
  })

  // The shelf drawn, or something above it in the pane come or gone.
  $effect(() => {
    void shelfEl
    void library.view
    void library.items.length
    void catchUps.length
    void toChoose
    void phone.on
    untrack(() => measure(true))
  })

  const grid = $derived(library.view === 'grid')
  const columns = $derived(
    grid
      ? gridMetrics(view.width, phone.on ? CARD_MIN_PHONE : CARD_MIN, view.colGap)
      : { cols: 1, cell: view.width },
  )
  const frame = $derived(frameHeight(ratio, columns.cell))
  /** What a card's or a row's height follows from. */
  const shape = $derived(`${library.view}|${columns.cols}|${columns.cell}|${ratio}|${phone.on}`)
  /** A card or a row as measured, for the shape it was measured at. */
  let measured = $state.raw<{ shape: string; height: number } | null>(null)
  const itemHeight = $derived(
    measured && measured.shape === shape
      ? measured.height
      : grid
        ? frame + CARD_TEXT_H
        : phone.on
          ? ROW_H_PHONE
          : ROW_H,
  )
  const lines = $derived(
    shelfLines(library.items.length, columns.cols, itemHeight, grid ? view.rowGap : 0),
  )
  const win = $derived(
    view.width > 0
      ? shelfWindow(lines, library.items.length, view.top, view.height || innerHeight)
      : { from: 0, to: 0, before: 0, after: 0 },
  )
  /** Where each item is in the whole shelf, for the arrow keys. */
  const indexOf = $derived(new Map(library.items.map((row, i) => [row.id, i])))
  /** The card or row with focus, by id. Its line stays drawn wherever the
   *  shelf is scrolled to (`keepLine`): unmounted, it would take focus with
   *  it out of the shelf, and the arrow keys with it. */
  let focusedId = $state<string | null>(null)
  const kept = $derived(focusedId === null ? null : (indexOf.get(focusedId) ?? null))
  const drawnShelf = $derived(keepLine(win, lines, library.items.length, kept))
  // Numbers, so a scroll that stays within the same lines draws nothing new.
  const from = $derived(drawnShelf.from)
  const to = $derived(drawnShelf.to)
  const before = $derived(drawnShelf.before)
  const after = $derived(drawnShelf.after)
  const thenFrom = $derived(drawnShelf.then.from)
  const thenTo = $derived(drawnShelf.then.to)
  const skip = $derived(drawnShelf.then.skip)
  /** What is drawn, in shelf order: `null` is the space standing for the
   *  lines between the window and the focused card's line apart from it. */
  const shown = $derived<(Item | null)[]>(
    thenFrom < thenTo
      ? [...library.items.slice(from, to), null, ...library.items.slice(thenFrom, thenTo)]
      : library.items.slice(from, to),
  )
  /** The cover's longer side in a card, for the scaled copy it asks for. */
  const drawn = $derived(Math.max(columns.cell, frame))

  // A card or a row is measured once it is drawn at a new shape: the window
  // is cut by what the page actually laid out, so lines never drift.
  const drawing = $derived(shown.length > 0)
  $effect(() => {
    void drawing
    const now = shape
    const first = shelfEl?.firstElementChild
    if (!first) return
    const height = first.getBoundingClientRect().height
    untrack(() => {
      if (height > 0 && (measured?.shape !== now || Math.abs(measured.height - height) > 0.01)) {
        measured = { shape: now, height }
      }
    })
  })

  function focusIn(e: FocusEvent) {
    const row = e.target instanceof Element ? e.target.closest('[data-row]') : null
    focusedId = row?.getAttribute('data-row') ?? null
  }

  function focusOut(e: FocusEvent) {
    // Gone elsewhere on the page, or nowhere. Not the window losing focus,
    // which leaves it on the card to come back to.
    const next = e.relatedTarget instanceof Node ? e.relatedTarget : document.activeElement
    if (!bodyEl?.contains(next)) focusedId = null
  }

  /** Bring item `index`'s line into view; the scroll draws it. */
  function scrollToIndex(index: number) {
    measure(true)
    const pane = scroller
    const shelfNode = shelfEl
    if (!pane || !shelfNode) return
    const offset = shelfNode.getBoundingClientRect().top - viewportTop + pane.scrollTop
    const line = { top: offset + lineTop(lines, index), height: itemHeight }
    pane.scrollTop = scrollFor(line, pane.scrollTop, pane.clientHeight)
    measure()
  }

  // One tab stop, and the arrow keys over the whole shelf rather than the
  // lines drawn: a card not drawn is scrolled to and then focused.
  const roving = $derived({
    current: library.selected,
    virtual: {
      length: library.items.length,
      idAt: (index: number) => library.items[index]?.id ?? null,
      indexOf: (id: string) => indexOf.get(id) ?? -1,
      scrollToIndex,
    },
  })
</script>

<div class="library" class:layered style="--tint: {library.accent}">
  <div class="main" class:column-page={library.view === 'list'} bind:this={mainEl}>
    <!-- A phone has this as its top bar: `inTopBar`, above. -->
    <ListBar spec={listSpec} />

    {#if target && !phone.on}
      <div class="adder">
        <Popover
          open={adding}
          onclose={() => {
            if (!choosing) adding = false
          }}
          within="[data-action='add']"
          role="dialog"
          aria-label={addLabel}
        >
          <AddItem
            bind:this={adder}
            kind={target}
            bind:choosing
            onclose={() => (adding = false)}
            onfromfile={() => {
              adding = false
              picking = target
            }}
          />
        </Popover>
      </div>
    {/if}

    {#if library.note}
      <p class="note">{library.note}</p>
    {/if}

    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <!-- One tab stop for the shelf, and the arrow keys inside it. The grid
         is two-dimensional and `rovingFocus` measures that for itself, so
         Down means the card below rather than the next card along. -->
    <div
      class="scroll body"
      bind:this={bodyEl}
      use:pullToRefresh={{ refresh: () => library.refresh() }}
      oncontextmenu={(e) => menu.show(e, shelfMenu())}
      onfocusin={focusIn}
      onfocusout={focusOut}
      data-key-list
      use:rovingFocus={roving}
    >
      <div class={['content', library.view === 'list' && 'page-column']}>
        {#each catchUps as p (p.id)}
          <div class="ghosts"><ProposalGhost proposal={p} /></div>
        {/each}
        {#if toChoose}
          <div class="choose">
            <button type="button" class="btn btn-sm" onclick={() => (choosingPeople = true)}>
              Choose who to keep in touch with
            </button>
          </div>
        {/if}
        {#if library.items.length === 0 && !library.loading}
          {#if library.query.trim()}
            <EmptyState lead={`Nothing matches “${library.query.trim()}”.`}>
              {#snippet note()}Try fewer words, or show <b>All</b>.{/snippet}
              {#snippet action()}
                <button class="btn btn-outline btn-sm" onclick={() => library.clearFilters()}>
                  Clear the filters
                </button>
              {/snippet}
            </EmptyState>
          {:else if library.favouritesOnly}
            <EmptyState lead="No favorites yet.">
              {#snippet note()}Star anything to keep it here.{/snippet}
            </EmptyState>
          {:else if library.filter !== 'all'}
            <EmptyState
              lead={`Nothing marked “${filterLabel(library.filter)}” on ${shelf ? 'this' : 'any'} shelf.`}
            >
              {#snippet action()}
                <button class="btn btn-outline btn-sm" onclick={() => library.setFilter('all')}>
                  Show everything
                </button>
              {/snippet}
            </EmptyState>
          {:else if mobileShell && isContactShelf(shelf)}
            <EmptyState lead="Nobody on this shelf yet.">
              {#snippet note()}Bring in the people on this phone, or add one by name.{/snippet}
              {#snippet action()}
                <PhoneContactsRow bare />
              {/snippet}
            </EmptyState>
          {:else if isContactShelf(shelf)}
            <EmptyState lead="Nobody on this shelf yet.">
              {#snippet note()}
                Add one by name. To add your phone’s contacts, open the Jatayu app on your phone and
                go to Library, then Contacts.
              {/snippet}
              {#snippet action()}
                <button class="btn btn-outline" onclick={() => library.focusCapture()}>
                  Add a contact
                </button>
              {/snippet}
            </EmptyState>
          {:else if target}
            <EmptyState
              lead={shelf ? `Nothing on this shelf yet.` : 'Nothing in your Library yet.'}
            >
              {#snippet note()}
                {#if looksThingsUp(target)}
                  Add one by its title. Jatayu can look up the cover and details.
                {:else}
                  Add one by name.
                {/if}
              {/snippet}
              {#snippet action()}
                <button class="btn btn-outline" onclick={() => library.focusCapture()}>
                  Add {article(target.singular)}
                  {target.singular.toLowerCase()}
                </button>
              {/snippet}
            </EmptyState>
          {:else}
            <EmptyState lead="No shelves yet.">
              {#snippet note()}
                Add one in the sidebar for books, movies, places or any list you keep.
              {/snippet}
            </EmptyState>
          {/if}
        {:else if library.view === 'grid'}
          <div
            class="grid"
            bind:this={shelfEl}
            style:grid-template-columns="repeat({columns.cols}, minmax(0, 1fr))"
            style:padding-top="{before}px"
            style:padding-bottom="{after}px"
          >
            {#each shown as row (row?.id ?? '')}
              {#if row}
                <ItemCard
                  item={row}
                  cell={columns.cell}
                  kind={library.kindOf(row)}
                  {ratio}
                  {drawn}
                  selected={library.selected === row.id}
                  onopen={() => void library.open(row.id)}
                  onmenu={(e: MouseEvent) => menu.show(e, rowMenu(row))}
                />
              {:else}
                <div class="skip" style:height="{skip}px"></div>
              {/if}
            {/each}
          </div>
        {:else}
          <div class="heads" class:one={shelf !== null} aria-hidden="true">
            <span class="thumb"></span>
            <span class="name">Name</span>
            {#if !shelf}<span class="shelf">Shelf</span>{/if}
            <span class="state">Status</span>
            <span class="year">Year</span>
            <span class="score">Rating</span>
          </div>
          <div
            class="rows"
            bind:this={shelfEl}
            style:padding-top="{before}px"
            style:padding-bottom="{after}px"
          >
            {#each shown as row (row?.id ?? '')}
              {#if row}
                {@const kind = library.kindOf(row)}
                {@const due = library.dueOf(row.id)}
                <SwipeRow toRight={() => swipeRight(row)} toLeft={() => swipeLeft(row)}>
                  <button
                    class="row list-row"
                    class:sel={library.selected === row.id}
                    data-row={row.id}
                    onclick={() => void library.open(row.id)}
                    oncontextmenu={(e) => menu.show(e, rowMenu(row))}
                  >
                    <span class="thumb" class:round={isContactShelf(kind)}>
                      <!-- A jacket taller than wide fills the square by its width,
                         so its longer side is drawn half as long again. -->
                      <Cover
                        blob={row.cover}
                        title={row.title}
                        symbol={kind?.icon}
                        color={kind?.color ?? 'var(--accent)'}
                        ratio="1 / 1"
                        drawn={(phone.on ? 40 : 34) * 1.5}
                      />
                    </span>
                    <span class="cell name">
                      <span class="t">
                        {row.title}
                        {#if row.files.length > 0}
                          <!-- A file to read: Read opens it from the panel. -->
                          <span class="filed" title="Has a file to read">
                            <Icon name="file" size={12} />
                          </span>
                        {/if}
                      </span>
                      {#if due && due.daysOver >= -7}
                        <span class="c">{lateness(due)}</span>
                      {:else if row.creator}<span class="c">{row.creator}</span>
                      {:else if kind}<span class="c phone-only">{kind.name}</span>{/if}
                    </span>
                    {#if !shelf}<span class="cell shelf">{kind?.name ?? ''}</span>{/if}
                    <!-- Side by side as columns; on a phone the state over the
                       stars, in the one column there is room for. -->
                    <span class="aside">
                      <span class="cell state">{library.label(kind, row.status)}</span>
                      <span class="cell year">{row.year ?? ''}</span>
                      <span class="cell score">
                        {#if row.rating !== null && row.rating !== undefined}
                          <span role="img" aria-label={ratingTitle(row.rating)}>
                            <Icon name="star" size={12} filled />{ratingLabel(row.rating)}
                          </span>
                        {/if}
                      </span>
                    </span>
                  </button>
                </SwipeRow>
              {:else}
                <div class="skip" style:height="{skip}px"></div>
              {/if}
            {/each}
          </div>
        {/if}
      </div>
    </div>
  </div>

  {#if item}
    <ItemDetail {item} kind={library.kindOf(item)} />
  {/if}
</div>

{#if adding && target && phone.on}
  <Sheet title={addLabel} onclose={() => (adding = false)}>
    <AddItem
      bind:this={adder}
      kind={target}
      bind:choosing
      onclose={() => (adding = false)}
      onfromfile={() => {
        adding = false
        picking = target
      }}
    />
  </Sheet>
{/if}

{#if choosingPeople}
  <PeoplePicker onclose={() => (choosingPeople = false)} />
{/if}

{#if offeringContacts}
  <Sheet title="Contacts on this phone" onclose={() => (offeringContacts = false)}>
    <PhoneContactsRow bare />
  </Sheet>
{/if}

{#if picking}
  <FilePicker
    title="Add from a file"
    note="Pick a document from Files. It goes on the {picking.name} shelf, with its title and author filled in."
    onchoose={addFromFile}
    onclose={() => (picking = null)}
  />
{/if}

{#if pendingDelete}
  <ConfirmDialog
    title={'Delete “' + pendingDelete.title + '”?'}
    detail="Its notes, rating and history go too. You can restore it from Recently deleted."
    confirmLabel="Delete"
    onconfirm={() => {
      const doomed = pendingDelete
      pendingDelete = null
      if (doomed) void library.remove(doomed.id)
    }}
    oncancel={() => (pendingDelete = null)}
  />
{/if}

<style>
  /* No background of its own: it stands on the raised surface `App.svelte`
     lays under every app. */
  .library {
    /* As tall as the stage by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }
  .main {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }

  .aside {
    display: contents;
  }

  .choose {
    display: flex;
    justify-content: flex-end;
    padding-bottom: var(--sp-2);
  }
  :global([data-phone]) .choose {
    justify-content: center;
  }
  :global([data-phone]) .choose .btn {
    min-height: 44px;
  }

  /* The panel to add by hangs under the +, at the bar's right. */
  .adder {
    position: relative;
    z-index: 40;
    height: 0;
  }
  .adder :global(.pop) {
    top: 0;
    right: var(--page-pad);
    left: auto;
    width: min(380px, calc(100% - 2 * var(--sp-4)));
    padding: var(--sp-3);
    transform-origin: calc(100% - 20px) 0;
  }

  .note {
    margin: 0 var(--sp-4) var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }

  .body {
    flex: 1;
    display: flex;
    flex-direction: column;
    /* The tail clears the floating assistant button. */
    padding: var(--sp-1) var(--sp-4) var(--fab-clear);
  }
  .content {
    display: flex;
    flex: 1 0 auto;
    flex-direction: column;
  }
  /* The list is read down a column, on the title's edges, and the column
     brings its own margins. */
  .column-page .body {
    padding: 0;
  }
  .column-page .content {
    gap: 0;
  }

  .ghosts {
    margin-bottom: var(--sp-3);
  }

  .grid {
    display: grid;
    flex: none;
    /* As many columns as keep a card at least 146px wide, worked out in
       script (`library-grid.ts`) the way `auto-fill` did, since the window
       of lines drawn has to know: a wide window should show more covers, not
       wider ones -- a stretched jacket is the one thing a cover grid must
       never do. */
    gap: var(--sp-5) var(--sp-4);
  }

  /* The lines not drawn between the window and the focused card's own,
     drawn apart from it (`keepLine`). */
  .skip {
    grid-column: 1 / -1;
    flex: none;
  }

  /* Pulled out by exactly the inset `.list-row` gives each card (see
     app.css's "Lists"), so the text stands on the title's edge. */
  .rows,
  .heads {
    display: flex;
    flex: none;
    margin-inline: calc(var(--sp-2) * -1);
  }
  .rows {
    flex-direction: column;
    /* Said, because a margin of its own stops the column stretching it: with
       nothing drawn yet it was no width at all, and a shelf no width at all
       draws nothing. */
    width: calc(100% + 2 * var(--sp-2));
  }
  /* The column heads, in the rows' own widths so they line up. */
  .heads {
    align-items: center;
    gap: var(--sp-3);
    height: 30px;
    padding: 0 var(--sp-2);
    border-bottom: 1px solid var(--border);
    font-size: var(--text-xs);
    font-weight: 500;
    color: var(--fg-subtle);
  }
  .heads .name {
    display: block;
  }
  .score span {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
  }
  .score :global(svg) {
    color: var(--star);
  }
  .thumb.round {
    overflow: hidden;
    border-radius: 50%;
  }
  .row {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) var(--sp-2);
    /* Room for a title over a byline whether a row has one or not, so every
       row is one height and the list can be drawn a window at a time. */
    --name-line: calc(var(--text-base) * var(--leading-snug));
    --byline-line: calc(var(--text-sm) * var(--leading-snug));
    height: calc(2 * var(--sp-2) + var(--name-line) + 1px + var(--byline-line));
  }
  /* The hairline between rows, starting under the title rather than the
     cover -- the column of covers stays one unbroken edge -- and clear of
     the card's rounded corners. Hidden under a hovered or open card, whose
     own tint does the separating. */
  .row::after {
    content: '';
    position: absolute;
    left: calc(var(--sp-2) + 34px + var(--sp-3));
    right: var(--sp-2);
    bottom: 0;
    height: 1px;
    background: var(--border);
  }
  .row:hover::after,
  .row.sel::after {
    opacity: 0;
  }
  .thumb {
    display: block;
    width: 34px;
    flex: none;
  }
  .cell {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .name {
    display: flex;
    flex-direction: column;
    gap: 1px;
    flex: 1;
    min-width: 0;
  }
  .name .t {
    font-size: var(--text-base);
    font-weight: 500;
    color: var(--fg);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .name .c {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .filed {
    display: inline-flex;
    margin-left: var(--sp-1);
    vertical-align: -2px;
    color: var(--fg-subtle);
  }
  .shelf {
    width: 100px;
    flex: none;
  }
  .state {
    width: 90px;
    flex: none;
  }
  .year {
    width: 48px;
    flex: none;
    font-variant-numeric: tabular-nums;
  }
  .score {
    width: 56px;
    flex: none;
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* The item is a page over the shelf, not a column beside it. The shelf is
     hidden, not taken away, so it is as it was -- scrolled to the same cover --
     when the page is put away. */
  :global([data-phone]) .library {
    position: relative;
  }
  :global([data-phone]) .library.layered .main {
    visibility: hidden;
  }

  :global([data-phone]) .note {
    margin: 0 var(--sp-3) var(--sp-2);
  }

  :global([data-phone]) .body {
    padding: var(--sp-2) var(--sp-3) var(--fab-clear);
  }
  :global([data-phone]) .column-page .body {
    padding: 0;
  }
  :global([data-phone]) .heads {
    display: none;
  }
  /* Two covers across every phone held upright (the least a column can be is
     140 px, `CARD_MIN_PHONE`), more on its side: a third across a portrait
     screen is too small to tell apart, one is a column of posters. */
  :global([data-phone]) .grid {
    gap: var(--sp-4) var(--sp-3);
  }

  /* A row: the cover, the title over who made it, and how far along over the
     stars. The shelf and the year are the cover's and the byline's to say. */
  :global([data-phone]) .row {
    min-height: 60px;
    height: 60px;
    gap: var(--sp-3);
    padding: var(--sp-2);
  }
  :global([data-phone]) .row::after {
    left: calc(var(--sp-2) + 40px + var(--sp-3));
  }
  :global([data-phone]) .thumb {
    width: 40px;
  }
  :global([data-phone]) .shelf,
  :global([data-phone]) .year {
    display: none;
  }
  :global([data-phone]) .aside {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: flex-end;
    gap: 3px;
    max-width: 38%;
  }
  :global([data-phone]) .state {
    width: auto;
    max-width: 100%;
  }
  :global([data-phone]) .score {
    width: auto;
    min-height: 12px;
  }

  /* A phone on its side has a couple of hundred pixels of screen between its
     two bars: the heading and the tabs are part of what scrolls there, and the covers get the whole of it once they are
     scrolled past. */
  @media (max-height: 500px) {
    :global([data-phone]) .main {
      overflow-y: auto;
    }
    :global([data-phone]) .main > :global(*) {
      flex: none;
    }
    :global([data-phone]) .body {
      overflow: visible;
      min-height: auto;
    }
  }

  /* A finger leaves nothing under it: no highlight stuck to the row last
     pressed or last opened, only the press itself. */
  :global([data-phone]) .row:hover,
  :global([data-phone]) .row.sel {
    background: transparent;
  }
  :global([data-phone]) .row:active {
    background: var(--bg-hover);
  }
  :global([data-phone]) .row.sel::after,
  :global([data-phone]) .row:hover::after {
    opacity: 1;
  }
</style>
