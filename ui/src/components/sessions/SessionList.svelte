<script lang="ts">
  // What can be started: today's, the saved ones, and something new. With
  // little saved, the ready-made ones too.

  import { api } from '../../lib/api'
  import { health } from '../../lib/health/health.svelte'
  import { lookOf, progressWords, rowWords } from '../../lib/sessions/sessions'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import { app, handle } from '../../lib/state.svelte'
  import { todayIso } from '../../lib/time'
  import { todo } from '../../lib/todo/todo.svelte'
  import type { SavedSession, Sitting, Startable } from '../../lib/types'
  import { menu } from '../../lib/ui/menu.svelte'
  import { notify } from '../../lib/ui/notify.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Loading from '../ui/Loading.svelte'
  import SessionHead from './SessionHead.svelte'

  let { onclose }: { onclose: () => void } = $props()

  const overview = $derived(sessions.overview)
  /** The ready-made ones are for somebody with little of their own. */
  const ready = $derived(overview && overview.saved.length < 3 ? overview.ready : [])

  let text = $state('')
  let drawing = $state(false)
  let deleting = $state<SavedSession | null>(null)

  async function walk() {
    if (!text.trim() || drawing) return
    drawing = true
    if (await sessions.walkMeThrough(text.trim())) text = ''
    drawing = false
  }

  function open(sitting: Sitting) {
    sessions.bring(sitting.id)
    sessions.place = 'now'
  }

  async function savedFor(row: Startable): Promise<SavedSession | undefined> {
    const id = row.from.type === 'saved' ? row.from.id : null
    try {
      return (await api.savedSessions()).find((s) => s.id === id)
    } catch (e) {
      await handle(e)
    }
  }

  async function edit(row: Startable) {
    // A workout is Health's, and is changed on its training page.
    if (row.from.type === 'workout') {
      sessions.close()
      health.setView('training')
      await app.goTo('health')
      return
    }
    const saved = await savedFor(row)
    if (saved) await sessions.edit(saved)
  }

  /** A task that starts it, to be given a day where tasks are. */
  async function addToTasks({ name, from }: Startable) {
    if (from.type !== 'saved' && from.type !== 'workout') return
    try {
      const task = await api.newTask({ projectId: null, parentId: null, status: null })
      task.title = name
      task.starts = { type: from.type, id: from.id }
      await api.saveTask(task)
      notify.success(`Added “${name}” to your tasks.`)
      void todo.refresh()
    } catch (e) {
      await handle(e)
    }
  }

  function more(e: MouseEvent, row: Startable) {
    e.preventDefault()
    menu.show(e, [
      { label: 'Edit', icon: 'pencil', run: () => void edit(row) },
      { label: 'Add to tasks', icon: 'plus', run: () => void addToTasks(row) },
      ...(row.from.type === 'saved'
        ? [
            {
              label: 'Delete',
              icon: 'trash' as const,
              danger: true,
              run: () => void savedFor(row).then((s) => (deleting = s ?? null)),
            },
          ]
        : []),
    ])
  }
</script>

{#snippet what(row: { name: string; look: Startable['look'] }, words: string)}
  {@const look = lookOf(row.look)}
  <span class="tile" style:color={look.color}><Icon name={look.icon} size={17} /></span>
  <span class="words"><b>{row.name}</b><small>{words}</small></span>
{/snippet}

<SessionHead title="Sessions" {onclose}>
  <IconButton icon="plus" label="New session" onclick={() => void sessions.edit(null)} />
</SessionHead>

<div class="body scroll">
  {#if !overview && sessions.loading}
    <Loading centred />
  {/if}

  {#if sessions.open.length > 0}
    <h3 class="eyebrow">Under way</h3>
    {#each sessions.open as sitting (sitting.id)}
      <div class="row">
        <button class="look" onclick={() => open(sitting)}>
          {@render what(sitting, progressWords(sitting))}
        </button>
      </div>
    {/each}
  {/if}

  {#if overview && overview.today.length > 0}
    <h3 class="eyebrow">Today</h3>
    {#each overview.today as row, at (at)}
      <div class="row">
        <button class="look" onclick={() => void sessions.look(row.from)}>
          {@render what(row, rowWords(row, todayIso()))}
        </button>
        {#if row.sitting}
          {@const id = row.sitting}
          <button
            class="btn btn-outline btn-sm"
            onclick={() => {
              sessions.bring(id)
              sessions.place = 'now'
            }}>Open</button
          >
        {:else if row.done}
          <span class="done"><Icon name="tick" size={14} />Done</span>
        {:else}
          <button class="btn btn-outline btn-sm" onclick={() => void sessions.start(row.from)}>
            <Icon name="play" size={12} filled />Start
          </button>
        {/if}
      </div>
    {/each}
  {/if}

  {#if overview && overview.saved.length > 0}
    <h3 class="eyebrow">Saved</h3>
    {#each overview.saved as row, at (at)}
      <div class="row" role="presentation" oncontextmenu={(e) => more(e, row)}>
        <button class="look" onclick={() => void sessions.look(row.from)}>
          {@render what(row, rowWords(row, todayIso()))}
        </button>
        <IconButton
          icon="play"
          label="Start {row.name}"
          filled
          onclick={() => void sessions.start(row.from)}
        />
        <IconButton
          icon="more"
          label="More for {row.name}"
          size="small"
          menu
          data-menu-trigger
          onclick={(e: MouseEvent) => more(e, row)}
        />
      </div>
    {/each}
  {/if}

  {#if ready.length > 0}
    <h3 class="eyebrow">Ready-made</h3>
    {#each ready as row, at (at)}
      <div class="row">
        <button class="look" onclick={() => void sessions.look(row.from)}>
          {@render what(row, rowWords(row, todayIso()))}
        </button>
        <IconButton
          icon="play"
          label="Start {row.name}"
          filled
          onclick={() => void sessions.start(row.from)}
        />
      </div>
    {/each}
  {/if}

  <h3 class="eyebrow">Or something new</h3>
  <form
    class="ask"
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
  <button class="clock" onclick={() => void sessions.clockOn({ type: 'adhoc' })}>
    <Icon name="clock" size={16} />Just start a clock
  </button>
</div>

{#if deleting}
  <ConfirmDialog
    title="Delete “{deleting.name}”?"
    detail="It’s removed from your saved sessions."
    onconfirm={() => {
      const gone = deleting!
      deleting = null
      void sessions.remove(gone)
    }}
    oncancel={() => (deleting = null)}
  />
{/if}

<style>
  .body {
    flex: 1;
    min-height: 0;
    padding: 0 var(--sp-3) calc(var(--safe-bottom) + var(--sp-4));
  }
  h3 {
    margin: var(--sp-3) var(--sp-2) var(--sp-1);
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    padding-right: var(--sp-2);
    border-radius: var(--radius);
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .look {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2);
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
  .ask {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin: var(--sp-1) var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-hover);
    color: var(--wing-ink);
  }
  .ask input {
    flex: 1;
    min-width: 0;
    border: none;
    background: none;
    color: var(--fg);
    font-size: var(--text-sm);
  }
  .clock {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-height: var(--ctl);
    padding: 0 var(--sp-5);
    color: var(--fg-muted);
  }
  :global([data-phone]) .row {
    min-height: 52px;
  }
  :global([data-phone]) .clock,
  :global([data-phone]) .ask {
    min-height: 44px;
  }
</style>
