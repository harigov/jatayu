<script lang="ts">
  // A setting's name and line on the left, whatever sets it on the right. What
  // the other rows are made of; used directly for a control none of them draws.

  import type { Snippet } from 'svelte'
  import type { SymbolName } from '../../lib/symbols'
  import Symbol from '../ui/Symbol.svelte'
  import InfoTip from '../ui/InfoTip.svelte'

  let {
    label,
    symbol,
    tint,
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
    /** The app's own mark before its name, where the rows are apps. */
    symbol?: SymbolName
    /** The mark's colour. */
    tint?: string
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
  {#if symbol}<span class="mark" style:color={tint}><Symbol name={symbol} size={20} /></span>{/if}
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

<style>
  .mark {
    display: inline-flex;
    flex: none;
    margin-right: calc(-1 * var(--sp-2));
    color: var(--fg-muted);
  }
  /* On the name's line, which on a phone's switch row starts a little down. */
  :global([data-phone]) .mark {
    margin-top: 3px;
  }
</style>
