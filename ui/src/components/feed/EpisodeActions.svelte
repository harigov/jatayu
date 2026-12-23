<script lang="ts">
  // What can be done with a story as something to hear or watch, in a list.
  //
  // In the story list a row is already a button, so what it holds beside the
  // row is only the one round control a podcast app puts at the end of every
  // episode -- play, pause, or the way to get the file -- and everything else
  // is in the row's menu (`compact`). In the open story the same things --
  // play, download, Up Next, played, listen -- are in the action pane
  // (`StoryView.svelte`), and what is drawn here is only how far a download
  // has got, which is a status and not a button.
  //
  // An episode plays from the files folder and never from the network (see
  // `player.svelte.ts`), so "play" is only offered once the file is there;
  // until then the one control is "download", turning into its own progress
  // while it runs, which is also how it is cancelled. Nothing here decides
  // what the player does next: it is asked to play, and it reports back
  // through the same stores everything else reads.

  import { playEpisode } from '../../lib/player/episodes'
  import { player } from '../../lib/player/player.svelte'
  import { downloadLine, downloadPercent } from '../../lib/player/podcast'
  import type { ContentRef, Story } from '../../lib/types'
  import { upnext } from '../../lib/feed/upnext.svelte'
  import Icon from '../ui/Icon.svelte'

  let { story, compact = false }: { story: Story; compact?: boolean } = $props()

  const ref = $derived<ContentRef>({ type: 'story', id: story.id })
  const isEpisode = $derived(!!story.media)
  const downloaded = $derived(!!story.files?.media)

  const status = $derived(upnext.downloadOf(story.id))
  const running = $derived(status?.state === 'downloading' || status?.state === 'waiting')
  const failed = $derived(status?.state === 'failed')
  const pct = $derived(downloadPercent(status))

  const progress = $derived(upnext.progressOf(ref))
  /** Something to resume from: begun, and not finished. */
  const started = $derived(!!progress && !progress.finished && (progress.positionMs ?? 0) > 0)

  const current = $derived(player.isCurrent(ref))
  const playing = $derived(player.isPlaying(ref))

  /** "Play", "Pause", or "Resume" for one that was left part way. */
  const playWord = $derived(playing ? 'Pause' : current || started ? 'Resume' : 'Play')

  /** The round control's one press: play it, get it, or stop getting it. */
  function primary() {
    if (downloaded) playEpisode(story)
    else if (running) void upnext.cancelDownload(story.id)
    else void upnext.download(story.id)
  }

  /** What the round control is, for the eye that cannot see its picture. */
  const primaryLabel = $derived(
    downloaded
      ? playWord
      : running
        ? `${downloadLine(status)}. Cancel the download`
        : failed
          ? `Download failed${status?.error ? `: ${status.error}` : ''}. Try again`
          : 'Download',
  )
</script>

{#if compact}
  {#if isEpisode}
    <button
      class="round"
      class:go={downloaded}
      class:now={playing}
      class:ring={running}
      class:failed
      style:--pct={pct ?? 0}
      aria-label={primaryLabel}
      aria-busy={running}
      onclick={primary}
    >
      {#if downloaded}
        <Icon name={playing ? 'pause' : 'play'} size={15} filled />
      {:else if running}
        <Icon name="close" size={13} />
      {:else}
        <Icon name="download" size={15} />
      {/if}
    </button>
  {/if}
{:else if running}
  <span class="status" role="status">
    <span class="spin"><Icon name="download" size={15} /></span>
    {downloadLine(status)}
  </span>
{/if}

<style>
  .status {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  /* The arrow breathes while the file is coming; stopped outright under
     reduced motion, where the words beside it still say it is going. */
  .spin {
    display: grid;
    animation: breathe 1.4s ease-in-out infinite;
  }
  @keyframes breathe {
    50% {
      opacity: 0.35;
    }
  }

  /* The round control at the end of a row. 34px, the face's own size, so it
     sits level with the icon at the other end. */
  .round {
    position: relative;
    display: grid;
    place-items: center;
    flex: none;
    width: 34px;
    height: 34px;
    border: 1px solid var(--border-strong);
    border-radius: 50%;
    background: var(--bg-raised);
    color: var(--fg-muted);
    transition:
      background var(--fast) var(--ease),
      color var(--fast) var(--ease),
      border-color var(--fast) var(--ease);
  }
  .round:hover {
    color: var(--fg);
    border-color: var(--fg-faint);
  }
  .round.go {
    border-color: transparent;
    background: var(--accent);
    color: var(--fg-on-accent);
  }
  .round.go:hover {
    background: var(--accent-hover);
    color: var(--fg-on-accent);
  }
  .round.failed {
    border-color: var(--danger);
    color: var(--danger);
  }
  /* The download's progress as a ring around the cross that stops it: a
     conic fill, with a disc over its middle. Cheap, and one element. */
  .round.ring {
    border: 0;
    background: conic-gradient(var(--accent) calc(var(--pct) * 1%), var(--border-strong) 0);
  }
  .round.ring::before {
    content: '';
    position: absolute;
    inset: 3px;
    border-radius: 50%;
    background: var(--bg-raised);
  }
  .round.ring :global(svg) {
    position: relative;
  }

  /* At the end of a phone's row the control is an outline, like the one
     beside it in a podcast app's list, and only the episode that is playing
     is filled: a column of filled discs is the loudest thing on the screen.
     Its reach is wider than it is drawn, for a finger. */
  :global([data-phone]) .round {
    width: 34px;
    height: 34px;
  }
  :global([data-phone]) .round::after {
    content: '';
    position: absolute;
    inset: -6px;
  }
  :global([data-phone]) .round.go:not(.now) {
    border-color: var(--border-strong);
    background: transparent;
    color: var(--fg-muted);
  }
</style>
