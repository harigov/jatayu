<script lang="ts">
  // The bar over every app's list, beside a pointer: see `lib/ui/list-bar.ts`.
  // A phone has the same spec as its top bar (`toTopBar`), which the page
  // says itself, so nothing is drawn here on one.
  //
  // First line: the title and its line, the step, then Filter, Sort, the
  // layout, the rest, the ⋯ and last the main action -- always in that order.
  // Second line: the views as chips, and the filters in force -- or, where the
  // pane is wide enough to hold both and nothing is filtered, the views on the
  // first line after the title, so a page starts one row sooner. In a narrow
  // pane the title and the buttons keep the first line, and a step there is no
  // room for goes under them.

  import type { Snippet } from 'svelte'
  import { barActions, type ListBarSpec, type ListBarView } from '../../lib/ui/list-bar'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { offer } from '../../lib/ui/offers'
  import { phone } from '../../lib/phone/phone.svelte'
  import { app } from '../../lib/state.svelte'
  import {
    asMenuItem,
    isFilled,
    shortcutOf,
    startsNew,
    type TopBarAction,
  } from '../../lib/ui/topbar'
  import Icon from './Icon.svelte'

  let {
    spec,
    under,
  }: {
    spec: ListBarSpec
    /** The line under the title, where it is more than words: a folder's path,
     *  a timer that can be stopped. In place of `detail`, which a phone keeps. */
    under?: Snippet
  } = $props()

  const actions = $derived(barActions(spec))
  /** Drawn as buttons: the fixed ones, and the main one. The app's extra
   *  actions too, up to two; more than that are the ⋯'s. */
  const fixed = new Set(['filter', 'sort'])
  const buttons = $derived.by(() => {
    let extra = 0
    const kept = actions.filter((a) => {
      if (a.tucked) return false
      if (a.primary || fixed.has(a.id) || a.id === spec.layout?.id) return true
      return ++extra <= 2
    })
    // `barActions` leads with the main one so a phone keeps it when space
    // runs out; here it is drawn last, after the ⋯, where the eye ends up and
    // where it stays put whatever comes and goes before it.
    const lead = kept.filter((a) => !a.primary && (fixed.has(a.id) || a.id === spec.layout?.id))
    return [...lead, ...kept.filter((a) => !a.primary && !lead.includes(a))]
  })
  const main = $derived(actions.filter((a) => a.primary))
  /** A button beside the main one that says its word: few of them, where the
   *  icon alone would not be understood ("To schedule 12"). A short one
   *  ("Done") has the room in a narrower pane. */
  const spelled = (a: TopBarAction) =>
    a.word && !tight && width > (a.word.length <= 5 ? 460 : 880) ? a.word : null
  /** How wide the pane is, and what a button and the padding take of it. */
  let width = $state(0)
  const BUTTON = 38
  /** The word on the main button, when it is not a + : "Log", "Reply". */
  const worded = (a: TopBarAction) => (a.word && !tight && width > 460 ? a.word : null)
  const PADDING = 32
  const STEP = 150
  /** The name of the list comes before a row of icons: where it could not be
   *  read, the others go in the ⋯ and only the main one is drawn. */
  const tight = $derived.by(() => {
    if (!width || !spec.title || buttons.length === 0) return false
    const all = buttons.length + main.length + (spec.more ? 1 : 0)
    return width - PADDING - all * BUTTON < Math.min(110, spec.title.length * 10)
  })
  const shown = $derived(tight ? [] : buttons)
  const rest = $derived(actions.filter((a) => !a.primary && !shown.includes(a)))
  /** What the buttons take of the title's line. */
  const taken = $derived(
    (shown.length + main.length + (rest.length > 0 || spec.more ? 1 : 0)) * BUTTON +
      main.reduce((sum, a) => sum + (worded(a)?.length ?? 0) * 8, 0) +
      shown.reduce((sum, a) => sum + (spelled(a) ? spelled(a)!.length * 8 + 24 : 0), 0),
  )
  const stepUnder = $derived(
    !!width &&
      !!spec.step &&
      width < 720 &&
      width - PADDING - taken - STEP < (spec.title?.length ?? 0) * 10,
  )
  const given = $derived(spec.views && spec.views.length > 1 ? spec.views : null)
  /** So many views that they have a line of their own under the title. */
  const ownLine = $derived((given?.length ?? 0) > 6)
  /** About what a view in words takes of that line. */
  const chip = (v: ListBarView) =>
    26 + v.label.length * 6.8 + (v.dot ? 14 : 0) + (v.count ? 8 + String(v.count).length * 7 : 0)
  /** The views drawn: all of them, or on a line of their own as many as fit,
   *  then More with the rest -- called by the open one when it is in there. */
  const views = $derived.by<ListBarView[] | null>(() => {
    if (!given || spec.compact || !ownLine || !width) return given
    const room = width - PADDING - 6
    let taken = given.reduce((sum, v) => sum + chip(v), 0)
    if (taken <= room) return given
    let shown = given.length
    const rest = () => given.slice(shown)
    const open = () => rest().find((v) => v.on)
    const moreWidth = () => chip(open() ?? { id: 'more', label: 'More', on: false, run() {} })
    while (shown > 1 && taken + moreWidth() > room) {
      shown--
      taken -= chip(given[shown]!)
    }
    const kept = rest()
    const on = open()
    return [
      ...given.slice(0, shown),
      {
        id: 'more',
        label: on?.label ?? 'More',
        dot: on?.dot,
        count: on?.count,
        on: !!on,
        run: () => {},
        menu: () =>
          kept.map((v) => ({
            label: v.label,
            icon: v.icon,
            checked: v.on,
            hint: v.count ? String(v.count) : undefined,
            run: () => void v.run(),
          })),
      },
    ]
  })
  /** More views than fit in one row with their numbers: those not open say
   *  only that there is something new, and the tooltip says how much. */
  const slim = $derived(!!spec.compact && !!views && views.length > 6)
  const active = $derived(spec.active ?? [])

  // For the keys that press them: see `lib/ui/offers.ts`.
  $effect(() => offer(() => actions))

  function moreMenu(): MenuItem[] {
    return tidyMenu([
      ...rest.map((a) => asMenuItem(a, app.section)),
      rest.length > 0 && SEP,
      ...(spec.more?.() ?? []),
    ])
  }

  function press(e: MouseEvent, action: TopBarAction) {
    if (action.menu) {
      if (menu.at) return menu.close()
      return menu.show(e, tidyMenu(action.menu()))
    }
    void action.run?.(e)
  }
  /** A view is looked at; one with a menu (Mail's More) opens it. */
  function pick(e: MouseEvent, view: ListBarView) {
    if (!view.menu) return void view.run()
    if (menu.at) return menu.close()
    menu.show(e, tidyMenu(view.menu()))
  }
  function openMore(e: MouseEvent) {
    if (menu.at) return menu.close()
    menu.show(e, moreMenu())
  }
