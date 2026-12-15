<script lang="ts">
  // The Overview: a page of widgets somebody arranged themselves.
  //
  // It was four fixed panes -- Today, This week, Goals, Habits -- and each of
  // them was somebody's guess at what mattered. The guesses were not bad, but
  // they were one guess for everybody: the person keeping a medication log
  // and the person keeping a reading list were shown the same four screens,
  // and neither could put the one number they open the app for at the top.
  // The panes are widgets now and the page is a grid you fill yourself.
  //
  // Two of the four panes did not become widgets, and both left for a better
  // address rather than being dropped. Goals are edited in the todo app,
  // beside the tasks that make them happen; areas are defined in Settings,
  // under About You, with the rest of what this vault knows about its owner.
  // What is left here is the reading, which is what an overview is.
  //
  // The grid is six columns wide. Widgets span two, three or six of them, so
  // every combination tiles without a hole -- see `dashboard.ts`. Below a
  // narrow width it collapses to three columns and then to one, because a
  // two-column card in a 320px pane is not a card, it is a sliver.
  //
  // The grid is one of two pages. The other is the newest brief, written
  // out in full with its timeline and figures (`BriefView`) -- reached from
  // the switch in the header, or the brief card's Read. The week, Add and
  // Arrange are the grid's and are not drawn over the brief.

  import { pullToRefresh } from '../lib/pull-refresh'
  import { dismissable } from '../lib/dismiss'
  import { fillRows, specOf, SPAN, type Widget, type WidgetType } from '../lib/dashboard'
  import { friendlyDate } from '../lib/format'
  import { menu } from '../lib/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../lib/menu'
  import { overview, type OverviewPage } from '../lib/overview.svelte'
  import { panels } from '../lib/panels.svelte'
  import { closesOnBack, phone } from '../lib/phone.svelte'
  import { inTopBar } from '../lib/topbar.svelte'
  import { toTopBar, type ListBarSpec } from '../lib/list-bar'
  import { purpose } from '../lib/purpose.svelte'
  import { app } from '../lib/state.svelte'
  import { todo } from '../lib/todo.svelte'
  import { currentDay } from '../lib/today.svelte'
  import AddWidgetDialog from './AddWidgetDialog.svelte'
  import BriefView from './BriefView.svelte'
  import EmptyState from './EmptyState.svelte'
  import Icon from './Icon.svelte'
  import ListBar from './ListBar.svelte'
  import LogReading from './LogReading.svelte'
  import NeedsAttention from './NeedsAttention.svelte'
  import SetupChecklist from './SetupChecklist.svelte'
  import OverviewWidget from './OverviewWidget.svelte'
  import WidgetCard from './WidgetCard.svelte'

  // Loaded when the view appears rather than when the store is imported, so
  // a vault whose owner never opens this app never pays for the queries.
  // `start` is idempotent: coming back reads again only what has gone stale
  // since, and never blanks.
  void overview.start()

  let logging = $state(false)
  /** The card being dragged, and the one the pointer is over. */
  let dragging = $state<string | null>(null)
  let over = $state<string | null>(null)
  /** The catalogue dialog is open. */
  let adding = $state(false)
  /**
   * A widget picked from the catalogue that has not been put anywhere yet.
   *
   * Picking and placing are two steps on purpose. A new card appended to the
   * bottom of a long page lands where nobody is looking, and then has to be
   * dragged up past everything else -- so the page asks where it goes, and
   * every card on it becomes a place to put it in front of.
   */
  let placing = $state<WidgetType | null>(null)

  function pick(type: WidgetType) {
    adding = false
    // An empty page has only one place, so there is nothing to ask.
    if (overview.widgets.length === 0) overview.add(type)
    else placing = type
  }

  /** Put the picked widget in front of `before`, or at the end. */
  function place(before: string | null) {
    if (placing) overview.add(placing, null, before)
    placing = null
  }

  // A phone's back button closes, in turn, what is over the page: the reading
  // field, the catalogue, and a card waiting for somewhere to go.
  closesOnBack(
    () => logging,
    () => (logging = false),
  )
  closesOnBack(
    () => adding,
    () => (adding = false),
  )
  closesOnBack(
    () => placing !== null,
    () => (placing = null),
  )

  // A tray action can ask for the reading field before this view exists to
  // give it.
  $effect(() => {
    if (overview.wantsLog) {
      overview.wantsLog = false
      // Not from the bar's button, so not placed under it.
      logAt = null
      logging = true
    }
  })

  const PAGES: { id: OverviewPage; label: string }[] = [
    { id: 'home', label: 'Home' },
    { id: 'brief', label: 'Brief' },
  ]

  /** The grid is on screen, rather than the brief. */
  const home = $derived(overview.page === 'home')

  // A card picked from the catalogue has nowhere to go once the grid is
  // gone, so leaving Home lets go of it.
  $effect(() => {
    if (!home) placing = null
  })

  // Followed across midnight, as the cards are: a reading logged from the
  // popover after the clock turned belongs to the new day.
  const today = $derived(currentDay())
  /** Does anything on the page care which week is showing? */
  const weekly = $derived(
    home && overview.shownWidgets.some((w) => specOf(w.type).needs.includes('balance')),
  )

  const weekLabel = $derived(
    overview.thisWeek
      ? 'This week'
      : `${friendlyDate(overview.weekStart)} – ${friendlyDate(overview.weekEnd)}`,
  )

  /**
   * Whether the grid should draw each card at the size it is actually set
   * to, rather than stretched to close out its row.
   *
   * True while arranging or while a picked card is looking for a home: a
   * resize handle that reads "Half" on a card drawn full-width, or a "Put it
   * here" target sized for the row it would leave rather than the row it is
   * joining, is the layout lying to the one person who needs it to be exact.
   */
  const trueSizes = $derived(overview.editing || placing !== null)
  /**
   * How many columns the grid is drawing: the two breakpoints in the style
   * block below, read here too so `fillRows` packs the rows the browser is
   * actually laying out rather than six-column ones.
   */
  let columns = $state(6)
  $effect(() => {
    const three = matchMedia('(max-width: 1180px)')
    const one = matchMedia('(max-width: 720px)')
    const read = () => (columns = one.matches ? 1 : three.matches ? 3 : 6)
    read()
    three.addEventListener('change', read)
    one.addEventListener('change', read)
    return () => {
      three.removeEventListener('change', read)
      one.removeEventListener('change', read)
    }
  })
  /** Spans widened to fill every row, computed only when they will be used. */
  const filled = $derived(trueSizes ? null : fillRows(overview.shownWidgets, columns))
  /** What a slot's `--span` should read, given the toggle above. */
  function spanOf(w: Widget): number {
    return trueSizes ? SPAN[w.size] : (filled?.get(w.id) ?? SPAN[w.size])
  }

  /** Goals are kept in the Todo app, beside the tasks that make them happen. */
  async function openGoals() {
    if (!(await app.goTo('todo'))) return
    await todo.setScope({ kind: 'goals' })
  }

  /** The page itself, where there is no card under the pointer. */
  function pageMenu(): MenuItem[] {
    return tidyMenu([
      home && { label: 'Add a card…', icon: 'plus', run: () => (adding = true) },
      home && {
        label: overview.editing ? 'Stop arranging' : 'Arrange this page',
        icon: 'grip',
        run: () => (overview.editing = !overview.editing),
      },
      { label: 'Log a habit…', icon: 'plus', run: () => (logging = true) },
      SEP,
      { label: 'Refresh', icon: 'refresh', run: () => void overview.refresh() },
      {
        label: 'Areas…',
        icon: 'compass',
        hint: 'in Settings',
        run: () => panels.openSettings('profile'),
      },
      { label: 'Goals…', icon: 'target', hint: 'in Todo', run: () => void openGoals() },
      SEP,
      home && {
        label: 'Put the page back as it was',
        icon: 'refresh',
        danger: true,
        run: () => overview.restoreDefaults(),
      },
    ])
  }

  /** The two pages, as chips beside a pointer and the title's menu on a phone. */
  const pageViews = $derived(
    PAGES.map((p) => ({
      id: p.id,
      label: p.label,
      on: overview.page === p.id,
      run: () => (overview.page = p.id),
    })),
  )

  /** Where the reading field hangs from: under the button that raised it. */
  let logAt = $state<{ top: number; right: number } | null>(null)

  /** The rows that are only in the ⋯: what the buttons beside it do not. */
  function moreRows(): MenuItem[] {
    return tidyMenu([
      { label: 'Refresh', icon: 'refresh', run: () => void overview.refresh() },
      {
        label: 'Areas…',
        icon: 'compass',
        hint: 'in Settings',
        run: () => panels.openSettings('profile'),
      },
      { label: 'Goals…', icon: 'target', hint: 'in Todo', run: () => void openGoals() },
      SEP,
      {
        label: 'Put the page back as it was',
        icon: 'refresh',
        danger: true,
        run: () => overview.restoreDefaults(),
      },
    ])
  }

  /** The bar over the grid. The week's arrows are there where a card cares
   *  which week it is; Home and Brief are its views. */
  const listSpec = $derived<ListBarSpec>({
    title: 'Overview',
    detail: weekly ? weekLabel : overview.loading ? 'Loading…' : undefined,
    views: pageViews,
    viewsLabel: 'Overview pages',
    step: weekly
      ? {
          prev: { label: 'The week before', run: () => overview.goWeek(-1) },
          next: { label: 'The week after', run: () => overview.goWeek(1) },
          today: { label: 'Today', run: () => overview.goWeek(0), disabled: overview.thisWeek },
        }
      : undefined,
    main: {
      id: 'log',
      label: 'Log a habit',
      icon: 'plus',
      run: (e?: MouseEvent) => {
        const at = (e?.currentTarget as HTMLElement | null | undefined)?.getBoundingClientRect()
        logAt = at ? { top: at.bottom + 8, right: window.innerWidth - at.right } : null
        logging = !logging
      },
    },
    actions: [
      { id: 'add', label: 'Add a card', icon: 'plus', run: () => (adding = true) },
      {
        id: 'arrange',
        label: overview.editing ? 'Done arranging' : 'Arrange this page',
        icon: 'grip',
        on: overview.editing || undefined,
        run: () => (overview.editing = !overview.editing),
      },
    ],
    more: moreRows,
  })

  // ── A phone's top bar ────────────────────────────────────────────────
  //
  // The same bar. Arranging is a page of its own, with the one way out of
  // it. The brief says its own, being mounted after this.

  inTopBar(() => {
    if (!home) return null
    if (overview.editing) {
      return {
        title: 'Arrange',
        actions: [
          {
            id: 'done',
            label: 'Done',
            primary: true,
            run: () => (overview.editing = false),
          },
        ],
      }
    }
    return toTopBar(listSpec)
  })

  function onDragStart(e: DragEvent, id: string) {
    if (!overview.editing) return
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
    if (dragging) overview.reorder(dragging, id)
    dragging = null
    over = null
  }
