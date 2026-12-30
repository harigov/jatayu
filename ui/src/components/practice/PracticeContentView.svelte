<script lang="ts">
  // What a card, a case or a round says: Markdown, and after it the pictures,
  // recordings, videos and pages it points at in Files. Every word of it was
  // written by a model or taken from somebody else's page, so the Markdown
  // goes through `renderMarkdown`, which escapes before it formats, and a
  // page runs only in the infographic's sandboxed frame.

  import { fileUrl, fileVersion, playUrl } from '../../lib/api'
  import { dictation } from '../../lib/voice/dictation.svelte'
  import { lookupFiles } from '../../lib/files/file-lookup'
  import { renderMarkdown } from '../../lib/editor/markdown'
  import { openFileLink } from '../../lib/files/open-file-link'
  import { openEntryLink } from '../../lib/goals/plan-actions'
  import { player } from '../../lib/player/player.svelte'
  import { formatDuration } from '../../lib/player/podcast'
  import type { ReaderPlaceRequest } from '../../lib/reader/reader.svelte'
  import { handle } from '../../lib/state.svelte'
  import type { FileEntry, FileId, PracticeContent, PracticeMedia } from '../../lib/types'
  import { voice } from '../../lib/voice/voice.svelte'
  import FileViewer from '../files/FileViewer.svelte'
  import InfographicFrame from '../assistant/InfographicFrame.svelte'
  import Loading from '../ui/Loading.svelte'

  let {
    content,
    compact = false,
    autoplay = false,
  }: {
    content: PracticeContent
    /** Closer together, for a turn of a conversation or a line of a list. */
    compact?: boolean
    /** Play the sound once, as soon as it is here: a side of a card that has
     *  just been turned to. */
    autoplay?: boolean
  } = $props()

  const html = $derived(renderMarkdown(content.text, { linkHosts: true, escapes: true }))
  const media = $derived(content.media ?? [])

  /** The files the media names, once asked after. One that was asked after
   *  and is not here, or is in the Trash, is null. */
  let files = $state.raw<Record<FileId, FileEntry | null>>({})
  /** What the webview could not draw or play, though Files has it. */
  let broken = $state.raw<FileId[]>([])
  /** The pictures opened large, and the one opened on. */
  let viewer = $state.raw<{ files: FileEntry[]; index: number } | null>(null)
  const pictures = $derived(
    media.flatMap((m) => (m.kind === 'picture' ? (files[m.fileId] ?? []) : [])),
  )

  let root: HTMLElement
  let autoplayed = false
  /** The sound being played in turn, so that the next one follows it. */
  let inTurn: HTMLAudioElement | null = null

  function start(node: HTMLAudioElement) {
    inTurn = node
    node.currentTime = 0
    // A browser may refuse to play by itself: the play button is there.
    node.play().catch(() => {})
  }

  /** Play the sounds from the first, one after another. */
  export function play() {
    const first = root.querySelector('audio')
    if (first) start(first)
  }

  function onloaded(node: HTMLAudioElement) {
    if (!autoplay || autoplayed || node !== root.querySelector('audio')) return
    autoplayed = true
    start(node)
  }

  function onended(node: HTMLAudioElement) {
    if (node !== inTurn) return
    const all = [...root.querySelectorAll('audio')]
    const next = all[all.indexOf(node) + 1]
    if (next) start(next)
  }

  // As a string, so that the same content read again asks nothing.
  const wanted = $derived(media.map((m) => m.fileId).join(' '))
  $effect(() => {
    if (!wanted) return
    const ids = wanted.split(' ')
    let current = true
    lookupFiles(ids).then(
      (found) => {
        if (!current) return
        files = Object.fromEntries(
          ids.map((id) => {
            const file = found.find((f) => f.id === id)
            return [id, file?.status.state === 'present' ? file : null]
          }),
        )
      },
      (e: unknown) => {
        if (!current) return
        files = Object.fromEntries(ids.map((id) => [id, null]))
        void handle(e)
      },
    )
    return () => (current = false)
  })

  function fail(id: FileId) {
    if (!broken.includes(id)) broken = [...broken, id]
  }

  /** "from 1:05 to 1:30", for a part of a recording. */
  function span(m: PracticeMedia): string {
    const from = m.from ? `from ${formatDuration(m.from)}` : ''
    const to = m.to ? `${m.from ? 'to' : 'up to'} ${formatDuration(m.to)}` : ''
    return [from, to].filter(Boolean).join(' ')
  }

  /** A recording or a video, held to the part that is meant and to being the
   *  only thing heard. Its own element rather than the app's player, which
   *  has no place to stop at. */
  function part(node: HTMLMediaElement, m: PracticeMedia) {
    let at = m
    const start = () => at.from ?? 0
    const onloaded = () => (node.currentTime = start())
    const onplay = () => {
      if (dictation.active || voice.active) return node.pause()
      player.pause()
      for (const other of document.querySelectorAll<HTMLMediaElement>(
        '.content audio, .content video',
      )) {
        if (other !== node) other.pause()
      }
      const past = !!at.to && node.currentTime >= at.to
      if (past || node.currentTime < start() - 0.5) node.currentTime = start()
    }
    const ontime = () => {
      if (!at.to || node.paused || node.currentTime < at.to) return
      node.pause()
      node.currentTime = start()
    }
    node.addEventListener('loadedmetadata', onloaded)
    node.addEventListener('play', onplay)
    node.addEventListener('timeupdate', ontime)
    $effect(() => {
      if (player.playing) node.pause()
    })
    $effect(() => {
      if (dictation.active || voice.active) node.pause()
    })
    return {
      update: (next: PracticeMedia) => (at = next),
      destroy() {
        node.pause()
        node.removeEventListener('loadedmetadata', onloaded)
        node.removeEventListener('play', onplay)
        node.removeEventListener('timeupdate', ontime)
      },
    }
  }

  /** One listener on the text rather than one on each chip, since the chips
   *  arrive inside `{@html}`. */
  function chips(node: HTMLElement) {
    const onclick = (e: MouseEvent) => {
      const chip = e.target instanceof Element ? e.target.closest<HTMLElement>('.file-chip') : null
      if (chip?.dataset.entry) {
        e.preventDefault()
        void openEntryLink(chip.dataset.entry)
        return
      }
      const id = chip?.dataset.file
      if (!chip || !id) return
      e.preventDefault()
      const place: ReaderPlaceRequest = {}
      const page = Number(chip.dataset.page)
      const block = Number(chip.dataset.block)
      if (page >= 1) place.page = page
      if (block >= 0) place.block = block
      const seconds = chip.dataset.seconds
      const atMs =
        seconds !== undefined && /^\d{1,9}$/.test(seconds) ? Number(seconds) * 1000 : null
      void openFileLink(id, place, atMs, (file) => (viewer = { files: [file], index: 0 }))
    }
    node.addEventListener('click', onclick)
    return { destroy: () => node.removeEventListener('click', onclick) }
  }
