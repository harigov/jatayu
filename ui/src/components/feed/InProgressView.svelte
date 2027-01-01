<script lang="ts">
  // In progress: everything somebody has started and not finished, most
  // recently touched first, wherever it lives.
  //
  // A page of its own, whole width, as History and Up Next are. An episode or
  // an article from the Feed, a recording or a document in Files and a book on
  // a shelf stand here the same way, and what differs is only what Resume does:
  // play it from its place, open it at its place, or open it on its shelf --
  // `inProgress.resume` decides, and this page only asks. A row says how far
  // along it is and how much is left, so a person can choose by how long it
  // will take.
  //
  // What a row can do besides: be shown in the Feed, where it lives among its
  // source's stories (a story only, and one the Feed no longer holds is said
  // under the page, not silently ignored), or be marked finished, which takes
  // it off the list without the thing itself being touched. On a phone a swipe
  // marks it finished too.
  //
  // The bar's search narrows the list by title and source. The list is the
  // store's and is kept current while this page is on screen.
  // See docs/plans/feed-in-progress.md.

  import { onMount } from 'svelte'
  import { feed } from '../../lib/feed/feed.svelte'
  import { IN_PROGRESS_ICONS, inProgressKind, inProgressLine } from '../../lib/feed/feed'
  import { plural, relativeTime } from '../../lib/format'
  import type { IconName } from '../../lib/icons'
  import { inProgress } from '../../lib/feed/inprogress.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { phone } from '../../lib/phone/phone.svelte'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import type { SwipeAction } from '../../lib/ui/swipe'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import type { InProgress } from '../../lib/types'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Loading from '../ui/Loading.svelte'
  import PaneHeader from '../ui/PaneHeader.svelte'
  import SwipeRow from '../ui/SwipeRow.svelte'
  import MediaRow from './MediaRow.svelte'

  // While this page is on screen a change to what is read, heard or kept reads
  // the list again; the first read is the Feed's own, made when it opened.
  onMount(() => {
    void inProgress.load()
    inProgress.watch(true)
    return () => inProgress.watch(false)
  })

  const query = $derived(feed.query.trim().toLowerCase())
  const entries = $derived(
    query === ''
      ? inProgress.items
      : inProgress.items.filter(
          (e) => e.title.toLowerCase().includes(query) || e.source.toLowerCase().includes(query),
        ),
  )
  const sub = $derived.by(() => {
    if (inProgress.items.length === 0) return ''
    const count = plural(entries.length, 'item')
    return query ? `${count} match` : count
  })

  // ── What each row says ────────────────────────────────────────────────

  function titleOf(entry: InProgress): string {
    return entry.title.trim() || 'Untitled'
  }

  function key(entry: InProgress): string {
    return `${entry.what.type}:${entry.what.id}`
  }

  /** "The Daily · 3 hours ago". */
  function meta(entry: InProgress): string {
    return [entry.source.trim(), relativeTime(entry.lastAt)].filter(Boolean).join(' · ')
  }

  /** The round button's mark: play for what is heard or watched, a page for what is read. */
  function resumeIcon(entry: InProgress): IconName {
    // A shelf item only opens in the Library, so it is not offered as play.
    if (entry.what.type === 'item') return 'book'
    if (entry.mode !== 'read') return 'play'
    return inProgressKind(entry) === 'book' ? 'book' : 'newspaper'
  }

  // ── Doing things ──────────────────────────────────────────────────────

  /** Said under the page when a story could not be shown: the Feed no longer has it. */
  let gone = $state<string | null>(null)

  function resume(entry: InProgress) {
    gone = null
    void inProgress.resume(entry)
  }

  async function show(entry: InProgress) {
    gone = null
    if (entry.what.type !== 'story') return
    if (!(await feed.reveal(entry.what.id))) {
      gone = `“${titleOf(entry)}” is no longer in the Feed.`
    }
  }

  function menuFor(entry: InProgress): MenuItem[] {
    return tidyMenu([
      { label: 'Resume', icon: resumeIcon(entry), run: () => resume(entry) },
      entry.what.type === 'story' && {
        label: 'Show in Feed',
        icon: 'rss',
        run: () => void show(entry),
      },
      SEP,
      { label: 'Mark finished', icon: 'tick', run: () => void inProgress.markFinished(entry) },
    ])
  }

  /** A phone's swipe to the right: the menu's own row. */
  function finish(entry: InProgress): SwipeAction[] {
    return [
      {
        label: 'Mark finished',
        icon: 'tick',
        color: 'var(--success)',
        goes: true,
        run: () => inProgress.markFinished(entry),
      },
    ]
  }

  function raise(e: MouseEvent, entry: InProgress) {
    if (menu.at) return menu.close()
    menu.show(e, menuFor(entry))
  }

  // A phone's header is its top bar.
  inTopBar(() => ({ title: 'In progress', detail: sub }))
