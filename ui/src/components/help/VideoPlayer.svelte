<script lang="ts">
  // A video playing, over whatever screen it was opened from: help, or the
  // last screen of setup. It streams from the website, which hears of it the
  // moment this opens and not before (`videos.ts`).
  import { tick, untrack } from 'svelte'
  import { clock, fileOf, pageUrlOf, videoAfter, videoOf } from '../../lib/help/videos'
  import { video } from '../../lib/help/video.svelte'
  import { player } from '../../lib/player/player.svelte'
  import { appLock } from '../../lib/phone/applock.svelte'
  import { openExternal } from '../../lib/shell/open-external'
  import { focusOnMount } from '../../lib/ui/focus'
  import { dictation } from '../../lib/voice/dictation.svelte'
  import { voice } from '../../lib/voice/voice.svelte'
  import Loading from '../ui/Loading.svelte'
  import Sheet from '../ui/Sheet.svelte'

  const v = $derived(video.id ? videoOf(video.id) : undefined)
  const next = $derived(v && videoAfter(v.id))

  /** How far an arrow key goes, in seconds. */
  const STEP = 5

  let frame = $state<HTMLElement>()
  let element = $state<HTMLVideoElement>()
  let stage = $state<'loading' | 'ready' | 'failed'>('loading')
  let at = $state(0)
  /** The part it is in. */
  const part = $derived((v?.chapters.filter((c) => c.at <= at + 0.25).length ?? 0) - 1)

  /** Whether it starts by itself. Not while somebody is talking to Jatayu or
   *  dictating: the open microphone would hear it as them. */
  let starts = $state(true)

  // A new one starts over, and quiets whatever else is being heard.
  $effect.pre(() => {
    void v
    untrack(() => {
      stage = 'loading'
      at = 0
      starts = !voice.active && !dictation.active
      if (starts) player.makeWayForVideo()
    })
  })

  // Quiet while somebody talks to Jatayu, and under a phone's app lock, which
  // covers the page without closing anything on it.
  $effect(() => {
    video.quiet = () => element?.pause()
    return () => (video.quiet = null)
  })
  $effect(() => {
    if (appLock.covered) element?.pause()
  })

  const play = () => void element?.play().catch(() => {})

  function jump(to: number) {
    if (!element) return
    element.currentTime = to
    play()
  }

  // Not the video itself: what a focused video does with Space is the
  // browser's own affair, twice over in Chrome and not at all in WebKitGTK.
  // Its built-in controls keep their keys once Tab has reached them.
  function onkeydown(e: KeyboardEvent) {
    if (e.target !== e.currentTarget || !element) return
    if (e.ctrlKey || e.metaKey || e.altKey) return
    if (e.key === ' ') {
      if (element.paused) play()
      else element.pause()
    } else if (e.key === 'ArrowLeft') element.currentTime = Math.max(0, element.currentTime - STEP)
    else if (e.key === 'ArrowRight') element.currentTime = element.currentTime + STEP
    else return
    e.preventDefault()
    e.stopPropagation()
  }

  /** Closed by hand: the keyboard goes back to the card. The sheet's own way
   *  of giving it back finds the sheet gone already, and the lock, which closes
   *  this too, has a password box to give it to. */
  async function close() {
    const { opener } = video
    video.close()
    await tick()
    if (document.activeElement === document.body && opener?.isConnected) opener.focus()
  }

  function again() {
    stage = 'loading'
    frame?.focus()
  }
</script>

