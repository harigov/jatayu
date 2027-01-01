<script lang="ts">
  // Up Next: what is lined up to hear, watch and read, in the order it will be
  // taken in.
  //
  // A page of its own, not a list with a reading pane beside it: the point of a
  // queue is that nothing has to be picked, so what it needs is room to see the
  // order, change it, and press Play. An episode, a file in Files and an
  // article all stand in it the same way; what differs is what pressing the
  // round button does -- play it, get the file first, or open it to read.
  //
  // The order is the service's, and the page only asks for changes to it: a
  // drag, or the arrows beside a row, or Alt and the arrow keys on one, all
  // say "move this just before that" and wait for the queue to be sent back.
  // On a phone the drag is by a row's grip, and a swipe takes an entry out.
  // Where each entry came from is said quietly and only when it was not the
  // person's own doing, because "you added it" is what everything in a queue
  // is assumed to be.
  //
  // Over the queue is a Continue strip: what is playing now and the few things
  // most recently touched and not finished, each with Resume, and a way to the
  // whole In progress page. It is drawn from the In progress list and kept
  // current while this page is on screen; with nothing to continue it is not
  // there at all.

  import { onMount, tick } from 'svelte'
  import { feed } from '../../lib/feed/feed.svelte'
  import { IN_PROGRESS_ICONS, inProgressKind, inProgressLine } from '../../lib/feed/feed'
  import { inProgress } from '../../lib/feed/inprogress.svelte'
  import { files } from '../../lib/files/files.svelte'
  import { plural, relativeTime } from '../../lib/format'
  import type { IconName } from '../../lib/icons'
  import { library } from '../../lib/library/library.svelte'
  import { listening } from '../../lib/player/listen.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { phone } from '../../lib/phone/phone.svelte'
  import { player } from '../../lib/player/player.svelte'
  import {
    addedByLabel,
    downloadLine,
    downloadPercent,
    dropBefore,
    episodeProgress,
    formatSpan,
    queueRemainingMs,
  } from '../../lib/player/podcast'
  import { app } from '../../lib/state.svelte'
  import type { ConsumeMode, InProgress, QueueEntryId, QueueItem } from '../../lib/types'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { reorder } from '../../lib/ui/reorder'
  import type { SwipeAction } from '../../lib/ui/swipe'
  import { upnext } from '../../lib/feed/upnext.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Loading from '../ui/Loading.svelte'
  import PaneHeader from '../ui/PaneHeader.svelte'
  import SwipeRow from '../ui/SwipeRow.svelte'
  import MediaRow from './MediaRow.svelte'
  import { handedOver } from '../../lib/shell/handed-over'

  // Loaded when the page opens: the sidebar's count is read from the same
  // list, and a change made on another device lands through `live`, but a
  // page opened after a long while should not wait to be told.
  void upnext.load()

  // ── Continue ──────────────────────────────────────────────────────────

  onMount(() => {
    void inProgress.load()
    inProgress.watch(true)
    return () => inProgress.watch(false)
  })

  /** What is being heard or watched now, unless the queue below already shows it. */
  const nowPlaying = $derived(
    player.current && !player.current.reading && !upnext.isQueued(player.current.what)
      ? player.current
      : null,
  )
  /** Left partway and not queued: what is queued is in the list below. */
  const recent = $derived(
    inProgress
      .recent(inProgress.items.length, player.current?.what ?? null)
      .filter((e) => !upnext.isQueued(e.what))
      .slice(0, 3),
  )
  const hasContinue = $derived(nowPlaying !== null || recent.length > 0)

  function continueIcon(entry: InProgress): IconName {
    return IN_PROGRESS_ICONS[inProgressKind(entry)]
  }

  /** The round button of a continue row: play for what is heard or watched, open for what is read. */
  function continueIconFor(entry: InProgress): IconName {
    // A shelf item only opens in the Library, so it is not offered as play.
    if (entry.what.type === 'item') return 'book'
    return entry.mode === 'read' ? 'newspaper' : 'play'
  }

  const items = $derived(upnext.items)
  const remaining = $derived(queueRemainingMs(items))
  const sub = $derived(
    items.length === 0
      ? ''
      : [plural(items.length, 'item'), remaining > 0 ? `${formatSpan(remaining)} to go` : '']
          .filter(Boolean)
          .join(' · '),
  )

  // ── What each entry is ────────────────────────────────────────────────

  function titleOf(item: QueueItem): string {
    return item.entry.title.trim() || item.story?.title.trim() || 'Untitled'
  }

  /**
   * How an entry is taken in. What there is to play is heard or watched
   * whatever it was lined up as: an article saved as audio since it was added
   * is still an article entry, and now it plays.
   */
  function modeOf(item: QueueItem): ConsumeMode {
    if (item.play) return item.play.kind === 'video' ? 'watch' : 'listen'
    return item.entry.mode
  }

  /** The mark in front of a row: how it is taken in. */
  function modeIcon(item: QueueItem): IconName {
    const mode = modeOf(item)
    if (mode === 'watch') return 'film'
    if (mode === 'listen') {
      if (item.story?.media) return 'podcast'
      return item.story ? 'volume' : 'music'
    }
    return item.item && !item.story ? 'book' : 'newspaper'
  }

  /** The mark, or a speaker while it is the thing being heard. */
  function markIcon(item: QueueItem, now: boolean): IconName {
    return now && modeOf(item) !== 'read' ? 'volume' : modeIcon(item)
  }

  function modeWord(item: QueueItem): string {
    const mode = modeOf(item)
    return mode === 'watch' ? 'To watch' : mode === 'listen' ? 'To listen to' : 'To read'
  }

  /** Reading it aloud, through Listen: an article's way of being played. */
  function isReading(item: QueueItem): boolean {
    return !!item.story && listening.isReading({ type: 'story', storyId: item.story.id })
  }

  function isNow(item: QueueItem): boolean {
    return player.isCurrent(item.entry.what) || isReading(item)
  }

  /** An episode whose file is not here yet: it has to come first. */
  function needsDownload(item: QueueItem): boolean {
    return !item.play && !!item.story?.media && !item.story.files?.media
  }

  /** "Added by you, 3 days ago": said on hover for every entry, quiet or not. */
  function whenAdded(item: QueueItem): string {
    return `${addedByLabel(item.entry.addedBy)}, ${relativeTime(item.entry.addedAt)}`
  }

  /** What the line under a title says: whose it is, how long, how far, and where it came from. */
  function facts(item: QueueItem): string[] {
    const out: string[] = []
    if (item.sourceTitle.trim()) out.push(item.sourceTitle.trim())
    const length = item.entry.durationMs ?? item.consumption?.durationMs ?? null
    const progress = episodeProgress(item.consumption, length)
    if (progress) out.push(progress.label)
    else if (length) out.push(formatSpan(length))
    // What was made of it in Files: its words written down, an article's voice.
    // A phone's line is short: the transcript is in the entry's menu.
    if (item.story?.files?.transcript && !phone.on) out.push('Has a transcript')
    if (item.story && !item.story.media && item.story.files?.audio) out.push('Saved as audio')
    if (item.entry.addedBy !== 'person') out.push(addedByLabel(item.entry.addedBy))
    return out
  }

  // ── Doing things ──────────────────────────────────────────────────────

  function playAll() {
    const first = items[0]
    if (first) void player.playItem(first)
  }

  /**
   * Open an entry where it lives: a story in its source, a library item on its
   * shelf, a file in Files. A file that is to be heard or watched has nowhere
   * better to be opened than the player.
   */
  async function open(item: QueueItem) {
    const what = item.entry.what
    if (item.story) {
      await feed.select({ kind: 'source', id: item.story.sourceId })
      await feed.open(item.story.id)
    } else if (item.item) {
      if (handedOver('library', `item:${item.item.id}`)) return
      if (await app.goTo('library')) await library.open(item.item.id)
    } else if (what.type === 'file' && modeOf(item) === 'read') {
      if (handedOver('files', `open:${what.id}`)) return
      if (await app.goTo('files')) files.open(what.id)
    } else {
      void player.playItem(item)
    }
  }

  /** The round button: play or pause it, get it, or open it to read. */
  function primary(item: QueueItem) {
    if (modeOf(item) === 'read') {
      void open(item)
    } else if (needsDownload(item) && item.story) {
      if (item.downloading) void upnext.cancelDownload(item.story.id)
      else void upnext.download(item.story.id)
    } else if (isReading(item)) {
      listening.stop()
    } else if (player.isCurrent(item.entry.what)) {
      player.toggle()
    } else {
      void player.playItem(item)
    }
  }

  function primaryIcon(item: QueueItem): IconName {
    if (modeOf(item) === 'read') return item.item && !item.story ? 'book' : 'newspaper'
    if (needsDownload(item)) return item.downloading ? 'close' : 'download'
    if (isReading(item) || player.isPlaying(item.entry.what)) {
      return isReading(item) ? 'stop' : 'pause'
    }
    return 'play'
  }

  function primaryLabel(item: QueueItem): string {
    const name = titleOf(item)
    if (modeOf(item) === 'read') return `Open “${name}” to read`
    if (needsDownload(item)) {
      return item.downloading ? `Cancel the download of “${name}”` : `Download “${name}”`
    }
    if (isReading(item)) return `Stop reading “${name}” aloud`
    if (player.isPlaying(item.entry.what)) return `Pause “${name}”`
    return `Play “${name}”`
  }

  /** "Downloading 43%" for an episode on its way; empty for anything else. */
  function downloadNote(item: QueueItem): string {
    if (!needsDownload(item)) return ''
    const status = item.story ? upnext.downloadOf(item.story.id) : undefined
    if (status) return downloadLine(status)
    return item.downloading ? 'Downloading' : 'Not downloaded yet'
  }

  function percent(item: QueueItem): number | null {
    const status = item.story ? upnext.downloadOf(item.story.id) : undefined
    return downloadPercent(status)
  }

  // ── Changing the order ────────────────────────────────────────────────

  let list = $state<HTMLElement | null>(null)

  /** After a move the row is given focus again: a node that is moved loses it. */
  async function refocus(id: QueueEntryId) {
    await tick()
    list?.querySelector<HTMLElement>(`[data-entry="${CSS.escape(id)}"] .title`)?.focus()
  }

  async function shift(item: QueueItem, delta: -1 | 1, keyboard = false) {
    const ids = items.map((i) => i.entry.id)
    const at = ids.indexOf(item.entry.id)
    const to = at + delta
    if (at < 0 || to < 0 || to >= ids.length) return
    // "Just before": above is the one that was above; below is the one two
    // down, or the end when there are none.
    const before = delta < 0 ? ids[to]! : (ids[to + 1] ?? null)
    await upnext.move(item.entry.id, before)
    if (keyboard) await refocus(item.entry.id)
  }

  /**
   * What a row's arrows and cross do, as a menu: on a phone they are this
   * one button -- or a long press on the row -- and not three small ones that
   * would take the title's room.
   */
  function entryMenu(item: QueueItem, at: number): MenuItem[] {
    return tidyMenu([
      {
        label: 'Move up',
        disabled: at === 0,
        run: () => void shift(item, -1),
      },
      {
        label: 'Move down',
        disabled: at === items.length - 1,
        run: () => void shift(item, 1),
      },
      SEP,
      {
        label: 'Take it out of Up Next',
        icon: 'close',
        run: () => void upnext.remove(item.entry.id),
      },
    ])
  }

  /** A phone's swipe to the left: what the row's menu calls the same thing. */
  function takeOut(id: QueueEntryId): SwipeAction[] {
    return [
      {
        label: 'Take it out of Up Next',
        icon: 'close',
        color: 'var(--danger)',
        goes: true,
        run: () => upnext.remove(id),
      },
    ]
  }

  let dragging = $state<QueueEntryId | null>(null)
  let over = $state<{ id: QueueEntryId; after: boolean } | null>(null)

  function dragStart(e: DragEvent, item: QueueItem) {
    dragging = item.entry.id
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = 'move'
      // Some webviews will not start a drag with nothing to carry.
      e.dataTransfer.setData('text/plain', titleOf(item))
    }
  }

  function dragOver(e: DragEvent, item: QueueItem) {
    if (!dragging) return
    e.preventDefault()
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move'
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    over = { id: item.entry.id, after: e.clientY > box.top + box.height / 2 }
  }

  function dragEnd() {
    dragging = null
    over = null
  }

  function drop(e: DragEvent) {
    e.preventDefault()
    const moved = dragging
    const target = over
    dragEnd()
    if (!moved || !target) return
    const before = dropBefore(
      items.map((i) => i.entry.id),
      moved,
      target.id,
      target.after,
    )
    if (before !== undefined) void upnext.move(moved, before)
  }

  // ── The keyboard ──────────────────────────────────────────────────────
  //
  // The arrow keys walk the titles, one tab stop each; with Alt they move the
  // row. Kept on the titles and not the whole list so a press in a button
  // beside them is that button's own.

  function titleKeys(e: KeyboardEvent, item: QueueItem) {
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return
    const delta = e.key === 'ArrowUp' ? -1 : 1
    e.preventDefault()
    if (e.altKey) {
      void shift(item, delta, true)
      return
    }
    const titles = [...(list?.querySelectorAll<HTMLElement>('.title') ?? [])]
    titles[titles.indexOf(e.currentTarget as HTMLElement) + delta]?.focus()
  }

  // A phone's header is its top bar.
  inTopBar(() => ({
    title: 'Up Next',
    detail: sub,
    actions: [
      items.length > 0 && {
        id: 'play-all',
        label: 'Play all',
        icon: 'play',
        primary: true,
        run: playAll,
      },
    ],
  }))
