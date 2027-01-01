<!--
  The show notes of the episode that is playing, in the player beside its
  topics and Up Next: what it is about, who is in it, the links it mentions, and
  the times it names, each a button that goes there.

  Its words, drawn by this app and not the document they came in: see
  `lib/player/show-notes.ts` for why, and for what is let through. The whole
  document, with its pictures, is the episode's pane in the Feed.

  A list of its own that scrolls, like the topics; on a phone, a stretch of the
  sheet.
-->
<script lang="ts">
  import { untrack } from 'svelte'
  import { api } from '../../lib/api'
  import { feed } from '../../lib/feed/feed.svelte'
  import { player } from '../../lib/player/player.svelte'
  import { formatDuration } from '../../lib/player/podcast'
  import { notesOf, type Block } from '../../lib/player/show-notes'
  import type { StoryId } from '../../lib/types'
  import EmptyState from '../ui/EmptyState.svelte'
  import Loading from '../ui/Loading.svelte'

  let { story }: { story: StoryId } = $props()

  let html = $state<string | null>(null)
  let failed = $state(false)
  /** Counts loads, so one overtaken by another episode is ignored when it lands. */
  let loads = 0

  async function load(id: StoryId) {
    const mine = ++loads
    html = null
    failed = false
    const got = await api
      .story(id)
      .then((found) => feed.loadBody(found, 'notes'))
      .catch(() => null)
    if (mine !== loads) return
    html = got?.html ?? null
    failed = got === null
  }

  $effect(() => {
    const id = story
    void feed.bodyStamp(id)
    untrack(() => void load(id))
  })

  const length = $derived(player.durationMs || player.current?.durationMs || 0)
  const blocks = $derived<Block[]>(html === null ? [] : notesOf(html, length))

  /** Go there, and play: pressing a time is wanting to hear it. */
  function jump(at: number) {
    player.seek(at)
    if (!player.playing) player.resume()
  }
</script>

<!-- Scrolled from the keyboard as well, having nothing in it that must take focus. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div class="player-notes scroll" tabindex="0" role="region" aria-label="Show notes">
  {#if failed}
    <p class="hint">
      Couldn’t load the show notes.
      <button class="link" onclick={() => void load(story)}>Try again</button>
    </p>
  {:else if html === null}
    <Loading label="Loading the show notes" />
  {:else if blocks.length === 0}
    <EmptyState lead="This episode has no show notes." centred={false} />
  {:else}
    {#each blocks as block, i (i)}
      {#snippet words()}
        {#each block.runs as run, n (n)}
          {#if run.at !== undefined}
            <button
              class="time"
              aria-label="Play from {formatDuration(run.at)}"
              onclick={() => jump(run.at!)}>{run.text}</button
            >
          {:else if run.href}
            <a href={run.href} target="_blank" rel="noopener noreferrer">{run.text}</a>
          {:else if run.strong}
            <strong>{run.text}</strong>
          {:else}
            {run.text}
          {/if}
        {/each}
      {/snippet}
      {#if block.kind === 'heading'}
        <h4>{@render words()}</h4>
      {:else if block.kind === 'item'}
        <p class="item" style:--depth={block.depth}>
          <span class="mark" aria-hidden="true">{block.mark}</span>
          <span>{@render words()}</span>
        </p>
      {:else}
        <p>{@render words()}</p>
      {/if}
    {/each}
  {/if}
</div>

<style>
  /* The rest of the panel's column, scrolling on its own. */
  .player-notes {
    flex: 1;
    min-height: 0;
    padding: var(--sp-2) var(--sp-4) var(--sp-4);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-muted);
    overflow-wrap: anywhere;
  }
  .player-notes:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  p,
  h4 {
    margin: 0 0 var(--sp-3);
    white-space: pre-line;
  }
  h4 {
    margin-top: var(--sp-4);
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--fg);
  }
  h4:first-child {
    margin-top: 0;
  }
  .item {
    display: flex;
    gap: var(--sp-2);
    margin-bottom: var(--sp-1);
    padding-left: calc((var(--depth) - 1) * var(--sp-4));
  }
  .mark {
    flex: none;
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  strong {
    font-weight: 600;
    color: var(--fg);
  }
  a {
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 0.18em;
  }
  .time {
    display: inline;
    padding: 0 2px;
    border-radius: var(--radius-sm);
    color: var(--accent);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .time:hover {
    background: var(--bg-hover);
  }
  .link {
    color: var(--accent);
    text-decoration: underline;
  }

  /* Part of the sheet, which scrolls whole, in the size a phone reads at. */
  :global([data-phone]) .player-notes {
    flex: none;
    min-height: 0;
    overflow: visible;
    font-size: var(--text-base);
  }
  :global([data-phone]) h4 {
    font-size: var(--text-base);
  }
  /* A finger's height, without moving the lines apart. */
  :global([data-phone]) .time {
    padding: 10px var(--sp-1);
    margin: -10px calc(-1 * var(--sp-1));
  }
</style>
