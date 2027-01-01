<script lang="ts">
  // Looking at a file without leaving the list: the picture, the film, the
  // recording, the PDF or the text, over the whole window, with the files
  // either side of it a key away. The mail attachment viewer's sibling -- the
  // same window, focus and keys -- for files in the catalog.
  //
  // What differs from a mail part is that a file's address answers range
  // requests, so a film plays from where it is and seeks without being held
  // whole in memory first, and a very large text file is read for its first
  // megabyte only. A PDF is still read whole, since pdf.js wants its bytes:
  // a long one a piece at a time (`fetchWhole`).
  //
  // Which files, and which is open, are the caller's: it hands the list and a
  // place in it, and hears of every step (`onindex`) so what it keeps -- the
  // store's `viewing`, a cursor -- follows. The open file is held by id here,
  // as the attachment viewer holds it by part: the list is read again now and
  // then, and can gain or lose files before this one.
  //
  // A recording or a film is not played by the viewer: every one in Files goes
  // through the window's one player (`player.svelte.ts`), so what is playing
  // goes on when the viewer is closed or another file is stepped to, and no
  // two copies of the same sound can start. The viewer shows an audio file's
  // play and pause, where it is and a slider to move it, since the player's
  // own bar is under the viewer; for a film it offers **Play**, which closes
  // the viewer and opens the player's panel, where the picture is. **Up Next**
  // queues a recording, a film or a document.
  //
  // The information panel is the inspector, the same one as in the rail.
  //
  // A phone's finger does what the dock and the header do: a picture is pinched,
  // swiped to the next and dragged down to close, and one tap puts the bars
  // away; anything else is swiped between files where nothing in it scrolls
  // sideways, and a recording or a failure is dragged down to close.
  //
  // A PDF is looked at here, and any document the reader can open -- a PDF, an
  // EPUB, Markdown, text, a web page -- can be read instead, with its contents
  // beside it and the assistant's rail; **Read** goes there. An EPUB cannot be
  // drawn here at all, so for one it is the only way on.

  import { untrack } from 'svelte'
  import { fetchWhole, fileUrl, fileVersion, thumbnailUrl } from '../../lib/api'
  import { isReadable } from '../../lib/files/documents'
  import { giveWord, sharesFiles } from '../../lib/files/handoff'
  import { formatSize, kindIcon, previewOf } from '../../lib/files/files'
  import { files as store } from '../../lib/files/files.svelte'
  import { focusOnMount, trapFocus } from '../../lib/ui/focus'
  import { menu } from '../../lib/ui/menu.svelte'
  import { tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { renderMarkdown } from '../../lib/editor/markdown'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import { dragToClose } from '../../lib/ui/drag-close'
  import { swipeBetween } from '../../lib/ui/swipe-between'
  import { pictureGestures } from '../../lib/ui/zoom'
  import { player } from '../../lib/player/player.svelte'
  import { formatDuration, playRequestForFile } from '../../lib/player/podcast'
  import type { ContentRef, FileEntry } from '../../lib/types'
  import { upnext } from '../../lib/feed/upnext.svelte'
  import FileInspector from './FileInspector.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Loading from '../ui/Loading.svelte'
  import PdfView from '../reader/PdfView.svelte'

  interface Props {
    files: FileEntry[]
    /** Which of them to open on. */
    index: number
    onclose: () => void
    /** Called with the place in `files` each time the viewer steps. */
    onindex?: (index: number) => void
  }
  let { files, index, onclose, onindex }: Props = $props()

  /** The most of a text file that is read. */
  const TEXT_BYTES = 1024 * 1024

  let openId = $state<string | null>(untrack(() => files[index]?.id ?? null))
  let lastAt = untrack(() => index)
  const position = $derived(openId === null ? -1 : files.findIndex((f) => f.id === openId))
  const current = $derived(position >= 0 ? files[position] : undefined)

  // The caller moved it: another file was opened from outside.
  $effect(() => {
    const i = index
    untrack(() => {
      const next = files[i]
      if (next && next.id !== openId) openId = next.id
    })
  })

  // The open file left the list -- trashed, moved, filtered out. Its
  // neighbour is shown rather than nothing, and the window closes only when
  // nothing is left.
  $effect(() => {
    if (position >= 0) {
      lastAt = position
      return
    }
    const keep = Math.min(lastAt, files.length - 1)
    if (keep >= 0) {
      openId = files[keep]!.id
      onindex?.(keep)
    } else onclose()
  })

  type Shown =
    | { state: 'loading' }
    | { state: 'failed'; reason: string; restorable?: boolean }
    | { state: 'image'; url: string; note?: string }
    | { state: 'media'; video: boolean }
    | { state: 'pdf'; data: Uint8Array }
    | { state: 'text'; text: string; truncated: boolean }
  let shown = $state.raw<Shown>({ state: 'loading' })
  /** The text of a text file on show, for the rendered Markdown view. */
  const shownText = $derived(shown.state === 'text' ? shown.text : '')

  /** What the load below depends on: the file and its version, and nothing
   *  else about it, so a rename or a tag does not reload what is open. */
  const opened = $derived(current ? `${current.id}:${fileVersion(current)}` : null)

  const COULD_NOT = 'Couldn’t show this file.'

  /** The start of a text file: asked for with a range, and not read past the
   *  cap even if the server sends the whole of it. */
  async function head(url: string, size: number): Promise<{ text: string; truncated: boolean }> {
    const response = await fetch(url, { headers: { Range: `bytes=0-${TEXT_BYTES - 1}` } })
    if (!response.ok) throw new Error(`${response.status} ${await response.text()}`)
    const reader = response.body?.getReader()
    let got: Uint8Array
    if (reader) {
      const chunks: Uint8Array[] = []
      let total = 0
      while (total < TEXT_BYTES) {
        const { done, value } = await reader.read()
        if (done) break
        chunks.push(value)
        total += value.length
      }
      void reader.cancel().catch(() => {})
      got = new Uint8Array(Math.min(total, TEXT_BYTES))
      let at = 0
      for (const chunk of chunks) {
        const room = got.length - at
        if (room <= 0) break
        got.set(chunk.subarray(0, room), at)
        at += Math.min(chunk.length, room)
      }
    } else {
      got = new Uint8Array(await response.arrayBuffer()).subarray(0, TEXT_BYTES)
    }
    // A file with NULs in its first screenful is not text, whatever its name.
    if (got.subarray(0, 8192).includes(0)) throw new Error('binary')
    return { text: new TextDecoder().decode(got), truncated: size > TEXT_BYTES }
  }

  // Load whichever file is open, and let go of the last one's bytes. Depends
  // on `opened` alone: everything else is read untracked, once.
  $effect(() => {
    if (!opened) return
    const f = untrack(() => (current ? { ...current } : undefined))
    if (!f) return
    let gone = false
    shown = { state: 'loading' }
    void (async () => {
      try {
        let next: Shown
        if (f.status.state === 'trashed') {
          next = {
            state: 'failed',
            reason: 'This file was deleted. Restore it to open it.',
            restorable: true,
          }
        } else if (f.status.state === 'missing') {
          next = { state: 'failed', reason: 'This file isn’t in your files folder anymore.' }
        } else {
          const url = fileUrl(f.id, fileVersion(f))
          switch (previewOf(f)) {
            case 'image':
              next = { state: 'image', url }
              break
            case 'video':
            case 'audio':
              next = { state: 'media', video: previewOf(f) === 'video' }
              break
            case 'pdf':
              next = { state: 'pdf', data: await fetchWhole(url) }
              break
            case 'text': {
              const { text, truncated } = await head(url, f.size)
              next = { state: 'text', text, truncated }
              break
            }
            default: {
              // HEIC and the camera RAW formats: the JPEG most cameras embed,
              // as far as the vault drew one.
              const thumb = f.kind === 'image' ? thumbnailUrl(f) : null
              next = thumb
                ? {
                    state: 'image',
                    url: thumb,
                    note: `Showing a preview. ${giveWord} the file to see it full size.`,
                  }
                : {
                    state: 'failed',
                    reason: `Can’t preview this kind of file. ${giveWord} it to open it.`,
                  }
            }
          }
        }
        if (!gone) shown = next
      } catch {
        if (!gone) shown = { state: 'failed', reason: COULD_NOT }
      }
    })()
    return () => {
      gone = true
    }
  })

  // The next picture is fetched while this one is looked at, so stepping
  // does not wait for it.
  $effect(() => {
    const at = position
    if (at < 0) return
    for (const near of [files[at + 1], files[at - 1]]) {
      if (near && near.status.state === 'present' && previewOf(near) === 'image') {
        new Image().src = fileUrl(near.id, fileVersion(near))
      }
    }
  })

  const name = $derived(current?.name || 'File')

  // A Markdown file is shown as it reads, with its source a button away. The
  // renderer escapes the text before it looks at it (see `markdown.ts`), so
  // nothing in the file can reach the page as markup. Which file is being
  // shown as source is held by id, so stepping to the next starts formatted.
  const isMarkdown = $derived(
    current !== undefined &&
      (/\.(md|markdown)$/i.test(current.name) || current.mime === 'text/markdown'),
  )
  let sourceOf = $state<string | null>(null)
  const asSource = $derived(current !== undefined && sourceOf === current.id)
  const facts = $derived.by(() => {
    if (!current) return ''
    const m = current.media
    return [
      formatSize(current.size),
      m.width && m.height ? `${m.width} × ${m.height}` : '',
      files.length > 1 ? `${position + 1} of ${files.length}` : '',
    ]
      .filter(Boolean)
      .join(' · ')
  })

  /** Whether the reader can open what is shown: a document that is there, not
   *  one in the trash or missing from the folder. */
  const readable = $derived(current !== undefined && isReadable(current))

  /** Open it in the reader. The viewer comes down first, so the reader is not
   *  opened behind it, and the caller hears of it as of any other close. */
  function read() {
    if (!current || !readable) return
    const id = current.id
    onclose()
    void store.read(id)
  }

  // ── Playing, and Up Next ───────────────────────────────────────────

  /** What the player would play for this file: absent for anything that is
   *  not a recording or a film, or that is not there to be played. */
  const request = $derived(current ? playRequestForFile(current) : null)
  const what = $derived<ContentRef | null>(current ? { type: 'file', id: current.id } : null)
  /** This file is what the player has loaded, playing or paused. */
  const loaded = $derived(what !== null && player.isCurrent(what))
  const playing = $derived(what !== null && player.isPlaying(what))
  /** What Up Next takes from Files: recordings, films and documents. */
  const queueable = $derived(
    current !== undefined && current.status.state === 'present' && (request !== null || readable),
  )
  const queued = $derived(what !== null && upnext.isQueued(what))
  /** Where a recording is, for the slider and the clock beside it. */
  const length = $derived(player.durationMs || request?.durationMs || 0)

  function toggleQueued() {
    if (!what) return
    if (queued) void upnext.removeFor(what)
    else void upnext.add(what)
  }

  /** A recording: play it, or pause it, in the player. */
  function playOrPause() {
    if (!request) return
    if (loaded) player.toggle()
    else void player.play(request)
  }

  /** A film: it plays in the player's panel, which the viewer would cover, so
   *  the viewer comes down first -- as for Read -- and the panel opens. */
  function watch() {
    if (!request) return
    onclose()
    if (!loaded) void player.play(request)
    else if (!player.playing) player.resume()
    player.expanded = true
  }

  function go(by: 1 | -1) {
    const to = position + by
    const next = files[to]
    if (next) {
      openId = next.id
      onindex?.(to)
    }
    // The next page of a long list is on its way before it is wanted.
    if (to >= files.length - 3 && store.hasMore) void store.loadMore()
  }

  // ── A phone's ⋯ ────────────────────────────────────────────────────

  /** What the dock keeps behind its ⋯: seven icons without a word in a row
   *  were more than anybody could tell apart. */
  const rest = $derived<MenuItem[]>(
    tidyMenu([
      readable && { label: 'Read', icon: 'book', run: read },
      queueable && {
        label: queued ? 'Remove from Up Next' : 'Add to Up Next',
        icon: 'queue-add',
        run: toggleQueued,
      },
      store.canPickNatively &&
        !!current && {
          label: 'Open in another program',
          icon: 'share',
          run: () => void store.openExternally(current.id),
        },
      !!current && {
        label: giveWord,
        icon: sharesFiles ? 'share' : 'download',
        run: () => void store.exportFiles([current.id]),
      },
    ]),
  )

  const only = $derived.by(() => {
    const [first, ...more] = rest
    return first && !more.length && 'run' in first ? first : null
  })

  function raiseRest(e: MouseEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    menu.showAt(box.right, box.top - 4, rest)
  }

  // ── Information ────────────────────────────────────────────────────

  let info = $state(false)

  // On a phone the viewer is a layer back puts away, and the information over
  // it another.
  closesOnBack(
    () => true,
    () => onclose(),
  )
  closesOnBack(
    () => info && phone.on,
    () => (info = false),
  )

  // The panel describes whichever file is open.
  $effect(() => {
    if (info && opened && current) {
      const id = current.id
      untrack(() => store.focus(id))
    }
  })

  // ── A phone's finger ───────────────────────────────────────────────

  let backdrop = $state<HTMLElement | null>(null)
  let picture = $state<HTMLImageElement | null>(null)
  /** One tap on a picture puts the header and the dock away, and another
   *  brings them back. Only over a picture: nothing else has the tap. */
  let tapped = $state(false)
  const bare = $derived(tapped && phone.on && shown.state === 'image')
  /** Where the slider is held by a finger, which the playing position would
   *  otherwise pull from under it. */
  let seeking = $state<number | null>(null)

  /** After the `change` that a lift raises, if it raises one. */
  function letGoOfSeek() {
    setTimeout(() => (seeking = null))
  }

  // ── Keys ───────────────────────────────────────────────────────────

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      // A field in the information panel gives up its edit first.
      if (e.defaultPrevented) return
      e.preventDefault()
      onclose()
      return
    }
    // A slider (a recording's position) moves with the arrows, a PDF zoomed
    // wider than the window scrolls sideways with them, and a field takes
    // every key.
    if (
      e.target instanceof HTMLInputElement ||
      e.target instanceof HTMLTextAreaElement ||
      e.target instanceof HTMLSelectElement ||
      e.defaultPrevented ||
      e.ctrlKey ||
      e.metaKey ||
      e.altKey ||
      scrollsSideways(e.target)
    ) {
      return
    }
    if (e.key === 'ArrowLeft') go(-1)
    else if (e.key === 'ArrowRight') go(1)
    else if (e.key === 'i' || e.key === 'I') info = !info
    else if ((e.key === 'r' || e.key === 'R') && readable) read()
    // A recording is played and paused with the space bar, as anywhere --
    // unless a button has the keyboard, which takes the space bar for itself.
    else if (
      e.key === ' ' &&
      shown.state === 'media' &&
      !shown.video &&
      !(e.target instanceof HTMLButtonElement)
    ) {
      e.preventDefault()
      playOrPause()
    }
  }

  function scrollsSideways(target: EventTarget | null): boolean {
    for (let el = target instanceof Element ? target : null; el; el = el.parentElement) {
      const overflow = getComputedStyle(el).overflowX
      if ((overflow === 'auto' || overflow === 'scroll') && el.scrollWidth > el.clientWidth) {
        return true
      }
    }
    return false
  }

  function failed(reason: string) {
    // A picture that would not draw falls back to its thumbnail, if it has
    // one, before giving up.
    const thumb = current && shown.state === 'image' ? thumbnailUrl(current) : null
    if (thumb && shown.state === 'image' && shown.url !== thumb) {
      shown = {
        state: 'image',
        url: thumb,
        note: 'Showing a smaller copy of this picture.',
      }
      return
    }
    shown = { state: 'failed', reason }
  }
