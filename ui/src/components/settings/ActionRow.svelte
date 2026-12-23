<script lang="ts">
  // Something to do now, with the button at the right: "Check for updates",
  // "Rescan". A `danger` one asks first: that is the caller's `ConfirmDialog`.

  import SettingRow from './SettingRow.svelte'

  let {
    label,
    hint,
    info,
    button,
    busy = false,
    disabled = false,
    danger = false,
    primary = false,
    child = false,
    onclick,
  }: {
    label: string
    hint?: string | null
    info?: string | null
    /** The button's word: "Check", "Change…". */
    button: string
    busy?: boolean
    disabled?: boolean
    danger?: boolean
    primary?: boolean
    child?: boolean
    onclick: () => unknown
  } = $props()
</script>

<SettingRow {label} {hint} {info} {child}>
  <button
    type="button"
    class="btn"
    class:btn-outline={!primary && !danger}
    class:btn-primary={primary && !danger}
    class:btn-ghost-danger={danger}
    disabled={disabled || busy}
    onclick={() => void onclick()}
  >
    {#if busy}<span class="spinner"></span>{/if}
    {button}
  </button>
</SettingRow>
