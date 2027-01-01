<script lang="ts">
  // The bar over the Files list, and over Photos and Albums too: where this is
  // (the folder's path, with every step a way back), how it is sorted and laid
  // out, whether hidden files show, and the ways to add. When files are
  // selected the action pane takes the title row's place beside a pointer, so
  // that nothing under it moves, and gives what can be done to them -- a different set
  // in the trash and under Missing, where what the files need is getting back,
  // not tagging -- and, over pictures, what only a picture can be: left out of
  // the timeline, stacked, an album's cover.
  //
  // There is no search here: the bar at the top of the window searches Files
  // (`apps.ts`), and a second field over the list would be two boxes for one
  // thing.
  //
  // It also draws the two small questions the pane asks over itself, because
  // a menu, a key and a button all reach them: a name (a new folder, an
  // album, some tags) and a folder to move into. The pane's own menus raise
  // them through `filesUi` and this is where they appear.

  import { untrack } from 'svelte'
  import { api } from '../../lib/api'
  import { giveWord, sharesFiles } from '../../lib/files/handoff'
  import { isReadable } from '../../lib/files/documents'
  import { formatSize } from '../../lib/files/files'
  import { files, type FilesView } from '../../lib/files/files.svelte'
  import {
    acceptDrag,
    clearAll,
    crumbsOf,
    dropInto,
    filesUi,
    newAlbumAsk,
    parseWords,
  } from '../../lib/files/files-ui.svelte'
  import { focusOnMount } from '../../lib/ui/focus'
  import { plural } from '../../lib/format'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { toTopBar, type ListBarSpec } from '../../lib/ui/list-bar'
  import { closesOnBack, details, phone, stepsOnBack } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { stackSize } from '../../lib/files/photos'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import type { FileSort, FolderInfo } from '../../lib/types'
  import ActionPane from '../ui/ActionPane.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import Sheet from '../ui/Sheet.svelte'

  const view = $derived(files.view)
  const browsing = $derived(view === 'browse')

  const TITLES: Record<FilesView, string> = {
    browse: 'Files',
    recent: 'Recent',
    photos: 'Photos',
    albums: 'Albums',
    favourites: 'Favorites',
    encrypted: 'Encrypted',
    unused: 'Not attached',
    missing: 'Missing',
    trash: 'Recently deleted',
  }

  // ── Where this is ──────────────────────────────────────────────────

  const trail = $derived(crumbsOf(files.dir))
  /** The last few steps; a deep path keeps its end and a way to the rest. */
  const shownTrail = $derived(trail.slice(-3))
  const hiddenAbove = $derived(trail.length > shownTrail.length ? trail[trail.length - 4] : null)
  /** An album is open: it heads itself, with its name to rename in place, so
   *  this bar says nothing over it. */
  const inAlbum = $derived(view === 'albums' && files.album !== null)
  const title = $derived(
    browsing ? (trail.length > 0 ? trail[trail.length - 1]!.name : TITLES.browse) : TITLES[view],
  )

  const sub = $derived.by(() => {
    // A search can match only words inside documents, listed below: "0 files"
    // over those results would be wrong.
    const insideOnly = files.search.trim() !== '' && files.documentHits.length > 0
    if (browsing) {
      const folders = files.listing?.folders.length ?? 0
      const n = files.visibleFiles.length
      // A folder of folders only: "0 files" says nothing the cards don’t.
      return [
        folders > 0 ? plural(folders, 'folder') : '',
        n > 0 || (folders === 0 && !insideOnly) ? plural(n, 'file') : '',
      ]
        .filter(Boolean)
        .join(' · ')
    }
    const total = files.page?.total
    const count = total === undefined || (total === 0 && insideOnly) ? '' : plural(total, 'file')
    const days = files.settings?.trashDays ?? 0
    switch (view) {
      case 'photos':
        return total === undefined ? '' : plural(total, 'photo')
      case 'albums':
        return files.albums.length > 0 ? plural(files.albums.length, 'album') : ''
      case 'trash':
        return [count, days > 0 ? `deleted after ${plural(days, 'day')}` : '']
          .filter(Boolean)
          .join(' · ')
      default:
        return count
    }
  })

  /** The crumb a drag is over. */
  let over = $state<string | null>(null)

  // ── Sort, layout, adding ───────────────────────────────────────────

  const SORTS: { id: FileSort; label: string }[] = [
    { id: 'when', label: 'Date' },
    { id: 'added', label: 'Added' },
    { id: 'name', label: 'Name' },
    { id: 'size', label: 'Size' },
  ]

  const order = $derived.by(() => {
    const down = files.descending
    switch (files.sort) {
      case 'name':
        return down ? 'Z to A' : 'A to Z'
      case 'size':
        return down ? 'Largest first' : 'Smallest first'
      default:
        return down ? 'Newest first' : 'Oldest first'
    }
  })

  /** Recent, Photos and Albums keep their own order, and only the lists are
   *  laid out as a choice of grid or rows. */
  const ordered = $derived(view !== 'recent' && view !== 'photos' && view !== 'albums')
  const laidOut = $derived(view !== 'photos' && view !== 'albums')
  const canAdd = $derived(view !== 'trash' && view !== 'missing' && view !== 'albums')

  /** Where the way back goes on a phone: the folder above this one. */
  const parentName = $derived(trail.length > 1 ? trail[trail.length - 2]!.name : TITLES.browse)

  /** The sort, and the way round, as rows of a menu: the Sort button's. */
  const sortItems = (): MenuItem[] => [
    ...SORTS.map((s): MenuItem => ({
      label: s.label,
      checked: files.sort === s.id,
      run: () => files.setSort(s.id, files.descending),
    })),
    SEP,
    {
      label: 'Reverse order',
      icon: 'refresh',
      checked: files.descending,
      run: () => files.setSort(files.sort, !files.descending),
    },
  ]

  function newFolder() {
    filesUi.askName({
      title: 'New folder',
      label: 'Name',
      confirm: 'Create',
      run: (name) => files.createFolder(name.trim()),
    })
  }

  // ── What is selected ───────────────────────────────────────────────

  const ids = $derived(files.selection)
  const chosen = $derived(files.selectedFiles)
  const bytes = $derived(chosen.reduce((sum, f) => sum + f.size, 0))
  const allFavourite = $derived(chosen.length > 0 && chosen.every((f) => f.favourite))
  const allSealed = $derived(chosen.length > 0 && chosen.every((f) => f.storage.kind === 'sealed'))
  const one = $derived(ids.length === 1 ? chosen[0] : undefined)
  /** The one file is a document the reader can open, and is there to open. */
  const readable = $derived(one !== undefined && isReadable(one))

  function tag() {
    filesUi.askName({
      title: ids.length > 1 ? `Tag ${ids.length} files` : 'Tag this file',
      label: 'Tags, separated by commas',
      confirm: 'Add',
      run: (text) => files.update(ids, { addTags: parseWords(text) }),
    })
  }

  // The albums are wanted to build the Album menu, which is made at once.
  $effect(() => {
    if (ids.length > 0) void filesUi.ensureAlbums()
  })

  /** The album open, when this is the Albums view with one open. */
  const album = $derived(
    view === 'albums' && files.album !== null
      ? (files.albums.find((v) => v.album.id === files.album)?.album ?? null)
      : null,
  )
  const allHidden = $derived(chosen.length > 0 && chosen.every((f) => f.hidden))
  const stacked = $derived(chosen.some((f) => f.stack || stackSize(f, files.page?.stackCounts) > 0))

  /** Whether the selection has its own row. One file beside its details does
   *  not: the details' pane has everything, and two bars would say it twice. */
  const picked = $derived(
    ids.length > 0 && (phone.on || ids.length > 1 || files.focused !== ids[0]),
  )

  /** What the action pane offers for what is selected, the most wanted first.
   *  What only a picture can be comes after the rest, in Photos and Albums. */
  const paneSpec = $derived.by((): ActionPaneSpec => {
    if (view === 'trash') {
      return {
        selected: ids.length,
        actions: [
          {
            id: 'restore',
            label: 'Restore',
            icon: 'refresh',
            run: () => void files.restore(ids),
          },
          {
            id: 'delete-forever',
            label: 'Delete forever…',
            icon: 'trash',
            danger: true,
            run: () => files.deleteForever(ids),
          },
        ],
      }
    }
    if (view === 'missing') {
      return {
        selected: ids.length,
        actions: [
          ids.length === 1 && {
            id: 'restore-backup',
            label: 'Restore from backup',
            icon: 'archive',
            run: () => void files.restoreFromBackup(ids[0]!),
          },
          {
            id: 'forget',
            label: 'Forget…',
            icon: 'trash',
            danger: true,
            run: () => files.forgetMissing(ids),
          },
        ],
      }
    }
    const pictures = view === 'photos' || view === 'albums'
    return {
      selected: ids.length,
      main: one && {
        id: 'open',
        label: 'Open',
        icon: 'eye',
        run: () => files.open(one.id),
      },
      actions: [
        {
          id: 'favourite',
          label: allFavourite ? 'Remove from favorites' : 'Add to favorites',
          icon: 'star',
          on: allFavourite,
          run: () => void files.update(ids, { favourite: !allFavourite }),
        },
        // A phone shows a file's details as a page of their own.
        phone.on &&
          ids.length === 1 && {
            id: 'details',
            label: 'Details',
            icon: 'info',
            run: showDetails,
          },
        {
          id: 'delete',
          label: 'Delete',
          icon: 'trash',
          danger: true,
          run: () => void files.trash(ids),
        },
        {
          id: 'move',
          label: 'Move',
          icon: 'folder',
          run: () => filesUi.pickFolder([...ids]),
        },
        {
          id: 'album',
          label: 'Add to album',
          icon: 'image',
          menu: () =>
            tidyMenu([
              ...files.albums.map((a): MenuItem => ({
                label: a.album.name,
                run: () => files.addToAlbum(a.album.id, ids),
              })),
              files.albums.length > 0 && SEP,
              { label: 'New album…', run: () => filesUi.askName(newAlbumAsk(ids)) },
            ]),
        },
        { id: 'tag', label: 'Tag…', icon: 'tag', run: tag },
        {
          id: 'export',
          label: `${giveWord}…`,
          icon: sharesFiles ? 'share' : 'download',
          run: () => void files.exportFiles(ids),
        },
        pictures && {
          id: 'hide',
          label: allHidden ? 'Show in Photos' : 'Hide from Photos',
          icon: 'hidden',
          on: allHidden || undefined,
          run: () => void files.update(ids, { hidden: !allHidden }),
        },
        pictures &&
          ids.length > 1 && {
            id: 'stack',
            label: 'Stack pictures',
            icon: 'layers',
            run: () => void files.stack(ids[0]!, ids.slice(1)),
          },
        pictures &&
          stacked && {
            id: 'unstack',
            label: 'Unstack',
            icon: 'layers',
            run: () => void files.unstack(ids),
          },
        album && {
          id: 'cover',
          label: 'Set as the album’s cover',
          icon: 'pin',
          disabled: ids.length !== 1,
          run: () => void files.setAlbumCover(album, ids[0]!),
        },
        album && {
          id: 'remove-from-album',
          label: 'Remove from this album',
          icon: 'minus',
          run: () => void files.removeFromAlbum(album.id, ids),
        },
      ],
      more: moreItems,
    }
  })

  /** The rows only ever in the ⋯: the rest of what one file can be opened
   *  with, how it is kept, and its rating. */
  function moreItems(): MenuItem[] {
    return tidyMenu([
      {
        label: 'Rate',
        icon: 'star',
        items: [
          ...[1, 2, 3, 4, 5].map((n): MenuItem => ({
            label: n === 1 ? '1 star' : `${n} stars`,
            checked: (one?.rating ?? 0) === n,
            run: () => files.setRating(ids, n),
          })),
          SEP,
          { label: 'No rating', run: () => files.setRating(ids, 0) },
        ],
      },
      SEP,
      // A document is also read, in the reader with its contents beside it.
      // For a PDF or an EPUB "Open" goes there too, and this is the same.
      one && readable && { label: 'Read', icon: 'book', run: () => files.read(one.id) },
      one &&
        files.canPickNatively && {
          label: 'Open in another program',
          icon: 'share',
          run: () => files.openExternally(one.id),
        },
      one &&
        files.canPickNatively &&
        one.storage.kind === 'plain' && {
          label: 'Show in folder',
          icon: 'folder',
          run: () => files.reveal(one.id),
        },
      SEP,
      !files.sealsEverything && {
        label: allSealed ? 'Store as a plain file' : 'Encrypt',
        icon: 'lock',
        run: async () => {
          for (const f of chosen) await files.setEncrypted(f.id, !allSealed)
        },
      },
    ])
  }

  // ── The list bar ───────────────────────────────────────────────────
  //
  // One spec for the bar beside a pointer and for a phone's top bar. The
  // folder's name is the title, with the steps above it as a row of their own
  // over the bar (they are drop targets, which the bar has no slot for).

  const listSpec = $derived<ListBarSpec>({
    title,
    detail: sub || undefined,
    filter: () => [
      {
        label: 'Show hidden files',
        icon: files.showHidden ? 'eye' : 'hidden',
        checked: files.showHidden,
        run: () => files.setShowHidden(!files.showHidden),
      },
    ],
    active: files.showHidden
      ? [{ id: 'hidden', label: 'Hidden files', clear: () => files.setShowHidden(false) }]
      : [],
    sort: ordered ? { label: order, menu: sortItems } : undefined,
    layout: laidOut
      ? {
          id: 'layout',
          label: files.layout === 'grid' ? 'Show as a list' : 'Show as a grid',
          icon: files.layout === 'grid' ? 'list' : 'grid',
          run: () => files.setLayout(files.layout === 'grid' ? 'list' : 'grid'),
        }
      : undefined,
    main: canAdd
      ? {
          id: 'add',
          label: 'Add files',
          icon: 'plus',
          shortcut: 'app:new',
          run: () => files.create(),
        }
      : undefined,
    actions: [
      browsing && {
        id: 'new-folder',
        label: 'New folder',
        icon: 'folder',
        tucked: true,
        run: newFolder,
      },
    ],
    more: () =>
      tidyMenu([
        phone.on &&
          view !== 'photos' &&
          view !== 'albums' &&
          files.visibleFiles.length > 0 && {
            label: 'Select all',
            icon: 'check',
            run: () => files.selectAll(),
          },
        view === 'trash' &&
          (files.status?.usage.trashedFiles ?? 0) > 0 && {
            label: 'Delete all forever…',
            icon: 'trash',
            danger: true,
            run: () => files.emptyTrash(),
          },
      ]),
  })

  // On a phone the same spec is the top bar: the folder and what is in it,
  // with its way up. Once something is selected, the way back and the count.
  inTopBar(() => {
    // What can be done with them is the action pane's.
    if (ids.length > 0) {
      return {
        title: `${ids.length} selected`,
        detail: bytes > 0 ? formatSize(bytes) : undefined,
        back: { label: title, run: clearAll },
      }
    }
    // An open album heads itself, in `AlbumsView`.
    if (inAlbum) return null
    return {
      ...toTopBar(listSpec),
      back: browsing && trail.length > 0 ? { label: parentName, run: () => files.up() } : undefined,
      // A folder is a list, however deep.
      search: true,
    }
  })

  // A phone's back does what the top bar's way back does, a step at a time:
  // each folder gone into is left, and what is picked is let go of.
  stepsOnBack(
    () => (phone.on && browsing ? trail.length : 0),
    () => files.up(),
  )
  closesOnBack(() => phone.on && ids.length > 0, clearAll, { step: true })

  // ── Questions ──────────────────────────────────────────────────────

  let nameText = $state('')
  $effect(() => {
    const ask = filesUi.name
    if (ask) nameText = ask.initial ?? ''
  })

  function submitName() {
    const ask = filesUi.name
    const text = nameText.trim()
    if (!ask || !text) return
    filesUi.name = null
    void Promise.resolve(ask.run(text))
  }

  /** The folder being looked into, and what is in it. */
  let into = $state('')
  let inside = $state<FolderInfo[]>([])
  let reading = $state(false)
  let readError = $state<string | null>(null)

  $effect(() => {
    if (filesUi.moving === null) return
    // Opened on the folder the pane is showing.
    into = untrack(() => (files.view === 'browse' ? files.dir : ''))
  })

  $effect(() => {
    const dir = into
    if (filesUi.moving === null) return
    let gone = false
    reading = true
    readError = null
    void api
      .listFolder(dir)
      .then((listing) => {
        if (!gone) inside = listing.folders
      })
      .catch((e: unknown) => {
        if (!gone) {
          inside = []
          readError = e instanceof Error ? e.message : String(e)
        }
      })
      .finally(() => {
        if (!gone) reading = false
      })
    return () => {
      gone = true
    }
  })

  const intoTrail = $derived(crumbsOf(into))

  function moveHere() {
    const moving = filesUi.moving
    filesUi.moving = null
    if (moving && moving.length > 0) void files.moveFiles(moving, into)
  }

  /** The selection's details, as a page over the list. */
  function showDetails() {
    details.open('files')
  }
