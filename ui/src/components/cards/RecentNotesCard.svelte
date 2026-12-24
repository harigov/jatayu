<script lang="ts">
  // The notes you touched last.

  import { relativeTime } from '../../lib/format'
  import { overview } from '../../lib/overview/overview.svelte'
  import { app } from '../../lib/state.svelte'
  import { notes as noteStore } from '../../lib/notes/notes.svelte'

  function openNote(id: string) {
    // Not in a window of the Overview alone, which hands Notes to the main
    // window: the note would be opened in a store nothing here draws.
    void app.goTo('notes').then((went) => {
      if (went) void noteStore.openNote(id)
    })
  }
</script>

<!-- ── Notes you touched last ────────────────────────────────────── -->
{#if overview.notes.length === 0}
  <p class="dim">No notes yet. The ones you write show here.</p>
{:else}
  <ul class="plain">
    {#each overview.notes as note (note.id)}
      <li>
        <button class="notelink" onclick={() => void openNote(note.id)}>
          <span class="nname">{note.title || 'Untitled note'}</span>
          <span class="when">{relativeTime(note.updatedAt)}</span>
        </button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .plain {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* The title over when it was last touched. */
  .notelink {
    display: flex;
    flex-direction: column;
    gap: 1px;
    /* Wider than its column by the padding, so the words stand on the card's
       own margins. */
    width: calc(100% + var(--sp-2) * 2);
    padding: 6px var(--sp-2);
    margin: 0 calc(var(--sp-2) * -1);
    border-radius: var(--radius);
    text-align: left;
    font-size: var(--text-base);
  }
  .notelink:hover {
    background: var(--bg-hover);
  }
  .nname {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
    font-weight: 500;
  }
  .when {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }

  /* A phone: what a card lists is a thing to press, and a pointer's target is
     not a fingertip's. */
  :global([data-phone]) .notelink {
    min-height: 40px;
  }
</style>
