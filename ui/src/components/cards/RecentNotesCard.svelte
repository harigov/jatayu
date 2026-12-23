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
  <p class="dim">No notes yet.</p>
{:else}
  <ul class="plain">
    {#each overview.notes as note (note.id)}
      <li>
        <button class="notelink" onclick={() => void openNote(note.id)}>
          <span class="nname">{note.title || 'Untitled note'}</span>
          <span class="dim">{relativeTime(note.updatedAt)}</span>
        </button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .dim {
    margin: 0;
    color: var(--fg-faint);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .plain {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .notelink {
    display: flex;
    align-items: baseline;
    gap: var(--sp-3);
    width: 100%;
    padding: var(--sp-1) var(--sp-2);
    margin: 0 calc(var(--sp-2) * -1);
    border-radius: var(--radius-sm);
    text-align: left;
    color: var(--fg-muted);
    font-size: var(--text-base);
  }
  .notelink:hover {
    background: var(--bg-hover);
  }
  .nname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
  }

  /* A phone: what a card lists is a thing to press, and a pointer's target is
     not a fingertip's. */
  :global([data-phone]) .notelink {
    min-height: 40px;
  }
  :global([data-phone]) .notelink:not(.mail-row) {
    align-items: center;
  }
</style>
