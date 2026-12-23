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
  // The grid is `BoardGrid`, the same one the apps' own pages of cards use:
  // six columns, fewer when it is narrow -- see there.
  //
  // The brief is a card on this one page: its full text, controls and
  // figures open in an expandable panel inside it (`BriefView`). The week,
  // Add and Arrange belong to the page and stay the same whatever is open.

  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { dismissable } from '../../lib/ui/dismiss'
  import { boardActions } from '../../lib/boards/boardbar'
  import { specOf } from '../../lib/boards/dashboard'
  import { friendlyDate } from '../../lib/format'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { overview } from '../../lib/overview/overview.svelte'
  import { rereadPanels } from '../../lib/boards/panelreads'
  import { panels } from '../../lib/ui/panels.svelte'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { toTopBar, type ListBarSpec } from '../../lib/ui/list-bar'
  import { purpose } from '../../lib/goals/purpose.svelte'
  import { app } from '../../lib/state.svelte'
  import { todo } from '../../lib/todo/todo.svelte'
  import { currentDay } from '../../lib/today.svelte'
  import BoardGrid from '../boards/BoardGrid.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import LogReading from '../trackers/LogReading.svelte'
  import NeedsAttention from './NeedsAttention.svelte'
  import SetupChecklist from '../onboarding/SetupChecklist.svelte'

  // Loaded when the view appears rather than when the store is imported, so
  // a vault whose owner never opens this app never pays for the queries.
  // `start` is idempotent: coming back reads again only what has gone stale
  // since, and never blanks.
  void overview.start()

  let logging = $state(false)
  /** The catalogue dialog is open: bound to the grid, which draws it. */
  let adding = $state(false)

  // A phone's back button closes the reading field. The grid closes the
  // catalogue and a card waiting for somewhere to go itself.
  closesOnBack(
    () => logging,
    () => (logging = false),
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

  // Followed across midnight, as the cards are: a reading logged from the
  // popover after the clock turned belongs to the new day.
  const today = $derived(currentDay())
  /** Does anything on the page care which week is showing? */
  const weekly = $derived(
    overview.shownWidgets.some((w) => specOf(w.type).needs.includes('balance')),
  )

  const weekLabel = $derived(
    overview.thisWeek
      ? 'This week'
      : `${friendlyDate(overview.weekStart)} – ${friendlyDate(overview.weekEnd)}`,
  )

  /** Everything on the page: the cards this store reads for, and the apps'
   *  own panels, which read their app's store and not this one. */
  async function refresh(): Promise<void> {
    await Promise.all([overview.refresh(), rereadPanels(overview.shownWidgets)])
  }

  /** Goals are kept in the Todo app, beside the tasks that make them happen. */
  async function openGoals() {
    if (!(await app.goTo('todo'))) return
    await todo.setScope({ kind: 'goals' })
  }

  /** The page itself, where there is no card under the pointer. */
  function pageMenu(): MenuItem[] {
    return tidyMenu([
      { label: 'Add a card…', icon: 'plus', run: () => (adding = true) },
      {
        label: overview.editing ? 'Stop arranging' : 'Arrange this page',
        icon: 'grip',
        run: () => (overview.editing = !overview.editing),
      },
      { label: 'Log a habit…', icon: 'pencil', run: () => (logging = true) },
      SEP,
      { label: 'Refresh', icon: 'refresh', run: () => void refresh() },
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

  /** Where the reading field hangs from: under the button that raised it. */
  let logAt = $state<{ top: number; right: number } | null>(null)

  /** The rows that are only in the ⋯: what the buttons beside it do not. */
  function moreRows(): MenuItem[] {
    return tidyMenu([
      { label: 'Refresh', icon: 'refresh', run: () => void refresh() },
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
   *  which week it is. */
  const listSpec = $derived<ListBarSpec>({
    title: 'Overview',
    detail: weekly ? weekLabel : overview.loading ? 'Loading…' : undefined,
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
      icon: 'pencil',
      shortcut: 'app:new',
      run: (e?: MouseEvent) => {
        const at = (e?.currentTarget as HTMLElement | null | undefined)?.getBoundingClientRect()
        logAt = at ? { top: at.bottom + 8, right: window.innerWidth - at.right } : null
        logging = !logging
      },
    },
    actions: boardActions(overview, () => (adding = true)),
    more: moreRows,
  })

  // ── A phone's top bar ────────────────────────────────────────────────
  //
  // The same bar. Arranging is a page of its own, with the one way out of
  // it.

  inTopBar(() => {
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
</script>

<div class="overview">
  <!-- A phone has this in its top bar: `inTopBar`, above. -->
  {#if !phone.on}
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

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="scroll body"
    use:pullToRefresh={{ refresh }}
    oncontextmenu={(e) => menu.show(e, pageMenu())}
  >
    <SetupChecklist />
    <NeedsAttention />
    <BoardGrid board={overview} bind:adding menu={pageMenu}>
      {#snippet empty()}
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
      {/snippet}
    </BoardGrid>

    {#if overview.shownWidgets.length > 0 && purpose.areas.length === 0 && overview.needs.has('purpose')}
      <!-- Areas are never seeded unasked: a list of what a life is made of
           is a claim, and writing one for somebody would be this
           application telling them who they are. Said once, under the
           cards that cannot fill themselves without it. -->
      <p class="hint">
        Some of these are about <em>areas</em> — the parts of your life — and nothing has said what
        yours are.
        <button class="link" onclick={() => panels.openSettings('profile')}>
          Set them up in About you
        </button>
      </p>
    {/if}
  </div>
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
  :global([data-phone]) .logpop :global(.chip) {
    min-height: 40px;
    padding-right: var(--sp-3);
  }

  :global([data-phone]) .body {
    padding: var(--sp-2) var(--sp-3) var(--fab-clear);
  }
  /* The brief has margins of its own: a second set is a reading column
     narrower by a thumb's width on each side. */
</style>
