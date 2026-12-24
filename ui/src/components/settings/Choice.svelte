<script lang="ts" generics="T">
  // One of a few. The control follows from the choices, so two pages cannot
  // draw the same kind of choice two ways: a segmented control when they are
  // few and short enough to read at a glance, a menu when they are not
  // (`drawsAsSegments`).
  //
  // Not for choices that each carry facts or buttons of their own -- a search
  // engine, a local model, a theme: those are cards to pick from.

  import { tick } from 'svelte'
  import { drawsAsSegments } from '../../lib/settings/settings-choice'
  import Segmented from '../ui/Segmented.svelte'

  let {
    id,
    label,
    value,
    options,
    disabled = false,
    describedby,
    onchange,
  }: {
    id?: string
    /** Its name, for a screen reader. */
    label: string
    value: T
    options: readonly { value: T; label: string; disabled?: boolean }[]
    disabled?: boolean
    describedby?: string
    onchange: (value: T) => unknown
  } = $props()

  const segments = $derived(drawsAsSegments(options.map((o) => o.label)))
  const at = $derived(options.findIndex((o) => o.value === value))
  /** A menu shows what was picked by itself: once the change has been answered
   *  it is put back to what is so, in case it was refused. */
  async function picked(e: Event & { currentTarget: HTMLSelectElement }) {
    const menu = e.currentTarget
    const option = options[Number(menu.value)]
    if (option) await onchange(option.value)
    await tick()
    menu.value = String(at)
  }
</script>

{#if segments}
  <Segmented
    {value}
    {options}
    {onchange}
    {label}
    {describedby}
    {id}
    {disabled}
    type="button"
    tabindex={-1}
    keys
  />
{:else}
  <select
    {id}
    class="field set-select"
    aria-label={label}
    aria-describedby={describedby}
    {disabled}
    value={at}
    onchange={picked}
  >
    {#each options as o, i (i)}<option value={i} disabled={o.disabled}>{o.label}</option>{/each}
  </select>
{/if}