</script>

<div class="content" class:compact bind:this={root}>
  {#if content.text}
    <div class="md" use:chips>
      <!-- eslint-disable-next-line svelte/no-at-html-tags -- renderMarkdown escapes before it formats -->
      {@html html}
    </div>
  {/if}
  {#each media as m, i (`${i} ${m.fileId}`)}
    {@const file = files[m.fileId]}
    {#if file === null || broken.includes(m.fileId)}
      <p class="missing">{m.alt || 'This file can’t be shown here.'}</p>
    {:else if !file}
      <Loading />
    {:else if m.kind === 'picture'}
      <button
        type="button"
        class="picture"
        aria-label={m.alt ? `Open the picture: ${m.alt}` : 'Open the picture'}
        onclick={() => (viewer = { files: pictures, index: pictures.indexOf(file) })}
      >
        <img
          src={fileUrl(file.id, fileVersion(file))}
          alt={m.alt}
          loading="lazy"
          onerror={() => fail(m.fileId)}
        />
      </button>
    {:else if m.kind === 'page'}
      <InfographicFrame page={file.id} title={m.alt || file.name} alt={m.alt || file.name} />
    {:else}
      <figure class="played">
        {#await playUrl(file.id, fileVersion(file)) then src}
          {#if m.kind === 'video'}
            <!-- svelte-ignore a11y_media_has_caption -->
            <video
              {src}
              controls
              playsinline
              preload="metadata"
              aria-label={m.alt}
              use:part={m}
              onerror={() => fail(m.fileId)}
            ></video>
          {:else}
            <audio
              {src}
              controls
              preload="metadata"
              aria-label={m.alt}
              use:part={m}
              onloadedmetadata={(e) => onloaded(e.currentTarget)}
              onended={(e) => onended(e.currentTarget)}
              onerror={() => fail(m.fileId)}
            ></audio>
          {/if}
        {:catch}
          <p class="missing">This can’t be played here.</p>
        {/await}
        <figcaption>{[m.alt, span(m)].filter(Boolean).join(' · ')}</figcaption>
      </figure>
    {/if}
  {/each}
</div>

{#if viewer}
  <FileViewer files={viewer.files} index={viewer.index} onclose={() => (viewer = null)} />
{/if}

<style>
  .content {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
    max-width: var(--measure);
  }
  .content.compact {
    gap: var(--sp-2);
  }
  .md {
    min-width: 0;
    overflow-wrap: anywhere;
    line-height: var(--leading-normal);
    user-select: text;
  }
  .md :global(> * + *) {
    margin-top: 0.55em;
  }
  .compact .md :global(> * + *) {
    margin-top: 0.3em;
  }
  .md :global(p) {
    margin: 0;
  }
  .md :global(h1),
  .md :global(h2),
  .md :global(h3),
  .md :global(h4),
  .md :global(h5),
  .md :global(h6) {
    font-size: inherit;
    font-weight: 600;
    line-height: var(--leading-snug);
    margin: 0.8em 0 0;
  }
  .md :global(strong) {
    font-weight: 600;
  }
  .md :global(del) {
    color: var(--fg-subtle);
  }
  .md :global(a) {
    color: var(--accent);
  }
  .md :global(.file-chip) {
    max-width: 100%;
    padding: 0;
    color: var(--accent);
    font: inherit;
    font-size: 0.92em;
    line-height: 1.5;
    overflow-wrap: anywhere;
    text-align: left;
    cursor: pointer;
  }
  .md :global(ul),
  .md :global(ol) {
    margin: 0;
    padding-left: 1.25em;
  }
  .md :global(li + li) {
    margin-top: 0.2em;
  }
  .md :global(li > p) {
    margin: 0;
  }
  .md :global(blockquote) {
    margin: 0;
    padding-left: 0.75em;
    border-left: 2px solid var(--border-strong);
    color: var(--fg-muted);
  }
  .md :global(hr) {
    border: none;
    border-top: 1px solid var(--border);
    margin: 0.8em 0;
  }
  .md :global(code) {
    font-family: var(--font-mono);
    font-size: 0.88em;
    padding: 0.05em 0.3em;
    border-radius: var(--radius-xs);
    background: var(--bg-hover);
  }
  .md :global(pre) {
    margin: 0;
    padding: var(--sp-2);
    border-radius: var(--radius);
    background: var(--bg-hover);
    overflow-x: auto;
    font-size: var(--text-sm);
  }
  .md :global(pre code) {
    padding: 0;
    background: none;
    font-size: inherit;
    white-space: pre;
  }
  /* A wide table scrolls by itself rather than taking the page with it. */
  .md :global(table) {
    display: block;
    max-width: 100%;
    overflow-x: auto;
    border-collapse: collapse;
    font-size: var(--text-sm);
  }
  .md :global(th),
  .md :global(td) {
    padding: 3px var(--sp-2);
    border: 1px solid var(--border);
    text-align: left;
  }
  .md :global(th) {
    font-weight: 600;
  }

  .picture {
    align-self: flex-start;
    max-width: 100%;
    padding: 0;
    cursor: pointer;
  }
  .picture img {
    display: block;
    max-width: 100%;
    max-height: min(45vh, 420px);
    object-fit: contain;
    border-radius: var(--radius-lg);
  }
  .played {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .played audio,
  .played video {
    width: 100%;
    max-height: 420px;
    border-radius: var(--radius-lg);
  }
  figcaption {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    overflow-wrap: anywhere;
  }
  .missing {
    margin: 0;
    padding: var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-hover);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    overflow-wrap: anywhere;
  }
</style>
