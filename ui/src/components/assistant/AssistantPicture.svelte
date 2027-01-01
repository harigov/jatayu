<script lang="ts">
  // The picture the assistant keeps of the person's life now: a note it
  // rewrites as it learns, shown read-only under What it remembers, with a way
  // into the note to correct it.

  import { assistantDay } from '../../lib/assistant/assistant-day.svelte'
  import { relativeTime } from '../../lib/format'
  import { renderMarkdown } from '../../lib/editor/markdown'
  import { notes } from '../../lib/notes/notes.svelte'
  import { app } from '../../lib/state.svelte'
  import SettingsSection from '../settings/SettingsSection.svelte'
  import { handedOver } from '../../lib/shell/handed-over'

  const picture = $derived(assistantDay.view?.picture ?? null)

  /** The note is another app's; opening it switches to Notes. */
  async function openNote(id: string) {
    if (handedOver('notes', `note:${id}`)) return
    if (await app.goTo('notes')) await notes.openNote(id)
  }
</script>

{#if picture}
  <SettingsSection title="What’s going on in your life" plain>
    <div class="now">
      <div class="picture">
        <!-- Safe by construction, and checked: `renderMarkdown` escapes the
             text before it converts any of it, so every angle bracket that
             comes back was written by that module -- the same argument the
             rail and the briefs make, with the tests in
             `scripts/markdown.test.mjs`. -->
        <!-- eslint-disable-next-line svelte/no-at-html-tags -->
        <div class="said">{@html renderMarkdown(picture.markdown, { linkHosts: true })}</div>
      </div>
      <p class="hint">
        Jatayu’s current understanding, rewritten as things change. Updated {relativeTime(
          picture.updatedAt,
        )}.
        <button class="link" onclick={() => void openNote(picture.noteId)}>Open note</button>
        to correct it.
      </p>
    </div>
  </SettingsSection>
{/if}

<style>
  .said {
    line-height: 1.55;
  }
  /* The note's own headings stay under the page's. */
  .said :global(:is(h1, h2, h3)) {
    margin: var(--sp-3) 0 var(--sp-1);
    font-size: var(--text-base);
    font-weight: 600;
  }
  .said :global(p + p) {
    margin-top: var(--sp-2);
  }
  .said :global(ul),
  .said :global(ol) {
    margin: var(--sp-2) 0;
    padding-left: 18px;
  }
  .link {
    color: var(--accent);
    font-size: var(--text-sm);
  }
  .link:hover {
    text-decoration: underline;
  }
  .now {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .hint {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .picture {
    max-height: 22rem;
    overflow: auto;
    padding: var(--sp-3) var(--sp-4);
    border: 1px solid var(--card-line);
    border-top-color: var(--card-edge);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    font-size: var(--text-sm);
    overflow-wrap: anywhere;
  }
</style>
