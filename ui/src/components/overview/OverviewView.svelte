<script lang="ts">
  // Home: a page of widgets somebody arranged themselves.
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
  import { boardActions } from '../../lib/boards/boardbar'
  import { specOf } from '../../lib/boards/dashboard'
  import { dayHeading, friendlyDate } from '../../lib/format'
  import { logMeal } from '../../lib/health/log-meal'
  import { startOfDay } from '../../lib/time'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { overview } from '../../lib/overview/overview.svelte'
  import { rereadPanels } from '../../lib/boards/panelreads'
  import { panels } from '../../lib/ui/panels.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { toTopBar, type ListBarSpec } from '../../lib/ui/list-bar'
  import { purpose } from '../../lib/goals/purpose.svelte'
  import { app } from '../../lib/state.svelte'
  import { todo } from '../../lib/todo/todo.svelte'
  import { currentDay } from '../../lib/today.svelte'
  import BoardGrid from '../boards/BoardGrid.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import LogReading from '../trackers/LogReading.svelte'
  import Popover from '../ui/Popover.svelte'
  import NeedsAttention from './NeedsAttention.svelte'
  import GetMore from '../onboarding/GetMore.svelte'
  import RecoveryOffer from '../onboarding/RecoveryOffer.svelte'
  import { handedOver } from '../../lib/shell/handed-over'

  // Loaded when the view appears rather than when the store is imported, so
  // a vault whose owner never opens this app never pays for the queries.
  // `start` is idempotent: coming back reads again only what has gone stale
  // since, and never blanks.
  void overview.start()

  let logging = $state(false)
  /** The catalogue dialog is open: bound to the grid, which draws it. */
  let adding = $state(false)

  // A tray action can ask for the reading field before this view exists to
  // give it.
  $effect(() => {
    const wants = overview.wantsLog
    if (wants) {
      overview.wantsLog = false
      // With a meal to log as well, it asks which, where the button is.
      if (wants === 'ask' && app.canShow('health')) {
        const at = logButton()
        menu.showAt(at?.left ?? window.innerWidth / 2, (at?.bottom ?? 0) + 4, logItems())
        return
      }
      // Not from the bar's button, so not placed under it.
      logAt = null
      logging = true
    }
  })

  const logButton = () => document.querySelector('[data-action="log"]')?.getBoundingClientRect()

  /** The habit field, hung under the Log button. */
  function openHabit(): void {
    const at = logButton()
    logAt = at ? { top: at.bottom + 8, right: window.innerWidth - at.right } : null
    logging = true
  }

  /** What Log offers where there is Health to keep a meal in. */
  function logItems(): MenuItem[] {
    return [
      {
        label: 'Log a meal',
        icon: 'meal',
        run: () => {
          logging = false
          logMeal()
        },
      },
      { label: 'Log a habit…', icon: 'check', run: openHabit },
    ]
  }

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
    if (handedOver('todo', 'scope:goals')) return
    if (!(await app.goTo('todo'))) return
    await todo.setScope({ kind: 'goals' })
  }

  /** The page itself, where there is no card under the pointer. */
  function pageMenu(): MenuItem[] {
    return tidyMenu([
      { label: 'Add a card…', icon: 'plus', run: () => (adding = true) },
      {
        label: overview.editing ? 'Done arranging' : 'Arrange this page',
        icon: 'grip',
        run: () => (overview.editing = !overview.editing),
      },
      ...(app.canShow('health')
        ? logItems()
        : [{ label: 'Log a habit…', icon: 'check' as const, run: openHabit }]),
      SEP,
      { label: 'Refresh', icon: 'refresh', run: () => void refresh() },
      {
        label: 'Areas…',
        icon: 'compass',
        hint: 'in Settings',
        run: () => panels.openSettings('profile'),
      },
      { label: 'Goals…', icon: 'target', hint: 'in Tasks', run: () => void openGoals() },
      SEP,
      {
        label: 'Restore default cards',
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
      { label: 'Goals…', icon: 'target', hint: 'in Tasks', run: () => void openGoals() },
      SEP,
      {
        label: 'Restore default cards',
        icon: 'refresh',
        danger: true,
        run: () => overview.restoreDefaults(),
      },
    ])
  }

  /** The day the page is about, or the week where a card asks which. */
  const detail = $derived(weekly && !overview.thisWeek ? weekLabel : dayHeading(startOfDay(today)))

  /** The bar over the grid. The week's arrows are there where a card cares
   *  which week it is. */
  const listSpec = $derived<ListBarSpec>({
    title: 'Home',
    detail,
    step: weekly
      ? {
          prev: { label: 'Previous week', run: () => overview.goWeek(-1) },
          next: { label: 'Next week', run: () => overview.goWeek(1) },
          today: { label: 'Today', run: () => overview.goWeek(0), disabled: overview.thisWeek },
        }
      : undefined,
    main: {
      id: 'log',
      label: app.canShow('health') ? 'Log' : 'Log a habit',
      word: 'Log',
      icon: 'check',
      shortcut: 'app:new',
      ...(app.canShow('health')
        ? { menu: logItems }
        : { run: () => (logging ? (logging = false) : openHabit()) }),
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

{#snippet aside()}
  <NeedsAttention />
  <GetMore />
  <RecoveryOffer />
{/snippet}

<div class="overview column-page">
  <!-- A phone has this in its top bar: `inTopBar`, above. -->
  {#if !phone.on}
    <ListBar spec={listSpec} />
  {/if}

  <!-- The reading field. Beside a pointer it hangs from the bar's button; a
       phone has no button for it to hang from, so the top bar's menu raises
       it. A phone's back button closes it (`Popover`); the grid closes the
       catalogue and a card waiting for somewhere to go itself. -->
  <Popover
    open={logging}
    onclose={() => (logging = false)}
    within={phone.on ? undefined : '[data-action="log"]'}
    class="logpop"
    role="dialog"
    aria-label="Log a habit"
    style={phone.on ? undefined : logAt ? `top: ${logAt.top}px; right: ${logAt.right}px;` : ''}
  >
    <LogReading date={today} onclose={() => (logging = false)} />
  </Popover>

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="scroll body"
    use:pullToRefresh={{ refresh }}
    oncontextmenu={(e) => menu.show(e, pageMenu())}
  >
    <BoardGrid board={overview} bind:adding menu={pageMenu} {aside}>
      {#snippet empty()}
        <EmptyState lead="Your day on one page. Add the cards you want to see.">
          {#snippet note()}
            Start with two or three: your brief, today’s events, tasks, mail or habits.
          {/snippet}
          {#snippet action()}
            <button class="btn btn-primary" onclick={() => (adding = true)}>Add a card</button>
            <button class="btn" onclick={() => overview.restoreDefaults()}>
              Use the default cards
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
        Some cards group by <em>area</em>, a part of your life such as Work or Family.
        <button class="link" onclick={() => panels.openSettings('profile')}> Set up areas </button>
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
    /* The cards' outer edge stands on the title's left edge (`ListBar`). */
    padding: var(--sp-2) calc(var(--page-pad) - var(--scrollbar-w)) var(--fab-clear) var(--page-pad);
    scrollbar-gutter: stable;
  }

  .overview :global(.logpop) {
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
  /* The field fills the popover, or its right side is left empty. */
  .overview :global(.logpop .log) {
    min-width: 0;
    max-width: none;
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
    font-weight: 500;
  }
  .link:hover {
    text-decoration: underline;
  }

  /* ── A phone ────────────────────────────────────────────────────────
     The header is in the top bar: see `inTopBar`. */
  /* The reading field, under the top bar and as wide as the screen. */
  :global([data-phone]) .overview :global(.logpop) {
    position: fixed;
    top: calc(var(--safe-top) + var(--topbar-h) + var(--sp-2));
    right: var(--sp-3);
    left: var(--sp-3);
    width: auto;
  }
  /* The field and its tick, and the trackers beneath it, a finger's size. */
  :global([data-phone]) .overview :global(.logpop .line) {
    height: 46px;
  }
  :global([data-phone]) .overview :global(.logpop .line input) {
    align-self: stretch;
  }
  :global([data-phone]) .overview :global(.logpop .chip) {
    min-height: 40px;
    padding-right: var(--sp-3);
  }

  :global([data-phone]) .body {
    padding: var(--sp-2) var(--sp-3) var(--fab-clear);
  }
</style>
