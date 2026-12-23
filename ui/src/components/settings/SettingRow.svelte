<script lang="ts">
  // A setting's name and line on the left, whatever sets it on the right. What
  // the other rows are made of; used directly for a control none of them draws.

  import type { Snippet } from 'svelte'
  import InfoTip from './InfoTip.svelte'

  let {
    label,
    hint,
    info,
    for: forId,
    labelId,
    hintId,
    disabled = false,
    child = false,
    stack = false,
    children,
  }: {
    label: string
    /** One short line. What it does, or what it costs. */
    hint?: string | null
    /** The (i)'s text. */
    info?: string | null
    /** The control's id, so its name is a label that can be pressed. */
    for?: string
    labelId?: string
    hintId?: string
    disabled?: boolean
    /** Set in under the row it depends on. */
    child?: boolean
    /** The control under the words at the row's full width: a text box. */
    stack?: boolean
    children?: Snippet
  } = $props()
</script>

<div class="set-row" class:disabled class:child class:stack>
  <div class="set-words">
    <span class="set-name">
      {#if forId}<label for={forId} id={labelId}>{label}</label>{:else}<span id={labelId}
          >{label}</span
        >{/if}
      {#if info}<InfoTip text={info} {label} />{/if}
    </span>
    {#if hint}<span class="set-hint" id={hintId}>{hint}</span>{/if}
  </div>
  {#if children}<div class="set-control">{@render children()}</div>{/if}
</div>
