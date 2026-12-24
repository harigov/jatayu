<script lang="ts">
  // The few words a chart says about the point under the pointer, over it at
  // the top of the plot.
  //
  // Use it inside a chart's own `position: relative` box, drawn only while a
  // point is under the pointer. `onpick` makes it a button, for a phone, where
  // pressing the point cannot both show it and open it. Not a tooltip for a
  // control (`title`, drawn by `Tooltips`), and not a legend.

  import Icon from '../Icon.svelte'

  let {
    x,
    text,
    onpick,
  }: {
    /** Where its middle goes, in pixels from the left of the box. */
    x: number
    text: string
    onpick?: (e: MouseEvent) => void
  } = $props()
</script>

{#if onpick}
  <button type="button" class="tip go" style="left: {x}px" onclick={onpick}>
    {text}
    <Icon name="chevron" size={12} weight={2} />
  </button>
{:else}
  <div class="tip" style="left: {x}px">{text}</div>
{/if}

<style>
  .tip {
    position: absolute;
    top: 0;
    translate: -50% 0;
    padding: 3px var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-raised);
    box-shadow: var(--shadow-sm);
    color: var(--fg);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    pointer-events: none;
  }
  .tip.go {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    min-height: 34px;
    padding: 0 var(--sp-3);
    color: var(--accent);
    font-weight: 600;
    pointer-events: auto;
  }
</style>
