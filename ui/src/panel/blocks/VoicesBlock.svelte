<script lang="ts">
  // Who spoke, one voice to a row: their name, their share of the words, a
  // thin bar of that share, and how fast and how loud they were where that was
  // measured.
  // The level is words only and never a bar: the person's microphone and the
  // others' sound are recorded at different gains, so a drawing of the two
  // side by side would say something that is not so.
  import type { PanelBlock } from '../panel'

  let {
    block,
  }: {
    block: Extract<PanelBlock, { type: 'voices' }>
  } = $props()
</script>

<section class="voices">
  <h3 class="pc-label">
    <span>{block.heading ?? 'Who spoke'}</span>
  </h3>
  <ul>
    {#each block.voices as voice, i (i)}
      <li class:you={voice.you}>
        <span class="line">
          <!-- The pace and level sit beside the name, and drop under it rather
               than squeeze the name away. -->
          <span class="lead">
            <span class="name">
              <span class="named">{voice.name}</span>
              <!-- An unnamed owner is already called "You". -->
              {#if voice.you && voice.name !== 'You'}<span class="tag">You</span>{/if}
            </span>
            {#if voice.pace}
              <span class="level" title="Words a minute while speaking">{voice.pace}</span>
            {/if}
            {#if voice.level}
              <span
                class="level"
                title="Typical level while speaking. 0 dB is the loudest a recording can hold."
              >
                {voice.level}{voice.note ? ` · ${voice.note}` : ''}
              </span>
            {/if}
          </span>
          <span class="percent">{voice.percent === 0 ? '<1' : voice.percent}%</span>
        </span>
        <span class="track" aria-hidden="true">
          <span class="fill" style:width="{voice.percent}%"></span>
        </span>
      </li>
    {/each}
  </ul>
</section>

<style>
  ul {
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  li {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .line {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }

  .lead {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    column-gap: 8px;
  }

  .name {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    max-width: 100%;
    font-size: var(--text-sm);
    font-weight: 600;
  }

  .named {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tag {
    flex: none;
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background: var(--bg-sunken);
    box-shadow: inset 0 0 0 1px var(--border);
    font-size: 11px;
    font-weight: 600;
    line-height: 17px;
    color: var(--fg-muted);
  }

  .level {
    font-size: var(--text-xs);
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
  }

  .percent {
    flex: none;
    font-size: var(--text-sm);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .track {
    display: block;
    height: 4px;
    overflow: hidden;
    border-radius: var(--radius-pill);
    background: var(--bg-sunken);
  }

  /* Never nothing: somebody who said a word still shows as a sliver. */
  .fill {
    display: block;
    height: 100%;
    min-width: 4px;
    border-radius: var(--radius-pill);
    background: color-mix(in oklab, var(--kind) 40%, transparent);
    transition: width var(--fast) var(--ease);
  }

  li.you .fill {
    background: var(--kind);
  }

  @media (prefers-reduced-motion: reduce) {
    .fill {
      transition: none;
    }
  }
</style>
