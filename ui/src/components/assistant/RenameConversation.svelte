<script lang="ts">
  // A conversation's title, changed by hand. It is written by the small model
  // after the first answer; a title given here is never written over.
  import { untrack } from 'svelte'
  import { agent } from '../../lib/assistant/agent.svelte'
  import type { ConversationSummary } from '../../lib/types'
  import Sheet from '../ui/Sheet.svelte'

  let { thread, onclose }: { thread: ConversationSummary; onclose: () => void } = $props()

  let title = $state(untrack(() => thread.title))
  const wanted = $derived(title.trim())

  function save(e?: Event) {
    e?.preventDefault()
    if (!wanted) return
    onclose()
    if (wanted !== thread.title) void agent.renameThread(thread.id, wanted)
  }

  function takeCaret(node: HTMLInputElement) {
    node.focus()
    node.select()
  }
</script>

<Sheet title="Rename conversation" {onclose} onsubmit={save}>
  <form id="rename-conversation" onsubmit={save}>
    <input
      class="field"
      aria-label="Title"
      autocomplete="off"
      maxlength="120"
      bind:value={title}
      use:takeCaret
    />
  </form>
  {#snippet footer()}
    <span class="spacer"></span>
    <button class="btn" onclick={onclose}>Cancel</button>
    <button type="submit" form="rename-conversation" class="btn btn-primary" disabled={!wanted}>
      Rename
    </button>
  {/snippet}
</Sheet>
