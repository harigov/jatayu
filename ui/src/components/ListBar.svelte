<script lang="ts">
  // The bar over every app's list, beside a pointer: see `lib/list-bar.ts`.
  // A phone has the same spec as its top bar (`toTopBar`), which the page
  // says itself; here only the chips are drawn there, and only when asked.
  //
  // First line: the title and its line, the step, then Filter, Sort, the
  // layout, the main action, the rest and the ⋯ -- always in that order.
  // Second line: the views as chips, and the filters in force.

  import { barActions, type ListBarSpec } from '../lib/list-bar'
  import { menu } from '../lib/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../lib/menu'
  import { phone } from '../lib/phone.svelte'
  import { asMenuItem, type TopBarAction } from '../lib/topbar'
  import Icon from './Icon.svelte'

  let {
    spec,
    chipsOnPhone = false,
  }: {
    spec: ListBarSpec
    /** Keep the views as a strip of chips on a phone too, under its top bar:
     *  for a row looked at on every visit (Mail's categories). */
    chipsOnPhone?: boolean
  } = $props()

  const actions = $derived(barActions(spec))
  /** Drawn as buttons: the fixed ones, and the main one. The app's extra
   *  actions too, up to two; more than that are the ⋯'s. */
  const fixed = new Set(['filter', 'sort'])
  const shown = $derived.by(() => {
    let extra = 0
    const kept = actions.filter((a) => {
      if (a.primary || fixed.has(a.id) || a.id === spec.layout?.id) return true
      return ++extra <= 2
    })
    // `barActions` leads with the main one so a phone keeps it when space
    // runs out; here it sits after Filter, Sort and the layout.
    const main = kept.filter((a) => a.primary)
    const lead = kept.filter((a) => !a.primary && (fixed.has(a.id) || a.id === spec.layout?.id))
    return [...lead, ...main, ...kept.filter((a) => !a.primary && !lead.includes(a))]
  })
  const rest = $derived(actions.filter((a) => !shown.includes(a)))
  const views = $derived(spec.views && spec.views.length > 1 ? spec.views : null)
  const active = $derived(spec.active ?? [])

  let strip = $state<HTMLElement | null>(null)
  // The open view scrolled into sight when it changes, in a strip wider
  // than its column (a phone's sideways chips).
  $effect(() => {
    const open = views?.find((v) => v.on)?.id
    if (!strip || !open) return
    strip
      .querySelector<HTMLElement>(`[data-view="${CSS.escape(open)}"]`)
      ?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  })

  function moreMenu(): MenuItem[] {
    return tidyMenu([...rest.map(asMenuItem), rest.length > 0 && SEP, ...(spec.more?.() ?? [])])
  }

  function press(e: MouseEvent, action: TopBarAction) {
    if (action.menu) {
      if (menu.at) return menu.close()
      return menu.show(e, tidyMenu(action.menu()))
    }
    void action.run?.(e)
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
          bind:this={strip}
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
              aria-label={v.count !== undefined ? `${v.label}, ${v.count}` : v.label}
              title={v.label}
              data-view={v.id}
              onclick={() => void v.run()}
            >
              {#if v.busy}<span class="spinner small" aria-hidden="true"></span>{/if}
              {#if v.dot}<span class="dot" style="--dot: {v.dot}"></span>{/if}
              {#if v.icon && spec.compact}<Icon name={v.icon} size={14} />{/if}
              {#if !(spec.compact && v.icon && !v.on)}<span>{v.label}</span>{/if}
              {#if v.count !== undefined && v.count !== 0}
                <span class="n" class:fresh={v.fresh}>{v.count}</span>
              {/if}
            </button>
          {/each}
        </div>
      {/if}
      {#if active.length > 0 && !phone.on}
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

{#if phone.on}
  {#if chipsOnPhone}
    <div class="listbar phone">{@render chips()}</div>
  {/if}
{:else}
  <div class="listbar" role="toolbar" aria-label="{spec.title ?? 'List'} controls">
    <div class="line">
      {#if spec.title || spec.detail}
        <div class="titles">
          {#if spec.title}<h2 class="pane-title">{spec.title}</h2>{/if}
          {#if spec.detail}<div class="pane-sub">{spec.detail}</div>{/if}
        </div>
      {/if}
      {#if spec.step}
        <div class="step" role="group" aria-label="Earlier and later">
          <button
            class="slot back"
            title={spec.step.prev.label}
            aria-label={spec.step.prev.label}
            disabled={spec.step.prev.disabled}
            onclick={() => void spec.step!.prev.run()}
          >
            <Icon name="chevron" size={16} />
          </button>
          {#if spec.step.today}
            <button
              class="today"
              disabled={spec.step.today.disabled}
              onclick={() => void spec.step!.today!.run()}>{spec.step.today.label}</button
            >
          {:else if spec.step.label}
            <span class="step-label">{spec.step.label}</span>
          {/if}
          <button
            class="slot"
            title={spec.step.next.label}
            aria-label={spec.step.next.label}
            disabled={spec.step.next.disabled}
            onclick={() => void spec.step!.next.run()}
          >
            <Icon name="chevron" size={16} />
          </button>
          {#if spec.step.today && spec.step.label}
            <span class="step-label">{spec.step.label}</span>
          {/if}
        </div>
      {/if}
      <span class="gap"></span>
      {#each shown as a (a.id)}
        {#if a.primary}
          <button
            class="main"
            class:busy={a.busy}
            data-action={a.id}
            disabled={a.disabled}
            title={a.label}
            aria-label={a.label}
            aria-haspopup={a.menu ? 'menu' : undefined}
            onclick={(e) => press(e, a)}
          >
            <Icon name={a.icon ?? 'plus'} size={18} />
          </button>
        {:else}
          <button
            class="slot"
            class:on={a.on}
            class:busy={a.busy}
            class:danger={a.danger}
            data-action={a.id}
            disabled={a.disabled}
            title={a.label}
            aria-label={a.label}
            aria-pressed={a.on}
            aria-haspopup={a.menu ? 'menu' : undefined}
            onclick={(e) => press(e, a)}
          >
            <Icon name={a.icon ?? 'more'} size={18} />
            {#if a.count}<span class="badge">{a.count}</span>{/if}
          </button>
        {/if}
      {/each}
      {#if rest.length > 0 || spec.more}
        <button
          class="slot"
          data-action="more"
          title="More"
          aria-label="More"
          aria-haspopup="menu"
          onclick={openMore}
        >
          <Icon name="more" size={18} />
        </button>
      {/if}
    </div>
    {@render chips()}
    {#if spec.problem}<p class="problem" role="alert">{spec.problem}</p>{/if}
  </div>
{/if}

<style>
  .listbar {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-3) var(--sp-4) var(--sp-2);
  }
  .listbar.phone {
    padding: var(--sp-1) var(--sp-3) var(--sp-2);
  }
  .line {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    min-height: 40px;
  }
  /* The title gives way last: buttons keep their size, the title ellipses
     down to a few letters but never vanishes in a narrow column. */
  .titles {
    flex: 0 1 auto;
    min-width: 4.5em;
    margin-right: var(--sp-2);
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
  .step {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .step-label {
    padding: 0 var(--sp-2);
    font-size: var(--text-sm);
    font-weight: 600;
    white-space: nowrap;
    color: var(--fg-muted);
  }
  .today {
    height: 30px;
    padding: 0 var(--sp-3);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-pill);
    font-size: var(--text-sm);
    font-weight: 550;
    color: var(--fg-muted);
  }
  .today:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .today:disabled {
    opacity: 0.45;
  }
  /* The same buttons as the action pane's: one size, one shape. */
  .slot {
    position: relative;
    flex: none;
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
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
    color: var(--accent);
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
    top: 3px;
    right: 2px;
    min-width: 15px;
    height: 15px;
    padding: 0 3px;
    border-radius: 8px;
    background: var(--accent);
    color: var(--fg-on-accent);
    font-size: 10px;
    font-weight: 700;
    line-height: 15px;
    text-align: center;
  }
  .main {
    flex: none;
    display: grid;
    place-items: center;
    width: 52px;
    height: 36px;
    margin-left: var(--sp-1);
    border-radius: var(--radius-pill);
    background: var(--accent);
    color: var(--fg-on-accent);
  }
  .main:disabled {
    opacity: 0.45;
  }
  .chips {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
  }
  .phone .chips {
    align-items: stretch;
  }
  .phone .filters {
    flex-wrap: nowrap;
    overflow-x: auto;
    justify-content: flex-start;
    scrollbar-width: none;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--dot);
  }
  .filter.icon-only {
    padding: 0 var(--sp-2);
  }
  .filter .n.fresh {
    color: var(--accent);
    font-weight: 650;
  }
  .filter.on .n.fresh {
    color: inherit;
  }
  .active {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--sp-1);
  }
  .on-chip {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    height: 26px;
    padding: 0 var(--sp-2) 0 var(--sp-3);
    border-radius: var(--radius-pill);
    background: color-mix(in oklab, var(--accent) 12%, transparent);
    color: color-mix(in oklab, var(--accent) 75%, var(--fg));
    font-size: var(--text-sm);
    font-weight: 550;
  }
  .on-chip:hover {
    background: color-mix(in oklab, var(--accent) 20%, transparent);
  }
  .clear {
    height: 26px;
    padding: 0 var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .clear:hover {
    color: var(--fg);
  }
  .problem {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--danger);
  }
</style>
