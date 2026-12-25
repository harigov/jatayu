<script lang="ts">
  // A video, before it is played: its app's symbol on its app's colour, its
  // name and how long it is. Drawn here rather than fetched, so showing it
  // asks nothing of the website. Pressing it opens `VideoPlayer`.
  import { clock, type Video } from '../../lib/help/videos'
  import { video } from '../../lib/help/video.svelte'
  import Icon from '../ui/Icon.svelte'
  import Symbol from '../ui/Symbol.svelte'

  let {
    of: v,
    label = v.title,
  }: {
    of: Video
    label?: string
  } = $props()
</script>

<button
  type="button"
  class="video"
  style:--tint="var(--app-{v.app})"
  aria-label="Watch {v.title}, {clock(v.seconds)}"
  onclick={() => video.play(v.id)}
>
  <span class="still" aria-hidden="true">
    <Symbol name={v.symbol} size={26} />
    <span class="play"><Icon name="play" size={12} /></span>
  </span>
  <span class="words">
    <span class="name">{label}</span>
    <span class="about">{v.promise}</span>
  </span>
  <span class="length">{clock(v.seconds)}</span>
</button>

<style>
  .video {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    width: 100%;
    padding: var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--card);
    text-align: left;
  }
  .video:hover {
    background: var(--bg-hover);
  }
  .still {
    position: relative;
    display: grid;
    flex: none;
    width: 80px;
    aspect-ratio: 16 / 9;
    border-radius: var(--radius-sm);
    background: color-mix(in oklab, var(--tint) 16%, var(--card));
    color: var(--tint);
    place-items: center;
  }
  .play {
    position: absolute;
    right: var(--sp-1);
    bottom: var(--sp-1);
    display: grid;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--tint);
    color: var(--card);
    place-items: center;
  }
  .play :global(svg) {
    fill: currentColor;
  }
  .words {
    flex: 1;
    min-width: 0;
  }
  .name {
    display: block;
    font-weight: 600;
    line-height: var(--leading-snug);
  }
  .about {
    display: block;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }
  .length {
    flex: none;
    padding-right: var(--sp-1);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
</style>
