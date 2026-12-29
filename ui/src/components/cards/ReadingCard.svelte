<script lang="ts">
  // The Feed's unread, and the few stories to open first.

  import { plural, relativeTime } from '../../lib/format'
  import { overview } from '../../lib/overview/overview.svelte'
  import { app } from '../../lib/state.svelte'
  import { feed } from '../../lib/feed/feed.svelte'
  import { folderUnread, topStories } from '../../lib/feed/feed'
  import type { Widget } from '../../lib/boards/dashboard'
  import type { Story } from '../../lib/types'
  import RankTable from '../ui/RankTable.svelte'
  import StatTile from '../ui/StatTile.svelte'
  import { rowsInRank } from '../../lib/cards/rows'
  import { handedOver } from '../../lib/shell/handed-over'

  const { widget }: { widget: Widget } = $props()

  /** Rows a ranked card draws: a short list half-width, a longer one across. */
  const rankRows = $derived(rowsInRank(widget.size))

  // ── Reading ──────────────────────────────────────────────────────────
  //
  // The Feed's unread, read from the sources and the newest twenty unread
  // stories the Overview fetched when the card went on the page. The counts are
  // the sidebar's own; the three stories are picked from the twenty -- Hacker
  // News by points, everything else newest first -- see `topStories`.

  const readingTotal = $derived(overview.newsSources.reduce((n, s) => n + s.unread, 0))

  const readingFolders = $derived(folderUnread(overview.newsSources))

  /** A folder table says nothing when everything is unfiled: it would be the total again. */
  const showFolders = $derived(
    readingFolders.length > 1 || (readingFolders.length === 1 && readingFolders[0]!.name !== ''),
  )

  const readingTop = $derived(topStories(overview.newsStories, overview.newsSources))

  const readingWaiting = $derived(
    !app.supportsNews
      ? 'The Feed isn’t available on this device.'
      : overview.loading
        ? 'Looking at what is unread…'
        : 'Follow a source in the Feed and its unread stories show here.',
  )

  const folderRows = $derived(
    readingFolders.map((f) => ({
      id: f.name || 'unfiled',
      name: f.label,
      value: f.unread,
      cells: [f.unread.toLocaleString()],
      onpick: () => void openFeedFolder(f.name),
      pickLabel: `Open ${f.label} in the Feed`,
    })),
  )

  /** What goes beside a story's title: its points on Hacker News, else how long ago. */
  function readingMeta(story: Story): string {
    return story.score !== null && story.score !== undefined
      ? `▲ ${story.score.toLocaleString()}`
      : relativeTime(story.publishedAt)
  }

  async function openFeedFolder(name: string) {
    if (handedOver('feed', `scope:${JSON.stringify({ kind: 'folder', name })}`)) return
    if (!(await app.goTo('feed'))) return
    await feed.select({ kind: 'folder', name })
  }

  /** Open the Feed on a story. The view starts its store as it mounts. */
  async function openStory(id: string) {
    if (handedOver('feed', `story:${id}`)) return
    if (!(await app.goTo('feed'))) return
    await feed.open(id)
  }
</script>

{#snippet total()}
  <StatTile
    value={readingTotal.toLocaleString()}
    note={readingTotal > 0
      ? `unread in ${plural(overview.newsSources.length, 'source')}`
      : 'unread: you’re all caught up'}
  />
{/snippet}

<!-- ── Reading ───────────────────────────────────────────────────── -->
{#if overview.newsSources.length === 0}
  <p class="dim">{readingWaiting}</p>
{:else}
  <!-- Wrapped only with something under it: alone, the figure has to stay the
       card's own child to be centred and set large by the frame. -->
  {#if showFolders || readingTop.length > 0}
    <div class="lead">{@render total()}</div>
  {:else}
    {@render total()}
  {/if}
  {#if showFolders}
    <RankTable
      head="Folder"
      columns={['Unread']}
      rows={folderRows}
      limit={rankRows}
      empty="Nothing unread."
    />
  {/if}
  {#if readingTop.length > 0}
    <ul class="plain top-stories">
      {#each readingTop as story (story.id)}
        <li>
          <button class="notelink" onclick={() => void openStory(story.id)}>
            <span class="nname">{story.title || 'Untitled'}</span>
            <span class="meta">{readingMeta(story)}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
{/if}

<style>
  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .lead {
    --figure-size: var(--text-3xl);
    margin-bottom: var(--sp-3);
  }

  .plain {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* A story's title over its points or its age. */
  .notelink {
    display: flex;
    flex-direction: column;
    gap: 1px;
    /* Wider than its column by the padding, so the words stand on the card's
       own margins. */
    width: calc(100% + var(--sp-2) * 2);
    padding: 6px var(--sp-2);
    margin: 0 calc(var(--sp-2) * -1);
    border-radius: var(--radius);
    text-align: left;
    font-size: var(--text-base);
  }
  .notelink:hover {
    background: var(--bg-hover);
  }
  /* The stories under the folder table, set apart from it the way a footnote
     is from a figure. */
  .top-stories {
    margin-top: var(--sp-3);
  }
  .nname {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
    font-weight: 500;
  }
  .meta {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }

  /* A phone: what a card lists is a thing to press, and a pointer's target is
     not a fingertip's. */
  :global([data-phone]) .notelink {
    min-height: 40px;
  }
</style>
