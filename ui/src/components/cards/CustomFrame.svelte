<script lang="ts" module>
  // The app's own typefaces, declared again in the frame: a document does not
  // inherit its parent's. The same files `styles/fonts.css` names, so they are
  // already loaded.
  import interExt from '@fontsource-variable/inter/files/inter-latin-ext-opsz-normal.woff2?url'
  import interExtItalic from '@fontsource-variable/inter/files/inter-latin-ext-opsz-italic.woff2?url'
  import inter from '@fontsource-variable/inter/files/inter-latin-opsz-normal.woff2?url'
  import interItalic from '@fontsource-variable/inter/files/inter-latin-opsz-italic.woff2?url'
  import readExt from '@fontsource-variable/source-sans-3/files/source-sans-3-latin-ext-wght-normal.woff2?url'
  import readExtItalic from '@fontsource-variable/source-sans-3/files/source-sans-3-latin-ext-wght-italic.woff2?url'
  import read from '@fontsource-variable/source-sans-3/files/source-sans-3-latin-wght-normal.woff2?url'
  import readItalic from '@fontsource-variable/source-sans-3/files/source-sans-3-latin-wght-italic.woff2?url'

  // The ext files first and without a range: where two rules match, the later
  // one is asked first, and what it lacks falls to the one before.
  const FACES = [
    ['Inter Variable', '100 900', 'normal', interExt],
    ['Inter Variable', '100 900', 'normal', inter],
    ['Inter Variable', '100 900', 'italic', interExtItalic],
    ['Inter Variable', '100 900', 'italic', interItalic],
    ['Source Sans 3 Variable', '200 900', 'normal', readExt],
    ['Source Sans 3 Variable', '200 900', 'normal', read],
    ['Source Sans 3 Variable', '200 900', 'italic', readExtItalic],
    ['Source Sans 3 Variable', '200 900', 'italic', readItalic],
  ] as const

  /** The rules for them, written once, with whole addresses: the frame has no
   *  address of its own to read a short one against. */
  let rules: string | null = null
  function faces(): string {
    rules ??= FACES.map(([family, weight, style, file], i) => {
      // The second of each pair covers what most text is made of.
      const range =
        i % 2 === 1
          ? 'unicode-range:U+0000-00FF,U+0131,U+0152-0153,U+2000-206F,U+20AC,U+2122,U+2212,U+2215;'
          : ''
      const address = new URL(file, document.baseURI).href
      return `@font-face{font-family:'${family}';font-weight:${weight};font-style:${style};font-display:block;${range}src:url('${address}') format('woff2-variations')}`
    }).join('')
    return rules
  }
</script>

<script lang="ts">
  // A custom card's own HTML and CSS, in a frame that runs nothing and opens
  // nothing. See `lib/boards/custom-card.ts` for what goes in it, and why
  // `allow-same-origin` may never have company.
  //
  // The frame hears no pointer and takes no focus, so a right click, a press
  // and hold and a drag on the card are the card's, as on every other one.

  import { untrack } from 'svelte'
  import { fileUrl } from '../../lib/api'
  import {
    LEAST_HEIGHT,
    MOST_HEIGHT,
    cardDocument,
    shownOn,
    themeRule,
  } from '../../lib/boards/custom-card'
  import { currentDay } from '../../lib/today.svelte'

  const { name, body, style }: { name: string; body: string; style: string } = $props()

  let box = $state<HTMLElement | null>(null)
  let frame = $state<HTMLIFrameElement | null>(null)
  let height = $state(LEAST_HEIGHT)
  /** The width it was last measured at. */
  let measured = 0

  function theme(from: HTMLElement): string {
    const styles = getComputedStyle(from)
    return themeRule((token) => styles.getPropertyValue(token).trim(), styles.colorScheme)
  }

  /** Where a picture may come from: this vault's files, and nothing else on
   *  the same host. A scheme of the app's own is named whole. */
  function pictures(): string {
    const { href, protocol } = new URL(fileUrl('x'), document.baseURI)
    return /^https?:$/.test(protocol) ? href.slice(0, href.lastIndexOf('/') + 1) : protocol
  }

  // Made once the box is on the page, for the theme it is in. A later theme is
  // written into the document that is there, below.
  const srcdoc = $derived.by(() => {
    const from = box
    if (from === null) return null
    return cardDocument({
      body,
      style,
      addressOf: (id) => new URL(fileUrl(id), document.baseURI).href,
      pictures: pictures(),
      typefaces: `'self' ${location.origin}`,
      faces: faces(),
      theme: untrack(() => theme(from)),
    })
  })

  /**
   * As tall as its content. Set to the least height, read and set back in one
   * go, so nothing is drawn in between: content that fills the frame
   * (`height: 100%`) would otherwise only ever answer the height it has.
   */
  function measure() {
    const root = frame?.contentDocument?.documentElement
    if (!frame || !root || frame.clientWidth === 0) return
    measured = frame.clientWidth
    frame.style.height = `${LEAST_HEIGHT}px`
    const tall = Math.max(root.scrollHeight, frame.contentDocument?.body?.scrollHeight ?? 0)
    frame.style.height = ''
    height = Math.min(MOST_HEIGHT, Math.max(LEAST_HEIGHT, tall))
  }

  /** Show today's of each `data-show="daily"`, and hide the others. */
  function choose(day: string) {
    const doc = frame?.contentDocument
    for (const of of doc?.querySelectorAll('[data-show="daily"]') ?? []) {
      const at = shownOn(day, of.children.length)
      for (const [i, child] of [...of.children].entries())
        child.toggleAttribute('data-on', i === at)
    }
  }

  let timers: ReturnType<typeof setTimeout>[] = []
  function settle() {
    choose(currentDay())
    measure()
    // Text is a different height in its own typeface. A document that runs no
    // script may never say its typefaces are ready, so it is also looked at
    // again after a moment.
    timers.forEach(clearTimeout)
    timers = [setTimeout(measure, 400), setTimeout(measure, 2000)]
    void frame?.contentDocument?.fonts?.ready.then(measure)
  }
  $effect(() => () => timers.forEach(clearTimeout))

  // Midnight, or a window looked at again after one.
  $effect(() => {
    choose(currentDay())
    measure()
  })

  $effect(() => {
    if (!box) return
    const el = box
    const width = new ResizeObserver(() => {
      if (el.clientWidth !== measured) measure()
    })
    width.observe(el)
    const look = new MutationObserver(() => {
      const rule = frame?.contentDocument?.head?.querySelector('style')
      if (rule) rule.textContent = theme(el)
      measure()
    })
    look.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ['data-theme', 'class', 'style'],
    })
    return () => {
      width.disconnect()
      look.disconnect()
    }
  })
</script>

<div class="own" data-fill bind:this={box} style="min-height: {height}px">
  {#if srcdoc !== null}
    <iframe
      bind:this={frame}
      title={name}
      {srcdoc}
      sandbox="allow-same-origin"
      tabindex="-1"
      onload={settle}
    ></iframe>
  {/if}
</div>

<style>
  .own {
    position: relative;
    min-width: 0;
  }
  iframe {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    border: 0;
    border-radius: inherit;
    /* Inherited from the theme, and said here because a frame whose scheme is
       not its document's is painted opaque. */
    color-scheme: inherit;
    pointer-events: none;
  }
</style>
