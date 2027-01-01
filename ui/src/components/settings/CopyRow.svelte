<script lang="ts">
  // Something to take elsewhere: an address to paste into another service.
  // It can be picked by hand too, where there is no clipboard to write to.

  import SettingRow from './SettingRow.svelte'

  let { label, hint, value }: { label: string; hint?: string | null; value: string } = $props()

  let copied = $state(false)

  async function copy() {
    await navigator.clipboard.writeText(value)
    copied = true
    setTimeout(() => (copied = false), 2000)
  }
</script>

<SettingRow {label} {hint} stack>
  <div class="copy">
    <code>{value}</code>
    <button class="btn btn-outline" aria-label="Copy {label}" onclick={() => void copy()}>
      {copied ? 'Copied' : 'Copy'}
    </button>
  </div>
</SettingRow>

<style>
  .copy {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
  }
  code {
    flex: 1;
    min-width: 0;
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    overflow-wrap: anywhere;
    /* The window turns selection off everywhere (app.css). */
    user-select: text;
  }
</style>
