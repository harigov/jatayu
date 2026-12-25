<script lang="ts">
  // Pinning a chat, or changing a pinned one: its name and its emoji, which is
  // what its button over the Assistant is. One dialog for both, since they ask
  // for the same two things.
  import { untrack } from 'svelte'
  import { agent } from '../../lib/assistant/agent.svelte'
  import type { ConversationSummary } from '../../lib/types'
  import Sheet from '../ui/Sheet.svelte'

  let {
    thread,
    onclose,
  }: {
    /** A chat nothing has been said in yet has only an id and no title. */
    thread: Pick<ConversationSummary, 'id' | 'title' | 'pin'>
    onclose: () => void
  } = $props()

  const SUGGESTED = [
    ['💪', 'Strength'],
    ['❤️', 'Heart'],
    ['🥗', 'Food'],
    ['😴', 'Sleep'],
    ['🧠', 'Mind'],
    ['💼', 'Work'],
    ['💰', 'Money'],
    ['🏠', 'Home'],
    ['✈️', 'Travel'],
    ['📚', 'Books'],
    ['🎨', 'Art'],
    ['🌱', 'Garden'],
  ] as const

  const pinned = untrack(() => !!thread.pin)
  let title = $state(untrack(() => thread.title))
  let emoji = $state(untrack(() => thread.pin?.emoji ?? ''))
  const ready = $derived(!!title.trim() && !!emoji.trim())
  /** The backend's refusal, said here with what was typed still there. */
  let problem = $state<string | null>(null)
  let saving = $state(false)

  async function save(e?: Event) {
    e?.preventDefault()
    if (!ready || saving) return
    saving = true
    problem = null
    try {
      await agent.pinThread(thread.id, title.trim(), emoji.trim())
      onclose()
    } catch (err) {
      problem = err instanceof Error ? err.message : String(err)
    } finally {
      saving = false
    }
  }

  function unpin() {
    onclose()
    void agent.unpinThread(thread.id)
  }

  function takeCaret(node: HTMLInputElement) {
    node.focus()
    node.select()
  }
</script>

<Sheet title={pinned ? 'Change pin' : 'Pin chat'} {onclose} onsubmit={save}>
  <form id="pin-chat" onsubmit={save}>
    <div class="row">
      <input
        class="field emoji"
        aria-label="Emoji"
        autocomplete="off"
        maxlength="16"
        bind:value={emoji}
      />
      <input
        class="field"
        aria-label="Name"
        placeholder="Name"
        autocomplete="off"
        maxlength="120"
        bind:value={title}
        use:takeCaret
      />
    </div>
    <div class="suggested" role="group" aria-label="Suggested emoji">
      {#each SUGGESTED as [glyph, name] (glyph)}
        <button
          type="button"
          class="suggestion"
          aria-label={name}
          aria-pressed={emoji === glyph}
          onclick={() => (emoji = glyph)}
        >
          {glyph}
        </button>
      {/each}
    </div>
  </form>
  {#if problem}<p class="error" role="alert">{problem}</p>{/if}
  {#snippet footer()}
    {#if pinned}<button class="btn" onclick={unpin}>Unpin</button>{/if}
    <span class="spacer"></span>
    <button class="btn" onclick={onclose}>Cancel</button>
    <button type="submit" form="pin-chat" class="btn btn-primary" disabled={!ready || saving}>
      {pinned ? 'Save' : 'Pin'}
    </button>
  {/snippet}
</Sheet>

<style>
  .row {
    display: flex;
    gap: var(--sp-2);
  }
  .field.emoji {
    flex: none;
    width: 56px;
    text-align: center;
  }
  .suggested {
    display: grid;
    grid-template-columns: repeat(6, max-content);
    justify-content: space-between;
    gap: var(--sp-1);
    margin-top: var(--sp-3);
  }
  .suggestion {
    display: grid;
    place-items: center;
    width: var(--ctl-lg);
    height: var(--ctl-lg);
    border-radius: var(--radius-sm);
    font-size: var(--text-lg);
  }
  .suggestion:hover {
    background: var(--bg-hover);
  }
  .suggestion[aria-pressed='true'] {
    background: var(--bg-active);
  }
  :global([data-phone]) .suggestion {
    width: 44px;
    height: 44px;
  }
</style>
