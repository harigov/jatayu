<script lang="ts">
  // An infographic the assistant drew, live: the HTML page it wrote, in a
  // frame that has no say over the app. `sandbox="allow-scripts"` and nothing
  // more -- no `allow-same-origin`, so the page is a stranger to this
  // window's storage, session and commands; no popups, forms or navigation of
  // the top window. The page's script reports how tall it has grown with a
  // `jatayu-infographic-size` message, which is honoured only from this
  // frame's own window and only as a number inside a fixed range.
  //
  // If the page does not load in a few seconds -- an old server, a route
  // blocked -- the picture of it, which the tool keeps beside it, is shown
  // instead, so the reply is never an empty box. A page kept without a
  // picture, as some of Practice's are, is described in words instead.
  //
  // The app takes the network from every frame it holds. A browser tab has
  // only the page's own policy, so there the picture is shown, and the page
  // runs when it is asked for.

  import { onDestroy } from 'svelte'
  import { frameHeight, pageUrl } from '../../lib/assistant/infographic'
  import { inShell } from '../../lib/platform'
  import Sheet from '../ui/Sheet.svelte'

  let {
    page,
    title,
    stillSrc = '',
    alt = '',
    onpicture,
  }: {
    /** The page's id in the files catalog. */
    page: string
    /** What the frame is called to a screen reader and in its bar. */
    title: string
    /** Where the picture is, for when the page cannot be shown. */
    stillSrc?: string
    /** What the page shows, in words, for when there is neither page nor
     *  picture. */
    alt?: string
    /** Open the picture in the viewer. Left out where there is no picture. */
    onpicture?: () => void
  } = $props()

  const src = $derived(pageUrl(page))

  let figure = $state<HTMLElement | null>(null)
  let frame = $state<HTMLIFrameElement | null>(null)
  let height = $state(360)
  let loaded = $state(false)
  let failed = $state(false)
  let expanded = $state(false)
  /** The page itself is wanted: at once in the app, on a press in a browser. */
  let moving = $state(inShell)

  // No load event within eight seconds of coming into view: show the
  // picture instead. Counted from when it is seen, because the frame loads
  // lazily -- one far up a long thread has not been asked for yet.
  let timer: ReturnType<typeof setTimeout> | undefined
  onDestroy(() => clearTimeout(timer))
  $effect(() => {
    if (!figure || !moving) return
    const watch = new IntersectionObserver((seen) => {
      if (!seen.some((entry) => entry.isIntersecting)) return
      watch.disconnect()
      timer = setTimeout(() => {
        if (!loaded) failed = true
      }, 8000)
    })
    watch.observe(figure)
    return () => watch.disconnect()
  })

  $effect(() => {
    if (!src) failed = true
  })

  $effect(() => {
    function onMessage(event: MessageEvent) {
      if (!frame || event.source !== frame.contentWindow) return
      const data = event.data as { type?: unknown; height?: unknown } | null
      if (!data || data.type !== 'jatayu-infographic-size') return
      const h = frameHeight(data.height)
      if (h !== null) height = h
    }
    window.addEventListener('message', onMessage)
    return () => window.removeEventListener('message', onMessage)
  })
</script>

<figure class="infographic" bind:this={figure}>
  {#if (failed || !moving) && stillSrc}
    <button class="still" onclick={onpicture} disabled={!onpicture} {title}>
      <img src={stillSrc} alt={title} loading="lazy" />
    </button>
  {:else if (failed || !moving) && alt}
    <p class="words">{alt}</p>
  {:else if !failed && moving}
    <iframe
      bind:this={frame}
      {src}
      sandbox="allow-scripts"
      referrerpolicy="no-referrer"
      loading="lazy"
      {title}
      style:height="{height}px"
      onload={() => (loaded = true)}
    ></iframe>
  {/if}
  {#if !failed && !moving}
    <div class="ask">
      <button type="button" class="btn btn-sm btn-outline" onclick={() => (moving = true)}>
        Show the moving version
      </button>
      <span>This runs a small program the assistant wrote.</span>
    </div>
  {/if}
  <figcaption class="bar">
    <span class="name">{title}</span>
    {#if !failed && moving}
      <button type="button" class="btn btn-sm" onclick={() => (expanded = true)}>Open</button>
    {/if}
    {#if onpicture}
      <button type="button" class="btn btn-sm" onclick={onpicture}>Picture</button>
    {/if}
  </figcaption>
</figure>

{#if expanded}
  <Sheet {title} size="large" onclose={() => (expanded = false)} sheetClass="infographic-sheet">
    <iframe class="big" {src} sandbox="allow-scripts" referrerpolicy="no-referrer" {title}></iframe>
  </Sheet>
{/if}

<style>
  .infographic {
    margin: 0;
    width: 100%;
    max-width: 100%;
    border: 1px solid var(--card-line);
    border-top-color: var(--card-edge);
    border-radius: var(--radius-lg);
    overflow: hidden;
    background: var(--bg-raised);
  }
  iframe {
    display: block;
    width: 100%;
    border: 0;
    background: #fff;
  }
  .still {
    display: block;
    width: 100%;
    padding: 0;
    cursor: pointer;
  }
  .still img {
    display: block;
    max-width: 100%;
    height: auto;
    margin: 0 auto;
  }
  .words {
    margin: 0;
    padding: var(--sp-3);
    color: var(--fg-muted);
    overflow-wrap: anywhere;
  }
  .ask {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    font-size: var(--text-xs);
    color: var(--fg-muted);
  }
  .bar {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-3);
    border-top: 1px solid var(--border);
    font-size: var(--text-xs);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-muted);
  }
  /* The page is looked at large: most of the window, the frame filling what
     is under the heading. */
  :global(.sheet.large.infographic-sheet) {
    width: min(1100px, calc(100vw - var(--sp-6)));
    height: min(800px, calc(100dvh - var(--sp-10)));
    max-height: calc(100dvh - var(--sp-10));
  }
  :global([data-phone] .sheet.large.infographic-sheet) {
    height: calc(100dvh - var(--safe-top) - var(--safe-bottom) - var(--sp-6));
    max-height: calc(100dvh - var(--safe-top) - var(--safe-bottom) - var(--sp-6));
  }
  :global(.sheet.infographic-sheet > .sheet-body) {
    display: flex;
    flex-direction: column;
  }
  .big {
    flex: 1;
    min-height: 0;
    border-radius: var(--radius-lg);
  }
</style>
