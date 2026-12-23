<script lang="ts">
  // The Save a page's draft ends on, pinned to the foot of the page by
  // `SettingsView`. Only for a page whose fields must be right together; every
  // other setting saves as it is changed. It has to be the last thing the page
  // draws, and not inside an element of its own.

  let {
    dirty,
    saving = false,
    notice,
    onsave,
  }: {
    dirty: boolean
    saving?: boolean
    /** "Saved.", or what went wrong. */
    notice?: string | null
    onsave: () => unknown
  } = $props()
</script>

<div class="save save-row">
  {#if notice}<span class="notice" role="status">{notice}</span>{:else if dirty}<span class="notice"
      >Not saved yet</span
    >{/if}
  <button class="btn btn-primary" onclick={() => void onsave()} disabled={saving || !dirty}>
    {saving ? 'Saving…' : 'Save'}
  </button>
</div>
