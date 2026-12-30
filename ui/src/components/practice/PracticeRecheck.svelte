<script lang="ts">
  // “Is this right?”: a card that seems wrong, looked at again by the Deep
  // model while it is being asked. It says the card stands and why, or offers
  // it put right, to take or leave. Draws its button into the row it is in,
  // and what was found on a line of its own under it.

  import { practice } from '../../lib/practice/practice.svelte'
  import type { PracticeItem, PracticeRecheck } from '../../lib/types'
  import PracticeContentView from './PracticeContentView.svelte'

  let { item }: { item: PracticeItem } = $props()

  let looking = $state(false)
  let saving = $state(false)
  let found = $state.raw<PracticeRecheck | null>(null)
  let updated = $state(false)

  async function look() {
    looking = true
    updated = false
    found = await practice.recheck(item.id)
    looking = false
  }

  async function use({ statement, questions }: PracticeRecheck) {
    saving = true
    updated = await practice.saveCard({
      id: item.id,
      statement,
      topicId: item.topicId ?? null,
      questions: questions.length > 0 ? questions : null,
    })
    saving = false
    if (updated) found = null
  }
</script>

<button type="button" class="btn btn-sm btn-outline" disabled={looking || saving} onclick={look}>
  Is this right?
</button>
<span class="hint">Asking sends this card to your AI provider.</span>

<div class="found" aria-live="polite">
  {#if looking}
    <p class="hint">
      <span class="spinner" aria-hidden="true"></span>
      Looking at the card…
    </p>
  {:else if updated}
    <p class="hint">Card updated.</p>
  {:else if found?.stands}
    <p><strong>The card stands.</strong> {found.why}</p>
  {:else if found && !found.statement}
    <p><strong>It isn’t right.</strong> {found.why} Edit the card to put it right.</p>
  {:else if found}
    <p>{found.why}</p>
    <h3 class="eyebrow">Put right</h3>
    <PracticeContentView content={{ text: found.statement }} compact />
    {#each found.questions as question, i (i)}
      <div class="pair">
        <PracticeContentView content={question.ask} compact />
        <PracticeContentView content={question.answer} compact />
      </div>
    {/each}
    <div class="choices">
      <button
        type="button"
        class="btn btn-sm btn-outline"
        disabled={saving}
        onclick={() => void use(found!)}
      >
        Use this
      </button>
      <button type="button" class="btn btn-sm" disabled={saving} onclick={() => (found = null)}>
        Leave it
      </button>
    </div>
  {/if}
</div>

<style>
  .found {
    display: flex;
    flex-basis: 100%;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .found:empty {
    display: none;
  }
  p,
  h3 {
    margin: 0;
  }
  p {
    line-height: var(--leading-normal);
    overflow-wrap: anywhere;
  }
  strong {
    font-weight: 600;
  }
  /* A question, and under it in a quieter voice its answer. */
  .pair {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    padding-top: var(--sp-2);
    border-top: 1px solid var(--border);
  }
  .pair > :global(.content:last-child) {
    color: var(--fg-muted);
  }
  .choices {
    display: flex;
    gap: var(--sp-2);
  }
  :global([data-phone]) .choices .btn {
    min-height: 44px;
  }
</style>
