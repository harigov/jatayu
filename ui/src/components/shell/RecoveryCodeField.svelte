<script lang="ts">
  // Where a recovery code is typed or pasted: the lock screen, and restoring a
  // backup. Two lines, because the whole code -- eight groups of four -- has to
  // be in view to be checked against the paper it came from, and one line of a
  // lock screen, or of a phone, shows about half of it.
  import { focusOnMount } from '../../lib/ui/focus'

  let {
    value = $bindable(''),
    disabled = false,
  }: {
    value?: string
    disabled?: boolean
  } = $props()

  /** Enter sends the form, as in any one-line field. */
  function onkeydown(e: KeyboardEvent & { currentTarget: HTMLTextAreaElement }) {
    if (e.key !== 'Enter' || e.isComposing) return
    e.preventDefault()
    e.currentTarget.form?.requestSubmit()
  }
</script>

<textarea
  class="field code"
  rows="2"
  data-first
  placeholder="Recovery code"
  aria-label="Recovery code"
  autocomplete="off"
  autocapitalize="characters"
  spellcheck="false"
  bind:value
  {disabled}
  {onkeydown}
  use:focusOnMount
></textarea>

<style>
  .code {
    display: block;
    width: 100%;
    height: auto;
    min-height: 0;
    /* Four groups and their dashes to a line, so the code sits in two even
       halves however wide the box is. */
    padding: var(--sp-2) max(var(--sp-3), calc((100% - 22ch) / 2));
    resize: none;
    text-align: center;
    font-family: var(--font-mono);
    line-height: var(--leading-snug);
  }
  .code::placeholder {
    font-family: var(--font-ui);
  }
</style>