</script>

<!-- Inside a folder the line under the title is the path: every step a way
     back, and a place a file can be dropped. A phone has the way up in its top
     bar. -->
{#snippet path()}
  <nav class="crumbs" aria-label="Folder">
    <button
      class="crumb"
      class:drop={over === ''}
      onclick={() => files.openFolder('')}
      ondragover={(e) => {
        if (acceptDrag(e)) over = ''
      }}
      ondragleave={() => (over = null)}
      ondrop={(e) => {
        over = null
        dropInto(e, '')
      }}>{TITLES.browse}</button
    >
    {#if hiddenAbove}
      <span class="crumb-sep" aria-hidden="true"><Icon name="chevron" size={11} /></span>
      <button
        class="crumb"
        aria-label={hiddenAbove.name}
        onclick={() => files.openFolder(hiddenAbove.path)}>…</button
      >
    {/if}
    {#each shownTrail.slice(0, -1) as c (c.path)}
      <span class="crumb-sep" aria-hidden="true"><Icon name="chevron" size={11} /></span>
      <button
        class="crumb"
        class:drop={over === c.path}
        onclick={() => files.openFolder(c.path)}
        ondragover={(e) => {
          if (acceptDrag(e)) over = c.path
        }}
        ondragleave={() => (over = null)}
        ondrop={(e) => {
          over = null
          dropInto(e, c.path)
        }}>{c.name}</button
      >
    {/each}
    {#if sub}<span class="counted">· {sub}</span>{/if}
  </nav>
{/snippet}

{#if view !== 'photos' && !inAlbum}
  <!-- Photos have their bar in `PhotosBar`; an open album heads itself, in
       `AlbumsView`. -->
  <div class="bar" inert={(picked && !phone.on) || undefined}>
    <ListBar spec={listSpec} under={browsing && trail.length > 0 && !phone.on ? path : undefined} />
  </div>
{/if}

<!-- On a phone the details page has its own pane (`FileInspector`), and two
     would be stacked in one place. -->
{#if picked && !(phone.on && details.isOpen('files'))}
  {#if phone.on}
    <ActionPane spec={paneSpec} label="Actions for the selected files" />
  {:else}
    <!-- Over the title row, whichever view drew it. It says where this is
         again, live: a folder further up is where ticked files get dragged. -->
    <div class="chosen">
      {#if !inAlbum}
        <div class="titles">
          <h2 class="pane-title">{title}</h2>
          {#if browsing && trail.length > 0}<div class="pane-sub">{@render path()}</div>{/if}
        </div>
      {/if}
      <div class="chosen-pane">
        <ActionPane spec={paneSpec} label="Actions for the selected files" />
      </div>
      <IconButton icon="close" label="Clear the selection" onclick={clearAll} />
    </div>
  {/if}
{/if}

{#if filesUi.name}
  {@const ask = filesUi.name}
  <Sheet title={ask.title} onclose={() => (filesUi.name = null)} onsubmit={submitName}>
    <form
      id="files-name-form"
      onsubmit={(e) => {
        e.preventDefault()
        submitName()
      }}
    >
      <label class="field-label asked" for="files-name">{ask.label}</label>
      <input
        id="files-name"
        class="field"
        bind:value={nameText}
        placeholder={ask.placeholder ?? ''}
        autocomplete="off"
        spellcheck="false"
        use:focusOnMount
      />
    </form>
    {#snippet footer()}
      <span class="spacer"></span>
      <button type="button" class="btn" onclick={() => (filesUi.name = null)}>Cancel</button>
      <button
        type="submit"
        form="files-name-form"
        class="btn btn-primary"
        disabled={nameText.trim() === ''}
      >
        {ask.confirm}
      </button>
    {/snippet}
  </Sheet>
{/if}

{#if filesUi.moving}
  <Sheet
    title="Move {plural(filesUi.moving?.length ?? 0, 'file')} to"
    label="Move to a folder"
    onclose={() => (filesUi.moving = null)}
    onsubmit={moveHere}
  >
    <nav class="where" aria-label="Folder to move into">
      <button class="crumb" onclick={() => (into = '')} disabled={into === ''}>Files</button>
      {#each intoTrail as c (c.path)}
        <span class="crumb-sep" aria-hidden="true"><Icon name="chevron" size={12} /></span>
        <button class="crumb" disabled={c.path === into} onclick={() => (into = c.path)}>
          {c.name}
        </button>
      {/each}
    </nav>
    <ul class="folders scroll">
      {#each inside as f (f.path)}
        <li>
          <button class="side-row" onclick={() => (into = f.path)}>
            <span class="side-icon"><Icon name="folder" size={15} /></span>
            <span class="side-text">{f.name}</span>
            <span class="side-count"><Icon name="chevron" size={12} /></span>
          </button>
        </li>
      {/each}
      {#if readError}
        <li class="error">{readError}</li>
      {:else if !reading && inside.length === 0}
        <li class="none">No folders in here.</li>
      {/if}
    </ul>
    {#snippet footer()}
      <span class="spacer"></span>
      <button class="btn" onclick={() => (filesUi.moving = null)}>Cancel</button>
      <button class="btn btn-primary" use:focusOnMount onclick={moveHere}>Move here</button>
    {/snippet}
  </Sheet>
{/if}

<style>
  .bar {
    flex: none;
  }
  .chosen {
    position: absolute;
    z-index: 5;
    top: 0;
    right: 0;
    left: 0;
    display: flex;
    align-items: center;
    height: var(--header-h);
    padding-right: var(--sp-4);
    background: var(--stage);
  }
  .titles {
    flex: 0 1 auto;
    min-width: 4.5em;
    max-width: 45%;
    padding-left: var(--page-pad);
  }
  .titles .pane-title {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chosen-pane {
    flex: 1;
    min-width: 0;
  }

  /* The path: every step is a way back, the folder itself is the heading. */
  .crumbs {
    display: flex;
    align-items: center;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
  }
  .crumb {
    flex: 0 1 auto;
    min-width: 2.2em;
    max-width: 14em;
    overflow: hidden;
    text-overflow: ellipsis;
    padding: 0 2px;
    border-radius: var(--radius-sm);
  }
  /* Its words start where the title's do. */
  .crumb:first-child {
    margin-left: -2px;
  }
  .crumb:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .crumb.drop {
    background: var(--bg-selected);
    color: var(--fg);
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .crumb-sep {
    flex: none;
    align-self: center;
    display: flex;
    color: var(--fg-faint);
  }
  .counted {
    flex: none;
    margin-left: var(--sp-1);
  }

  /* The two questions. */
  .asked {
    margin-bottom: var(--sp-2);
  }
  .where {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
    margin-bottom: var(--sp-2);
  }
  .where .crumb {
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--fg-muted);
  }
  .where .crumb:disabled {
    color: var(--fg);
  }
  .folders {
    list-style: none;
    margin: 0;
    padding: 0;
    height: 14rem;
    border-block: 1px solid var(--border);
    overflow-y: auto;
  }
  .none,
  .error {
    margin: var(--sp-3);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .error {
    color: var(--danger);
  }

  /* ── A phone ──────────────────────────────────────────────────────────── */

  :global([data-phone]) .where .crumb {
    min-height: 36px;
    padding: 0 var(--sp-2);
  }
</style>
