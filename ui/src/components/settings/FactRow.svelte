<script lang="ts">
  // Something to read rather than to set: a version, a size, a path.

  import type { Snippet } from 'svelte'
  import SettingRow from './SettingRow.svelte'

  let {
    label,
    value,
    info,
    warn = false,
    child = false,
    children,
  }: {
    label: string
    value?: string | null
    info?: string | null
    warn?: boolean
    child?: boolean
    children?: Snippet
  } = $props()
</script>

<SettingRow {label} {info} {child}>
  <span class="set-value" class:warn
    >{#if children}{@render children()}{:else}{value ?? '—'}{/if}</span
  >
</SettingRow>
