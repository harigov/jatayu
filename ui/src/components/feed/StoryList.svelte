<script lang="ts">
  // The Feed's list column: what the sidebar has selected, newest first, as
  // rows you read down and finish.
  //
  // `VirtualList`-backed, so a source with ten thousand stories costs the same
  // DOM as one with ten -- the shape Mail's thread list has, and for the same
  // reason. The page after this one is asked for as the end comes into view.
  //
  // The chips over it are the one choice a feed reader has to make all day:
  // what is still unread, everything, or what was kept. Unread is first and
  // the default, because the point of a feed is to get to the end of it.
  //
  // A row that is an episode says what is true of an episode -- how long it
  // is, how far along, whether it is downloaded, whether it is lined up --
  // and ends in the round control a podcast app has there. It is kept to
  // reads of what the stores already hold, once per row drawn: this list is
  // virtualised so that ten thousand stories cost the DOM of ten, and a row
  // that did work of its own would take that back.
  //
  // Two more things a list can be asked for. Sorted For me, a row says in a
  // quiet line why it is high (the reasons the service gave, which can all be
  // checked against what was done). Under the In progress chip -- what was
  // started and not finished, most recently touched first, so there is no sort
  // to choose -- every row, article or episode, says how far along it is.

  import { untrack } from 'svelte'
  import { app } from '../../lib/state.svelte'
  import { feed, FEED_FILTERS } from '../../lib/feed/feed.svelte'
  import {
    FEED_KINDS,
    FILTER_LABELS,
    KIND_LABELS,
    KIND_NONE,
    bylineParts,
    feedListRows,
    hostOf,
    inProgressLine,
    isHackerNews,
    isOfKind,
    isPodcastSource,
    leanLabel,
    pointsLine,
    scopeTitle,
    scopeUnread,
    sourceLabel,
  } from '../../lib/feed/feed'
  import type { FeedListRow } from '../../lib/feed/feed'
  import { relativeTime, rowDate } from '../../lib/format'
  import { inProgress } from '../../lib/feed/inprogress.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { phone } from '../../lib/phone/phone.svelte'
  import { player } from '../../lib/player/player.svelte'
  import { downloadLine, episodeProgress, formatDuration, workLine } from '../../lib/player/podcast'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { upnext } from '../../lib/feed/upnext.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { toTopBar, type ListBarSpec } from '../../lib/ui/list-bar'
  import type { ContentRef, FileId, InProgress, Story } from '../../lib/types'
  import Avatar from '../ui/Avatar.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import { openTranscript, playEpisode } from '../../lib/player/episodes'
  import EpisodeActions from './EpisodeActions.svelte'
  import Icon from '../ui/Icon.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import Loading from '../ui/Loading.svelte'
  import PaneResizer from '../ui/PaneResizer.svelte'
  import SourceIcon from './SourceIcon.svelte'
  import StoryRow from './StoryRow.svelte'
  import VirtualList from '../ui/VirtualList.svelte'

  /** A phone shows a story, or the Feed's home (`onhome`), over the list,
   *  which stays as it was beneath it. `alone` is a window too narrow to
   *  keep the home beside it, where the list has the width. */
  let {
    under = false,
    alone = false,
    onhome,
  }: { under?: boolean; alone?: boolean; onhome: () => void } = $props()

  const rows = $derived(feed.visible)
  /** Newest first (and not the progress list's own order): the only order a run of date headings fits. */
  const sectioned = $derived(feed.filter !== 'progress' && feed.sort === 'newest')
  /** The column's rows: stories, with a date heading ahead of each run. */
  const listRows = $derived<FeedListRow[]>(
    sectioned ? feedListRows(rows) : rows.map((story) => ({ type: 'story' as const, story })),
  )
  const title = $derived(scopeTitle(feed.scope, feed.sources, feed.kind))
  const unread = $derived(scopeUnread(feed.scope, feed.sources, feed.kind))
  /** Newest or For me on every list; Points as well where a source has them. No choice under In progress. */
  const sortable = $derived(feed.filter !== 'progress')
  const sortLabel = $derived(
    feed.sort === 'forme' ? 'Best for you' : feed.sort === 'points' ? 'Points' : 'Newest',
  )
  const forMe = $derived(feed.sort === 'forme' && feed.filter !== 'progress')
  const sub = $derived.by(() => {
    if (feed.sources.length === 0) return ''
    if (forMe && feed.forMeWaiting > 0) return `Sorting ${feed.forMeWaiting.toLocaleString()} more…`
    return unread > 0 ? `${unread.toLocaleString()} unread` : 'Nothing unread'
  })
  /** Points only mean something on a Hacker News source, so only there can they sort. */
  const canSortByPoints = $derived(isHackerNews(feed.source?.source))
  const anyUnread = $derived(rows.some((s) => !s.read))
  const searching = $derived(feed.query.trim() !== '')
  const caughtUpNote = $derived(
    feed.scope.kind !== 'all'
      ? `Nothing in ${title} is unread.`
      : feed.kind === 'all'
        ? 'Nothing is unread.'
        : `No ${KIND_LABELS[feed.kind].toLowerCase()} are unread.`,
  )
  /** All, under a chip, with nothing of that kind followed: not a caught-up list, an empty one. */
  const noneOfKind = $derived(
    feed.scope.kind === 'all' &&
      feed.kind !== 'all' &&
      !feed.sources.some((s) => isOfKind(s.source, feed.kind)),
  )
  /** What to try when a search finds nothing: Unread and Saved leave a lot out. */
  const searchNote = $derived(
    feed.filter === 'all'
      ? 'Try fewer words.'
      : 'Try fewer words, or choose All to include what you’ve read.',
  )

  /** Ask the network for what is in view: a source, a folder's worth, or everything. */
  function refreshScope(): Promise<unknown> {
    const scope = feed.scope
    if (scope.kind === 'source') {
      return feed.refresh(scope.id)
    } else if (scope.kind === 'folder') {
      const inFolder = feed.folders.find((f) => f.name === scope.name)?.sources ?? []
      return Promise.all(inFolder.map((s) => feed.refresh(s.source.id)))
    }
    return feed.refresh()
  }

  /** The sort's choices, for the bar and for the list's menu. */
  function sortItems(): MenuItem[] {
    return [
      { label: 'Newest', checked: feed.sort === 'newest', run: () => feed.setSort('newest') },
      { label: 'Best for you', checked: feed.sort === 'forme', run: () => feed.setSort('forme') },
      ...(canSortByPoints
        ? [{ label: 'Points', checked: feed.sort === 'points', run: () => feed.setSort('points') }]
        : []),
    ]
  }

  // ── In progress ───────────────────────────────────────────────────────

  // The chip's rows are drawn from the stories the feed store loaded; how far
  // along each is comes from the In progress list, kept current while the chip
  // is on.
  $effect(() => {
    if (feed.filter !== 'progress') return
    void inProgress.load()
    inProgress.watch(true)
    return () => inProgress.watch(false)
  })
  // The record moved on (a story finished on screen, another begun): the rows
  // follow it without a trip to the server.
  $effect(() => {
    void inProgress.items
    untrack(() => feed.refreshProgressRows())
  })
  /** The entry for each story in progress, by story id: one lookup per row. */
  const progressById = $derived.by(() => {
    const byId = new Map<string, InProgress>()
    if (feed.filter !== 'progress') return byId
    for (const entry of inProgress.items) {
      if (entry.what.type === 'story') byId.set(entry.what.id, entry)
    }
    return byId
  })

  function storyTitle(story: Story): string {
    return story.title.trim() || hostOf(story.url) || 'Untitled'
  }

  /** "Source · author · 3 hours ago", or the time or short date under its date heading. */
  function meta(story: Story): string {
    const source = feed.sourceOf(story)
    return [
      ...bylineParts(story, source ? sourceLabel(source.source) : ''),
      sectioned ? rowDate(story.publishedAt) : relativeTime(story.publishedAt),
    ].join(' · ')
  }

  /** The first reason a story is high under For me, for a phone's one line. */
  function whyLine(story: Story): string {
    if (!forMe) return ''
    return feed.interestOf(story.id)?.reasons[0] ?? ''
  }

  function rowKey(row: FeedListRow): string {
    return row.type === 'header' ? `header:${row.key}` : row.story.id
  }

  /** A story row's story. Spelled out rather than read as `row.story` under the
   *  template's `{:else}`, for the reason `MailView.svelte`'s `threadOf` gives:
   *  the type-aware lint cannot carry the `row.type === 'header'` narrowing
   *  into an `{:else}` branch. */
  function storyOf(row: Extract<FeedListRow, { type: 'story' }>): Story {
    return row.story
  }

  // ── What a right-click offers ─────────────────────────────────────────

  /** Open a transcript from a menu; one that is gone is said under the list. */
  async function openFromMenu(file: FileId) {
    if (!(await openTranscript(file))) {
      feed.note = 'That transcript was deleted. Transcribe the episode again.'
    }
  }

  /** The listening half of a story's menu: an episode's play and download, and Up Next for any. */
  function listeningMenu(story: Story): (MenuItem | false)[] {
    const ref: ContentRef = { type: 'story', id: story.id }
    const queued = upnext.isQueued(ref)
    const queueItem: MenuItem = queued
      ? { label: 'Remove from Up Next', icon: 'queue-add', run: () => void upnext.removeFor(ref) }
      : { label: 'Add to Up Next', icon: 'queue-add', run: () => void upnext.add(ref) }
    if (!story.media) {
      // An article: it can be saved as audio, and played once it has been.
      const audio = upnext.workFor({ story: story.id }, 'audio')
      // Only what the vault was last heard to say about the file: a row is not
      // looked up, and a menu is raised by a click, so it asks for the next one.
      const saved = upnext.linkedFile(story.files?.audio) !== null
      void upnext.checkLinks([story.files?.audio])
      return [
        saved && {
          label: player.isPlaying(ref) ? 'Pause audio' : 'Play audio',
          icon: player.isPlaying(ref) ? 'pause' : 'play',
          run: () => playEpisode(story),
        },
        !saved &&
          !story.expired &&
          (audio && audio.state !== 'failed'
            ? { label: workLine(audio), icon: 'volume', disabled: true }
            : {
                label: 'Save as audio',
                icon: 'volume',
                run: () => void upnext.renderAudio(story.id),
              }),
        queueItem,
      ]
    }
    const transcript = upnext.linkedFile(story.files?.transcript)
    void upnext.checkLinks([story.files?.transcript])
    const transcribing = upnext.workFor({ story: story.id }, 'transcript')
    const writing = upnext.workFor({ story: story.id }, 'article')
    const downloaded = !!story.files?.media
    const download = upnext.downloadOf(story.id)
    const running = download?.state === 'downloading' || download?.state === 'waiting'
    const played = !!upnext.progressOf(ref)?.finished
    return [
      downloaded
        ? {
            label: player.isPlaying(ref) ? 'Pause' : 'Play',
            icon: player.isPlaying(ref) ? 'pause' : 'play',
            run: () => playEpisode(story),
          }
        : running
          ? {
              label: 'Cancel download',
              icon: 'close',
              run: () => void upnext.cancelDownload(story.id),
            }
          : { label: 'Download', icon: 'download', run: () => void upnext.download(story.id) },
      queueItem,
      {
        label: played ? 'Mark unplayed' : 'Mark played',
        icon: 'tick',
        run: () => void upnext.markFinished(ref, !played),
      },
      downloaded && {
        label: 'Remove download',
        icon: 'trash',
        run: () => void upnext.removeDownload(story.id),
      },
      SEP,
      transcript
        ? { label: 'Open transcript', icon: 'quote', run: () => void openFromMenu(transcript) }
        : transcribing && transcribing.state !== 'failed'
          ? { label: workLine(transcribing), icon: 'quote', disabled: true }
          : { label: 'Transcribe', icon: 'quote', run: () => void upnext.transcribe(story.id) },
      writing && writing.state !== 'failed'
        ? { label: workLine(writing), icon: 'newspaper', disabled: true }
        : {
            label: 'Read as an article',
            icon: 'newspaper',
            run: () => void upnext.readAsArticle(story),
          },
    ]
  }

  /** "More from this show" and "Less from this show": the checked one, chosen again, is taken back. */
  function leanItems(story: Story): (MenuItem | false)[] {
    const source = feed.sourceOf(story)
    if (!source) return []
    const id = source.source.id
    const podcast = isPodcastSource(source.source)
    const now = feed.leanOf(id)
    return ([1, -1] as const).map((lean) => ({
      label: leanLabel(lean, podcast),
      checked: now === lean,
      run: () => void feed.setLean(id, now === lean ? 0 : lean),
    }))
  }

  function rowMenu(story: Story): MenuItem[] {
    return tidyMenu([
      { label: 'Open', icon: 'newspaper', run: () => void feed.open(story.id) },
      {
        label: story.read ? 'Mark unread' : 'Mark read',
        icon: 'tick',
        run: () => void feed.toggleRead(story.id),
      },
      {
        label: story.saved ? 'Unsave' : 'Save',
        icon: 'star',
        run: () => void feed.toggleSaved(story.id),
      },
      app.canShow('library') && {
        label: 'Add to Library',
        icon: 'book',
        run: () => void feed.addToLibrary(story.id),
      },
      SEP,
      ...listeningMenu(story),
      SEP,
      !!story.url && {
        label: 'Open original',
        icon: 'link',
        run: () => void feed.openOriginal(story.id),
      },
      !!story.discussionUrl && {
        label: 'Open discussion',
        icon: 'link',
        run: () => void feed.openDiscussion(story.id),
      },
      ...leanItems(story),
      SEP,
      // Opens it on its Summary tab and starts one if there is none.
      !story.expired && {
        label: 'Summarize',
        icon: 'sparkle',
        run: () => void feed.summarise(story.id),
      },
      // No question asked: it is one article, and a refresh does not bring it back.
      {
        label: 'Delete',
        icon: 'trash',
        danger: true,
        hint: '#',
        run: () => void feed.deleteStories([story.id], { advance: !phone.on }),
      },
    ])
  }

  /** The column itself, where there is no row under the pointer. */
  function listMenu(): MenuItem[] {
    return tidyMenu([
      { label: 'Refresh', icon: 'refresh', hint: 'R', run: () => void refreshScope() },
      {
        label: 'Mark all read',
        icon: 'tick',
        hint: 'M',
        disabled: !anyUnread,
        run: () => void feed.markAllRead(),
      },
      SEP,
      {
        label: 'Show',
        icon: 'eye',
        items: FEED_FILTERS.map((f) => ({
          label: FILTER_LABELS[f],
          checked: feed.filter === f,
          run: () => void feed.setFilter(f),
        })),
      },
      sortable && { label: 'Sort by', icon: 'layers', items: sortItems() },
    ])
  }

  // ── The list's bar ────────────────────────────────────────────────────
  //
  // Beside a pointer it is drawn over the list, on a phone it is the top bar.

  const listSpec = $derived<ListBarSpec>({
    title,
    detail: feed.refreshing ? 'Refreshing…' : sub || undefined,
    views: FEED_FILTERS.map((f) => ({
      id: f,
      label: FILTER_LABELS[f],
      on: feed.filter === f,
      run: () => void feed.setFilter(f),
    })),
    viewsLabel: 'Show',
    filter: () =>
      FEED_KINDS.map((kind) => ({
        label: KIND_LABELS[kind],
        checked: feed.kind === kind,
        run: () => void feed.setKind(kind),
      })),
    active:
      feed.kind !== 'all'
        ? [{ id: 'kind', label: KIND_LABELS[feed.kind], clear: () => void feed.setKind('all') }]
        : [],
    sort: sortable ? { label: sortLabel, menu: sortItems } : undefined,
    main: {
      id: 'mark-read',
      label: 'Mark all read',
      icon: 'tick',
      disabled: !anyUnread,
      run: () => void feed.markAllRead(),
    },
    // Pulling the list down refreshes it too; the line under the title says
    // so while it goes.
    more: () =>
      tidyMenu([
        alone && { label: 'Overview', icon: 'grid', run: onhome },
        { label: 'Refresh', icon: 'refresh', hint: 'R', run: () => void refreshScope() },
        { label: 'Follow something', icon: 'plus', run: () => feed.openAdd() },
      ]),
  })

  /** A phone's views are behind its title, so the title says which one is
   *  open unless it is the usual one, Unread. The overview is a row of the
   *  same menu. */
  inTopBar(() => {
    const narrowed = feed.filter !== 'unread'
    const named = feed.filter === 'all' ? 'All stories' : FILTER_LABELS[feed.filter]
    const bar = toTopBar(
      narrowed
        ? {
            ...listSpec,
            title: named,
            // The count, or how far sorting has to go, first: a long name is
            // what may be cut.
            detail: feed.refreshing
              ? 'Refreshing…'
              : [sub, title === 'All' ? 'Every source' : title].filter(Boolean).join(' · '),
          }
        : listSpec,
    )
    const views = bar.views
    return {
      ...bar,
      views: () => [{ label: 'Overview', icon: 'grid', run: onhome }, SEP, ...(views?.() ?? [])],
    }
  })
