<script lang="ts">
  // One memory in the Memory view: its words (edited in place), what sort of
  // thing it is, where it came from, and what it rests on.
  //
  // The wording and the promises are the old pane's: a noticed memory "may be
  // wrong -- say so, and it stops assuming it", a struck-out one is kept so a
  // later dream cannot learn it again, and a pin means it will not be
  // forgotten to make room.

  import { assistant } from '../../lib/assistant/assistant.svelte'
  import { focusOnMount } from '../../lib/ui/focus'
  import { relativeTime } from '../../lib/format'
  import {
    hasReasons,
    MEMORY_KIND_LABELS,
    trackRecord,
    type TopicRow,
  } from '../../lib/assistant/memory-topics'
  import { app } from '../../lib/state.svelte'
  import type { Memory } from '../../lib/types'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import IconButton from '../ui/IconButton.svelte'

  let {
    memory,
    rows,
    onforget,
  }: {
    memory: Memory
    /** Every topic, as the rows of the tree, for "Move to". */
    rows: TopicRow[]
    onforget: (memory: Memory) => void
  } = $props()

  let editing = $state(false)
  let draft = $state('')
  let open = $state(false)

  const kind = $derived(memory.kind ?? 'fact')
  const noticed = $derived(memory.origin === 'inferred')
  const struck = $derived(memory.origin === 'rejected')
  const record = $derived(trackRecord(memory))

  /** "from your journal (Daily, 3 Dec)". Never the page's words. */
  const source = $derived.by(() => {
    const from = memory.fromJournal
    if (!from) return null
    const name = app.journals.find((j) => j.id === from.journalId)?.name ?? 'a journal'
    const day = new Date(from.day + 'T00:00:00').toLocaleDateString(undefined, {
      day: 'numeric',
      month: 'short',
    })
    return `from your journal (${name}, ${day})`
  })

  function begin() {
    draft = memory.text
    editing = true
  }

  function commit() {
    if (!editing) return
    editing = false
    void assistant.rewrite(memory, draft)
  }

  function items(): MenuItem[] {
    const places: MenuItem[] = [
      ...(memory.topicId
        ? [{ label: 'Not yet filed', run: () => void assistant.file(memory.id, null) }]
        : []),
      ...rows
        .filter((row) => row.topic.id !== memory.topicId)
        .map((row) => ({
          label: row.path,
          run: () => void assistant.file(memory.id, row.topic.id),
        })),
    ]
    return tidyMenu([
      { label: 'Edit', icon: 'pencil', run: begin },
      { label: 'Move to', icon: 'folder', disabled: places.length === 0, items: places },
      {
        label: memory.pinned ? 'Unpin' : 'Pin to keep',
        icon: 'pin',
        run: () => void assistant.togglePinned(memory),
      },
      SEP,
      { label: 'Forget', icon: 'trash', danger: true, run: () => onforget(memory) },
    ])
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="memory"
  class:noticed
  class:struck
  oncontextmenu={struck ? undefined : (e) => menu.show(e, items())}
>
  <div class="line">
    {#if editing}
      <input
        class="field text"
        aria-label="Memory"
        bind:value={draft}
        use:focusOnMount
        onblur={commit}
        onkeydown={(e) => {
          if (e.key === 'Enter') commit()
          if (e.key === 'Escape') editing = false
        }}
      />
    {:else if struck}
      <span class="memtext text">{memory.text}</span>
    {:else}
      <button class="memtext text" title="Edit" onclick={begin}>{memory.text}</button>
    {/if}

    {#if !editing && !struck}
      <IconButton
        icon="more"
        label="More, for this memory"
        size="small"
        menu
        onclick={(e: MouseEvent) => menu.show(e, items())}
      />
    {/if}
  </div>

  <div class="meta">
    <span class="kind">{MEMORY_KIND_LABELS[kind]}</span>
    {#if memory.pinned && !struck}<span class="dim">Pinned: Jatayu keeps this</span>{/if}
    {#if source}<span class="dim">{source}</span>{/if}
    {#if noticed && memory.lastSupported}
      <span class="dim">last seen {relativeTime(memory.lastSupported)}</span>
    {/if}
    {#if hasReasons(memory)}
      <button class="link" aria-expanded={open} onclick={() => (open = !open)}>
        {open ? 'Hide why' : 'Why?'}
      </button>
    {/if}
  </div>

  {#if open}
    <div class="why">
      {#if memory.evidence?.length}
        <ul>
          {#each memory.evidence as line, i (i)}<li>{line}</li>{/each}
        </ul>
      {/if}
      {#if memory.prediction}
        <p>Expects: {memory.prediction}</p>
      {/if}
      {#if record}<p class="dim">{record}</p>{/if}
    </div>
  {/if}

  {#if !editing && (struck || noticed)}
    <div class="actions">
      {#if struck}
        <button class="btn btn-sm btn-outline" onclick={() => void assistant.restore(memory.id)}
          >Restore</button
        >
        <button class="btn btn-sm btn-ghost-danger" onclick={() => onforget(memory)}>Delete</button>
      {:else}
        <button
          class="btn btn-sm btn-outline"
          onclick={() => void assistant.answerNoticed(memory.id, 'confirmed')}
        >
          That’s right
        </button>
        <button
          class="btn btn-sm btn-outline"
          onclick={() => void assistant.answerNoticed(memory.id, 'rejected')}
        >
          That’s wrong
        </button>
      {/if}
    </div>
  {/if}
</div>

<style>
  /* A row of the card `MemoryView` puts these in. */
  .memory {
    display: grid;
    gap: var(--sp-2);
    padding: var(--sp-3) var(--set-inset, var(--sp-4));
  }

  .line {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
  }

  .text {
    flex: 1;
    min-width: 0;
  }

  .memtext {
    color: var(--fg);
    font-size: var(--text-base);
    text-align: left;
  }

  button.memtext:hover {
    text-decoration: underline dotted;
  }

  .noticed .memtext {
    color: var(--fg-muted);
  }

  .struck .memtext {
    color: var(--fg-subtle);
    text-decoration: line-through;
    text-decoration-color: var(--fg-faint);
  }

  .meta,
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1) var(--sp-3);
  }

  .kind {
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 500;
  }

  .dim {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }

  .link {
    color: var(--accent);
    font-size: var(--text-sm);
  }

  .link:hover {
    text-decoration: underline;
  }

  .why {
    display: grid;
    gap: var(--sp-1);
    padding-left: var(--sp-3);
    border-left: 2px solid var(--border);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: 1.5;
  }

  .why ul {
    margin: 0;
    padding-left: var(--sp-4);
  }

  :global([data-phone]) .meta .link {
    display: inline-flex;
    align-items: center;
    min-height: 44px;
    font-size: var(--text-base);
  }
  :global([data-phone]) .actions .btn {
    min-height: 44px;
  }
  :global([data-phone]) .memtext {
    min-height: 44px;
    padding: var(--sp-2) 0;
  }
  :global([data-phone]) .line :global(.icon-button) {
    width: 44px;
    height: 44px;
  }
</style>
