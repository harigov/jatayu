<script lang="ts">
  // A video, played where it is: one the assistant put in the conversation,
  // or one somebody linked to in a note, a task or an event.
  //
  // Until Play is pressed this is a picture out of the vault, and nobody has
  // been asked for anything. Pressing it puts the player in the picture's
  // place: a page of the app's, holding one of the website's, holding
  // YouTube's own (see `playerUrl`). The frame may run the player and open a
  // video's page on YouTube when that is clicked, and may not navigate this
  // window.

  import { tick } from 'svelte'
  import { mediaUrl } from '../../lib/api'
  import { video } from '../../lib/help/video.svelte'
  import { appLock } from '../../lib/phone/applock.svelte'
  import { player } from '../../lib/player/player.svelte'
  import { openExternal } from '../../lib/shell/open-external'
  import type { LinkCard } from '../../lib/types'
  import { lengthOf, PAUSE, playerUrl } from '../../lib/video/player-page'
  import { dictation } from '../../lib/voice/dictation.svelte'
  import { voice } from '../../lib/voice/voice.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'

  let { link, alone = false }: { link: LinkCard; alone?: boolean } = $props()

  const src = $derived(playerUrl(link.video))
  const length = $derived(lengthOf(link.video))

  let playing = $state(false)
  let card = $state<HTMLElement>()
  let frame = $state<HTMLIFrameElement>()
  let still = $state<HTMLButtonElement>()

  /** The player is there to be told things. */
  let loaded = false

  /** Quiet. A player still on its way hears nothing, and would begin when it
   *  arrived, so it is sent back: the picture and its Play button return. */
  function pause() {
    if (loaded) frame?.contentWindow?.postMessage(PAUSE, '*')
    else playing = false
  }

  async function play() {
    // A conversation out loud is over, and so is dictation: the microphone
    // would hear the video as the person. Whatever else is being heard is
    // paused, another video too.
    if (voice.active) void voice.stop()
    if (dictation.active) dictation.stop()
    video.pause()
    player.makeWayForVideo()
    loaded = false
    playing = true
    // The button that had the keyboard is gone; the player takes it, so that
    // Space pauses. It is larger than the picture was, so its top may now be
    // out of sight.
    await tick()
    frame?.focus({ preventScroll: true })
    requestAnimationFrame(() => card?.scrollIntoView({ block: 'nearest' }))
  }

  async function close() {
    playing = false
    await tick()
    still?.focus()
  }

  // Quiet while somebody talks to Jatayu or another video plays, and under a
  // phone's app lock, which covers the page without closing anything on it.
  $effect(() => {
    if (playing) return video.onPause(pause)
  })
  $effect(() => {
    if (playing && appLock.covered) pause()
  })
</script>

<figure bind:this={card} class="video" class:alone class:playing>
  {#if playing && src}
    <iframe
      bind:this={frame}
      {src}
      title={link.title}
      sandbox="allow-scripts allow-same-origin allow-presentation allow-popups allow-popups-to-escape-sandbox"
      allow="autoplay; encrypted-media; fullscreen; picture-in-picture"
      allowfullscreen
      referrerpolicy="strict-origin-when-cross-origin"
      onload={() => (loaded = true)}
    ></iframe>
  {:else}
    <!-- One its owner lets nobody else play opens where it does. -->
    <button
      bind:this={still}
      type="button"
      class="still"
      aria-label="{src ? 'Play' : 'Open'} {link.title}{length ? `, ${length}` : ''}"
      onclick={() => (src ? play() : openExternal(link.url))}
    >
      {#if link.picture}<img src={mediaUrl(link.picture)} alt="" loading="lazy" />{/if}
      <span class="play" aria-hidden="true"><Icon name={src ? 'play' : 'link'} size={22} /></span>
      {#if length}<span class="length" aria-hidden="true">{length}</span>{/if}
    </button>
  {/if}
  <figcaption>
    <span class="words">
      <span class="title">{link.title}</span>
      {#if link.note}<span class="note">{link.note}</span>{/if}
      <span class="facts">{[link.by, link.site].filter(Boolean).join(' · ')}</span>
    </span>
    {#if playing}
      <IconButton icon="close" label="Close the video" size="small" onclick={close} />
    {/if}
    <IconButton
      icon="link"
      label="Open on {link.site}"
      size="small"
      onclick={() => {
        pause()
        void openExternal(link.url)
      }}
    />
  </figcaption>
</figure>

<style>
  .video {
    display: flex;
    flex-direction: column;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    border: 1px solid var(--card-line);
    border-top-color: var(--card-edge);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
  }
  .alone,
  .playing {
    grid-column: 1 / -1;
  }
  .alone {
    max-width: 560px;
  }
  /* Large enough to watch, and never taller than the window it is in. */
  .playing {
    width: 100%;
    max-width: min(720px, calc((100dvh - 220px) * 16 / 9));
  }
  .still,
  iframe {
    display: block;
    width: 100%;
    aspect-ratio: 16 / 9;
    border: 0;
    background: #000;
  }
  .still {
    position: relative;
    padding: 0;
    cursor: pointer;
  }
  /* Out of the flow, so that a picture of another shape is cropped to the
     player's and does not stretch it. */
  .still img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  /* White on a dark disc in every theme: what is behind it is a photograph. */
  .play {
    position: absolute;
    inset: 0;
    display: grid;
    width: 52px;
    height: 52px;
    margin: auto;
    border-radius: 50%;
    background: rgb(0 0 0 / 0.62);
    color: #fff;
    place-items: center;
    transition: background var(--fast) var(--ease);
  }
  .play :global(svg) {
    fill: currentColor;
  }
  .still:hover .play {
    background: rgb(0 0 0 / 0.82);
  }
  .length {
    position: absolute;
    right: var(--sp-2);
    bottom: var(--sp-2);
    padding: 1px 6px;
    border-radius: var(--radius-sm);
    background: rgb(0 0 0 / 0.72);
    color: #fff;
    font-size: var(--text-xs);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  figcaption {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-1);
    padding: var(--sp-2) var(--sp-2) var(--sp-3) var(--sp-3);
  }
  .words {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    padding-top: 3px;
  }
  .title {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    font-weight: 500;
    line-height: var(--leading-snug);
    overflow-wrap: anywhere;
  }
  .note {
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
    overflow-wrap: anywhere;
  }
  .facts {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
</style>
