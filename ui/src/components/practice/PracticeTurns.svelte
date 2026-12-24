<script lang="ts">
  // A conversation as Practice draws one: in a case, after it, and about a
  // card. What the other side says is content; what the person said is their
  // own words, as they typed them.

  import type { PracticeFact, PracticeTurn } from '../../lib/types'
  import PracticeContentView from './PracticeContentView.svelte'

  let {
    turns,
    them,
    facts = [],
    pending = null,
  }: {
    turns: PracticeTurn[]
    /** Who the other side is, over each thing they say. */
    them: string
    /** What a turn may have brought out, by its place in this list. */
    facts?: PracticeFact[]
    /** What has just been said and not been replied to: empty when only the
     *  reply is awaited, null when nothing is. */
    pending?: string | null
  } = $props()
</script>

<ol class="turns">
  {#each turns as turn, i (i)}
    <li class="turn" class:mine={turn.who === 'me'}>
      <span class="who">{turn.who === 'me' ? 'You' : them}</span>
      {#if turn.who === 'me'}
        <p class="said">{turn.text}</p>
      {:else}
        {#if turn.text}
          <PracticeContentView content={{ text: turn.text }} compact />
        {/if}
        {#each turn.facts ?? [] as index (index)}
          {#if facts[index]}
            <PracticeContentView content={facts[index].body} compact />
          {/if}
        {/each}
      {/if}
    </li>
  {/each}
  {#if pending !== null}
    {#if pending}
      <li class="turn mine">
        <span class="who">You</span>
        <p class="said">{pending}</p>
      </li>
    {/if}
    <li class="waiting" role="status">
      <span class="spinner" aria-hidden="true"></span>
      Waiting for a reply…
    </li>
  {/if}
</ol>

<style>
  .turns {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .turns:empty {
    display: none;
  }
  /* What was said by whom is told by the name over it, and by the side it
     stands on -- never by colour alone. */
  .turn {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    align-self: flex-start;
    max-width: min(92%, var(--measure));
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius-lg);
    background: var(--bg-hover);
  }
  .turn.mine {
    align-self: flex-end;
    background: var(--bg-active);
  }
  .who {
    font-size: var(--text-xs);
    font-weight: 500;
    color: var(--fg-subtle);
  }
  :global([data-phone]) .who {
    font-size: var(--text-sm);
  }
  .said {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }
  .waiting {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
</style>
