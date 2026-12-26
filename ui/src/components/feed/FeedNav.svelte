<script lang="ts">
  // The Feed app's half of the sidebar: everything you follow, in one flat
  // list.
  //
  // Newsletters, web feeds and shows sit together in the store's order, with
  // no folders and no subtrees -- a show is a row like any other. Folders are
  // still a field of each source (and of an OPML file), but nothing here
  // draws them.
  //
  // The same three menu layers as every other sidebar list: the blank space,
  // a source, and the heading. What a source's menu offers is what has a
  // command behind it; the rest of what can be changed is in its settings.
  //
  // Above the following, four places that are lists of their own and not
  // sources: Up Next, what is lined up to read, hear and watch; In progress,
  // what was started and not finished, wherever it lives; Recommended,
  // what the Feed would pick from everything unread; and History, what has
  // been read, heard and watched, by day.
  //
  // There is one list of what is followed, and two ways to narrow it. A menu
  // on its heading chooses a kind, and with one on All is
  // only that kind's stories: that is the store's, and is remembered on this
  // device. The search field is this sidebar's alone: it finds a row by its
  // name and leaves the stories as they are.
  //
  // "Select" over the list turns the rows into checkboxes, for what is done to
  // many sources at once: unsubscribing from them, or saying newsletters the
  // Feed found are not newsletters -- which it gets wrong often enough to need
  // saying in bulk. A source's own menu asks the same questions about one, in
  // the same words, so one and many behave alike.

  import { onDestroy } from 'svelte'
  import { isMailSender } from '../../lib/feed/automation'
  import { feed, type ClearTarget, type FeedScope } from '../../lib/feed/feed.svelte'
  import {
    FEED_KINDS,
    KIND_LABELS,
    KIND_NONE,
    clearDetail,
    clearTitle,
    isPickable,
    notNewsletterChoices,
    notNewslettersDetail,
    notNewslettersTitle,
    searchSources,
    siteOf,
    isPodcastSource,
    leanLabel,
    sourceLabel,
    unfollowDetail,
    unfollowManyDetail,
    unsubscribeDetail,
    unsubscribeTitle,
    unsubscribeVerb,
  } from '../../lib/feed/feed'
  import { upnext } from '../../lib/feed/upnext.svelte'
  import { inProgress } from '../../lib/feed/inprogress.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import type { TopBarAction } from '../../lib/ui/topbar'
  import { openExternal } from '../../lib/shell/open-external'
  import { phone } from '../../lib/phone/phone.svelte'
  import { sidebar } from '../../lib/shell/sidebar.svelte'
  import type { MailCategory, NewsSource, SourceSummary, UnsubscribeOutcome } from '../../lib/types'
  import ChoiceDialog from '../ui/ChoiceDialog.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import FeedResort from './FeedResort.svelte'
  import Icon from '../ui/Icon.svelte'
  import SideHead from '../ui/sidebar/SideHead.svelte'
  import SidePick from '../ui/sidebar/SidePick.svelte'
  import SidePickRow from '../ui/sidebar/SidePickRow.svelte'
  import SideRow from '../ui/sidebar/SideRow.svelte'
  import SourceIcon from './SourceIcon.svelte'
  import SourceSettings from './SourceSettings.svelte'
  import UnsubscribeResults from '../mail/UnsubscribeResults.svelte'

  let editing = $state<SourceSummary | null>(null)
  let pendingUnfollow = $state<SourceSummary | null>(null)
  /** Sources waiting on the question before they are unsubscribed from. Replaced whole. */
  let pendingUnsubscribe = $state.raw<NewsSource[] | null>(null)
  /** Newsletters waiting on the question before they are said not to be. Replaced whole. */
  let pendingNotNewsletters = $state.raw<NewsSource[] | null>(null)
  /** Articles waiting on the question before they are all deleted. Replaced whole. */
  let pendingClear = $state.raw<ClearTarget | null>(null)
  /** Sources waiting on the question before they are unfollowed together. Replaced whole. */
  let pendingUnfollowMany = $state.raw<NewsSource[] | null>(null)

  // ── Finding a row ─────────────────────────────────────────────────────

  let search = $state('')
  const searching = $derived(search.trim() !== '')
  /** A short list is read at a glance and the top bar's search finds stories;
   *  this field narrows the sidebar's rows, so it appears once there are more
   *  rows than fit. It stays while something is typed, so it cannot vanish
   *  under the cursor as the list shrinks. */
  const LONG_LIST = 8
  const showFind = $derived(searching || feed.sources.length > LONG_LIST)

  /** The rows under the chip, as the search leaves them. */
  const shown = $derived(searchSources(feed.listed, search))

  function findKey(e: KeyboardEvent) {
    if (e.key !== 'Escape' || search === '') return
    // Clears the field and nothing else: the key is not also asked to close
    // whatever is open behind it.
    e.preventDefault()
    e.stopPropagation()
    search = ''
  }

  // ── What the rows show ────────────────────────────────────────────────

  /** Is this the place the list is showing? */
  function isScope(scope: FeedScope): boolean {
    const now = feed.scope
    if (scope.kind === 'source') return now.kind === 'source' && now.id === scope.id
    return now.kind === scope.kind
  }

  function rowTitle(summary: SourceSummary): string {
    const name = sourceLabel(summary.source)
    const state = summary.source.paused ? ' (paused)' : ''
    return summary.unread > 0 ? `${name}${state}, ${summary.unread} unread` : `${name}${state}`
  }

  const upNextCount = $derived(upnext.items.length)
  /** Shown once read: a count of nothing is not drawn, and one still loading is not a zero. */
  const progressCount = $derived(inProgress.loaded ? inProgress.items.length : 0)

  // ── Picking several ───────────────────────────────────────────────────

  /** Anything listed that could be picked: the Newsletters source alone is nothing to pick. */
  const canPick = $derived(feed.listed.some((s) => isPickable(s.source)))

  /** The rows the "all" box picks: what the chip and the search leave. */
  const pickableShown = $derived(shown.filter((s) => isPickable(s.source)).map((s) => s.source.id))
  const allShownPicked = $derived(
    pickableShown.length > 0 && pickableShown.every((id) => feed.checkedSources.has(id)),
  )
  const someShownPicked = $derived(pickableShown.some((id) => feed.checkedSources.has(id)))

  /** What is picked, in the sidebar's order, and what can be done to all of it. */
  const picked = $derived(feed.checkedSummaries.map((s) => s.source))
  /** Only one sender's newsletter can be said not to be one. */
  const allNewsletters = $derived(picked.length > 0 && picked.every((s) => isMailSender(s)))
  /** Any newsletter among them can be read again; a feed among them says it cannot be sorted. */
  const anyNewsletter = $derived(picked.some((s) => isMailSender(s)))
  /** Unsubscribing already only unfollows when nothing picked is a newsletter, so one button does. */
  const unfollowApart = $derived(unsubscribeVerb(picked) === 'Unsubscribe')

  const pickActions = $derived.by((): TopBarAction[] => {
    const actions: TopBarAction[] = [
      {
        id: 'unsubscribe',
        label: `${unsubscribeVerb(picked)}…`,
        icon: unfollowApart ? 'mail-x' : 'minus',
        run: () => (pendingUnsubscribe = picked),
      },
      {
        id: 'sort',
        label: 'Sort again…',
        icon: 'sparkle',
        tucked: !anyNewsletter,
        disabled: !anyNewsletter,
        run: () => feed.openResort(picked.map((s) => s.id)),
      },
      {
        id: 'not-newsletters',
        label: 'Not newsletters…',
        row: {
          label: 'Not newsletters…',
          hint: allNewsletters ? undefined : 'Newsletters only',
        },
        icon: 'inbox',
        tucked: true,
        disabled: !allNewsletters,
        run: () => (pendingNotNewsletters = picked),
      },
      {
        id: 'delete-stories',
        label: 'Delete stories…',
        icon: 'trash',
        danger: true,
        run: () => (pendingClear = feed.clearTargetForPicked()),
      },
    ]
    if (unfollowApart) {
      actions.push({
        id: 'unfollow',
        label: 'Unfollow only…',
        icon: 'minus',
        tucked: true,
        run: () => (pendingUnfollowMany = picked),
      })
    }
    return actions
  })

  function toggleSelecting() {
    if (feed.selecting) feed.stopSelecting()
    else feed.startSelecting()
  }

  function pickAll() {
    if (allShownPicked) feed.clearChecked()
    else feed.checkAllShown(pickableShown)
  }

  function unsubscribe(sources: readonly NewsSource[]) {
    pendingUnsubscribe = null
    void feed.unsubscribeSources(sources.map((s) => s.id))
  }

  function notNewsletters(sources: readonly NewsSource[], category: MailCategory | null) {
    pendingNotNewsletters = null
    void feed.markNotNewsletters(
      sources.map((s) => s.id),
      category,
    )
  }

  function clearArticles(target: ClearTarget) {
    pendingClear = null
    void feed.clearStories(target)
  }

  function unfollowMany(sources: readonly NewsSource[]) {
    pendingUnfollowMany = null
    void feed.unfollowSources(sources.map((s) => s.id))
  }

  // Leaving the Feed is leaving what was being picked in it.
  onDestroy(() => feed.stopSelecting())

  // ── What a right-click offers ─────────────────────────────────────────

  /**
   * Mark everything in `scope` read.
   *
   * By opening it first: "mark all read" is the store's verb for what is in
   * view, and a menu that quietly marked a list you cannot see would be one
   * you could not trust. The Saved chip is stepped off, because "all read" on
   * a source that is showing only its starred stories would mark those and
   * say it had done the lot.
   */
  async function markScopeRead(scope: FeedScope) {
    await feed.select(scope)
    if (feed.filter === 'saved') await feed.setFilter('unread')
    await feed.markAllRead()
  }

  /** "More from this show" and "Less from this show". */
  function leanItems(summary: SourceSummary): MenuItem[] {
    const id = summary.source.id
    const podcast = isPodcastSource(summary.source)
    const now = feed.leanOf(id)
    return ([1, -1] as const).map((lean) => ({
      label: leanLabel(lean, podcast),
      checked: now === lean,
      run: () => void feed.setLean(id, now === lean ? 0 : lean),
    }))
  }

  function sourceMenu(summary: SourceSummary): MenuItem[] {
    const source = summary.source
    const id = source.id
    const site = siteOf(source)
    const letter = isMailSender(source)
    const found = letter && source.found === true
    const web = source.kind.type === 'web'
    const show = isPodcastSource(source)
    return tidyMenu([
      { label: 'Refresh', icon: 'refresh', run: () => void feed.refresh(id) },
      {
        label: 'Mark all read',
        icon: 'tick',
        disabled: summary.unread === 0,
        hint: summary.unread > 0 ? String(summary.unread) : undefined,
        run: () => void markScopeRead({ kind: 'source', id }),
      },
      SEP,
      // What the For me order leans on, besides what is finished: choosing the
      // one that is ticked takes it back.
      ...leanItems(summary),
      SEP,
      { label: 'Source settings…', icon: 'settings', run: () => (editing = summary) },
      site !== '' && { label: 'Open site', icon: 'globe', run: () => void openExternal(site) },
      web && {
        label: show ? 'Show as a blog or site' : 'Show as a podcast',
        icon: show ? 'newspaper' : 'podcast',
        run: () => void feed.setPodcastKind(id, !show),
      },
      SEP,
      // Reads a few of its issues with the decision model, for the one answer a
      // newsletter can be wrong about: what it is.
      letter && {
        label: 'Check if it’s a newsletter…',
        icon: 'sparkle',
        run: () => feed.openResort([id]),
      },
      summary.total > 0 && {
        label: 'Delete all stories…',
        icon: 'trash',
        danger: true,
        run: () => (pendingClear = feed.clearTargetFor({ kind: 'source', id })),
      },
      letter && {
        label: 'Unsubscribe…',
        icon: 'mail',
        run: () => (pendingUnsubscribe = [source]),
      },
      // A newsletter the Feed found was never followed, so there is nothing to
      // unfollow: what is said is that it is not one, and it is not found again
      // -- the same question "Not newsletters…" asks of several.
      found && {
        label: 'Not a newsletter…',
        icon: 'trash',
        danger: true,
        run: () => (pendingNotNewsletters = [source]),
      },
      !found && {
        label: 'Unfollow…',
        icon: 'trash',
        danger: true,
        run: () => (pendingUnfollow = summary),
      },
    ])
  }

  /** Which kind of feed is listed: rows of the heading's ⋯ and of its chip. */
  function kindMenu(): MenuItem[] {
    return FEED_KINDS.map((kind) => ({
      label: KIND_LABELS[kind],
      checked: feed.kind === kind,
      run: () => void feed.setKind(kind),
    }))
  }

  /** What the heading's ⋯ holds: which kind of feed is listed, where to find
   *  another, and picking several to act on. */
  function followingMenu(): MenuItem[] {
    return tidyMenu([
      { kind: 'heading', label: 'Show' },
      ...kindMenu(),
      SEP,
      {
        label: 'Browse podcasts and feeds…',
        icon: 'compass',
        run: () => {
          // A phone's drawer goes with the choice it was opened for.
          if (phone.on) sidebar.hide()
          feed.openDirectory()
        },
      },
      canPick &&
        !feed.selecting && { label: 'Select sources', icon: 'check', run: toggleSelecting },
    ])
  }

  /** The blank space, and the heading: nothing in either is about one source. */
  function navMenu(): MenuItem[] {
    // What the list on screen holds, which is what "all articles" means there.
    const here = feed.clearTargetFor(feed.scope)
    const clearable = !!here && here.articles > 0
    return tidyMenu([
      { label: 'Follow something…', icon: 'plus', run: () => feed.openAdd() },
      { label: 'Browse podcasts and feeds…', icon: 'compass', run: () => feed.openDirectory() },
      feed.sources.length > 0 && {
        label: 'Refresh everything',
        icon: 'refresh',
        run: () => void feed.refresh(),
      },
      feed.unreadTotal > 0 && {
        label: 'Mark all read',
        icon: 'tick',
        hint: String(feed.unreadTotal),
        run: () => void markScopeRead({ kind: 'all' }),
      },
      clearable && {
        label: 'Delete all stories…',
        icon: 'trash',
        danger: true,
        run: () => (pendingClear = feed.clearTargetFor(feed.scope)),
      },
      (canPick || feed.selecting) && SEP,
      (canPick || feed.selecting) && {
        label: feed.selecting ? 'Done selecting' : 'Select sources',
        icon: 'check',
        run: toggleSelecting,
      },
    ])
  }
