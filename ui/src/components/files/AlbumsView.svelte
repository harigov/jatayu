<script lang="ts">
  // The Albums pane. With no album open it is a grid of them -- a cover, a
  // name and how many it holds -- and a card to start another. With one open
  // it is that album: one row with its name, how many it holds and the line
  // about it, what can be done with it, and its pictures in the same timeline
  // Photos draws.
  //
  // The Files toolbar above supplies the title, the search (which narrows the
  // grid of albums by name), and the action pane of what is selected. An open
  // album has an action pane of its own, while nothing in it is selected.
  // Deleting an album asks first, through the store, and takes the album
  // alone: the pictures stay where they are.

  import { api } from '../../lib/api'
  import { handle } from '../../lib/errors'
  import { files } from '../../lib/files/files.svelte'
  import { filesUi, newAlbumAsk } from '../../lib/files/files-ui.svelte'
  import { plural } from '../../lib/format'
  import { menu } from '../../lib/ui/menu.svelte'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { ZOOMS, remembered, type Zoom } from '../../lib/files/photos'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import ActionPane from '../ui/ActionPane.svelte'
  import type { Album, AlbumView } from '../../lib/types'
  import EmptyState from '../ui/EmptyState.svelte'
  import FileThumb from './FileThumb.svelte'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'
  import PhotosTimeline from './PhotosTimeline.svelte'

  /** A cover's edge in the grid of albums. */
  const COVER = 188

  const open = $derived(
    files.album !== null ? files.albums.find((v) => v.album.id === files.album) : undefined,
  )
  const album = $derived(open?.album)
  const shown = $derived(files.visibleAlbums)
  /** A different list of pictures -- another album, another search or order --
   *  starts at the top. */
  const resetKey = $derived(
    [files.album, files.search.trim(), files.sort, files.descending].join('\u0000'),
  )

  let zoom = $state(remembered.zoom)
  function setZoom(next: Zoom) {
    zoom = next
    remembered.zoom = next
  }

  function newAlbum() {
    filesUi.askName(newAlbumAsk([]))
  }

  function cardMenu(e: MouseEvent, view: AlbumView) {
    menu.show(e, [
      { label: 'Open', icon: 'eye', run: () => files.openAlbum(view.album.id) },
      {
        label: 'Delete album…',
        icon: 'trash',
        danger: true,
        run: () => files.deleteAlbum(view.album),
      },
    ])
  }

  // ---- renaming and describing ----------------------------------------------

  function rename(target: Album) {
    filesUi.askName({
      title: 'Rename album',
      label: 'Name',
      initial: target.name,
      confirm: 'Rename',
      run: (name) => files.renameAlbum(target, name),
    })
  }

  /** The line about the album is written where it stands, under the row. */
  let editing = $state(false)
  let draft = $state('')

  function edit() {
    if (!album) return
    draft = album.description
    editing = true
  }

  /** Save what was typed. `editing` is cleared first, so the blur that follows
   *  an Enter, or the removal of the field, finds nothing left to do. */
  async function commit() {
    const was = editing
    editing = false
    if (was && album) await describe(album, draft)
  }

  async function describe(target: Album, text: string) {
    const description = text.trim()
    if (description === target.description) return
    try {
      await api.saveAlbum({ ...$state.snapshot(target), description })
      await files.reload()
    } catch (e) {
      await handle(e)
    }
  }

  // ---- the open album's actions and a phone's top bar -----------------------
  //
  // An open album is its name, with the way back to the albums, and what can
  // be done with it, which is the action pane's. The pictures it holds are the
  // Files toolbar's while any is selected, and the grid of albums is its too.
  // A phone gives that selection the whole of its bars; beside a pointer the
  // album keeps its title row, as a folder does, and the selection's pane
  // lies over it where there is one.

  const alone = $derived(album !== undefined && files.selection.length === 0)

  /** The selection has a row of its own, over this one: see `picked` in
   *  `FilesToolbar`. */
  const covered = $derived(
    !phone.on &&
      files.selection.length > 0 &&
      (files.selection.length > 1 || files.focused !== files.selection[0]),
  )

  const paneSpec = $derived<ActionPaneSpec | null>(
    album && (alone || !phone.on)
      ? {
          back: phone.on ? undefined : { label: 'All albums', run: () => files.openAlbum(null) },
          title: album.name,
          detail: [open ? plural(open.count, 'item') : '', album.description]
            .filter(Boolean)
            .join(' · '),
          actions: [
            { id: 'rename', label: 'Rename', icon: 'pencil', run: () => rename(album) },
            {
              id: 'describe',
              label: album.description ? 'Edit the line about it' : 'Add a line about it',
              icon: 'quote',
              run: edit,
            },
            phone.on && {
              id: 'select',
              label: 'Select all',
              icon: 'check',
              run: () => files.selectAll(),
            },
            {
              id: 'delete-album',
              label: 'Delete album…',
              icon: 'trash',
              danger: true,
              run: () => files.deleteAlbum(album),
            },
          ],
          more: () => [
            {
              label: 'Size of the pictures',
              icon: 'grid',
              items: ZOOMS.map((z) => ({
                label: z.label,
                checked: zoom === z.id,
                run: () => setZoom(z.id),
              })),
            },
          ],
        }
      : null,
  )

  inTopBar(() =>
    album && alone
      ? {
          title: album.name,
          detail: open ? plural(open.count, 'item') : undefined,
          back: { label: 'All albums', run: () => files.openAlbum(null) },
          // A search made over the albums narrows an open one too.
          search: true,
        }
      : null,
  )

  // A phone's back leaves the open album, as its top bar's way back does.
  closesOnBack(
    () => phone.on && files.album !== null,
    () => files.openAlbum(null),
    { step: true },
  )

  /** Give a field the keyboard, its text selected, as it appears. */
  function focusAndSelect(node: HTMLInputElement | HTMLTextAreaElement) {
    const frame = requestAnimationFrame(() => {
      node.focus()
      node.select()
    })
    return { destroy: () => cancelAnimationFrame(frame) }
  }
