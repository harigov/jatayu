<script lang="ts">
  // The page of sessions in Tasks: what is under way, today's, the saved ones,
  // the ready-made ones, and a field to write a new one. What a row opens goes
  // in the column beside it. With Tasks put away it is the list in the pane,
  // and what a row opens takes its place.

  import { onMount } from 'svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { lookOf, progressWords, rowWords, sameFrom } from '../../lib/sessions/sessions'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import { app } from '../../lib/state.svelte'
  import { todayIso } from '../../lib/time'
  import type { Sitting, Startable } from '../../lib/types'
  import { toTopBar, type ListBarSpec } from '../../lib/ui/list-bar'
  import type { MenuItem } from '../../lib/ui/menu'
  import type { SwipeAction } from '../../lib/ui/swipe'
  import { menu } from '../../lib/ui/menu.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import Loading from '../ui/Loading.svelte'
  import SwipeRow from '../ui/SwipeRow.svelte'
  import { addToTasks, editInHealth } from './actions'
  import SessionHead from './SessionHead.svelte'

  let {
    onclose,
  }: {
    /** Given in the pane, which has a line of its own at the top. */
    onclose?: () => void
  } = $props()

  const overview = $derived(sessions.overview)

  onMount(() => void sessions.refresh())

  const spec = $derived<ListBarSpec>({
    title: 'Sessions',
    main: {
      id: 'new-session',
      label: 'New session',
      icon: 'plus',
      // The column's own Done is the filled button then.
      quiet: sessions.expanded && sessions.docked && sessions.place !== 'saved',
      run: () => void sessions.startNew(),
    },
  })

  // In the pane, the top bar is still the app's beside it.
  // svelte-ignore state_referenced_locally
  if (!onclose) inTopBar(() => toTopBar(spec))

  let text = $state('')
  let drawing = $state(false)

  async function walk() {
    if (!text.trim() || drawing) return
    drawing = true
    if (await sessions.walkMeThrough(text.trim())) text = ''
    drawing = false
  }

  // ── which row is the one in the column ───────────────────────────────

  const shownSitting = $derived(
    sessions.expanded && sessions.place === 'now' ? sessions.front?.id : undefined,
  )

  function chosen(row: Startable): boolean {
    if (!sessions.expanded) return false
    if (row.sitting && row.sitting === shownSitting) return true
    if (sessions.editing) {
      return row.from.type === 'saved' && row.from.id === sessions.editing.id
    }
    return !!sessions.ready && sameFrom(sessions.ready.from, row.from)
  }

  function press(row: Startable) {
    if (row.sitting) sessions.bring(row.sitting)
    else void sessions.look(row.from)
  }

  function more(e: MouseEvent, row: Startable) {
    e.preventDefault()
    const { from, name, sitting } = row
    const items: MenuItem[] = [
      ...(sitting || row.done
        ? []
        : [{ label: 'Start', icon: 'play' as const, run: () => void sessions.start(from) }]),
      sitting
        ? { label: 'Go on', icon: 'play', run: () => sessions.bring(sitting) }
        : { label: 'Open', icon: 'list', run: () => press(row) },
    ]
    // The row of one under way brings that, so this is the way to what is saved.
    if (sitting && from.type === 'saved') {
      items.push({ label: 'Edit', icon: 'pencil', run: () => void sessions.openSaved(from.id) })
    }
    if ((from.type === 'saved' || from.type === 'workout') && app.canShow('todo')) {
      items.push({ label: 'Add to tasks', icon: 'plus', run: () => void addToTasks(name, from) })
    }
    if (from.type === 'workout') {
      items.push({ label: 'Edit in Health', icon: 'pencil', run: () => void editInHealth() })
    }
    if (from.type === 'saved') {
      items.push({
        label: 'Delete',
        icon: 'trash',
        danger: true,
        run: () => void sessions.remove(from.id),
      })
    }
    menu.show(e, items)
  }

  // A row's swipes are rows of its menu.
  function toRight({ from, sitting, done }: Startable): SwipeAction[] {
    if (!sitting && done) return []
    return [
      {
        label: sitting ? 'Go on' : 'Start',
        icon: 'play',
        color: 'var(--success)',
        run: () => (sitting ? sessions.bring(sitting) : sessions.start(from)),
      },
    ]
  }

  function toLeft({ from }: Startable): SwipeAction[] {
    if (from.type !== 'saved') return []
    return [
      {
        label: 'Delete',
        icon: 'trash',
        color: 'var(--danger)',
        goes: true,
        run: () => sessions.remove(from.id),
      },
    ]
  }
</script>

