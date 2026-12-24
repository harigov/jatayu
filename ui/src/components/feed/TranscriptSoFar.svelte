<!--
  An episode's transcript while it is being made: what has been heard so far,
  growing as it is, so that nobody has to wait for the end of an episode to read
  its beginning.

  It is begun from where the episode was being listened to, when somebody was
  partway through (`news::transcribe`), so there may be two parts, with what has
  not been heard yet between them. The words are text, never markup; the
  finished transcript is the document its tab shows after.
-->
<script lang="ts">
  import { untrack } from 'svelte'
  import { api } from '../../lib/api'
  import { player } from '../../lib/player/player.svelte'
  import { formatDuration } from '../../lib/player/podcast'
  import { upnext } from '../../lib/feed/upnext.svelte'
  import type { Story, HeardPart } from '../../lib/types'

  let {
    story,
  }: {
    story: Pick<Story, 'id'>
  } = $props()

  let parts = $state.raw<HeardPart[]>([])
  let read: Story['id'] | null = null
  let loads = 0

  $effect(() => {
    const id = story.id
    // Read again each time the list of work is, which is every second while
    // there is any. How far it has got will not do: it is not known of a
    // recording that does not say how long it is.
    void upnext.work
    const mine = ++loads
    untrack(() => {
      if (read !== id) parts = []
      read = id
    })
    api
      .transcriptSoFar(id)
      .then((got) => {
        if (mine === loads) parts = got
      })
      // It is asked for again in a moment, and what is on screen still stands.
      .catch(() => {})
  })

  /** The episode is the one in the player, so a time can be gone to. */
  const playing = $derived(player.isCurrent({ type: 'story', id: story.id }))

  function jump(at: number) {
    player.seek(at)
    if (!player.playing) player.resume()
  }
</script>

{#if parts.length > 0}
  <div class="so-far card">
    {#each parts as part, i (part.fromMs)}
      {#if i === 0 && part.fromMs > 0}
        <p class="gap">Started near where you are listening. The beginning comes after.</p>
      {:else if i > 0}
        <p class="gap">Still to be transcribed, up to {formatDuration(part.fromMs)}.</p>
      {/if}
      {#each part.paragraphs as paragraph (paragraph.startMs)}
        <p>
          {#if playing}
            <button
              class="at"
              aria-label="Play from {formatDuration(paragraph.startMs)}"
              onclick={() => jump(paragraph.startMs)}>{formatDuration(paragraph.startMs)}</button
            >
          {:else}
            <span class="at">{formatDuration(paragraph.startMs)}</span>
          {/if}
          {paragraph.text}
        </p>
      {/each}
    {/each}
  </div>
{/if}

<style>
  .so-far {
    padding: var(--sp-4) var(--sp-5);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--bg);
    font-size: var(--text-base);
    line-height: 1.6;
    overflow-wrap: anywhere;
  }
  p {
    margin: 0 0 var(--sp-4);
  }
  p:last-child {
    margin-bottom: 0;
  }
  .at {
    display: inline;
    margin-right: var(--sp-1);
    font-size: var(--text-xs);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--fg-faint);
  }
  button.at {
    color: var(--accent);
  }
  button.at:hover {
    text-decoration: underline;
  }
  .gap {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
</style>