{#if v}
  <Sheet title={v.title} size="large" sheetClass="video-sheet" onclose={close}>
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div
      class="frame"
      bind:this={frame}
      use:focusOnMount
      role="group"
      aria-label="Video"
      tabindex="-1"
      {onkeydown}
    >
      {#if stage !== 'failed'}
        <!-- Ready as soon as its length is known: Safari on a phone fetches
             nothing more until Play is pressed, which it has to be there. -->
        {#key v.id}
          <video
            bind:this={element}
            bind:currentTime={at}
            src={fileOf(v.id, 'mp4')}
            crossorigin="anonymous"
            controls
            autoplay={starts}
            playsinline
            onplay={() => player.makeWayForVideo()}
            onloadedmetadata={() => (stage = 'ready')}
            onerror={() => (stage = 'failed')}
          >
            <track kind="captions" src={fileOf(v.id, 'vtt')} srclang="en" label="English" />
          </video>
        {/key}
        {#if stage === 'loading'}<div class="over"><Loading /></div>{/if}
      {:else}
        <div class="over failed">
          <p role="alert">
            Can’t play the video here. Check your connection, or watch it on our website.
          </p>
          <button type="button" class="btn" use:focusOnMount onclick={again}>Try again</button>
        </div>
      {/if}
    </div>
    {#if v.chapters.length > 1}
      <ol>
        {#each v.chapters as c, i (c.at)}
          <li>
            <button
              type="button"
              class:on={i === part}
              disabled={stage === 'failed'}
              onclick={() => jump(c.at)}
            >
              <span class="time">{clock(c.at)}</span>
              {c.title}
            </button>
          </li>
        {/each}
      </ol>
    {/if}
    {#snippet footer()}
      <button type="button" class="btn" onclick={() => void openExternal(pageUrlOf(v.id))}>
        Watch on our website
      </button>
      <span class="spacer"></span>
      {#if next}
        <button type="button" class="btn" onclick={() => video.play(next.id)}>
          Next: {next.title}
        </button>
      {/if}
    {/snippet}
  </Sheet>
{/if}

<style>
  /* As big as the window allows: what it shows is a window too, and its words
     have to be read. */
  :global(.sheet.large.framed.video-sheet) {
    --room: calc(100dvh - 240px);
    width: min(1120px, calc(100vw - var(--sp-8)), calc(var(--room) * 16 / 9 + 2 * var(--sp-5)));
    max-height: calc(100dvh - var(--sp-6));
  }
  .frame {
    position: relative;
    aspect-ratio: 16 / 9;
    border-radius: var(--radius);
    background: var(--bg-sunken);
    overflow: hidden;
  }
  video {
    display: block;
    width: 100%;
    height: 100%;
  }
  .over {
    position: absolute;
    inset: 0;
    display: grid;
    padding: var(--sp-5);
    color: var(--fg-muted);
    text-align: center;
    pointer-events: none;
    place-items: center;
  }
  .over.failed {
    gap: var(--sp-3);
    align-content: center;
    pointer-events: auto;
  }
  ol {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1) var(--sp-2);
    margin: var(--sp-3) calc(-1 * var(--sp-2)) 0;
    padding: 0;
    list-style: none;
  }
  li button {
    padding: var(--sp-1) var(--sp-2);
    border-radius: var(--radius-sm);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    text-align: left;
  }
  li button:hover {
    background: var(--bg-hover);
  }
  li button.on {
    color: var(--fg);
    font-weight: 600;
  }
  .time {
    margin-right: var(--sp-1);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
    font-weight: 400;
  }
  /* A phone's sheet is as wide as the phone. Held sideways that is twice as
     wide as the picture can be, so here the picture is what is held to the
     height, and on so short a screen it has the sheet to itself. */
  :global([data-phone] .sheet.large.framed.video-sheet) {
    width: calc(100vw - var(--sp-6) - var(--safe-left) - var(--safe-right));
  }
  :global([data-phone]) .frame {
    --around: 180px;
    width: min(
      100%,
      calc((100dvh - var(--around) - var(--safe-top) - var(--safe-bottom)) * 16 / 9)
    );
    margin-inline: auto;
  }
  @media (max-height: 500px) {
    :global([data-phone]) .frame {
      --around: 108px;
    }
    :global([data-phone]) ol,
    :global([data-phone] .video-sheet .sheet-foot) {
      display: none;
    }
  }
</style>