</script>

{#snippet describing()}
  {#if editing}
    <textarea
      class="field about-field"
      rows="2"
      use:focusAndSelect
      bind:value={draft}
      aria-label="About this album"
      placeholder="What this album is"
      onblur={() => void commit()}
      onkeydown={(e) => {
        if (e.key === 'Enter' && !e.shiftKey) {
          e.preventDefault()
          void commit()
        } else if (e.key === 'Escape') {
          e.stopPropagation()
          editing = false
        }
      }}
    ></textarea>
  {:else if album && phone.on}
    <button class="about" class:none={!album.description} onclick={edit}>
      {album.description || 'Add a line about it'}
    </button>
  {/if}
{/snippet}

<div class="albums" style="--tint: {files.accent}">
  {#if files.album === null}
    <div class="grid-pane scroll" use:pullToRefresh={{ refresh: () => files.reload() }}>
      {#if files.albums.length === 0 && files.loaded}
        <EmptyState lead="No albums yet.">
          {#snippet note()}
            Albums group photos without moving them. Start one, then add from Photos.
          {/snippet}
          {#snippet action()}
            <button class="btn btn-primary" onclick={newAlbum}>
              <Icon name="plus" size={14} /> New album
            </button>
          {/snippet}
        </EmptyState>
      {:else}
        <div class="grid">
          <button class="card start" onclick={newAlbum}>
            <span class="cover blank"><Icon name="plus" size={26} weight={1.3} /></span>
            <span class="name">New album</span>
          </button>
          {#each shown as view (view.album.id)}
            <button
              class="card"
              title={view.album.description || undefined}
              onclick={() => files.openAlbum(view.album.id)}
              oncontextmenu={(e) => cardMenu(e, view)}
            >
              <span class="cover">
                {#if view.cover}
                  <FileThumb file={view.cover} size={phone.on ? undefined : COVER} fit="cover" />
                {:else}
                  <span class="blank"><Icon name="image" size={26} weight={1.3} /></span>
                {/if}
              </span>
              <span class="name">{view.album.name}</span>
              <span class="count">{plural(view.count, 'item')}</span>
            </button>
          {/each}
        </div>
        {#if shown.length === 0 && files.search.trim()}
          <p class="hint none">No album has “{files.search.trim()}” in its name.</p>
        {/if}
      {/if}
    </div>
  {:else}
    <!-- A phone has the name in its top bar: `inTopBar`, above. -->
    {#if paneSpec && !phone.on}
      <!-- Under the selection's row nothing is to be pressed or tabbed to. -->
      <div class="own" inert={covered || undefined}>
        <ActionPane spec={paneSpec} label="Actions for this album" />
      </div>
    {/if}
    {#if phone.on || editing}
      <div class="about-line">{@render describing()}</div>
    {/if}

    <PhotosTimeline
      items={files.visibleFiles}
      hasMore={files.hasMore}
      onend={() => void files.loadMore()}
      headings={files.sort === 'when'}
      {zoom}
      onzoom={setZoom}
      {resetKey}
    >
      {#snippet empty()}
        {#if files.page === null}
          <Loading label="Loading the album…" centred />
        {:else if files.search.trim()}
          <EmptyState lead="No pictures here match.">
            {#snippet action()}
              <button class="btn" onclick={() => files.setSearch('')}>Clear the search</button>
            {/snippet}
          </EmptyState>
        {:else}
          <EmptyState lead="This album is empty.">
            {#snippet note()}
              In Photos, select pictures and choose Add to album, or press A.
            {/snippet}
            {#snippet action()}
              <button class="btn" onclick={() => files.setView('photos')}>Go to Photos</button>
            {/snippet}
          </EmptyState>
        {/if}
      {/snippet}
    </PhotosTimeline>
    {#if paneSpec && phone.on}
      <ActionPane spec={paneSpec} label="Actions for this album" />
    {/if}
  {/if}
</div>

<style>
  /* No background of its own: it stands on the raised surface the shell lays
     under every app. A column, so the album's timeline gets a definite height. */
  .albums {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }

  /* ── the grid of albums ──────────────────────────────────────────────── */
  .grid-pane {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    padding: var(--sp-1) var(--sp-4) var(--fab-clear);
  }
  .grid {
    display: grid;
    /* Fixed-width cards, so a wide window shows more albums and never a
       stretched cover. */
    grid-template-columns: repeat(auto-fill, 188px);
    gap: var(--sp-5) var(--sp-4);
    justify-content: start;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 188px;
    text-align: left;
  }
  .cover {
    display: grid;
    place-items: center;
    width: 188px;
    height: 188px;
    margin-bottom: var(--sp-2);
    border-radius: var(--radius-lg);
    overflow: hidden;
    background: var(--bg-sunken);
    color: var(--fg-faint);
    transition: background var(--fast) var(--ease);
  }
  .blank {
    display: grid;
    place-items: center;
  }
  .card:hover .cover {
    background: var(--bg-active);
  }
  .card.start .cover {
    background: var(--bg-hover);
  }
  .card.start:hover .cover {
    background: var(--bg-active);
    color: var(--fg);
  }
  .name {
    font-size: var(--text-base);
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .card.start .name {
    color: var(--fg-muted);
    font-weight: 500;
  }
  .count {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .none {
    margin-top: var(--sp-6);
  }

  /* ── an open album ──────────────────────────────────────────────────── */
  .own {
    flex: none;
  }
  .about-line {
    flex: none;
    padding: var(--sp-1) var(--sp-4) var(--sp-2);
  }
  .about {
    max-width: 60ch;
    text-align: left;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    line-height: var(--leading-snug);
  }
  .about.none {
    color: var(--fg-faint);
  }
  .about:hover {
    color: var(--fg);
  }
  .about-field {
    width: 100%;
    max-width: 60ch;
    font-size: var(--text-sm);
  }

  /* ── A phone ──────────────────────────────────────────────────────────
     Two albums across, each cover as wide as its column and square. */
  :global([data-phone]) .grid-pane {
    padding: var(--sp-2) var(--sp-3) var(--fab-clear);
  }
  :global([data-phone]) .grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-4) var(--sp-3);
  }
  :global([data-phone]) .card {
    width: auto;
    min-width: 0;
  }
  :global([data-phone]) .cover {
    width: 100%;
    height: auto;
    aspect-ratio: 1 / 1;
  }
  :global([data-phone]) .about-line {
    padding: var(--sp-1) var(--sp-3) 0;
  }
  :global([data-phone]) .about {
    min-height: 36px;
  }
  :global([data-phone]) .about-field {
    max-width: none;
  }
</style>
