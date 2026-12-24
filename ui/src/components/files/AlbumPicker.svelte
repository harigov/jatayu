<script lang="ts">
  // "Add these to an album": a small dialog listing the albums, with a field
  // that filters them and, when what is typed is not an album yet, starts one.

  import { onMount } from 'svelte'
  import { focusOnMount } from '../../lib/ui/focus'
  import { files } from '../../lib/files/files.svelte'
  import { filesUi } from '../../lib/files/files-ui.svelte'
  import type { AlbumId, FileId } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import Sheet from '../ui/Sheet.svelte'

  let {
    ids,
    onclose,
  }: {
    /** What to add. */
    ids: FileId[]
    onclose: () => void
  } = $props()

  let name = $state('')
  let busy = $state(false)

  // The albums, fetched once if the store has none yet.
  onMount(() => void filesUi.ensureAlbums())

  const typed = $derived(name.trim())
  const shown = $derived(
    typed
      ? files.albums.filter((v) => v.album.name.toLowerCase().includes(typed.toLowerCase()))
      : files.albums,
  )
  /** What was typed is an album already: Enter adds to it rather than making
   *  a second with the same name. */
  const same = $derived(
    files.albums.find((v) => v.album.name.toLowerCase() === typed.toLowerCase()),
  )

  async function add(id: AlbumId) {
    if (busy || ids.length === 0) return
    busy = true
    await files.addToAlbum(id, ids)
    onclose()
  }

  async function create() {
    if (busy || !typed || ids.length === 0) return
    busy = true
    await files.createAlbum(typed, ids)
    onclose()
  }

  function submit() {
    if (same) void add(same.album.id)
    else void create()
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Enter') return
    // Taken here, so that the sheet's Ctrl Enter does not add a second time.
    e.preventDefault()
    submit()
  }
</script>

<Sheet title="Add to album" {onclose}>
  <input
    class="field"
    use:focusOnMount
    bind:value={name}
    placeholder="Find an album or start one"
    aria-label="Album name"
    autocomplete="off"
    spellcheck="false"
    {onkeydown}
  />
  <div class="list scroll">
    {#each shown as view (view.album.id)}
      <button class="side-row" disabled={busy} onclick={() => void add(view.album.id)}>
        <span class="side-icon"><Icon name="image" size={14} /></span>
        <span class="side-text">{view.album.name}</span>
        <span class="side-count">{view.count}</span>
      </button>
    {/each}
    {#if typed && !same}
      <button class="side-row" disabled={busy} onclick={() => void create()}>
        <span class="side-icon"><Icon name="plus" size={14} /></span>
        <span class="side-text">New album “{typed}”</span>
      </button>
    {:else if files.albums.length === 0}
      <p class="hint">No albums yet. Type a name to start one.</p>
    {/if}
  </div>
</Sheet>

<style>
  /* Roughly seven rows, then it scrolls. */
  .list {
    display: flex;
    flex-direction: column;
    max-height: calc(var(--side-row-h) * 7);
    margin-top: var(--sp-2);
  }
  .hint {
    padding: var(--sp-2) var(--sp-3);
  }

  :global([data-phone]) .field {
    height: 44px;
  }
  :global([data-phone]) .list {
    max-height: min(calc(var(--side-row-h) * 7), 40dvh);
  }
</style>
