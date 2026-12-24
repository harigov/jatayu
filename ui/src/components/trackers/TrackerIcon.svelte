<script lang="ts">
  // A tracker's icon, in its own colour.
  //
  // The colour and the silhouette are what make a row of twenty chips
  // scannable -- at a glance you are matching them, not reading five-letter
  // words -- and they are the reason this set is filled rather than stroked.

  import { trackerIconPath } from '../../lib/trackers/tracker-icons'

  let {
    name,
    color = 'currentColor',
    size = 30,
    /** Give the glyph a square of room. Off gives the bare mark. */
    tile = true,
  }: {
    name: string
    color?: string
    size?: number
    tile?: boolean
  } = $props()

  // The glyph is drawn at 62% of the tile, which is the proportion that keeps
  // a 20-unit mark optically centred in a rounded square rather than crowding
  // its corners.
  const glyph = $derived(Math.round(size * 0.62))
</script>

<span
  class="tile"
  class:bare={!tile}
  style="--c: {color}; --size: {size}px; --radius: {Math.round(size * 0.3)}px"
>
  <svg width={glyph} height={glyph} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
    <!-- eslint-disable-next-line svelte/no-at-html-tags -- compile-time constants from tracker-icons.ts -->
    {@html trackerIconPath(name)}
  </svg>
</span>

<style>
  .tile {
    display: grid;
    place-items: center;
    flex: none;
    width: var(--size);
    height: var(--size);
    border-radius: var(--radius);
    color: var(--c);
  }

  .tile.bare {
    width: auto;
    height: auto;
  }
</style>
