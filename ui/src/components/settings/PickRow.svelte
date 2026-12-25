<script lang="ts">
  // One of a few that each have facts or buttons of their own: a search
  // engine, a model on this computer. A row each, with a dot at its left.
  //
  // `onpick` may answer a promise; the dot is put back to `picked` after it,
  // so a choice that was refused is not shown as made.

  import type { Snippet } from 'svelte'
  import InfoTip from '../ui/InfoTip.svelte'

  let {
    group,
    label,
    hint,
    info,
    picked,
    disabled = false,
    onpick,
    children,
  }: {
    /** The name the rows of one choice share. */
    group: string
    label: string
    hint?: string | null
    info?: string | null
    picked: boolean
    disabled?: boolean
    onpick: () => unknown
    /** At the right: Download, a size, a tag. */
    children?: Snippet
  } = $props()

  const id = $props.id()

  async function changed(e: Event & { currentTarget: HTMLInputElement }) {
    const dot = e.currentTarget
    await onpick()
    dot.checked = picked
  }
</script>

<div class="set-row set-pick" class:disabled>
  <input
    {id}
    type="radio"
    name={group}
    checked={picked}
    {disabled}
    aria-describedby={hint ? `${id}-hint` : undefined}
    onchange={changed}
  />
  <div class="set-words">
    <span class="set-name">
      <label for={id}>{label}</label>
      {#if info}<InfoTip text={info} {label} />{/if}
    </span>
    {#if hint}<label class="set-hint" for={id} id="{id}-hint">{hint}</label>{/if}
  </div>
  {#if children}<div class="set-control">{@render children()}</div>{/if}
</div>
