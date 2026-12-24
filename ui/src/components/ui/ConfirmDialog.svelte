<script lang="ts">
  import { focusOnMount } from '../../lib/ui/focus'
  import Sheet from './Sheet.svelte'

  let {
    title,
    detail = '',
    confirmLabel = 'Delete',
    danger = true,
    confirmDisabled = false,
    onconfirm,
    oncancel,
  }: {
    title: string
    detail?: string
    confirmLabel?: string
    /** Style the confirming button as destructive. */
    danger?: boolean
    /** Refuse confirming while something is still being read or done. */
    confirmDisabled?: boolean
    onconfirm: () => void
    oncancel: () => void
  } = $props()

  // Shown for as long as it exists, so a phone's back button is a "no"
  // (`Sheet` does that, and Escape).
</script>

<Sheet label={title} role="alertdialog" onclose={oncancel}>
  <h2>{title}</h2>
  {#if detail}<p class="hint">{detail}</p>{/if}
  <div class="sheet-row">
    <span class="spacer"></span>
    <!-- Focus lands here, not on the destructive button beside it: this
         dialog appears *because* something irreversible was asked for, and
         Enter on a dialog you have not finished reading should not be the
         thing that deletes an entry. Tab reaches the other one in one step. -->
    <button class="btn" use:focusOnMount onclick={oncancel}>Cancel</button>
    <button
      class="btn"
      class:btn-danger={danger}
      class:btn-primary={!danger}
      disabled={confirmDisabled}
      onclick={onconfirm}>{confirmLabel}</button
    >
  </div>
</Sheet>

<style>
  h2 {
    font-size: var(--text-md);
    font-weight: 600;
    letter-spacing: -0.008em;
  }
  h2 + :global(.hint) {
    margin-top: var(--sp-2);
  }
</style>
