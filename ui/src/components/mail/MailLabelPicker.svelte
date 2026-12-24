<script lang="ts">
  // "Label this thread as…" -- the proper picker `l` opens, in place of the
  // `window.prompt` this app used to fall back to. Shaped like
  // `MailSnoozePicker.svelte`, which is the "small sheet with one field and
  // a primary button" this app already has a pattern for; there is no
  // `list_labels` command yet for a real "choose an existing one" picker to
  // read from (see `shortcuts.svelte.ts`'s own note on the same gap), so
  // this is a text field rather than a list -- worth revisiting once real
  // accounts have real label lists to offer.

  import { focusOnMount } from '../../lib/ui/focus'
  import Sheet from '../ui/Sheet.svelte'

  let { onchoose, oncancel }: { onchoose: (label: string) => void; oncancel: () => void } = $props()

  let text = $state('')

  function submit() {
    const label = text.trim()
    if (label) onchoose(label)
  }
</script>

<!-- `Sheet` puts the picker away on Escape and a phone's back button, as Cancel does. -->
<Sheet title="Label as…" label="Label this conversation" onclose={oncancel} onsubmit={submit}>
  <form
    onsubmit={(e) => {
      e.preventDefault()
      submit()
    }}
  >
    <input
      class="field"
      use:focusOnMount
      bind:value={text}
      placeholder="Label name"
      aria-label="Label"
      autocomplete="off"
      spellcheck="false"
    />
  </form>

  {#snippet footer()}
    <span class="spacer"></span>
    <button class="btn" onclick={oncancel}>Cancel</button>
    <button class="btn btn-primary" disabled={!text.trim()} onclick={submit}>Add label</button>
  {/snippet}
</Sheet>

<style>
  /* ── On a phone ─────────────────────────────────────────────────────
     A field a finger tall, in letters iOS does not zoom into. */
  :global([data-phone]) .field {
    min-height: 44px;
    font-size: var(--text-md);
  }
</style>
