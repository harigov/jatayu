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
  // it off the list without the thing itself being touched.
  //
  // The bar's search narrows the list by title and source. The list is the
  // store's and is kept current while this page is on screen.
  // See docs/plans/feed-in-progress.md.

  import { onMount } from 'svelte'
  import { feed } from '../lib/feed.svelte'
  import { IN_PROGRESS_ICONS, inProgressKind, inProgressLine } from '../lib/feed'
  import { plural, relativeTime } from '../lib/format'
  import type { IconName } from '../lib/icons'
  import { inProgress } from '../lib/inprogress.svelte'
  import { menu } from '../lib/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../lib/menu'
  import { phone } from '../lib/phone.svelte'
  import { pullToRefresh } from '../lib/pull-refresh'
  import { inTopBar } from '../lib/topbar.svelte'
  import type { InProgress } from '../lib/types'
  import EmptyState from './EmptyState.svelte'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'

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

  function raise(e: MouseEvent, entry: InProgress) {
    if (menu.at) return menu.close()
    menu.show(e, menuFor(entry))
  }

  // A phone's header is its top bar.
  inTopBar(() => ({ title: 'In progress', detail: sub }))
</script>

<main class="page" style:--tint={feed.accent}>
  <!-- A phone has these in its top bar: `inTopBar`, above. -->
  {#if !phone.on}
    <div class="top">
      <div class="pane-titles">
        <span class="pane-title">In progress</span>
        {#if sub}<span class="pane-sub">{sub}</span>{/if}
      </div>
    </div>
  {/if}

  {#if inProgress.loading && !inProgress.loaded}
    <Loading label="Loading what you are partway through" centred />
  {:else if inProgress.items.length === 0}
    <EmptyState lead="Nothing partway through.">
      {#snippet icon()}<Icon name="hourglass" size={30} weight={1.3} />{/snippet}
      {#snippet note()}
        What you start reading, listening to or watching — in the Feed, in Files or on a shelf —
        waits here until you finish it.
      {/snippet}
    </EmptyState>
  {:else if entries.length === 0}
    <EmptyState lead={`Nothing matches “${feed.query.trim()}”.`}>
      {#snippet note()}Try fewer words, or the name of the show or the site.{/snippet}
    </EmptyState>
  {:else}
    <div class="scroll body" use:pullToRefresh={{ refresh: () => inProgress.load() }}>
      <ul class="records">
        {#each entries as entry (key(entry))}
          {@const line = inProgressLine(entry)}
          {@const kind = inProgressKind(entry)}
          <li class="entry list-row" oncontextmenu={(e) => menu.show(e, menuFor(entry))}>
            <span class="mode" title={kind} role="img" aria-label={kind}>
              <Icon name={IN_PROGRESS_ICONS[kind]} size={18} />
            </span>

            <div class="text">
              <button class="title" title="Resume" onclick={() => resume(entry)}>
                {titleOf(entry)}
              </button>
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
            </div>

            <div class="controls">
              <button
                class="small"
                title="More"
                aria-label="More about “{titleOf(entry)}”"
                onclick={(e) => raise(e, entry)}
              >
                <Icon name="more" size={15} />
              </button>
              <button
                class="round"
                title="Resume"
                aria-label="Resume “{titleOf(entry)}”"
                onclick={() => resume(entry)}
              >
                <Icon name={resumeIcon(entry)} size={14} filled={resumeIcon(entry) === 'play'} />
              </button>
            </div>
          </li>
        {/each}
      </ul>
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
  .top {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: var(--header-h);
    padding: var(--sp-2) var(--sp-5) var(--sp-1);
    flex: none;
  }

  .body {
    flex: 1;
    min-height: 0;
    padding: var(--sp-2) 0 var(--sp-6);
  }
  :global([data-phone]) .body {
    padding-bottom: var(--fab-clear);
  }
  /* A measure to read the list at: a title across a wide window is a long way
     from the buttons that belong to it. */
  .records {
    max-width: 780px;
    margin: 0 auto;
    padding: 0;
    list-style: none;
  }

  /* The shared `.list-row` card; what is here is the row's own layout. */
  .entry {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-3);
    cursor: default;
  }
  .mode {
    flex: none;
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    border-radius: var(--radius);
    background: var(--bg-sunken);
    color: var(--fg-muted);
  }

  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .title {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    width: fit-content;
    max-width: 100%;
    text-align: left;
    font-size: var(--text-base);
    font-weight: 620;
    line-height: 1.3;
    color: var(--fg);
    overflow-wrap: anywhere;
  }
  .title:hover {
    color: var(--accent);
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
    height: 3px;
    border-radius: 2px;
    background: var(--border);
    overflow: hidden;
  }
  .bar > span {
    display: block;
    height: 100%;
    background: var(--accent);
  }

  .controls {
    flex: none;
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .round {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    margin-right: var(--sp-1);
    border: 1px solid var(--border-strong);
    border-radius: 50%;
    background: var(--bg-raised);
    color: var(--fg-muted);
    transition:
      background var(--fast) var(--ease),
      color var(--fast) var(--ease);
  }
  .round:hover {
    background: var(--accent);
    border-color: transparent;
    color: var(--fg-on-accent);
  }
  /* The row's small control: quiet until the row is under the pointer or
     holds focus, and never out of the tab order. */
  .small {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    color: var(--fg-faint);
    opacity: 0.55;
    transition:
      background var(--fast) var(--ease),
      color var(--fast) var(--ease),
      opacity var(--fast) var(--ease);
  }
  .entry:hover .small,
  .entry:focus-within .small {
    opacity: 1;
  }
  .small:hover {
    background: var(--bg-hover);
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

  /* A phone: the small control is always at full strength -- there is no
     pointer to bring it up -- and each control is a finger's size. */
  :global([data-phone]) .page {
    min-width: 0;
  }
  :global([data-phone]) .title {
    padding: 7px 0;
  }
  :global([data-phone]) .small {
    width: 44px;
    height: 44px;
    opacity: 1;
  }
  :global([data-phone]) .round {
    width: 44px;
    height: 44px;
  }
</style>