{#snippet what(row: { name: string; look: Startable['look'] }, words: string)}
  {@const look = lookOf(row.look)}
  <span class="tile" style:color={look.color}><Icon name={look.icon} size={17} /></span>
  <span class="words"><b>{row.name}</b><small>{words}</small></span>
{/snippet}

{#snippet group(title: string, rows: Startable[], today: boolean)}
  {#if rows.length > 0}
    <section>
      <h2>{title}</h2>
      <ul class="hung-rows">
        {#each rows as row, at (`${at} ${row.name}`)}
          <li class="list-row row" class:sel={chosen(row)} oncontextmenu={(e) => more(e, row)}>
            <SwipeRow toRight={() => toRight(row)} toLeft={() => toLeft(row)}>
              <div class="line">
                <button
                  class="look"
                  aria-current={chosen(row) ? 'true' : undefined}
                  onclick={() => press(row)}
                >
                  {@render what(row, rowWords(row, todayIso()))}
                </button>
                {#if row.sitting}
                  {@const id = row.sitting}
                  <button class="btn btn-outline btn-sm" onclick={() => sessions.bring(id)}
                    >Go on</button
                  >
                {:else if today && row.done}
                  <span class="done"><Icon name="tick" size={14} />Done</span>
                {:else if today}
                  <button
                    class="btn btn-outline btn-sm"
                    onclick={() => void sessions.start(row.from)}
                  >
                    <Icon name="play" size={12} filled />Start
                  </button>
                {:else}
                  <IconButton
                    icon="play"
                    label="Start {row.name}"
                    filled
                    onclick={() => void sessions.start(row.from)}
                  />
                {/if}
                <IconButton
                  icon="more"
                  label="More for {row.name}"
                  size="small"
                  menu
                  data-menu-trigger
                  onclick={(e: MouseEvent) => more(e, row)}
                />
              </div>
            </SwipeRow>
          </li>
        {/each}
      </ul>
    </section>
  {/if}
{/snippet}

{#snippet underWay(sitting: Sitting)}
  <li class="list-row row" class:sel={sitting.id === shownSitting}>
    <button
      class="look"
      aria-current={sitting.id === shownSitting ? 'true' : undefined}
      onclick={() => sessions.bring(sitting.id)}
    >
      {@render what(sitting, progressWords(sitting))}
    </button>
    <button class="btn btn-outline btn-sm" onclick={() => sessions.bring(sitting.id)}>Go on</button>
  </li>
{/snippet}

<div class="pane column-page">
  {#if onclose}
    <SessionHead title="Sessions" {onclose}>
      <IconButton icon="plus" label="New session" onclick={() => void sessions.startNew()} />
    </SessionHead>
  {:else}
    <ListBar {spec} />
  {/if}

  <div class="scroll list">
    <div class="page-column shelves" class:tight={phone.on}>
      <div class="ways">
        <form
          class="ask"
          aria-busy={drawing}
          onsubmit={(e) => {
            e.preventDefault()
            void walk()
          }}
        >
          <Icon name="sparkle" size={16} />
          <input
            bind:value={text}
            disabled={drawing}
            placeholder="Walk me through descaling the coffee machine…"
            aria-label="Walk me through"
          />
        </form>
        <button class="btn btn-sm" onclick={() => void sessions.clockOn({ type: 'adhoc' })}>
          <Icon name="clock" size={14} />Start a clock
        </button>
      </div>
      {#if drawing}<Loading label="Writing the steps…" />{/if}

      {#if !overview && sessions.loading}
        <Loading centred />
      {/if}

      {#if sessions.open.length > 0}
        <section>
          <h2>Under way</h2>
          <ul class="hung-rows">
            {#each sessions.open as sitting (sitting.id)}
              {@render underWay(sitting)}
            {/each}
          </ul>
        </section>
      {/if}

      {#if overview}
        {@render group('Today', overview.today, true)}
        {@render group('Saved', overview.saved, false)}
        {@render group('Ready-made', overview.ready, false)}
      {/if}
    </div>
  </div>
</div>

<style>
  .pane {
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
    flex-direction: column;
  }
  .list {
    flex: 1;
    min-width: 0;
  }
  .page-column.shelves {
    gap: var(--sp-6);
  }
  .page-column.shelves.tight {
    gap: var(--sp-4);
  }
  h2 {
    margin: 0 0 var(--sp-2);
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--fg-muted);
  }
  .ways {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .ask {
    flex: 1 1 16rem;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-height: var(--ctl-lg);
    padding: 0 var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-hover);
    color: var(--wing-ink);
  }
  .ask:focus-within {
    box-shadow: 0 0 0 3px color-mix(in oklab, var(--accent) 18%, transparent);
  }
  .ask input {
    flex: 1;
    min-width: 0;
    border: none;
    background: none;
    color: var(--fg);
    font-size: var(--text-base);
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  /* Only a phone's swipe needs a box round what is in a row. */
  .line {
    display: contents;
  }
  .look {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) var(--sp-3);
    text-align: left;
  }
  .tile {
    flex: none;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: var(--radius);
    background: var(--bg-hover);
  }
  .words {
    flex: 1;
    min-width: 0;
  }
  b,
  small {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  b {
    font-weight: 500;
  }
  small {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .done {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  :global([data-phone]) .row {
    min-height: 52px;
  }
  :global([data-phone]) .row > :global(.swipe) {
    flex: 1;
    min-width: 0;
  }
  :global([data-phone]) .line {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  :global([data-phone]) .ask,
  :global([data-phone]) .ways .btn,
  :global([data-phone]) .row .btn {
    min-height: 44px;
  }
</style>
