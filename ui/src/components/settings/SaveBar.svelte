<script lang="ts">
  // The Save a page's draft ends on, pinned to the foot of the page by
  // `SettingsView`. Only for a page whose fields must be right together; every
  // other setting saves as it is changed. It has to be the last thing the page
  // draws, and not inside an element of its own. With nothing changed and
  // nothing to say it is not drawn, so it covers none of the page.

  let {
    dirty,
    saving = false,
    notice,
    problem,
    onsave,
  }: {
    dirty: boolean
    saving?: boolean
    /** "Saved." */
    notice?: string | null
    /** What went wrong, in place of it. */
    problem?: string | null
    onsave: () => unknown
  } = $props()
</script>

{#if dirty || saving || notice || problem}
  <div class="save save-row">
    {#if problem}<span class="notice set-problem" role="alert">{problem}</span
      >{:else if notice}<span class="notice" role="status">{notice}</span>{:else if dirty}<span
        class="notice">Not saved yet</span
      >{/if}
    <button class="btn btn-primary" onclick={() => void onsave()} disabled={saving || !dirty}>
      {saving ? 'Saving…' : 'Save'}
    </button>
  </div>
{/if}
