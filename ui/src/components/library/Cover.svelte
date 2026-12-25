<script lang="ts">
  import { mediaUrl, scaledSet } from '../../lib/api'

  let {
    blob = null,
    title = '',
    symbol = '',
    color = 'var(--accent)',
    ratio = '2 / 3',
    rounded = true,
    drawn,
  }: {
    /** A blob id. Covers live in the vault; nothing here loads a remote URL. */
    blob?: string | null
    title?: string
    /** The shelf's emoji, the one mark on a cover with no picture. The title
     *  is under the cover wherever it is drawn, so it is not said twice. */
    symbol?: string
    color?: string
    /**
     * Aspect ratio. `2 / 3` is a book jacket and a film poster; a shelf of
     * restaurants passes `4 / 3`, because a square photograph of a dining
     * room in a portrait frame is a photograph of a chair.
     */
    ratio?: string
    rounded?: boolean
    /**
     * The length in CSS pixels of the picture's longer side as drawn here,
     * when that is small: a grid's card or a list's thumbnail. The webview
     * then asks for a copy scaled down to fit (see `scaledSet`) rather than
     * the stored cover, which is sized for the widest card on a sharp screen.
     * Left out, the stored cover is drawn, as the detail panel's is.
     */
    drawn?: number
  } = $props()

  /**
   * Set when the image element gives up.
   *
   * A blob id can outlive its blob -- the garbage collector has a grace
   * period, not a guarantee, and a vault restored from an older backup can
   * be missing one. The fallback below is what stops that being a broken-
   * image glyph in the middle of an otherwise finished grid.
   */
  let broken = $state(false)
  /** Set when a scaled copy would not load: the stored cover is tried before
   *  the placeholder is drawn. */
  let unscaled = $state(false)
  // A new blob deserves a new attempt; without this, one failure would stick
  // to the card even after a cover was successfully re-fetched into it.
  $effect(() => {
    void blob
    broken = false
    unscaled = false
  })

  const src = $derived(blob && !broken ? mediaUrl(blob) : null)
  const srcset = $derived(blob && drawn && !unscaled ? scaledSet(blob) : undefined)
  const sizes = $derived(drawn ? `${Math.ceil(drawn)}px` : undefined)
  /** The first letter, for a thumbnail too small to letter the title on. */
  const initial = $derived(title.trim().slice(0, 1).toUpperCase() || '?')
</script>

<div class="cover" class:rounded style="--ratio: {ratio}; --tint: {color}">
  {#if src}
    <!-- `sizes` and `srcset` before `src`, so the copy is chosen with the
         frame's size already known rather than chosen twice. -->
    <img
      {sizes}
      {srcset}
      {src}
      alt=""
      loading="lazy"
      decoding="async"
      onerror={() => {
        if (srcset) unscaled = true
        else broken = true
      }}
    />
  {:else}
    <div class="blank" aria-hidden="true">
      <span class="mark">{symbol || initial}</span>
    </div>
  {/if}
</div>

<style>
  .cover {
    position: relative;
    aspect-ratio: var(--ratio);
    /* So that the mark on a bare cover is sized by the cover. */
    container-type: inline-size;
    overflow: hidden;
    background: var(--bg-sunken);
    /* A jacket has an edge. Without this, a pale cover on a pale panel has
       no boundary and the grid reads as floating text. */
    box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.08);
  }
  .rounded {
    border-radius: var(--radius-sm);
  }

  img {
    display: block;
    width: 100%;
    height: 100%;
    /* Cover art arrives at every ratio anyone has ever used. Cropping to the
       frame keeps the grid a grid; letterboxing would make each row a
       different shape. */
    object-fit: cover;
  }

  /* A cover with no picture is bound like a cloth one: a dark cloth with a
     breath of the shelf's colour, and one small mark in the middle. The books
     that have a picture are the ones to look at. */
  .blank {
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
    background: linear-gradient(
      155deg,
      color-mix(in oklab, var(--tint) 34%, #4a4f58),
      color-mix(in oklab, var(--tint) 22%, #23262c)
    );
    user-select: none;
  }
  .mark {
    color: #fff;
    font-size: clamp(var(--text-sm), 20cqw, 40px);
    font-weight: 600;
    line-height: 1;
  }
</style>
