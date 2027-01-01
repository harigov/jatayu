<script lang="ts">
  // A page of cards in a six-column grid: the Overview's, and the pages the
  // apps have of their own. Draws each card in its `WidgetCard` frame with
  // `PanelBody` inside, and owns dragging, the catalogue dialog and choosing
  // where a picked card goes.
  //
  // The grid is six columns wide. Cards span two, three or six of them, so
  // every combination tiles without a hole -- see `dashboard.ts`. It takes
  // fewer columns when it is narrow, because a two-column card in a 320px
  // pane is not a card, it is a sliver. "Narrow" is the grid's own width, not
  // the window's: the mail home and the Feed's home sit in a reading pane
  // beside a list, and the Overview fills the stage.

  import type { Snippet } from 'svelte'
  import { untrack } from 'svelte'
  import type { CustomCardId } from '../../lib/types'
  import type { Board } from '../../lib/boards/board.svelte'
  import { boards } from '../../lib/boards/boards.svelte'
  import { cardName } from '../../lib/boards/custom-cards.svelte'
  import { fillRows, specOf, SPAN, type Widget, type WidgetType } from '../../lib/boards/dashboard'
  import { menu } from '../../lib/ui/menu.svelte'
  import { tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import { reorder } from '../../lib/ui/reorder'
  import AddWidgetDialog from './AddWidgetDialog.svelte'
  import CustomCardEditor from './CustomCardEditor.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import PanelBody from './PanelBody.svelte'
  import WidgetCard from './WidgetCard.svelte'

  interface Props {
    board: Board
    /** Whether the catalogue dialog is open. Bindable, so a button in the
     *  page's own bar can open it. */
    adding?: boolean
    /**
     * Return false to leave a card out while the page is not being arranged
     * -- a panel with nothing to show today. Arranging draws every card.
     */
    visible?: (w: Widget) => boolean
    /** Drawn instead of the grid when the page has no cards. Without one, a
     *  line saying so and the two ways to put something here. */
    empty?: Snippet
    /**
     * The page's own right-click menu, when it has a longer one than the
     * grid's (the Overview's: Log a habit, Refresh, Areas, Goals). A right
     * click on the grid stops there, so without this the cards would hide
     * the page's menu behind the grid's shorter one.
     */
    menu?: () => MenuItem[]
    /** What the page says for itself, across it: under the first card where
     *  that card has the whole width, or else above them all. Home's: the
     *  day's brief is read first, and then what is waiting for an answer. */
    aside?: Snippet
  }

  let { board, adding = $bindable(false), visible, empty, menu: ownMenu, aside }: Props = $props()

  /** The card being dragged, and the one the pointer is over. */
  let dragging = $state<string | null>(null)
  let over = $state<string | null>(null)
  /**
   * A card picked from the catalogue that has not been put anywhere yet.
   *
   * Picking and placing are two steps on purpose. A new card appended to the
   * bottom of a long page lands where nobody is looking, and then has to be
   * dragged up past everything else -- so the page asks where it goes, and
   * every card on it becomes a place to put it in front of.
   */
  let placing = $state<{ type: WidgetType; subject: string | null } | null>(null)

  /** The custom card open in the editor; `id` is null for one being made. */
  let writing = $state<{ id: CustomCardId | null } | null>(null)

  // The page's own reads, where it has any: an app's page borrows the
  // Overview store's while it is on screen. Untracked because the call reads
  // the board's cards, and a card added must not tear the borrow down and
  // set it up again -- that would also drop the page out of arranging.
  $effect(() => {
    const b = board
    return untrack(() => b.mount?.())
  })

  // The pages live in the vault. Read them when the first grid mounts, and
  // draw nothing until they are here, so the default page is never seen
  // for a moment before the one somebody arranged.
  $effect(() => {
    void boards.ensure()
  })

  const trueSizes = $derived(board.editing || placing !== null)

  /**
   * Leaves out the cards with nothing to show, except while arranging or
   * placing. A card of somebody's own is not one the page can judge.
   */
  const cards = $derived(
    board.editing || placing !== null || !visible
      ? board.shownWidgets
      : board.shownWidgets.filter((w) => w.type === 'custom' || visible(w)),
  )

  // Move earlier and later count over the cards drawn, not over
  // `board.move`'s list, which still holds the empty cards hidden here:
  // stepping past one of those changes the saved layout and nothing on
  // screen. So the card lands just past its visible neighbour instead.
  function moveVisible(id: string, by: number) {
    const from = cards.findIndex((w) => w.id === id)
    const to = from + by
    if (from < 0 || to < 0 || to >= cards.length) return
    board.reorder(id, (by < 0 ? cards[to] : cards[to + 1])?.id ?? null)
  }

  function pick(type: WidgetType, subject: string | null = null) {
    adding = false
    // An empty page has only one place, so there is nothing to ask.
    if (board.widgets.length === 0) board.add(type, subject)
    else placing = { type, subject }
  }

  function write(id: CustomCardId | null) {
    adding = false
    writing = { id }
  }

  /** Put the picked card in front of `before`, or at the end. */
  function place(before: string | null) {
    if (placing) board.add(placing.type, placing.subject, before)
    placing = null
  }

  // A phone's back button gives up on a card waiting for somewhere to go. The
  // catalogue is a `Sheet`, which answers back by itself.
  closesOnBack(
    () => placing !== null,
    () => (placing = null),
  )

  // ── Columns ──────────────────────────────────────────────────────────
  //
  // Read from the grid's own width, and kept here as well as in the CSS so
  // `fillRows` packs the rows the browser is actually laying out. Six from
  // 880px, which an app's own page (`--page-w`, less its margins) reaches: at
  // three, a card set to half or to full width is drawn the same.
  let box = $state<HTMLElement | null>(null)
  let columns = $state(6)
  $effect(() => {
    if (!box) return
    const el = box
    const read = (width: number) => (columns = width >= 880 ? 6 : width >= 560 ? 3 : 1)
    read(el.clientWidth)
    const watch = new ResizeObserver((entries) => {
      const entry = entries[entries.length - 1]
      if (entry) read(entry.contentRect.width)
    })
    watch.observe(el)
    return () => watch.disconnect()
  })

  /**
   * Spans widened to fill every row, computed only when they will be used:
   * while arranging or placing, a card is drawn at the size it is actually
   * set to. A resize handle that reads "Half" on a card drawn full-width, or
   * a "Put it here" target sized for the row it would leave rather than the
   * row it is joining, is the layout lying to the one person who needs it to
   * be exact.
   */
  const filled = $derived(trueSizes ? null : fillRows(cards, columns))
  function spanOf(w: Widget): number {
    return trueSizes ? SPAN[w.size] : (filled?.get(w.id) ?? SPAN[w.size])
  }

  /** A phone arranges its one column by hand as well as by the arrows. Not a
   *  wider one: there the cards stand beside each other. */
  const byHand = $derived(phone.on && board.editing && placing === null && columns === 1)

  // By hand, the aside stands above the cards rather than among them, so that
  // they are one run for a card to move along.
  const asideUnder = $derived(!byHand && !!cards[0] && spanOf(cards[0]) >= columns)

  /**
   * What the grid draws, the aside among the cards: one keyed list, so that
   * changing its place moves it rather than making it again, which would shut
   * whatever it had open.
   */
  const entries = $derived.by(() => {
    const list: { key: string; card: Widget | null; i: number }[] = cards.map((card, i) => ({
      key: card.id,
      card,
      i,
    }))
    if (aside) list.splice(asideUnder ? 1 : 0, 0, { key: 'aside:', card: null, i: -1 })
    return list
  })

  /** The page itself, where there is no card under the pointer. */
  function pageMenu(): MenuItem[] {
    return tidyMenu([
      { label: 'Add a card…', icon: 'plus', run: () => (adding = true) },
      {
        label: board.editing ? 'Done arranging' : 'Arrange this page',
        icon: 'grip',
        run: () => (board.editing = !board.editing),
      },
      {
        label: 'Restore default cards',
        icon: 'refresh',
        danger: true,
        run: () => board.restoreDefaults(),
      },
    ])
  }

  function onDragStart(e: DragEvent, id: string) {
    if (!board.editing) return
    dragging = id
    e.dataTransfer?.setData('text/plain', id)
    if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move'
  }

  function onDragOver(e: DragEvent, id: string) {
    if (!dragging || dragging === id) return
    e.preventDefault()
    over = id
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move'
  }

  function onDrop(id: string | null) {
    if (dragging) board.reorder(dragging, id)
    dragging = null
    over = null
  }
</script>

<svelte:window
  onkeydown={(e: KeyboardEvent) => {
    if (e.key === 'Escape' && placing && !adding) placing = null
  }}
/>

{#if adding && boards.ready}
  <AddWidgetDialog
    section={board.section}
    widgets={board.widgets}
    onpick={pick}
    onwrite={write}
    onclose={() => (adding = false)}
  />
{/if}

{#if writing}
  <CustomCardEditor
    id={writing.id}
    page={board.section}
    onsaved={(id: CustomCardId) => {
      // A new one asks where it goes, as a card picked from the catalogue does.
      const made = writing?.id === null
      writing = null
      if (made) pick('custom', id)
    }}
    onclose={() => (writing = null)}
  />
{/if}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="board"
  data-board={board.id}
  oncontextmenu={(e) => menu.show(e, ownMenu ? ownMenu() : pageMenu())}
  ondragover={(e) => {
    if (dragging) e.preventDefault()
  }}
  ondrop={() => onDrop(null)}
>
  {#if boards.ready}
    {#if placing}
      <div class="placing" role="status">
        <span>
          Where should <b>{cardName(placing)}</b> go? {phone.on ? 'Tap' : 'Click'} a card to place it
          before, or choose the end.
        </span>
        <button class="btn btn-outline btn-sm" onclick={() => (placing = null)}>Cancel</button>
      </div>
    {/if}

    {#if aside && board.shownWidgets.length === 0}{@render aside()}{/if}
    {#if board.shownWidgets.length === 0 && empty}
      {@render empty()}
    {:else if board.shownWidgets.length === 0}
      <EmptyState lead="This page has no cards" centred={false}>
        {#snippet action()}
          <div class="bare-actions">
            <button class="btn btn-primary" onclick={() => (adding = true)}>Add a card</button>
            <button class="btn" onclick={() => board.restoreDefaults()}>
              Restore default cards
            </button>
          </div>
        {/snippet}
      </EmptyState>
    {:else}
      <div
        class="grid"
        bind:this={box}
        style="--cols: {columns}"
        data-board={board.id}
        data-adding={adding}
        use:reorder={{
          move: (id: string, before: string | null) => board.reorder(id, before),
          disabled: !byHand,
        }}
      >
        {#each entries as { key, card: w, i } (key)}
          {#if w}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
              class="slot"
              data-order={w.id}
              style="--span: {spanOf(w)}"
              draggable={board.editing && !phone.on}
              ondragstart={(e) => onDragStart(e, w.id)}
              ondragend={() => {
                dragging = null
                over = null
              }}
              ondragover={(e) => onDragOver(e, w.id)}
              ondragleave={() => {
                if (over === w.id) over = null
              }}
              ondrop={(e) => {
                e.stopPropagation()
                onDrop(w.id)
              }}
            >
              <WidgetCard
                widget={w}
                {board}
                move={moveVisible}
                index={i}
                count={cards.length}
                dragOver={over === w.id}
                grip={byHand}
                onedit={() => write(w.subject)}
              >
                <PanelBody widget={w} {board} />
              </WidgetCard>
              {#if placing}
                <!-- Over the card rather than between cards: a gap in a grid is a
                     sliver nobody can hit, and a card is a target. -->
                <button
                  class="target"
                  aria-label="Put {cardName(placing)} before {cardName(w)}"
                  onclick={() => place(w.id)}
                >
                  <span><Icon name="plus" size={14} /> Put it here</span>
                </button>
              {/if}
            </div>
          {:else if aside}
            <!-- Not a place to drop a card: kept from the page behind, which
                 would move it to the end. -->
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
              class="aside"
              ondragover={(e) => e.stopPropagation()}
              ondrop={(e) => e.stopPropagation()}
            >
              {@render aside()}
            </div>
          {/if}
        {/each}
        {#if placing}
          <!-- The end of the page, drawn at the width the card will arrive at,
               so this is also a preview of what it will take up. -->
          <button
            class="slot ghost"
            style="--span: {SPAN[specOf(placing.type).size]}"
            onclick={() => place(null)}
          >
            <Icon name="plus" size={14} /> At the end
          </button>
        {/if}
      </div>
    {/if}
  {/if}
</div>

<style>
  .board {
    min-width: 0;
  }

  /* Up to six columns, so a two-, three- or six-wide card always tiles. The
     `minmax(0, 1fr)` matters: a plain `1fr` is `minmax(auto, 1fr)`, and a
     chart with a long label in it would then push its column wider than its
     share and knock the row out of alignment. `--cols` is set from the
     grid's own width, above. */
  .grid {
    display: grid;
    grid-template-columns: repeat(var(--cols, 6), minmax(0, 1fr));
    gap: var(--sp-4);
  }

  /* Stretched, which is the grid's default, so every slot in a row is the
     height of the tallest -- and a flex column, so the card inside grows to
     fill it. A row of cards with ragged bottoms reads as a page half-loaded.
     A card never asks for more columns than the grid has. */
  .slot {
    position: relative;
    display: flex;
    flex-direction: column;
    grid-column: span min(var(--span), var(--cols, 6));
    min-width: 0;
  }

  /* Rows of their own, however many of them there are just now: with nothing
     to say there is no row, and no gap where one would be. */
  .aside {
    display: contents;
  }
  .aside > :global(*) {
    grid-column: 1 / -1;
    margin: 0;
  }

  /* Stays in view while the page scrolls under it: the cards it asks about
     are not always the ones on screen. */
  .placing {
    position: sticky;
    top: 0;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    margin-bottom: var(--sp-3);
    padding: var(--sp-2) var(--sp-4);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .placing span {
    flex: 1;
  }

  .bare-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--sp-2);
  }

  .target {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    border: 2px dashed var(--accent);
    border-radius: var(--radius-lg);
    background: color-mix(in oklab, var(--bg-raised) 55%, transparent);
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 500;
    opacity: 0.55;
    transition: opacity var(--fast) var(--ease);
  }
  .target span {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .target:hover,
  .target:focus-visible {
    opacity: 1;
  }

  .ghost {
    align-items: center;
    justify-content: center;
    flex-direction: row;
    gap: var(--sp-1);
    min-height: 120px;
    border: 2px dashed var(--border-strong);
    border-radius: var(--radius-lg);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .ghost:hover,
  .ghost:focus-visible {
    border-color: var(--accent);
    color: var(--accent);
  }

  :global([data-phone]) .grid {
    gap: var(--sp-3);
  }
  :global([data-phone]) .placing {
    flex-wrap: wrap;
    padding: var(--sp-2) var(--sp-3);
  }
  :global([data-phone]) .placing span {
    flex: 1 1 200px;
  }
</style>