</script>

<nav class="scroll side-nav" oncontextmenu={(e: MouseEvent) => menu.show(e, navMenu())}>
  {#if showFind}
    <input
      class="field find"
      type="search"
      bind:value={search}
      placeholder="Filter sources"
      aria-label="Filter sources"
      spellcheck="false"
      autocomplete="off"
      onkeydown={findKey}
    />
  {/if}

  <SideRow
    label="All"
    icon="newspaper"
    selected={isScope({ kind: 'all' })}
    title={feed.unreadTotal > 0 ? `All, ${feed.unreadTotal} unread` : 'All'}
    count={feed.unreadTotal > 0 ? feed.unreadTotal : null}
    strong
    onclick={() => void feed.select({ kind: 'all' })}
  />

  <SideRow
    label="Up Next"
    icon="play"
    selected={isScope({ kind: 'upnext' })}
    title={upNextCount > 0 ? `Up Next, ${upNextCount} queued` : 'Up Next'}
    count={upNextCount > 0 ? upNextCount : null}
    onclick={() => void feed.select({ kind: 'upnext' })}
  />

  <SideRow
    label="In progress"
    icon="hourglass"
    selected={isScope({ kind: 'inprogress' })}
    title={progressCount > 0 ? `In progress, ${progressCount} started` : 'Started and not finished'}
    count={progressCount > 0 ? progressCount : null}
    onclick={() => void feed.select({ kind: 'inprogress' })}
  />

  <SideRow
    label="Recommended"
    icon="sparkle"
    selected={isScope({ kind: 'recommended' })}
    title="Recommended"
    onclick={() => void feed.select({ kind: 'recommended' })}
  />

  <SideRow
    label="History"
    icon="clock"
    selected={isScope({ kind: 'history' })}
    title="What you’ve read, played and watched"
    onclick={() => void feed.select({ kind: 'history' })}
  />

  <SideHead
    label="Following"
    add={feed.selecting
      ? undefined
      : {
          label: 'Follow something',
          run: () => {
            if (phone.on) sidebar.hide()
            feed.openAdd()
          },
        }}
  >
    <!-- What All and the rows are narrowed to, in words while it is, and
         "Done" while sources are being picked: both put it back. Done stands
         last, where the + was, over what is done to the ones picked. -->
    {#if !feed.selecting && feed.kind !== 'all'}
      <button
        class="side-pick"
        aria-label="Show: {KIND_LABELS[feed.kind]}"
        aria-haspopup="menu"
        onclick={(e) => (menu.at ? menu.close() : menu.show(e, kindMenu()))}
      >
        {KIND_LABELS[feed.kind]}
      </button>
    {/if}
    <button
      class="side-add"
      aria-label="More for what you follow"
      aria-haspopup="menu"
      onclick={(e) => (menu.at ? menu.close() : menu.show(e, followingMenu()))}
    >
      <Icon name="more" size={15} />
    </button>
    {#if feed.selecting}
      <button class="side-pick" title="Done selecting" onclick={toggleSelecting}>Done</button>
    {/if}
  </SideHead>

  {#if feed.selecting}
    <SidePick
      label="Selected sources"
      count={picked.length}
      all={allShownPicked}
      some={someShownPicked}
      disabled={pickableShown.length === 0}
      onall={pickAll}
      actions={pickActions}
    />
  {/if}

  {#snippet sourceRow(summary: SourceSummary)}
    {#if feed.selecting && isPickable(summary.source)}
      <SidePickRow
        label={sourceLabel(summary.source)}
        picked={feed.checkedSources.has(summary.source.id)}
        also={{ paused: summary.source.paused }}
        title={rowTitle(summary)}
        ontoggle={() => feed.toggleSource(summary.source.id)}
        oncontextmenu={(e: MouseEvent) => menu.show(e, sourceMenu(summary))}
      >
        {#snippet leading()}
          <span class="side-icon"><SourceIcon source={summary.source} size={18} /></span>
        {/snippet}
        {#if summary.unread > 0}<span class="side-count">{summary.unread}</span>{/if}
      </SidePickRow>
    {:else}
      <SideRow
        label={sourceLabel(summary.source)}
        selected={isScope({ kind: 'source', id: summary.source.id })}
        also={{ paused: summary.source.paused }}
        title={rowTitle(summary)}
        onclick={() => void feed.select({ kind: 'source', id: summary.source.id })}
        oncontextmenu={(e: MouseEvent) => menu.show(e, sourceMenu(summary))}
      >
        {#snippet leading()}
          <span class="side-icon"><SourceIcon source={summary.source} size={18} /></span>
        {/snippet}
        {#if summary.lastError}
          <!-- Not the red of an alarm: a source that failed to refresh still has
               every story it already fetched, and is readable. -->
          <span
            class="side-dot"
            style:--dot="var(--danger)"
            role="img"
            aria-label="Couldn’t refresh: {summary.lastError}"
          ></span>
        {/if}
        {#if summary.unread > 0}<span class="side-count">{summary.unread}</span>{/if}
      </SideRow>
    {/if}
  {/snippet}

  {#if shown.length === 0}
    <p class="hint">
      {#if searching}
        No sources match “{search.trim()}”.
      {:else if feed.kind === 'all'}
        Nothing followed yet. Press + to follow a site or show.
      {:else}
        {KIND_NONE[feed.kind]}
      {/if}
    </p>
  {/if}

  {#each shown as summary (summary.source.id)}
    {@render sourceRow(summary)}
  {/each}
</nav>

{#if editing}
  <SourceSettings source={editing.source} onclose={() => (editing = null)} />
{/if}

{#if pendingUnfollow}
  <ConfirmDialog
    title={'Unfollow “' + sourceLabel(pendingUnfollow.source) + '”?'}
    detail={unfollowDetail(pendingUnfollow.source)}
    confirmLabel="Unfollow"
    onconfirm={() => {
      const doomed = pendingUnfollow
      pendingUnfollow = null
      if (doomed) void feed.deleteSource(doomed.source.id)
    }}
    oncancel={() => (pendingUnfollow = null)}
  />
{/if}

{#if pendingUnsubscribe}
  {@const doomed = pendingUnsubscribe}
  <!-- Not drawn as a danger: nothing is lost that Mail does not keep, and a
       sender who is asked is the point. -->
  <ConfirmDialog
    title={unsubscribeTitle(doomed)}
    detail={unsubscribeDetail(doomed)}
    confirmLabel={unsubscribeVerb(doomed)}
    danger={false}
    onconfirm={() => unsubscribe(doomed)}
    oncancel={() => (pendingUnsubscribe = null)}
  />
{/if}

{#if pendingNotNewsletters}
  {@const doomed = pendingNotNewsletters}
  <!-- Where their emails go is the answer: out of Mail's Newsletters, or
       left where they are. The service remembers each was said not to be
       one, so it is not found again. -->
  <ChoiceDialog
    title={notNewslettersTitle(doomed.map((s) => sourceLabel(s)))}
    detail={notNewslettersDetail(doomed.length)}
    options={notNewsletterChoices(doomed.length).map((choice) => ({
      label: choice.label,
      run: () => notNewsletters(doomed, choice.category),
    }))}
    oncancel={() => (pendingNotNewsletters = null)}
  />
{/if}

{#if pendingClear}
  {@const target = pendingClear}
  <ConfirmDialog
    title={clearTitle(target.names, target.label)}
    detail={clearDetail(target.articles, target.letters)}
    confirmLabel="Delete stories"
    onconfirm={() => clearArticles(target)}
    oncancel={() => (pendingClear = null)}
  />
{/if}

{#if pendingUnfollowMany}
  {@const doomed = pendingUnfollowMany}
  <ConfirmDialog
    title={doomed.length === 1 ? 'Unfollow 1 source?' : `Unfollow ${doomed.length} sources?`}
    detail={unfollowManyDetail(doomed)}
    confirmLabel="Unfollow"
    onconfirm={() => unfollowMany(doomed)}
    oncancel={() => (pendingUnfollowMany = null)}
  />
{/if}

{#if feed.resort}
  <FeedResort ids={feed.resort} />
{/if}

{#if feed.unsubscribeResults}
  <UnsubscribeResults
    outcomes={feed.unsubscribeResults}
    send={(o: UnsubscribeOutcome) => feed.sendUnsubscribe(o)}
    onclose={() => feed.dismissUnsubscribeResults()}
  />
{/if}

<style>
  /* The rows, headings and counts are the shared sidebar's -- see app.css's
     "Sidebars". What is the Feed's own: a source that is paused. */

  /* The shared field, one row high like the rows it finds. */
  .find {
    height: var(--side-row-h);
    margin-bottom: var(--sp-2);
    font-size: var(--text-sm);
  }

  /* Paused is quiet, not gone: it can still be opened, refreshed by hand and
     read. */
  .side-nav :global(.side-row.paused) {
    color: var(--fg-subtle);
  }

  .hint {
    padding: var(--sp-3);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
</style>
