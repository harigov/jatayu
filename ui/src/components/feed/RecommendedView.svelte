<script lang="ts">
  // Recommended: what the Feed would pick from everything unread, best first.
  //
  // The same two panes as every list in the Feed -- a column of stories and the
  // one being read beside it, which `FeedView` supplies -- but the column is
  // not newest-first and is not the sidebar's source: it is whatever the
  // ranking put at the top, from every source, with the reasons it did. Each
  // reason is a question of Sam's own (Settings → Feed) that the story
  // answered yes to, said in his words, so a recommendation is never "because
  // the model said so".
  //
  // A story here is opened in place and marked read the way any story is, and
  // the row keeps its place in the column until the list is asked for again --
  // a row that left the moment it was read would take the next one up under
  // the pointer. What leaves it is putting it in Up Next, which is what the
  // button at the row's end is: the service does not recommend what is already
  // lined up.
  //
  // Under it, when the Feed has noticed something about what was finished and
  // what was dropped, a phrase it would like to rank by, one at a time: it
  // says what it was drawn from, and is added (it becomes a criterion) or
  // turned down for good. How much each counts is for Settings.
  //
  // The line under the heading says how the order was made, and when it is
  // only newest-first -- no criteria, or no model to judge with -- says that
  // and where to put it right, because a list that looks ranked and is not
  // would be a quiet lie.

  import { onMount } from 'svelte'
  import { feed } from '../../lib/feed/feed.svelte'
  import { bylineParts, rankingNote, sourceLabel } from '../../lib/feed/feed'
  import { relativeTime, plural } from '../../lib/format'
  import { episodeProgress, formatDuration } from '../../lib/player/podcast'
  import { panels } from '../../lib/ui/panels.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { upnext } from '../../lib/feed/upnext.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import type { Recommendation } from '../../lib/types'
  import Avatar from '../ui/Avatar.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import EpisodeActions from './EpisodeActions.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import Loading from '../ui/Loading.svelte'
  import { toTopBar, type ListBarSpec } from '../../lib/ui/list-bar'
  import PaneResizer from '../ui/PaneResizer.svelte'
  import SourceIcon from './SourceIcon.svelte'
  import StoryRow from './StoryRow.svelte'

  /** A phone shows a story, or the Feed's home (`onhome`), over the list,
   *  which stays as it was beneath it. `alone` is a window too narrow to
   *  keep the home beside it, where the list has the width. */
  let {
    under = false,
    alone = false,
    onhome,
  }: { under?: boolean; alone?: boolean; onhome: () => void } = $props()

  onMount(() => {
    void upnext.loadRecommended()
    // The criteria are what the note under the heading is checked against.
    void upnext.loadSettings()
  })

  const recs = $derived(upnext.recommended)
  const ranking = $derived(rankingNote(upnext.ranking, upnext.settings))
  const suggestion = $derived(upnext.settings?.suggestions?.[0] ?? null)
  /** Where the note's own words lead: settings can put these right. */
  const fixable = $derived(
    ranking?.kind === 'off' || ranking?.kind === 'criteria' || ranking?.kind === 'judge',
  )

  function open(rec: Recommendation) {
    void feed.open(rec.story.id)
  }

  function storyTitle(rec: Recommendation): string {
    return rec.story.title.trim() || 'Untitled'
  }

  /** "Source · author · 3 hours ago". */
  function meta(rec: Recommendation): string {
    const found = feed.sourceOf(rec.story)
    const name = rec.sourceTitle.trim() || (found ? sourceLabel(found.source) : '')
    return [...bylineParts(rec.story, name), relativeTime(rec.story.publishedAt)].join(' · ')
  }

  /** -1 to 1 as a percentage: 50 is "neither". */
  const match = (score: number) => Math.round(Math.min(1, Math.max(0, (score + 1) / 2)) * 100)

  // How many reasons a row has room to show; the rest are counted.
  const REASONS = 1

  function toggleQueued(rec: Recommendation) {
    const ref = { type: 'story', id: rec.story.id } as const
    if (upnext.isQueued(ref)) void upnext.removeFor(ref)
    else void upnext.add(ref)
  }

  /** The first reason, and how many more there are: a phone's row has one line for it. */
  function why(rec: Recommendation): string {
    const [first, ...more] = rec.reasons
    if (!first) return ''
    return more.length > 0 ? `${first} +${more.length}` : first
  }

  /** What a long press on a phone's row offers: what swiping it does, and the rest. */
  function rowMenu(rec: Recommendation): MenuItem[] {
    const story = rec.story
    const ref = { type: 'story', id: story.id } as const
    const queued = upnext.isQueued(ref)
    return tidyMenu([
      { label: 'Open', icon: 'newspaper', run: () => open(rec) },
      {
        label: rec.story.read ? 'Mark unread' : 'Mark read',
        icon: 'tick',
        run: () => void feed.toggleRead(story.id),
      },
      {
        label: story.saved ? 'Unsave' : 'Save',
        icon: 'star',
        run: () => void feed.toggleSaved(story.id),
      },
      {
        label: queued ? 'Remove from Up Next' : 'Add to Up Next',
        icon: 'queue-add',
        run: () => toggleQueued(rec),
      },
      SEP,
      !!story.url && {
        label: 'Open original',
        icon: 'link',
        run: () => void feed.openOriginal(story.id),
      },
    ])
  }

  // ── The keyboard ──────────────────────────────────────────────────────
  //
  // The arrow keys walk the rows; Enter, which a button already takes, opens.
  // `j` and `k` are the Feed's own for the list `feed` holds, which this is
  // not, so the arrows are what is offered here.

  let rows = $state<HTMLElement | null>(null)

  function rowKeys(e: KeyboardEvent) {
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return
    const all = [...(rows?.querySelectorAll<HTMLElement>('.row') ?? [])]
    const at = all.indexOf(e.target as HTMLElement)
    if (at < 0) return
    e.preventDefault()
    all[at + (e.key === 'ArrowUp' ? -1 : 1)]?.focus()
  }

  const listSpec = $derived<ListBarSpec>({
    title: 'Recommended',
    detail: upnext.recommendedLoading
      ? 'Looking…'
      : recs.length > 0
        ? plural(recs.length, 'story', 'stories')
        : undefined,
    // Pulling the list down looks again on a phone; this is the other way.
    actions: [
      {
        id: 'refresh',
        label: upnext.recommendedLoading ? 'Refreshing' : 'Refresh',
        icon: 'refresh',
        busy: upnext.recommendedLoading,
        run: () => void upnext.loadRecommended(),
      },
    ],
    more: alone ? () => [{ label: 'Overview', icon: 'grid', run: onhome }] : undefined,
  })

  /** The overview is a row of the title's menu on a phone, as on the other lists. */
  inTopBar(() => ({
    ...toTopBar(listSpec),
    views: () => [{ label: 'Overview', icon: 'grid', run: onhome }],
  }))
