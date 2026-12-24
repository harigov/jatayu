<script lang="ts">
  // What is in a painted card's sky: stars and a moon, rain, snow, clouds, a
  // sun. Only decoration, behind the words and out of their way: thinnest at
  // the left, where the words are, and still, because a layer that moves is
  // drawn for as long as the page is open.

  import type { Scene, Sky } from '../../lib/boards/scenes'

  const { scene, sky }: { scene: Scene; sky: Sky | null } = $props()

  const night = $derived(scene === 'night' || sky === 'night')
  const falling = $derived(sky === 'rain' || sky === 'storm' || sky === 'snow')

  /** The same scatter every time: a sky that changed on each visit would be
   *  one more thing to look at. */
  function scatter(count: number, seed: number) {
    let s = seed
    const next = () => (s = (s * 16807) % 2147483647) / 2147483647
    return Array.from({ length: count }, () => ({ x: next(), y: next(), r: next(), o: next() }))
  }
  const STARS = scatter(64, 31)
  const DROPS = scatter(70, 97)
</script>

<div class="art" aria-hidden="true">
  {#if night}
    <svg width="100%" height="100%">
      {#each STARS as s, i (i)}
        <!-- Only in the upper part, and thicker towards the moon. -->
        <circle
          cx="{(1 - s.x * s.x) * 100}%"
          cy="{s.y * 62}%"
          r={0.4 + s.r * 0.8}
          fill="#fff"
          opacity={(0.2 + s.o * 0.6) * (1 - s.y * 0.6)}
        />
      {/each}
    </svg>
  {:else if falling}
    <svg width="100%" height="100%">
      {#each DROPS as d, i (i)}
        {#if sky === 'snow'}
          <circle
            cx="{d.x * 100}%"
            cy="{d.y * 100}%"
            r={1 + d.r * 1.6}
            fill="#fff"
            opacity={0.5 * d.o * d.x}
          />
        {:else}
          <svg x="{d.x * 100}%" y="{d.y * 100}%" overflow="visible">
            <path
              d="M0 0l-{(4 + d.r * 3).toFixed(1)} {(13 + d.r * 9).toFixed(1)}"
              stroke="#fff"
              stroke-width="1.3"
              stroke-linecap="round"
              opacity={0.36 * (0.3 + d.o * 0.7) * d.x}
            />
          </svg>
        {/if}
      {/each}
    </svg>
  {/if}
  {#if scene === 'night'}<span class="moon"></span>{/if}
  {#if sky === 'day'}<span class="sun"></span>{/if}
</div>

<style>
  .art {
    position: absolute;
    inset: 0;
    z-index: -1;
    overflow: hidden;
    border-radius: inherit;
    pointer-events: none;
  }
  .art > svg {
    position: absolute;
    inset: 0;
  }
  /* A crescent: a disc with its lit edge drawn inside it. */
  .moon {
    position: absolute;
    top: 18px;
    right: 22px;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    box-shadow: inset -8px 3px 0 0 rgb(255 247 224 / 0.95);
  }
  .sun {
    position: absolute;
    top: -46px;
    right: -34px;
    width: 150px;
    height: 150px;
    border-radius: 50%;
    background: rgb(255 244 214 / 0.16);
    box-shadow: 0 0 0 26px rgb(255 244 214 / 0.07);
  }
</style>
