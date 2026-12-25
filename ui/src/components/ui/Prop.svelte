<script lang="ts">
  // One fact of an open thing: its name, and its value or the control that
  // sets it. Inside an element with the class `props`; the look is
  // `styles/controls.css`, "Properties".

  import type { Snippet } from 'svelte'
  import InfoTip from '../settings/InfoTip.svelte'

  let {
    label,
    for: control,
    tip,
    tall = false,
    children,
  }: {
    label: string
    /** The id of the control, so a press on the name reaches it. */
    for?: string
    /** What it means, behind a small ⓘ, where the name cannot say it. */
    tip?: string
    /** A value of several lines: its name stands level with the first. */
    tall?: boolean
    children: Snippet
  } = $props()
</script>

<div class="prop" class:tall>
  <span class="prop-name">
    {#if control}<label for={control}>{label}</label>{:else}{label}{/if}
    {#if tip}<InfoTip {label} text={tip} />{/if}
  </span>
  <div class="prop-value">{@render children()}</div>
</div>