</script>

<section class="list" class:under class:alone style:--tint={feed.accent}>
  <ListBar spec={listSpec} />

  {#if feed.loading && feed.stories.length === 0}
    <Loading label="Loading stories" centred />
  {:else if rows.length === 0}
    <div class="empty-pull" use:pullToRefresh={{ refresh: refreshScope }}>
      {#if searching}
        <EmptyState lead={`Nothing matches “${feed.query.trim()}”.`}>
          {#snippet note()}{searchNote}{/snippet}
        </EmptyState>
      {:else if noneOfKind && feed.kind !== 'all'}
        <EmptyState lead={KIND_NONE[feed.kind]}>
          {#snippet action()}
            {#if feed.kind === 'podcast'}
              <button class="btn" onclick={() => feed.openDirectory('podcasts')}>
                Browse podcasts
              </button>
            {:else}
              <button class="btn" onclick={() => feed.openAdd()}>Follow something</button>
            {/if}
          {/snippet}
        </EmptyState>
      {:else if feed.filter === 'progress'}
        <EmptyState lead="Nothing in progress here.">
          {#snippet note()}
            Episodes, articles and documents you start stay here until you finish.
          {/snippet}
          {#snippet action()}
            <button class="btn" onclick={() => void feed.select({ kind: 'inprogress' })}>
              See all in progress
            </button>
          {/snippet}
        </EmptyState>
      {:else if feed.filter === 'saved'}
        <EmptyState lead="Nothing saved here.">
          {#snippet note()}Save a story to keep it here forever.{/snippet}
        </EmptyState>
      {:else if feed.filter === 'unread'}
        <EmptyState lead="You’re all caught up.">
          {#snippet note()}{caughtUpNote}{/snippet}
          {#snippet action()}
            <button class="btn" onclick={() => void feed.setFilter('all')}>Show everything</button>
          {/snippet}
        </EmptyState>
      {:else}
        <EmptyState lead={feed.refreshing ? 'Fetching stories…' : 'Nothing here yet.'}>
          {#snippet note()}New stories show up after the next refresh.{/snippet}
          {#snippet action()}
            <button class="btn" disabled={feed.refreshing} onclick={() => void refreshScope()}>
              Refresh
            </button>
          {/snippet}
        </EmptyState>
      {/if}
    </div>
  {:else}
    <!-- The scrolling parent `VirtualList` needs: `virtua` watches its
         container's parent for scroll, and `section.list` itself never
         scrolls. -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="scroll story-rows"
      data-key-list
      oncontextmenu={(e) => menu.show(e, listMenu())}
      use:pullToRefresh={{ refresh: refreshScope }}
    >
      <VirtualList
        items={listRows}
        getKey={rowKey}
        selectedId={feed.selected}
        onEndReached={() => void feed.loadMore()}
      >
        {#snippet children(row: FeedListRow)}
          {#if row.type === 'header'}
            <div class="date-section" aria-hidden="true">{row.label}</div>
          {:else}
            {@const story = storyOf(row)}
            {#if phone.on}
              {@const source = feed.sourceOf(story)}
              <StoryRow
                {story}
                source={source?.source}
                name={source ? sourceLabel(source.source) : ''}
                scoped={feed.scope.kind === 'source'}
                read={story.read}
                selected={feed.selected === story.id}
                open={() => void feed.open(story.id)}
                why={whyLine(story)}
                entry={progressById.get(story.id)}
                when={sectioned ? rowDate(story.publishedAt) : undefined}
                menuItems={() => rowMenu(story)}
              />
            {:else}
              {@render storyRow(story)}
            {/if}
          {/if}
        {/snippet}
      </VirtualList>
      {#if feed.next}
        <!-- The scroll cue above only fires on a scroll, and a narrow search
             can leave the column too short to scroll at all. -->
        <button class="load-more" disabled={feed.loading} onclick={() => void feed.loadMore()}>
          {feed.loading ? 'Loading…' : 'Load more'}
        </button>
      {/if}
    </div>
  {/if}

  {#if feed.note}
    <p class="note" role="status">{feed.note}</p>
  {/if}

  {#if !phone.on && !alone}
    <PaneResizer
      cssVar="--feed-list-w"
      storageKey="pane-w:feed-list"
      defaultWidth={380}
      min={270}
      max={640}
    />
  {/if}
</section>

<!-- One story in the list. The unread dot sits in the gutter left of the
     face, where the eye starts; the title is the loud thing, bold while the
     story is unread; and the source, the author and the age sit quietly under
     it, with two lines of what it says.

     An episode adds a line of what is true of it, and the round control at the
     end. That control is beside the row's button and not in it -- a button
     holding a button is not something a browser or a screen reader will
     treat as two -- so the row is wrapped, and the wrapper is what the
     context menu belongs to, so a right-click on the control opens the row's
     menu too. -->
{#snippet storyRow(story: Story)}
  {@const source = feed.sourceOf(story)}
  {@const points = pointsLine(story)}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="cell" oncontextmenu={(e) => menu.show(e, rowMenu(story))}>
    <button
      class="row list-row"
      class:sel={feed.selected === story.id}
      class:unread={!story.read}
      class:episode={!!story.media}
      data-row={story.id}
      onclick={() => void feed.open(story.id)}
    >
      <span class="dot" class:on={!story.read} aria-hidden="true"></span>
      <span class="face">
        {#if source}
          <SourceIcon source={source.source} size={34} />
        {:else}
          <Avatar name={story.author || story.title} size={34} />
        {/if}
      </span>
      <div class="body">
        <div class="line1">
          <span class="title">{storyTitle(story)}</span>
          {#if story.saved}
            <span class="mark saved" title="Saved"><Icon name="star" size={13} filled /></span>
          {/if}
          {#if story.files?.audio}
            <span class="mark" role="img" aria-label="Saved as audio">
              <Icon name="volume" size={13} />
            </span>
          {/if}
        </div>
        <div class="meta">{meta(story)}</div>
        {#if story.media}{@render episodeLine(story)}{/if}
        {#if progressById.has(story.id) && !story.media}
          {@render progressLine(progressById.get(story.id)!)}
        {/if}
        {#if forMe}
          {@const reasons = feed.interestOf(story.id)?.reasons ?? []}
          {#if reasons.length > 0}
            <div class="reasons" aria-label="Why it is here">
              {#each reasons.slice(0, 2) as reason, i (i)}
                <span class="tag" title={reason}>{reason}</span>
              {/each}
            </div>
          {/if}
        {/if}
        {#if story.summary}<p class="summary">{story.summary}</p>{/if}
        {#if points}<div class="points">{points}</div>{/if}
      </div>
    </button>
    {#if story.media}
      <span class="end"><EpisodeActions {story} compact /></span>
    {/if}
  </div>
{/snippet}

<!-- How far along an article or a document is, under the In progress chip: the
     words and a hairline, as an episode's are. An episode shows its own. -->
{#snippet progressLine(entry: InProgress)}
  {@const line = inProgressLine(entry)}
  <div class="facts"><span>{line.label}</span></div>
  {#if line.fraction > 0 && line.fraction < 1}
    <div
      class="bar"
      role="progressbar"
      aria-label="How far along"
      aria-valuemin="0"
      aria-valuemax="100"
      aria-valuenow={Math.round(line.fraction * 100)}
    >
      <span style:width="{line.fraction * 100}%"></span>
    </div>
  {/if}
{/snippet}

<!-- What an episode row says beyond what any story's does: how long, how far
     along, where the file is, and whether it is lined up. A bar only once it
     has been started: an episode with none reads as new. -->
{#snippet episodeLine(story: Story)}
  {@const ref = { type: 'story', id: story.id } as const}
  {@const length = story.media?.durationMs}
  {@const progress = episodeProgress(upnext.progressOf(ref), length)}
  {@const download = upnext.downloadOf(story.id)}
  {@const work = upnext.workFor({ story: story.id })}
  <div class="facts">
    {#if length}<span>{formatDuration(length)}</span>{/if}
    {#if progress}<span class:played={progress.finished}>{progress.label}</span>{/if}
    {#if download}
      <span class:bad={download.state === 'failed'}>{downloadLine(download)}</span>
    {:else if story.files?.media}
      <span class="fact-mark" title="Downloaded">
        <Icon name="download" size={12} />
        <span class="vh">Downloaded</span>
      </span>
    {/if}
    {#if story.files?.transcript}
      <span class="fact-mark" title="Has a transcript">
        <Icon name="quote" size={12} />
        <span class="vh">Has a transcript</span>
      </span>
    {/if}
    {#if work}
      <span class:bad={work.state === 'failed'}>{workLine(work)}</span>
    {/if}
    {#if upnext.isQueued(ref)}
      <span class="fact-mark" title="In Up Next">
        <Icon name="queue-add" size={12} /> Up Next
      </span>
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
  {/if}
{/snippet}

<style>
  .list {
    /* As tall as the stage by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    position: relative;
    /* Its own variable, so a drag here leaves Mail's and the journal's lists
       alone. The fallback is the width it opens at before anything is stored. */
    width: var(--feed-list-w, 380px);
    /* Gives way in a narrow window, so what is open keeps its room. */
    flex: 0 1 auto;
    min-width: 270px;
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--border);
  }
  .list.alone {
    flex: 1;
    border-right: 0;
  }
  .note {
    flex: none;
    margin: 0;
    padding: var(--sp-2) var(--sp-5);
    border-top: 1px solid var(--border);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .load-more {
    width: 100%;
    padding: var(--sp-3);
    text-align: center;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .load-more:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  /* ── Rows ───────────────────────────────────────────────────────── */

  .story-rows {
    flex: 1;
    min-height: 0;
    padding-bottom: var(--sp-2);
  }

  /* The row's button and, for an episode, the control beside it. */
  .cell {
    position: relative;
  }
  .end {
    position: absolute;
    top: 50%;
    right: calc(var(--sp-2) + var(--sp-3));
    translate: 0 -50%;
    display: flex;
  }
  /* Room for the control, so a long title does not run under it. */
  .row.episode {
    padding-right: calc(34px + var(--sp-3) * 2);
  }

  /* Each row is the shared `.list-row` card (app.css's "Lists"); what is
     here is the story row's own layout inside it. */
  .row {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-3) var(--sp-3) var(--sp-3) var(--sp-5);
  }
  /* A date heading over a run of rows, as Mail's list draws one: never a
     button, never focusable, lined up with the row's text. */
  .date-section {
    padding: var(--sp-4) var(--sp-5) var(--sp-1) calc(var(--sp-2) + var(--sp-5));
    font-size: var(--text-xs);
    font-weight: 500;
    color: var(--fg-subtle);
  }

  /* The hairline between rows, starting under the text rather than the face,
     so the column of icons stays one unbroken edge. */
  .row::after {
    content: '';
    position: absolute;
    left: calc(var(--sp-5) + 34px + var(--sp-3));
    right: var(--sp-3);
    bottom: 0;
    height: 1px;
    background: var(--border);
  }
  .row.sel::after,
  .row:hover::after {
    opacity: 0;
  }
  .dot {
    position: absolute;
    left: 8px;
    top: calc(var(--sp-3) + 14px);
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: transparent;
  }
  .dot.on {
    background: var(--accent);
  }
  .face {
    flex: none;
    display: flex;
    margin-top: 2px;
  }

  .body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .line1 {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    min-width: 0;
  }
  .title {
    flex: 1;
    min-width: 0;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    font-size: var(--text-base);
    font-weight: 400;
    line-height: 1.3;
    color: var(--fg);
    overflow-wrap: anywhere;
  }
  .row.unread .title {
    font-weight: 600;
  }
  .mark {
    flex: none;
    display: grid;
    place-items: center;
    margin-top: 2px;
    color: var(--fg-subtle);
  }
  .mark.saved {
    color: var(--star);
  }
  .meta {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .summary {
    margin: 2px 0 0;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    font-size: var(--text-sm);
    line-height: 1.4;
    color: var(--fg-subtle);
    overflow-wrap: anywhere;
  }
  .points {
    margin-top: 2px;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }

  /* An episode's facts, one quiet line that wraps rather than clips. */
  .facts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 var(--sp-3);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .facts .played {
    color: var(--fg-subtle);
  }
  .facts .bad {
    color: var(--danger);
  }
  .fact-mark {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }
  /* How far along: a bar under the facts, in the Feed's own colour. */
  .bar {
    height: 4px;
    margin-top: 3px;
    border-radius: 2px;
    background: var(--border);
    overflow: hidden;
  }
  .bar > span {
    display: block;
    height: 100%;
    background: var(--app-feed);
  }
  /* Why a story is high under For me: one line of words, shortened at the end. */
  .reasons {
    margin-top: 2px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .reasons .tag + .tag::before {
    content: ' · ';
  }
  .reasons .tag {
    display: inline;
    height: auto;
    padding: 0;
    background: none;
    font: inherit;
    color: inherit;
  }
  /* Said to a screen reader, not drawn: the icon beside it is the picture. */
  .vh {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* The list is the whole screen, not a column beside a story, and stays
     where it is -- scrolled to the same row -- while a story is over it. */
  :global([data-phone]) .list {
    width: auto;
    flex: 1;
    min-width: 0;
    border-right: 0;
  }
  :global([data-phone]) .list.under {
    visibility: hidden;
  }

  /* A row: the unread dot in the gutter, and the round control for an
     episode a finger's size at its end. */
  :global([data-phone]) .date-section {
    padding: var(--sp-3) var(--sp-4) var(--sp-1);
  }
  :global([data-phone]) .row {
    padding: var(--sp-3) var(--sp-3) var(--sp-3) var(--sp-5);
  }
  :global([data-phone]) .row.episode {
    padding-right: calc(44px + var(--sp-3) * 2);
  }
  :global([data-phone]) .end {
    right: var(--sp-3);
  }
  /* The assistant button floats over the bottom right: the last row, and the
     episode button at its end, scroll clear of it. */
  :global([data-phone]) .story-rows {
    padding-top: var(--sp-2);
    padding-bottom: var(--fab-clear);
  }
  :global([data-phone]) .load-more {
    min-height: 48px;
  }
  :global([data-phone]) .note {
    padding: var(--sp-2) var(--sp-4);
  }

  /* A finger leaves nothing under it: no highlight stuck to the row last
     pressed or last opened, only the press itself. */
  :global([data-phone]) .row:hover,
  :global([data-phone]) .row.sel {
    background: transparent;
  }
  :global([data-phone]) .row:active {
    background: var(--bg-hover);
  }
  :global([data-phone]) .row.sel::after,
  :global([data-phone]) .row:hover::after {
    opacity: 1;
  }
</style>