</script>

<section class="list" class:under class:alone style:--tint={feed.accent}>
  <ListBar spec={listSpec} />

  {#if ranking}
    <p class="ranking" class:problem={ranking.kind === 'problem'} role="status">
      {ranking.text}
      {#if fixable}
        <button class="link" onclick={() => panels.openSettings('feed')}>Settings → Feed</button>.
      {/if}
    </p>
  {/if}

  {#if suggestion}
    <div class="suggestion">
      <span class="spark" aria-hidden="true"><Icon name="sparkle" size={14} /></span>
      <span class="suggestion-words">
        <span class="suggestion-text">{suggestion.text}</span>
        <span class="suggestion-why">{suggestion.because || 'Suggested from what you finish.'}</span
        >
      </span>
      <IconButton
        icon="tick"
        label="Add “{suggestion.text}” to your interests"
        onclick={() => void upnext.answerSuggestion(suggestion.id, true)}
      />
      <IconButton
        icon="close"
        label="Never suggest “{suggestion.text}” again"
        onclick={() => void upnext.answerSuggestion(suggestion.id, false)}
      />
    </div>
  {/if}

  {#if upnext.recommendedLoading && recs.length === 0}
    <Loading label="Looking…" centred />
  {:else if recs.length === 0}
    <div class="empty-pull" use:pullToRefresh={{ refresh: () => upnext.loadRecommended() }}>
      <EmptyState lead="Nothing to recommend.">
        {#snippet note()}
          Picks from your unread stories show here. Follow a few more sources.
        {/snippet}
        {#snippet action()}
          <button class="btn" onclick={() => feed.openDirectory()}>
            Browse podcasts and feeds
          </button>
        {/snippet}
      </EmptyState>
    </div>
  {:else}
    <!-- The scrolling parent the rows need; `section.list` itself never scrolls. -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="scroll story-rows"
      bind:this={rows}
      onkeydown={rowKeys}
      use:pullToRefresh={{ refresh: () => upnext.loadRecommended() }}
    >
      {#each recs as rec (rec.story.id)}
        {#if phone.on}
          {@const found = feed.sourceOf(rec.story)}
          <StoryRow
            story={rec.story}
            source={found?.source}
            name={rec.sourceTitle.trim() || (found ? sourceLabel(found.source) : '')}
            read={rec.story.read}
            selected={feed.selected === rec.story.id}
            why={why(rec)}
            canDelete={false}
            open={() => open(rec)}
            menuItems={() => rowMenu(rec)}
          />
        {:else}
          {@render recRow(rec)}
        {/if}
      {/each}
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

<!-- One recommendation. Laid out as a story's row is -- the unread dot, the
     source's mark, a loud title, a quiet line, two lines of what it says -- so
     that moving between this column and any other is not learning a second
     list. What is its own: the reasons it is here, in words, and at
     its end the controls, beside the row's button and not in it (a button
     holding a button is not two buttons to a screen reader). -->
{#snippet recRow(rec: Recommendation)}
  {@const story = rec.story}
  {@const source = feed.sourceOf(story)}
  {@const ref = { type: 'story', id: story.id } as const}
  {@const queued = upnext.isQueued(ref)}
  {@const reasons = rec.reasons}
  {@const length = story.media?.durationMs}
  {@const progress = story.media ? episodeProgress(upnext.progressOf(ref), length) : null}
  <div class="cell">
    <button
      class="row list-row"
      class:sel={feed.selected === story.id}
      class:unread={!rec.story.read}
      onclick={() => open(rec)}
    >
      <span class="dot" class:on={!rec.story.read} aria-hidden="true"></span>
      <span class="face">
        {#if source}
          <SourceIcon source={source.source} size={34} />
        {:else}
          <Avatar name={rec.sourceTitle || story.title} size={34} />
        {/if}
      </span>
      <div class="body">
        <div class="line1">
          <span class="title">{storyTitle(rec)}</span>
        </div>
        <div class="meta">
          <span class="byline">{meta(rec)}</span>
          {#if rec.score !== null && rec.score !== undefined}
            <span class="match" title="How well this story matches your interests"
              >· {match(rec.score)}% match</span
            >
          {/if}
        </div>
        {#if story.media}
          <div class="facts">
            {#if length}<span>{formatDuration(length)}</span>{/if}
            {#if progress}<span>{progress.label}</span>{/if}
            {#if story.files?.media}
              <span class="fact-mark" title="Downloaded">
                <Icon name="download" size={12} />
                <span class="vh">Downloaded</span>
              </span>
            {/if}
          </div>
        {/if}
        {#if reasons.length > 0}
          <div class="reasons" aria-label="Why this?">
            {#each reasons.slice(0, REASONS) as reason, i (i)}
              <span class="tag" title={reason}>{reason}</span>
            {/each}
            {#if reasons.length > REASONS}
              <span class="tag more" title={reasons.slice(REASONS).join('\n')}>
                +{reasons.length - REASONS}
              </span>
            {/if}
          </div>
        {/if}
        {#if story.summary}<p class="summary">{story.summary}</p>{/if}
      </div>
    </button>
    <span class="end">
      {#if story.media}<EpisodeActions {story} compact />{/if}
      <button
        class="round"
        class:on={queued}
        aria-pressed={queued}
        aria-label={queued ? 'Remove from Up Next' : 'Add to Up Next'}
        onclick={() => toggleQueued(rec)}
      >
        <Icon name={queued ? 'tick' : 'queue-add'} size={15} />
      </button>
    </span>
  </div>
{/snippet}

<style>
  .list {
    /* As tall as the stage by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    position: relative;
    /* The Feed's list width, shared with `StoryList`: dragging it in one is
       dragging it in both, and the column does not jump between them. */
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
  /* How the order was made: one quiet paragraph, in the danger colour only
     when something is wrong and not merely missing. */
  .ranking {
    flex: none;
    margin: 0;
    padding: 0 var(--sp-5) var(--sp-3);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }
  /* What the Feed would like to rank by: one row, the phrase over what it was
     drawn from, and its two answers at the end. */
  .suggestion {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin: 0 var(--sp-4) var(--sp-2);
  }
  .spark {
    flex: none;
    display: grid;
    color: var(--wing-ink);
  }
  .suggestion-words {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .suggestion-text {
    color: var(--fg);
    font-size: var(--text-sm);
    overflow-wrap: anywhere;
  }
  .suggestion-why {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .ranking.problem {
    color: var(--danger);
  }
  .link {
    color: var(--accent);
    text-decoration: underline;
  }

  .note {
    flex: none;
    margin: 0;
    padding: var(--sp-2) var(--sp-5);
    border-top: 1px solid var(--border);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }

  /* ── Rows ───────────────────────────────────────────────────────── */

  .story-rows {
    flex: 1;
    min-height: 0;
    padding-bottom: var(--sp-2);
  }
  .cell {
    position: relative;
  }
  .row {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    /* Room at the end for the controls. */
    padding: var(--sp-3) calc(34px + var(--sp-3) * 2) var(--sp-3) var(--sp-5);
  }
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
  .meta {
    display: flex;
    gap: var(--sp-1);
    white-space: nowrap;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  /* The byline gives way, so the match is always read. */
  .byline {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .match {
    flex: none;
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 var(--sp-3);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .fact-mark {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }
  .reasons {
    margin-top: 2px;
    min-width: 0;
    overflow-wrap: anywhere;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  /* A reason is a question somebody wrote: the first is shown whole, and the
     rest are counted and listed in the tooltip. */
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

  /* The controls at the row's end: play or get an episode, and Up Next. */
  .end {
    position: absolute;
    top: 50%;
    right: calc(var(--sp-2) + var(--sp-3));
    translate: 0 -50%;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }
  .round {
    position: relative;
    display: grid;
    place-items: center;
    flex: none;
    width: 34px;
    height: 34px;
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
  .round.on {
    background: var(--bg-active);
    color: var(--fg);
  }

  .vh {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* The list is the whole screen, not a column beside a story, and stays
     where it is while a story is over it. */
  :global([data-phone]) .list {
    width: auto;
    flex: 1;
    min-width: 0;
    border-right: 0;
  }
  :global([data-phone]) .list.under {
    visibility: hidden;
  }
  /* The last row clears the floating assistant button. */
  :global([data-phone]) .story-rows {
    padding-top: var(--sp-2);
    padding-bottom: var(--fab-clear);
  }
  :global([data-phone]) .ranking {
    padding: var(--sp-3) var(--sp-4) var(--sp-1);
  }
  :global([data-phone]) .note {
    padding: var(--sp-2) var(--sp-4);
  }
</style>
