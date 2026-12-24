<script lang="ts">
  import { mediaUrl, scaledSet } from '../../lib/api'

  let {
    blob = null,
    title = '',
    creator = '',
    color = 'var(--accent)',
    ratio = '2 / 3',
    rounded = true,
    drawn,
  }: {
    /** A blob id. Covers live in the vault; nothing here loads a remote URL. */
    blob?: string | null
    title?: string
    /** Who made it, lettered under the title when there is no picture. */
    creator?: string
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
      <span class="initial">{initial}</span>
      <span class="lettering">
        <span class="name">{title}</span>
        {#if creator}<span class="by">{creator}</span>{/if}
      </span>
    </div>
  {/if}
</div>

<style>
  .cover {
    position: relative;
    aspect-ratio: var(--ratio);
    /* So that a cover knows whether it is wide enough to be lettered. */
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

  /* A cover with no picture is bound like a cloth one: the shelf's colour,
     flat, with the title lettered at its foot. */
  .blank {
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    width: 100%;
    height: 100%;
    padding: var(--sp-3);
    background: color-mix(in oklab, var(--tint) 14%, var(--bg-raised));
    text-align: left;
    user-select: none;
  }
  .initial {
    display: none;
  }
  .lettering {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name {
    display: -webkit-box;
    -webkit-line-clamp: 4;
    line-clamp: 4;
    -webkit-box-orient: vertical;
    overflow: hidden;
    font-family: var(--font-read);
    font-size: var(--text-base);
    font-weight: 600;
    line-height: 20px;
    color: var(--fg);
  }
  .by {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-xs);
    color: var(--fg-muted);
  }
  /* A thumbnail: one small letter, which is all there is room for. */
  @container (max-width: 90px) {
    .blank {
      justify-content: center;
      align-items: center;
      padding: 0;
    }
    .initial {
      display: block;
      font-size: var(--text-sm);
      font-weight: 600;
      color: var(--fg-muted);
    }
    .lettering {
      display: none;
    }
  }
</style>