</script>

<svelte:window
  onkeydown={(e: KeyboardEvent) => {
    if (e.key === 'Escape' && placing && !adding) placing = null
  }}
/>

{#if adding}
  <AddWidgetDialog onpick={pick} onclose={() => (adding = false)} />
{/if}

<div class="overview">
  <!-- A phone has this in its top bar: `inTopBar`, above. The brief draws its
       own bar, being a page of its own. -->
  {#if !phone.on && home}
    <ListBar spec={listSpec} />
  {/if}

  {#if !phone.on && logging}
    <div
      class="logpop"
      role="dialog"
      aria-label="Log a habit"
      style:top={logAt ? `${logAt.top}px` : undefined}
      style:right={logAt ? `${logAt.right}px` : undefined}
      use:dismissable={{ onaway: () => (logging = false), within: '[data-action="log"]' }}
    >
      <LogReading date={today} onclose={() => (logging = false)} />
    </div>
  {/if}

  {#if phone.on && logging}
    <!-- The reading field, which the top bar's menu raises: a phone has no
         button for it to hang from. -->
    <div
      class="logpop"
      role="dialog"
      aria-label="Log a habit"
      use:dismissable={{ onaway: () => (logging = false) }}
    >
      <LogReading date={today} onclose={() => (logging = false)} />
    </div>
  {/if}

  {#if placing}
    <div class="placing" role="status">
      <span>
        Choose where <b>{specOf(placing).label}</b> goes: {phone.on ? 'tap' : 'click'} a card to put it
        in front of it, or the space at the end.
      </span>
      <button class="btn" onclick={() => (placing = null)}>Cancel</button>
    </div>
  {/if}

  {#if !home}
    <!-- Its own scroll, beside which its action pane stands. -->
    <BriefView />
  {:else}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="scroll body"
      use:pullToRefresh={{ refresh: () => overview.refresh() }}
      oncontextmenu={(e) => {
        if (home) menu.show(e, pageMenu())
      }}
      ondragover={(e) => {
        if (dragging) e.preventDefault()
      }}
      ondrop={() => onDrop(null)}
    >
      <!-- Above the arranged page and not part of it: drawn only while the
         assistant is waiting on an answer. Not above the brief: a brief is
         read top to bottom, and what is waiting on you is in it already. -->
      {#if home}
        <SetupChecklist />
        <NeedsAttention />
      {/if}
      {#if overview.shownWidgets.length === 0}
        <EmptyState lead="This page is empty, which is a thing you are allowed to do.">
          {#snippet icon()}<Icon name="compass" size={28} />{/snippet}
          {#snippet note()}
            Everything the Overview can show is behind <b>Add</b>, filed under what it is about. Add
            the two or three you would actually look at.
          {/snippet}
          {#snippet action()}
            <button class="btn btn-primary" onclick={() => (adding = true)}>Add a card</button>
            <button class="btn" onclick={() => overview.restoreDefaults()}>
              Start me off with a few
            </button>
          {/snippet}
        </EmptyState>
      {:else}
        <div class="grid">
          {#each overview.shownWidgets as w, i (w.id)}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
              class="slot"
              style="--span: {spanOf(w)}"
              draggable={overview.editing && !phone.on}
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
                index={i}
                count={overview.shownWidgets.length}
                dragOver={over === w.id}
              >
                <OverviewWidget widget={w} />
              </WidgetCard>
              {#if placing}
                <!-- Over the card rather than between cards: a gap in a grid
                   is a sliver nobody can hit, and a card is a target. -->
                <button
                  class="target"
                  aria-label="Put {specOf(placing).label} in front of {specOf(w.type).label}"
                  onclick={() => place(w.id)}
                >
                  <span><Icon name="plus" size={14} /> Put it here</span>
                </button>
              {/if}
            </div>
          {/each}
          {#if placing}
            <!-- The end of the page, drawn at the width the card will arrive
               at, so this is also a preview of what it will take up. -->
            <button
              class="slot ghost"
              style="--span: {SPAN[specOf(placing).size]}"
              onclick={() => place(null)}
            >
              <Icon name="plus" size={14} /> At the end
            </button>
          {/if}
        </div>

        {#if purpose.areas.length === 0 && overview.needs.has('purpose')}
          <!-- Areas are never seeded unasked: a list of what a life is made of
             is a claim, and writing one for somebody would be this
             application telling them who they are. Said once, under the
             cards that cannot fill themselves without it. -->
          <p class="hint">
            Some of these are about <em>areas</em> — the parts of your life — and nothing has said
            what yours are.
            <button class="link" onclick={() => panels.openSettings('profile')}>
              Set them up in About you
            </button>
          </p>
        {/if}
      {/if}
    </div>
  {/if}
</div>

<style>
  /* The page colour, unlike the other apps: its cards are raised and need it to stand on. */
  .overview {
    /* As tall as the stage by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    display: flex;
    flex: 1;
    min-width: 0;
    flex-direction: column;
    background: var(--bg);
  }

  .body {
    flex: 1;
    padding: var(--sp-5) var(--sp-5) var(--fab-clear);
  }

  /* Six columns, so a two-, three- or six-wide card always tiles. The
     `minmax(0, 1fr)` matters: a plain `1fr` is `minmax(auto, 1fr)`, and a
     chart with a long label in it would then push its column wider than its
     share and knock the row out of alignment. */
  .grid {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: var(--sp-4);
  }

  /* Stretched, which is the grid's default, so every slot in a row is the
     height of the tallest -- and a flex column, so the card inside grows to
     fill it. A row of cards with ragged bottoms reads as a page half-loaded. */
  .slot {
    position: relative;
    display: flex;
    flex-direction: column;
    grid-column: span var(--span);
    min-width: 0;
  }

  .placing {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    flex: none;
    padding: var(--sp-2) var(--sp-4);
    border-bottom: 1px solid var(--border);
    background: color-mix(in oklab, var(--accent) 8%, var(--bg));
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .placing span {
    flex: 1;
  }

  .target {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    border: 2px dashed var(--accent);
    border-radius: var(--radius-lg);
    background: color-mix(in oklab, var(--bg-raised) 55%, transparent);
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 600;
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
    font-weight: 600;
  }
  .ghost:hover,
  .ghost:focus-visible {
    border-color: var(--accent);
    color: var(--accent);
  }

  /* A narrow window is a single column of cards rather than six slivers.
     Two steps, because three-across is still readable at tablet widths and
     dropping straight to one wastes a lot of a 900px pane. */
  @media (max-width: 1180px) {
    .grid {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
    .slot {
      grid-column: span min(var(--span), 3);
    }
  }
  @media (max-width: 720px) {
    .grid {
      grid-template-columns: minmax(0, 1fr);
    }
    .slot {
      grid-column: span 1;
    }
  }

  .logpop {
    position: fixed;
    top: calc(var(--header-h) + var(--sp-4));
    right: var(--sp-4);
    z-index: 20;
    width: min(420px, 80vw);
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--float);
    box-shadow: var(--shadow-lg);
  }

  .hint {
    margin: var(--sp-4) 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .link {
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 550;
  }
  .link:hover {
    text-decoration: underline;
  }

  /* ── A phone ────────────────────────────────────────────────────────
     The header is in the top bar: see `inTopBar`. */
  /* The reading field, under the top bar and as wide as the screen. */
  :global([data-phone]) .logpop {
    position: fixed;
    top: calc(var(--safe-top) + var(--topbar-h) + var(--sp-2));
    right: var(--sp-3);
    left: var(--sp-3);
    width: auto;
  }
  :global([data-phone]) .logpop :global(.log) {
    min-width: 0;
    max-width: none;
  }
  /* The field and its tick, and the trackers beneath it, a finger's size. */
  :global([data-phone]) .logpop :global(.line) {
    height: 46px;
  }
  :global([data-phone]) .logpop :global(.line input) {
    align-self: stretch;
  }
  :global([data-phone]) .logpop :global(.go) {
    width: 38px;
    height: 38px;
  }
  :global([data-phone]) .logpop :global(.chip) {
    min-height: 40px;
    padding-right: var(--sp-3);
  }

  :global([data-phone]) .placing {
    flex-wrap: wrap;
    padding: var(--sp-2) var(--sp-3);
  }
  :global([data-phone]) .placing span {
    flex: 1 1 200px;
  }

  :global([data-phone]) .body {
    padding: var(--sp-2) var(--sp-3) var(--fab-clear);
  }
  :global([data-phone]) .grid {
    gap: var(--sp-3);
  }
  /* The brief has margins of its own: a second set is a reading column
     narrower by a thumb's width on each side. */
</style>
