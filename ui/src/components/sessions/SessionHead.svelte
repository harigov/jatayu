<script lang="ts">
  // The top of the pane, whichever of its pages is showing.

  import type { Snippet } from 'svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import IconButton from '../ui/IconButton.svelte'

  let {
    title,
    sub,
    onback,
    onclose,
    away = false,
    children,
  }: {
    title: string
    sub?: string
    onback?: () => void
    onclose: () => void
    /** Something is under way, which goes on: on a phone the sheet is put down
     *  rather than closed. */
    away?: boolean
    /** Buttons before the close. */
    children?: Snippet
  } = $props()

  const down = $derived(away && phone.on)
</script>

<header class="head">
  {#if onback}
    <IconButton icon="chevron" label="Back" class="back" onclick={onback} />
  {/if}
  <div class="words">
    <h2 class="pane-title">{title}</h2>
    {#if sub}<p>{sub}</p>{/if}
  </div>
  {@render children?.()}
  <IconButton
    icon={down ? 'chevron' : 'close'}
    label="Close"
    class={down ? 'down' : ''}
    onclick={onclose}
  />
</header>

<style>
  .head {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    padding: var(--sp-3) var(--sp-3) var(--sp-2) var(--sp-5);
  }
  .head :global(.back) {
    margin-left: calc(-1 * var(--sp-3));
  }
  .head :global(.back svg) {
    rotate: 180deg;
  }
  .head :global(.down svg) {
    rotate: 90deg;
  }
  .words {
    flex: 1;
    min-width: 0;
  }
  h2 {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  p {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  :global([data-phone]) .head {
    min-height: 52px;
    padding-left: var(--sp-4);
  }
  :global([data-phone]) .head :global(.icon-button) {
    width: 44px;
    height: 44px;
  }
</style>