</script>

{#snippet chips()}
  {#if views || active.length > 0}
    <div class="chips">
      {#if views}
        <div
          class="filters"
          class:slim
          class:words={!spec.compact}
          role="tablist"
          aria-label={spec.viewsLabel ?? 'Views'}
        >
          {#each views as v (v.id)}
            <button
              class="filter"
              class:on={v.on}
              class:icon-only={spec.compact && v.icon && !v.on}
              role="tab"
              aria-selected={v.on}
              aria-label={v.title ?? (v.count !== undefined ? `${v.label}, ${v.count}` : v.label)}
              title={v.title}
              aria-haspopup={v.menu ? 'menu' : undefined}
              data-view={v.id}
              onclick={(e) => pick(e, v)}
            >
              {#if v.busy}<span class="spinner small" aria-hidden="true"></span>{/if}
              {#if v.dot}<span class="dot" style="--dot: {v.dot}"></span>{/if}
              {#if v.icon && spec.compact}<Icon name={v.icon} size={14} />{/if}
              {#if !(spec.compact && v.icon && !v.on)}<span>{v.label}</span>{/if}
              {#if v.count === undefined && v.fresh && !v.on}
                <span class="mark" aria-hidden="true"></span>
              {:else if v.count !== undefined && v.count !== 0}
                {#if slim && !v.on}
                  {#if v.fresh}<span class="mark" aria-hidden="true"></span>{/if}
                {:else}
                  <span class="n" class:fresh={v.fresh}>{v.count}</span>
                {/if}
              {/if}
            </button>
          {/each}
        </div>
      {/if}
      {#if active.length > 0}
        <div class="active" aria-label="Filters in force">
          {#each active as a (a.id)}
            <button
              class="on-chip"
              title="Stop filtering by {a.label}"
              onclick={() => void a.clear()}
            >
              {a.label}
              <Icon name="close" size={12} />
            </button>
          {/each}
          {#if active.length > 1 && spec.clear}
            <button class="clear" onclick={() => void spec.clear?.()}>Clear</button>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
{/snippet}

{#if !phone.on}
  <div class="bar-room" bind:clientWidth={width}>
    <div
      class="listbar"
      class:step-under={stepUnder}
      style:--acts="{taken}px"
      class:own-line={active.length > 0 || ownLine}
      role="toolbar"
      aria-label="{spec.title ?? 'List'} controls"
    >
      {#if spec.title || spec.detail || under}
        <div class="titles">
          {#if spec.title}<h2 class="pane-title">{spec.title}</h2>{/if}
          {#if under}<div class="pane-sub under">{@render under()}</div>
          {:else if spec.detail}<div class="pane-sub">{spec.detail}</div>{/if}
        </div>
      {/if}
      {#if spec.step}
        <div class="step" role="group" aria-label="Earlier and later">
          <button
            class="slot back"
            aria-label={spec.step.prev.label}
            data-shortcut="{app.section}:prev"
            disabled={spec.step.prev.disabled}
            onclick={() => void spec.step!.prev.run()}
          >
            <Icon name="chevron" size={16} />
          </button>
          {#if spec.step.today}
            <button
              class="today"
              data-shortcut="{app.section}:today"
              disabled={spec.step.today.disabled}
              onclick={() => void spec.step!.today!.run()}>{spec.step.today.label}</button
            >
          {:else if spec.step.label}
            <span class="step-label">{spec.step.label}</span>
          {/if}
          <button
            class="slot"
            aria-label={spec.step.next.label}
            data-shortcut="{app.section}:next-stretch"
            disabled={spec.step.next.disabled}
            onclick={() => void spec.step!.next.run()}
          >
            <Icon name="chevron" size={16} />
          </button>
          {#if spec.step.today && spec.step.label && spec.step.label !== spec.step.today.label}
            <span class="step-label">{spec.step.label}</span>
          {/if}
        </div>
      {/if}
      <span class="gap"></span>
      <div class="acts">
        {#each shown as a (a.id)}
          <button
            class="slot"
            class:spelled={spelled(a)}
            class:on={a.on}
            class:busy={a.busy}
            class:danger={a.danger}
            data-action={a.id}
            data-shortcut={shortcutOf(a, app.section)}
            disabled={a.disabled}
            aria-label={a.label}
            aria-pressed={a.on}
            aria-haspopup={a.menu ? 'menu' : undefined}
            onclick={(e) => press(e, a)}
          >
            {#if spelled(a)}
              {spelled(a)}
              {#if a.count}<span class="tally">{a.count}</span>{/if}
            {:else}
              <Icon name={a.icon ?? 'more'} size={18} />
              {#if a.count}<span class="badge">{a.count}</span>{/if}
            {/if}
          </button>
        {/each}
        {#if rest.length > 0 || spec.more}
          <button
            class="slot"
            class:on={rest.some((a) => a.on)}
            data-action="more"
            aria-label="More"
            aria-haspopup="menu"
            onclick={openMore}
          >
            <Icon name="more" size={18} />
          </button>
        {/if}
        {#each main as a (a.id)}
          <button
            class="main"
            class:filled={isFilled(a)}
            class:busy={a.busy}
            class:worded={worded(a)}
            data-action={a.id}
            data-shortcut={startsNew(a)
              ? `${shortcutOf(a, app.section)} app:new`
              : shortcutOf(a, app.section)}
            disabled={a.disabled}
            aria-label={a.label}
            aria-haspopup={a.menu ? 'menu' : undefined}
            onclick={(e) => press(e, a)}
          >
            <Icon name={a.icon ?? 'plus'} size={17} />
            {#if worded(a)}<span>{worded(a)}</span>{/if}
          </button>
        {/each}
      </div>
      {@render chips()}
    </div>
    {#if spec.problem}<p class="problem" role="alert">{spec.problem}</p>{/if}
  </div>
{/if}

<style>
  /* What the bar measures itself against, to know whether the views fit
     beside the title. */
  .bar-room {
    flex: none;
    container: listbar / inline-size;
  }
  .listbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--page-end, var(--page-pad)) var(--sp-2) var(--page-pad);
  }
  /* The title gives way last: buttons keep their size, the title ellipses
     down to a few letters but never vanishes in a narrow column. */
  .titles {
    /* A title alone and a title with its line under it take the same height,
       so the buttons of every pane's bar are centred on one line across the
       window. */
    display: flex;
    flex-direction: column;
    justify-content: center;
    min-height: calc(var(--header-h) - var(--sp-2) * 2);
    flex: 0 1 auto;
    min-width: 4.5em;
    max-width: calc(100% - 12rem);
    margin-right: var(--sp-1);
  }
  .titles .pane-title {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .spinner.small {
    width: 10px;
    height: 10px;
    border-width: 1.5px;
  }
  .gap {
    flex: 1;
  }
  .acts,
  .step {
    display: flex;
    flex: none;
    align-items: center;
    gap: 2px;
  }
  .step-label {
    padding: 0 var(--sp-2);
    font-size: var(--text-sm);
    font-weight: 500;
    white-space: nowrap;
    color: var(--fg-muted);
  }
  .today {
    height: var(--ctl-sm);
    padding: 0 var(--sp-3);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--fg);
  }
  .today:hover:not(:disabled) {
    background: var(--bg-active);
  }
  .today:disabled {
    background: none;
    color: var(--fg-subtle);
  }
  /* The same buttons as the action pane's: one size, one shape. */
  .slot,
  .main {
    position: relative;
    flex: none;
    display: grid;
    place-items: center;
    width: var(--ctl);
    height: var(--ctl);
    border-radius: 50%;
    color: var(--fg-muted);
    transition: background var(--fast) var(--ease);
  }
  .slot:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .slot:disabled {
    opacity: 0.3;
  }
  .slot.on {
    background: var(--bg-active);
    color: var(--fg);
  }
  .slot.spelled {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    width: auto;
    margin-right: var(--sp-1);
    padding: 0 var(--sp-3);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .slot.spelled:is(:hover, .on):not(:disabled) {
    background: var(--bg-active);
  }
  .tally {
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  /* What stands in it is as tall as the words would be. */
  .under {
    display: flex;
    align-items: center;
    min-width: 0;
    height: 18px;
  }
  .slot.danger:hover:not(:disabled) {
    color: var(--danger);
  }
  .slot.back :global(svg) {
    transform: rotate(180deg);
  }
  .busy :global(svg) {
    animation: ky-spin 0.9s linear infinite;
  }
  .badge {
    position: absolute;
    top: 1px;
    right: 0;
    min-width: 15px;
    height: 15px;
    padding: 0 3px;
    border-radius: 8px;
    background: var(--accent);
    color: var(--fg-on-accent);
    font-size: var(--text-2xs);
    font-weight: 600;
    line-height: 15px;
    text-align: center;
  }
  /* What the list is for. Starting something new is the one filled button on
     the pane; anything else that leads a list -- mark all read, log a habit
     -- is a neutral one, so there is never a second thing to look at first. */
  .main {
    margin-inline: var(--sp-1);
    background: var(--bg-active);
    color: var(--fg);
  }
  .main:hover:not(:disabled) {
    background: color-mix(in oklab, var(--fg) 12%, transparent);
  }
  .main.filled {
    background: var(--accent);
    color: var(--fg-on-accent);
  }
  .main.filled:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  .main:last-child {
    margin-right: 0;
  }
  .main:disabled {
    opacity: 0.45;
  }
  .main.worded {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    width: auto;
    padding: 0 14px 0 10px;
    border-radius: var(--radius-pill);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .chips {
    flex: 1 0 100%;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
  }
  .chips .filters {
    justify-content: flex-start;
  }
  @container listbar (max-width: 460px) {
    .titles {
      max-width: calc(100% - var(--acts) - var(--sp-2));
      margin-right: 0;
    }
    .gap {
      display: none;
    }
    .acts {
      margin-left: auto;
    }
  }
  .step-under .titles {
    flex: 1 1 calc(100% - var(--acts) - var(--sp-2));
    max-width: none;
    margin-right: 0;
  }
  .step-under .gap {
    display: none;
  }
  .step-under .step {
    order: 1;
    margin-left: calc(var(--sp-2) * -1);
  }
  .step-under .chips {
    flex: 0 1 auto;
    order: 2;
  }
  /* Words side by side in a narrow list stay on one line. */
  @container listbar (max-width: 300px) {
    .words .filter {
      padding: 0 6px;
    }
  }
  @container listbar (min-width: 720px) {
    .listbar:not(.own-line) {
      flex-wrap: nowrap;
    }
    .listbar:not(.own-line) .chips {
      flex: none;
      order: -1;
      margin-left: var(--sp-2);
    }
    .listbar:not(.own-line) :is(.titles, .step) {
      order: -2;
    }
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--dot);
  }
  .filter.icon-only {
    position: relative;
    padding: 0 var(--sp-2);
  }
  /* Many tabs over a narrow list stay on one line: the marks close up, and
     the open one's name gives way before the strip does. */
  .filters.slim {
    flex-wrap: nowrap;
    max-width: 100%;
  }
  .slim .filter {
    min-width: 0;
  }
  .slim .filter.icon-only {
    /* A width, not a basis: the strip is as wide as its marks ask to be. */
    flex: 0 1 auto;
    width: 30px;
    justify-content: center;
    padding: 0;
  }
  .slim .filter.on > span:not(.n) {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* In the narrowest list the open one says its name, not its number too. */
  @container listbar (max-width: 260px) {
    .slim .filter.on .n {
      display: none;
    }
  }
  .chips .filter {
    position: relative;
  }
  /* Something new in it, where there is no room to say how much. */
  .mark {
    position: absolute;
    top: 5px;
    right: 3px;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--fg-subtle);
  }
  .filter .n.fresh {
    color: var(--fg);
    font-weight: 500;
  }
  .filter.on .n.fresh {
    color: inherit;
  }
  .active {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
  }
  .on-chip {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    height: var(--ctl-sm);
    padding: 0 var(--sp-2) 0 var(--sp-3);
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .on-chip:hover {
    background: color-mix(in oklab, var(--fg) 12%, transparent);
  }
  .clear {
    height: var(--ctl-sm);
    padding: 0 var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .clear:hover {
    color: var(--fg);
  }
  .problem {
    margin: 0;
    padding: 0 var(--page-end, var(--page-pad)) var(--sp-2) var(--page-pad);
    font-size: var(--text-sm);
    color: var(--danger);
  }
</style>