</script>

<main class="page column-page" style:--tint={feed.accent}>
  <!-- A phone has these in its top bar: `inTopBar`, above. -->
  {#if !phone.on}
    <PaneHeader title="In progress" {sub} />
  {/if}

  {#if inProgress.loading && !inProgress.loaded}
    <Loading label="Loading…" centred />
  {:else if inProgress.items.length === 0}
    <div class="empty-pull" use:pullToRefresh={{ refresh: () => inProgress.load() }}>
      <EmptyState lead="Nothing in progress.">
        {#snippet note()}
          Anything you start reading, playing or watching waits here until you finish.
        {/snippet}
      </EmptyState>
    </div>
  {:else if entries.length === 0}
    <div class="empty-pull" use:pullToRefresh={{ refresh: () => inProgress.load() }}>
      <EmptyState lead={`Nothing matches “${feed.query.trim()}”.`}>
        {#snippet note()}Try fewer words, or the name of the show or the site.{/snippet}
      </EmptyState>
    </div>
  {:else}
    <div class="scroll body" use:pullToRefresh={{ refresh: () => inProgress.load() }}>
      <div class="page-column">
        <ul class="records hung-rows">
          {#each entries as entry (key(entry))}
            {@const line = inProgressLine(entry)}
            {@const kind = inProgressKind(entry)}
            <SwipeRow toRight={() => finish(entry)}>
              <MediaRow
                icon={IN_PROGRESS_ICONS[kind]}
                {kind}
                title={titleOf(entry)}
                tip={titleOf(entry)}
                onopen={() => resume(entry)}
                oncontextmenu={(e: MouseEvent) => menu.show(e, menuFor(entry))}
              >
                {#snippet under()}
                  <div class="meta">{meta(entry)}</div>
                  <div class="meta">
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
                    {#if line.label}<span>{line.label}</span>{/if}
                  </div>
                {/snippet}
                {#snippet controls()}
                  <IconButton
                    icon="more"
                    label="More about “{titleOf(entry)}”"
                    size="small"
                    menu
                    onclick={(e: MouseEvent) => raise(e, entry)}
                  />
                  <button
                    class="round"
                    aria-label="Resume “{titleOf(entry)}”"
                    onclick={() => resume(entry)}
                  >
                    <Icon
                      name={resumeIcon(entry)}
                      size={14}
                      filled={resumeIcon(entry) === 'play'}
                    />
                  </button>
                {/snippet}
              </MediaRow>
            </SwipeRow>
          {/each}
        </ul>
      </div>
    </div>
  {/if}

  {#if gone}
    <p class="note" role="status">{gone}</p>
  {/if}
</main>

<style>
  .page {
    /* As tall as the stage by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    flex: 1;
    min-width: 360px;
    display: flex;
    flex-direction: column;
  }

  .body {
    flex: 1;
    min-height: 0;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 var(--sp-2);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .bar {
    flex: 0 1 160px;
    height: 4px;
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

  .note {
    flex: none;
    margin: 0;
    padding: var(--sp-2) var(--sp-5);
    border-top: 1px solid var(--border);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }

  /* A phone: each control is a finger's size. */
  :global([data-phone]) .page {
    min-width: 0;
  }
  /* The swipe box stands between a row and `.hung-rows`, which sizes it. */
  :global([data-phone]) .records :global(.entry) {
    width: 100%;
    margin-inline: 0;
    padding-right: var(--hang);
  }
  :global([data-phone]) .records :global(.controls .icon-button) {
    width: 44px;
    height: 44px;
  }
  :global([data-phone]) .round {
    width: 44px;
    height: 44px;
  }
</style>