</script>

<main class="page column-page" style:--tint={feed.accent}>
  <!-- A phone has these in its top bar: `inTopBar`, above. -->
  {#if !phone.on}
    <PaneHeader title="Up Next" {sub}>
      {#if items.length > 0}
        <button class="btn btn-primary" onclick={playAll}>
          <Icon name="play" size={15} filled /> Play all
        </button>
      {/if}
    </PaneHeader>
  {/if}

  {#if upnext.loading && items.length === 0}
    <Loading label="Loading Up Next" centred />
  {:else if items.length === 0}
    {#if hasContinue}
      <div class="continue-wrap page-column">{@render continueStrip()}</div>
    {/if}
    <div class="empty-pull" use:pullToRefresh={{ refresh: () => upnext.load() }}>
      <EmptyState lead="Nothing in Up Next.">
        {#snippet note()}
          Your listening queue. Add episodes or articles and they play in order.
        {/snippet}
        {#snippet action()}
          <div class="actions">
            <button
              class="btn btn-primary"
              onclick={() => void feed.select({ kind: 'recommended' })}
            >
              Open Recommended
            </button>
            <button class="btn" onclick={() => feed.openDirectory('podcasts')}>
              Browse podcasts
            </button>
          </div>
        {/snippet}
      </EmptyState>
    </div>
  {:else}
    <div class="scroll body" use:pullToRefresh={{ refresh: () => upnext.load() }}>
      <div class="page-column">
        {#if hasContinue}{@render continueStrip()}{/if}
        <ol
          class="queue hung-rows"
          aria-label="Up Next, in order"
          bind:this={list}
          use:reorder={{ move: (id, before) => upnext.move(id, before) }}
          ondragleave={(e) => {
            // Out of the list altogether, not just from one row to the next.
            if (!list?.contains(e.relatedTarget as Node | null)) over = null
          }}
        >
          {#each items as item, i (item.entry.id)}
            {@const now = isNow(item)}
            {@const note = downloadNote(item)}
            {@const pct = percent(item)}
            {@const progress = episodeProgress(item.consumption, item.entry.durationMs)}
            {@const icon = primaryIcon(item)}
            <SwipeRow toLeft={() => takeOut(item.entry.id)}>
              <!-- Draggable by the whole row: a handle is the one place a drag would
                 have to be found, and the arrows beside it are for whoever
                 cannot or would rather not. -->
              <MediaRow
                icon={markIcon(item, now)}
                kind={modeWord(item)}
                title={titleOf(item)}
                tip={titleOf(item)}
                titleClass={!!item.consumption?.finished && 'read'}
                onopen={() => void open(item)}
                ontitlekey={(e: KeyboardEvent) => titleKeys(e, item)}
                class={[
                  now && 'sel',
                  dragging === item.entry.id && 'dragging',
                  over?.id === item.entry.id && !over.after && 'before',
                  over?.id === item.entry.id && over.after && 'after',
                ]}
                data-entry={item.entry.id}
                data-order={item.entry.id}
                draggable={!phone.on}
                oncontextmenu={phone.on
                  ? (e: MouseEvent) => menu.show(e, entryMenu(item, i))
                  : undefined}
                ondragstart={(e: DragEvent) => dragStart(e, item)}
                ondragover={(e: DragEvent) => dragOver(e, item)}
                ondrop={drop}
                ondragend={dragEnd}
              >
                {#snippet lead()}
                  <span class="grip" data-grip aria-hidden="true">
                    <Icon name="grip" size={phone.on ? 18 : 14} />
                  </span>
                {/snippet}
                {#snippet under()}
                  <div class="meta" title={whenAdded(item)}>
                    {#each facts(item) as fact, n (n)}
                      {#if n > 0}<span class="dotsep" aria-hidden="true">·</span>{/if}
                      <span>{fact}</span>
                    {/each}
                    {#if note}
                      <span class="dotsep" aria-hidden="true">·</span>
                      <span class="note">{note}</span>
                    {/if}
                  </div>
                  {#if progress && !progress.finished}
                    <div
                      class="bar"
                      role="progressbar"
                      aria-label="How much has been played"
                      aria-valuemin="0"
                      aria-valuemax="100"
                      aria-valuenow={Math.round(progress.fraction * 100)}
                    >
                      <span style:width="{progress.fraction * 100}%"></span>
                    </div>
                  {:else if pct !== null}
                    <div
                      class="bar"
                      role="progressbar"
                      aria-label="How much has been downloaded"
                      aria-valuemin="0"
                      aria-valuemax="100"
                      aria-valuenow={pct}
                    >
                      <span style:width="{pct}%"></span>
                    </div>
                  {/if}
                {/snippet}
                {#snippet controls()}
                  <button
                    class="round"
                    class:go={!needsDownload(item) && modeOf(item) !== 'read'}
                    class:now
                    aria-label={primaryLabel(item)}
                    onclick={() => primary(item)}
                  >
                    <Icon name={icon} size={15} filled={icon === 'play' || icon === 'pause'} />
                  </button>
                  <IconButton
                    icon="more"
                    label="More for “{titleOf(item)}”"
                    class="more phone-only"
                    menu
                    data-menu-trigger
                    aria-expanded={menu.at !== null}
                    onclick={(e: MouseEvent) =>
                      menu.at ? menu.close() : menu.show(e, entryMenu(item, i))}
                  />
                  <IconButton
                    icon="chevron"
                    label="Move “{titleOf(item)}” up"
                    size="small"
                    class="move move-up"
                    shortcut="upnext:up"
                    disabled={i === 0}
                    onclick={() => void shift(item, -1)}
                  />
                  <IconButton
                    icon="chevron"
                    label="Move “{titleOf(item)}” down"
                    size="small"
                    class="move move-down"
                    shortcut="upnext:down"
                    disabled={i === items.length - 1}
                    onclick={() => void shift(item, 1)}
                  />
                  <IconButton
                    icon="close"
                    label="Remove “{titleOf(item)}” from Up Next"
                    size="small"
                    class="take"
                    onclick={() => void upnext.remove(item.entry.id)}
                  />
                {/snippet}
              </MediaRow>
            </SwipeRow>
          {/each}
        </ol>
      </div>
    </div>
  {/if}
</main>

<!-- Continue: what is playing and what was last left partway, compact, with a
     way on to all of it. -->
{#snippet continueStrip()}
  <section class="continue" aria-label="Continue">
    <div class="continue-head">
      <h2 class="eyebrow">Continue</h2>
      <button class="link" onclick={() => void feed.select({ kind: 'inprogress' })}>See all</button>
    </div>
    {#if nowPlaying}
      <div class="crow list-row sel">
        <span class="mode"><Icon name="volume" size={16} /></span>
        <div class="text">
          <span class="ctitle">{nowPlaying.title.trim() || 'Untitled'}</span>
          <span class="cmeta">Playing now{nowPlaying.source ? ` · ${nowPlaying.source}` : ''}</span>
        </div>
      </div>
    {/if}
    {#each recent as entry (entry.what.type + entry.what.id)}
      {@const line = inProgressLine(entry)}
      <div class="crow list-row">
        <span class="mode"><Icon name={continueIcon(entry)} size={16} /></span>
        <div class="text">
          <span class="ctitle">{entry.title.trim() || 'Untitled'}</span>
          <span class="cmeta">{[entry.source.trim(), line.label].filter(Boolean).join(' · ')}</span>
          {#if line.fraction > 0 && line.fraction < 1}
            <div class="bar"><span style:width="{line.fraction * 100}%"></span></div>
          {/if}
        </div>
        <button
          class="round"
          aria-label="Resume “{entry.title.trim() || 'Untitled'}”"
          onclick={() => void inProgress.resume(entry)}
        >
          <Icon
            name={continueIconFor(entry)}
            size={14}
            filled={continueIconFor(entry) === 'play'}
          />
        </button>
      </div>
    {/each}
  </section>
{/snippet}

<style>
  .continue-wrap {
    flex: none;
  }
  .continue {
    padding: 0;
  }
  .continue-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    padding: var(--sp-2) 0 var(--sp-1);
  }
  .continue .link {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .crow {
    width: calc(100% + var(--sp-2) + var(--sp-4));
    margin-inline: calc(-1 * var(--sp-3));
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) var(--sp-3);
    cursor: default;
  }
  .crow .mode {
    flex: none;
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    border-radius: var(--radius);
    background: var(--bg-sunken);
    color: var(--fg-muted);
  }
  .crow .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .ctitle {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-base);
    font-weight: 500;
    color: var(--fg);
  }
  .cmeta {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .page {
    /* As tall as the stage by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    flex: 1;
    min-width: 360px;
    display: flex;
    flex-direction: column;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--sp-2);
  }

  .body {
    flex: 1;
    min-height: 0;
  }
  .queue {
    margin-left: calc(-1 * var(--sp-2));
  }

  /* What a queue row has beside `MediaRow`'s: a handle at the left edge, so
     less room there. A row being played is `.sel`, filled as every open thing
     is. */
  .queue :global(.entry) {
    padding-left: var(--sp-2);
  }
  .queue :global(.entry.dragging) {
    opacity: 0.45;
  }
  /* Where a dropped row would land: a line in the accent, on the edge it
     would sit against. */
  .queue :global(.entry.before::before),
  .queue :global(.entry.after::after) {
    content: '';
    position: absolute;
    left: var(--sp-3);
    right: var(--sp-3);
    height: 2px;
    border-radius: 1px;
    background: var(--accent);
    pointer-events: none;
  }
  .queue :global(.entry.before::before) {
    top: -1px;
  }
  .queue :global(.entry.after::after) {
    bottom: -1px;
  }

  .grip {
    flex: none;
    display: grid;
    place-items: center;
    width: 14px;
    color: var(--fg-faint);
    cursor: grab;
    opacity: 0.6;
  }
  :global(.entry:hover) .grip {
    opacity: 1;
  }
  .queue :global(.entry.sel .mode) {
    background: var(--bg-active);
    color: var(--fg);
  }
  /* Finished but still lined up: quieter, not struck through. */
  .queue :global(.title.read) {
    font-weight: 400;
    color: var(--fg-muted);
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 6px;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .dotsep {
    color: var(--fg-faint);
  }
  /* A wrapped line would leave a dot dangling at its end; on a phone the
     facts wrap often, so the gap alone separates them. */
  :global([data-phone]) .dotsep {
    display: none;
  }
  :global([data-phone]) .meta {
    gap: 0 var(--sp-2);
  }
  .note {
    color: var(--fg-muted);
  }
  .bar {
    height: 4px;
    margin-top: 3px;
    max-width: 240px;
    border-radius: 2px;
    background: var(--border);
    overflow: hidden;
  }
  .bar > span {
    display: block;
    height: 100%;
    background: var(--app-feed);
  }
  .round {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    margin-right: var(--sp-1);
    border: 0;
    border-radius: 50%;
    background: var(--bg-hover);
    color: var(--fg-muted);
    transition:
      background var(--fast) var(--ease),
      color var(--fast) var(--ease);
  }
  .round:hover {
    background: var(--bg-active);
    color: var(--fg);
  }
  .round.go {
    color: var(--fg);
  }
  .round.now {
    background: var(--bg-active);
  }
  /* The chevron points right, as it does in the sidebar; turned up and down. */
  .queue :global(.controls .move-up svg) {
    transform: rotate(-90deg);
  }
  .queue :global(.controls .move-down svg) {
    transform: rotate(90deg);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  :global([data-phone]) .page {
    min-width: 0;
  }
  :global([data-phone]) .body {
    padding-top: var(--sp-2);
    padding-bottom: var(--fab-clear);
  }
  /* A row: what it is, its title over its facts, the round control, one
     button for everything else -- three small ones would leave the title a
     sliver -- and at the end the grip it is dragged by. The width is said
     here because the swipe box stands between the row and `.hung-rows`. */
  :global([data-phone]) .queue :global(.entry) {
    width: 100%;
    margin-inline: 0;
    min-height: 68px;
    padding: var(--sp-2) var(--sp-1) var(--sp-2) var(--sp-3);
  }
  :global([data-phone]) .grip {
    order: 1;
    width: 40px;
    height: 44px;
  }
  :global([data-phone]) .queue :global(.controls :is(.move, .take)) {
    display: none;
  }
  :global([data-phone]) .round {
    width: 44px;
    height: 44px;
    margin-right: 0;
  }
  :global([data-phone]) .queue :global(.controls .icon-button.more) {
    width: 44px;
    height: 44px;
  }

  :global([data-phone]) .queue :global(.title) {
    padding: 6px 0;
  }
</style>
