<script lang="ts">
  // One line of what a prompt is told: its words, changed in place and saved
  // on leaving them, quietly what is known about it, and the way to take it
  // out.

  import { MAX_LINE_CHARS } from '../../lib/assistant/learned'
  import { focusOnMount } from '../../lib/ui/focus'
  import IconButton from '../ui/IconButton.svelte'

  let {
    text,
    note = null,
    removeLabel,
    onsave,
    onremove,
  }: {
    text: string
    /** Why it is there, and since when. */
    note?: string | null
    /** What taking it out is called. */
    removeLabel: string
    /** Answers why it was refused, or `null`. */
    onsave: (text: string) => Promise<string | null>
    onremove: () => void
  } = $props()

  let editing = $state(false)
  let draft = $state('')
  let error = $state<string | null>(null)

  function begin() {
    draft = text
    error = null
    editing = true
  }

  async function commit() {
    if (!editing) return
    const said = draft.trim()
    if (!said || said === text) {
      editing = false
      return
    }
    error = await onsave(said)
    if (error === null) editing = false
  }
</script>

<div class="set-row line">
  <div class="set-words">
    {#if editing}
      <textarea
        class="field"
        rows="2"
        aria-label="Line"
        maxlength={MAX_LINE_CHARS}
        bind:value={draft}
        use:focusOnMount
        onblur={() => void commit()}
        onkeydown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault()
            void commit()
          }
          if (e.key === 'Escape') editing = false
        }}
      ></textarea>
      {#if error}<span class="set-problem" role="alert">{error}</span>{/if}
    {:else}
      <button class="words" title="Edit" onclick={begin}>{text}</button>
    {/if}
    {#if note}<span class="set-hint">{note}</span>{/if}
  </div>
  {#if !editing}
    <IconButton icon="close" label={removeLabel} size="small" onclick={onremove} />
  {/if}
</div>

<style>
  .line {
    flex-wrap: nowrap;
    align-items: flex-start;
  }
  .words {
    color: var(--fg);
    font-size: var(--text-base);
    text-align: left;
    overflow-wrap: anywhere;
  }
  .words:hover {
    text-decoration: underline dotted;
  }
  textarea {
    width: 100%;
    resize: vertical;
    line-height: var(--leading-normal);
  }
  :global([data-phone]) .words {
    min-height: 44px;
  }
  :global([data-phone]) .line :global(.icon-button) {
    width: 44px;
    height: 44px;
  }
</style>
