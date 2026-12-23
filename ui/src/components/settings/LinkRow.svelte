<script lang="ts">
  // The way to another page of Settings, or to something that opens over this
  // one: the whole row is the button.

  import type { SettingsTarget } from '../../lib/settings/settings-map'
  import { panels } from '../../lib/ui/panels.svelte'
  import Icon from '../ui/Icon.svelte'

  let {
    label,
    hint,
    value,
    tab,
    part,
    section,
    child = false,
    onclick,
  }: {
    label: string
    hint?: string | null
    /** What it is set to there: "Brave Search". */
    value?: string | null
    tab?: SettingsTarget
    part?: string
    section?: string
    child?: boolean
    onclick?: () => unknown
  } = $props()

  function go() {
    if (onclick) void onclick()
    else if (tab) panels.openSettings(tab, part ?? null, section ?? null)
  }
</script>

<button type="button" class="set-row set-link" class:child onclick={go}>
  <span class="set-words">
    <span class="set-name">{label}</span>
    {#if hint}<span class="set-hint">{hint}</span>{/if}
  </span>
  {#if value}<span class="set-value">{value}</span>{/if}
  <span class="set-go"><Icon name="chevron" size={14} /></span>
</button>