</script>

<svelte:window {onkeydown} />

<!-- What the viewer's file can be given: stepping to the next and the one
     before, reading, Up Next, a favourite, its information, saving it. A
     desktop has them along the top, and a phone in a dock along the bottom,
     under the thumb, where all but the steps, the star and the information
     are behind the ⋯. -->
{#snippet controls()}
  {#if files.length > 1}
    <IconButton
      icon="chevron"
      label="Previous"
      shortcut="viewer:previous"
      class="back"
      disabled={position <= 0}
      onclick={() => go(-1)}
    />
    <IconButton
      icon="chevron"
      label="Next"
      shortcut="viewer:next"
      disabled={position >= files.length - 1}
      onclick={() => go(1)}
    />
  {/if}
  {#if readable && !phone.on}
    <button
      class="tool labelled"
      aria-label="Read"
      data-shortcut="viewer:read"
      title="Read and ask about it"
      onclick={read}
    >
      <Icon name="book" size={16} />
      <span class="lbl">Read</span>
    </button>
  {/if}
  {#if queueable && !phone.on}
    <IconButton
      icon="queue-add"
      label={queued ? 'Remove from Up Next' : 'Add to Up Next'}
      on={queued}
      onclick={toggleQueued}
    />
  {/if}
  {#if current}
    <IconButton
      icon="star"
      label={current.favourite ? 'Remove from favorites' : 'Add to favorites'}
      on={current.favourite}
      filled={current.favourite}
      onclick={() => void store.toggleFavourite(current.id)}
    />
  {/if}
  <IconButton
    icon="info"
    label="Information"
    shortcut="viewer:info"
    on={info}
    onclick={() => (info = !info)}
  />
  {#if store.canPickNatively && current && !phone.on}
    <IconButton
      icon="share"
      label="Open in another program"
      onclick={() => void store.openExternally(current.id)}
    />
  {/if}
  {#if current && !phone.on}
    <button
      class="tool labelled"
      aria-label={giveWord}
      onclick={() => void store.exportFiles([current.id])}
    >
      <Icon name={sharesFiles ? 'share' : 'download'} size={16} />
      <span class="lbl">{giveWord}</span>
    </button>
  {/if}
  <!-- A ⋯ with one row in it is that row's button. -->
  {#if phone.on && only}
    <IconButton icon={only.icon ?? 'more'} label={only.label} onclick={() => void only.run?.()} />
  {:else if phone.on && rest.length > 0}
    <IconButton icon="more" label="More" menu onclick={raiseRest} />
  {/if}
{/snippet}

<div class="backdrop" bind:this={backdrop}></div>
<div
  class="viewer"
  class:bare
  role="dialog"
  aria-modal="true"
  aria-label="Preview of {name}"
  tabindex="-1"
  use:focusOnMount
  use:trapFocus
>
  <!-- On a computer the window's own top bar, with its controls, stays above
       this; the bar is still somewhere to drag the window by. -->
  <header class="bar" data-tauri-drag-region>
    {#if phone.on}
      <IconButton icon="chevron" label="Close" size="large" class="back" onclick={onclose} />
    {/if}
    <div class="what" data-tauri-drag-region>
      <span class="file" title={name} data-tauri-drag-region>{name}</span>
      <span class="facts" data-tauri-drag-region>{facts}</span>
    </div>
    {#if !phone.on}
      {@render controls()}
      <IconButton icon="close" label="Close" onclick={onclose} />
    {/if}
  </header>

  <div class="body">
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div
      class="stage"
      onclick={(e) => !phone.on && e.target === e.currentTarget && onclose()}
      use:swipeBetween={{
        next: position < files.length - 1 ? () => go(1) : null,
        prev: position > 0 ? () => go(-1) : null,
        disabled: shown.state === 'image',
      }}
      use:dragToClose={{
        close: onclose,
        behind: () => backdrop,
        disabled: shown.state !== 'media' && shown.state !== 'failed',
      }}
    >
      {#if shown.state === 'loading'}
        <Loading label="Opening it…" />
      {:else if shown.state === 'failed'}
        <div class="failed">
          {#if current}<span class="kind"
              ><Icon name={kindIcon(current.kind)} size={30} weight={1.3} /></span
            >{/if}
          <p>{shown.reason}</p>
          <div class="row">
            {#if readable}
              <button class="btn btn-primary" onclick={read}>
                <Icon name="book" size={15} /> Read
              </button>
            {/if}
            {#if shown.restorable && current}
              <button class="btn btn-primary" onclick={() => void store.restore([current.id])}>
                Restore
              </button>
            {/if}
            {#if store.canPickNatively && current && current.status.state === 'present'}
              <button class="btn" onclick={() => void store.openExternally(current.id)}>
                Open in another program
              </button>
            {/if}
            {#if current && current.status.state === 'present'}
              <button
                class="btn"
                class:btn-primary={!readable}
                onclick={() => void store.exportFiles([current.id])}
              >
                {giveWord}…
              </button>
            {/if}
          </div>
        </div>
      {:else if shown.state === 'image'}
        <div
          class="figure"
          use:pictureGestures={{
            picture: () => picture,
            key: openId,
            next: position < files.length - 1 ? () => go(1) : null,
            prev: position > 0 ? () => go(-1) : null,
            close: onclose,
            tap: () => (tapped = !tapped),
            behind: () => backdrop,
          }}
        >
          <img
            bind:this={picture}
            class="picture"
            src={shown.url}
            alt={name}
            draggable="false"
            onerror={() => failed('Couldn’t show this picture.')}
          />
          {#if shown.note}<p class="quiet small">{shown.note}</p>{/if}
        </div>
      {:else if shown.state === 'media'}
        <div class="recording">
          {#if shown.video}
            <!-- The picture a film has been given, if the catalog drew one;
                 the film itself is the player's. -->
            {#if current && thumbnailUrl(current)}
              {#if phone.on && request}
                <button
                  class="watch"
                  aria-label={loaded ? 'Show the player' : 'Play'}
                  onclick={watch}
                >
                  <img
                    class="picture poster"
                    src={thumbnailUrl(current)}
                    alt=""
                    draggable="false"
                  />
                  <span class="play-mark"><Icon name="play" size={24} filled /></span>
                </button>
              {:else}
                <img class="picture poster" src={thumbnailUrl(current)} alt="" draggable="false" />
              {/if}
            {:else}
              <span class="kind"><Icon name="film" size={30} weight={1.3} /></span>
            {/if}
          {:else}
            <span class="kind"><Icon name="mic" size={28} /></span>
          {/if}
          <span class="file">{name}</span>
          {#if !request}
            <p class="quiet">This {shown.video ? 'video' : 'recording'} can’t play here.</p>
          {:else if shown.video}
            <div class="row">
              <button class="btn btn-primary" onclick={watch}>
                <Icon name="play" size={15} filled />
                {loaded ? 'Show the player' : 'Play'}
              </button>
              {#if current && store.canPickNatively}
                <button class="btn" onclick={() => void store.openExternally(current.id)}>
                  Open in another program
                </button>
              {/if}
            </div>
          {:else}
            <div class="row">
              <button
                class="btn btn-primary"
                aria-label={playing ? 'Pause' : 'Play'}
                data-shortcut="viewer:play"
                onclick={playOrPause}
              >
                <Icon name={playing ? 'pause' : 'play'} size={15} filled />
                {playing ? 'Pause' : 'Play'}
              </button>
              {#if loaded}
                <span class="clock">
                  {formatDuration(player.positionMs)}{length > 0
                    ? ` / ${formatDuration(length)}`
                    : ''}
                </span>
              {/if}
              {#if current && store.canPickNatively}
                <button class="btn" onclick={() => void store.openExternally(current.id)}>
                  Open in another program
                </button>
              {/if}
            </div>
            {#if loaded && length > 0}
              <input
                class="seek"
                type="range"
                min="0"
                max={length}
                step="1000"
                value={seeking ?? Math.min(player.positionMs, length)}
                aria-label="Position"
                aria-valuetext={formatDuration(player.positionMs)}
                oninput={(e) => {
                  if (phone.on) seeking = Number(e.currentTarget.value)
                }}
                onchange={(e) => {
                  seeking = null
                  player.seek(Number(e.currentTarget.value))
                }}
                ontouchend={letGoOfSeek}
                ontouchcancel={letGoOfSeek}
              />
            {/if}
            {#if loaded && player.error}
              <p class="quiet small" role="alert">{player.error}</p>
            {/if}
          {/if}
        </div>
      {:else if shown.state === 'pdf'}
        <div class="reader">
          <PdfView data={shown.data} onfail={failed} />
        </div>
      {:else}
        <div class="paper scroll">
          {#if isMarkdown}
            <button
              class="btn btn-sm source"
              aria-pressed={asSource}
              onclick={() => (sourceOf = asSource ? null : (current?.id ?? null))}
            >
              {asSource ? 'Show formatted' : 'Show source'}
            </button>
          {/if}
          {#if isMarkdown && !asSource}
            <!-- Safe by construction: `renderMarkdown` escapes before anything
                 else (see `scripts/markdown.test.mjs`). -->
            <!-- eslint-disable-next-line svelte/no-at-html-tags -->
            <div class="rendered">{@html renderMarkdown(shownText)}</div>
          {:else}
            <pre>{shown.text}</pre>
          {/if}
          {#if shown.truncated}
            <p class="cut">Showing the first 1 MB. {giveWord} the file to read the rest.</p>
          {/if}
        </div>
      {/if}
    </div>

    {#if info}
      <aside class="info">
        <FileInspector onclose={() => (info = false)} onleave={onclose} />
      </aside>
    {/if}
  </div>

  {#if phone.on}
    <div class="dock" role="toolbar" aria-label="This file">{@render controls()}</div>
  {/if}
</div>

<style>
  /* A lightbox is dark whatever the theme: a picture is judged against it. The
     same literals the attachment viewer's lightbox uses. */
  .backdrop {
    position: fixed;
    inset: var(--topbar-h) 0 0;
    z-index: 64;
    background: rgb(14 13 16 / 0.97);
  }
  .viewer {
    position: fixed;
    inset: var(--topbar-h) 0 0;
    z-index: 65;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    color: #f2f1ee;
    outline: none;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 10px 12px 10px 20px;
  }
  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: baseline;
    gap: 10px;
  }
  .file {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 500;
  }
  .facts {
    flex: none;
    color: rgb(255 255 255 / 0.6);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .tool {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 34px;
    padding: 0 14px 0 10px;
    border-radius: var(--radius-pill);
    color: inherit;
  }
  .tool:hover {
    background: rgb(255 255 255 / 0.12);
  }
  /* The icon buttons on the dark: the viewer's own ink and washes, not the
     theme's. */
  .bar :global(.icon-button),
  .dock :global(.icon-button) {
    color: inherit;
  }
  .bar :global(.icon-button:hover:not(:disabled)),
  .dock :global(.icon-button:hover:not(:disabled)) {
    background: rgb(255 255 255 / 0.12);
    color: inherit;
  }
  .bar :global(.icon-button.on),
  .dock :global(.icon-button.on) {
    background: rgb(255 255 255 / 0.16);
  }
  .bar :global(.back .icon),
  .dock :global(.back .icon) {
    transform: scaleX(-1);
  }

  .body {
    display: flex;
    min-height: 0;
  }
  .stage {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0 24px 24px;
  }
  /* The rail is the inspector's, drawn on its own surface over the dark. */
  .info {
    flex: none;
    display: flex;
    min-height: 0;
    margin: 0 12px 12px 0;
    border-radius: var(--radius-lg);
    overflow: hidden;
    color: var(--fg);
  }

  .quiet {
    margin: 0;
    color: rgb(255 255 255 / 0.7);
  }
  .quiet.small {
    font-size: var(--text-sm);
  }
  .failed {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    max-width: 30em;
    text-align: center;
  }
  .failed p {
    margin: 0;
  }
  .failed .kind {
    display: flex;
    color: rgb(255 255 255 / 0.6);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
  }
  .failed .btn:not(.btn-primary),
  .recording .btn:not(.btn-primary) {
    color: inherit;
    background: rgb(255 255 255 / 0.12);
  }
  .figure {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    max-width: 100%;
    max-height: 100%;
    min-height: 0;
  }
  .picture {
    max-width: 100%;
    max-height: 100%;
    min-height: 0;
    object-fit: contain;
    border-radius: 4px;
    box-shadow: 0 4px 24px rgb(0 0 0 / 0.45);
  }
  .picture {
    /* A transparent picture is drawn on what it was most likely made for. */
    background: #ffffff;
  }
  .recording {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    max-width: 100%;
  }
  .recording .row {
    align-items: center;
  }
  .recording .kind {
    display: flex;
    color: rgb(255 255 255 / 0.6);
  }
  /* A film's own picture is shown smaller than a photograph would be: it is
     the doorway to the player, not what is looked at. */
  .poster {
    max-width: min(560px, 80vw);
    max-height: 50vh;
  }
  .watch {
    position: relative;
    display: flex;
    justify-content: center;
    max-width: 100%;
    padding: 0;
  }
  .play-mark {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    margin: auto;
    border-radius: 50%;
    background: rgb(0 0 0 / 0.5);
    color: #fff;
  }
  .clock {
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
    color: rgb(255 255 255 / 0.7);
  }
  .seek {
    width: min(480px, 80vw);
    accent-color: currentColor;
  }
  .reader {
    align-self: stretch;
    width: 100%;
  }
  .paper {
    align-self: stretch;
    width: min(100%, 940px);
    padding: var(--sp-4) var(--sp-5);
    border-radius: 8px;
    overflow: auto;
    background: var(--card);
    color: var(--fg);
    box-shadow: 0 4px 24px rgb(0 0 0 / 0.45);
    user-select: text;
  }
  .paper pre {
    margin: 0;
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    tab-size: 4;
  }
  .source {
    float: right;
    margin: 0 0 var(--sp-2) var(--sp-3);
  }
  .rendered {
    font-size: var(--text-base);
    line-height: var(--leading-normal);
    overflow-wrap: anywhere;
  }
  .rendered :global(h1),
  .rendered :global(h2),
  .rendered :global(h3),
  .rendered :global(h4) {
    margin: 1.2em 0 0.4em;
    line-height: var(--leading-tight);
  }
  .rendered :global(h1:first-child),
  .rendered :global(h2:first-child) {
    margin-top: 0;
  }
  .rendered :global(p),
  .rendered :global(ul),
  .rendered :global(ol),
  .rendered :global(blockquote),
  .rendered :global(pre),
  .rendered :global(table) {
    margin: 0 0 0.8em;
  }
  .rendered :global(blockquote) {
    padding-left: var(--sp-3);
    border-left: 3px solid var(--border);
    color: var(--fg-muted);
  }
  .rendered :global(code) {
    font-family: var(--font-mono);
    font-size: 0.9em;
  }
  .rendered :global(pre) {
    padding: var(--sp-3);
    border-radius: var(--radius-sm);
    background: var(--bg-sunken);
    overflow-x: auto;
  }
  .rendered :global(th),
  .rendered :global(td) {
    padding: 2px var(--sp-2);
    border: 1px solid var(--border);
  }
  .rendered :global(a) {
    color: var(--accent);
  }
  .stage :global(.loading) {
    color: rgb(255 255 255 / 0.6);
  }
  .cut {
    margin: var(--sp-4) 0 0;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }

  /* ── A phone ──────────────────────────────────────────────────────────
     The whole screen, edge to edge, under the status bar and above the
     gesture bar. The name is the header, with the way out at its left; what
     can be done is a dock of icons along the bottom, where a thumb is, and
     the information is a page over all of it. */
  /* Not see-through: the screen is the viewer's, whatever is under it. */
  :global([data-phone]) .backdrop {
    background: rgb(14 13 16);
  }
  :global([data-phone]) .backdrop,
  :global([data-phone]) .viewer {
    inset: 0;
  }
  :global([data-phone]) .viewer {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: auto minmax(0, 1fr) auto;
  }
  :global([data-phone]) .bar {
    gap: var(--sp-1);
    padding: calc(var(--safe-top) + 4px) calc(var(--safe-right) + 12px) 4px
      calc(var(--safe-left) + 4px);
  }
  :global([data-phone]) .what {
    flex-direction: column;
    gap: 0;
  }
  :global([data-phone]) .file {
    font-size: var(--text-base);
  }
  :global([data-phone]) .tool {
    min-width: 44px;
    height: 44px;
  }
  :global([data-phone]) .stage {
    padding: 0;
  }
  /* The whole stage is the picture's to be pinched and dragged in. */
  :global([data-phone]) .figure {
    align-self: stretch;
    justify-content: center;
    width: 100%;
    /* A picture looked at closely stays under the header and the dock. */
    overflow: hidden;
  }
  /* Out of sight and not out of the layout, so the picture stays put. */
  .viewer.bare .bar,
  .viewer.bare .dock {
    visibility: hidden;
  }
  :global([data-phone]) .picture {
    border-radius: 0;
    box-shadow: none;
  }
  :global([data-phone]) .paper {
    border-radius: 0;
    padding: var(--sp-3) var(--sp-3);
  }
  :global([data-phone]) .recording,
  :global([data-phone]) .failed {
    padding: 0 var(--sp-4);
  }
  .dock {
    display: flex;
    align-items: center;
    justify-content: space-around;
    padding: var(--sp-1) calc(var(--safe-right) + var(--sp-2))
      calc(var(--safe-bottom) + var(--sp-1)) calc(var(--safe-left) + var(--sp-2));
    border-top: 1px solid rgb(255 255 255 / 0.12);
  }
  /* As many as eight across the smallest screen, so they share it. */
  :global([data-phone]) .dock .tool,
  :global([data-phone]) .dock :global(.icon-button) {
    flex: 1 1 0;
    width: auto;
    min-width: 40px;
    max-width: 64px;
    height: 44px;
    padding: 0;
    border-radius: var(--radius-pill);
  }
  .dock .lbl {
    display: none;
  }
  /* The information, a page of its own over the viewer. */
  :global([data-phone]) .info {
    position: fixed;
    inset: 0;
    z-index: 66;
    margin: 0;
    padding-top: var(--safe-top);
    border-radius: 0;
    background: var(--stage);
  }
</style>
