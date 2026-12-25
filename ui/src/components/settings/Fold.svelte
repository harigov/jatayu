<script lang="ts">
  // Words that open: a line with the app's own chevron, turned when what it
  // holds is showing. In place of the browser's triangle wherever Settings or
  // the first run folds something away. `Advanced` is the one for the foot of
  // a card.

  import type { Snippet } from 'svelte'
  import Icon from '../ui/Icon.svelte'

  let {
    label,
    open = false,
    class: kind = '',
    children,
  }: { label: string; open?: boolean; class?: string; children: Snippet } = $props()
</script>

<details class="fold {kind}" {open}>
  <summary><span class="turn"><Icon name="chevron" size={13} /></span>{label}</summary>
  {@render children()}
</details>

<style>
  summary {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 28px;
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--fg-muted);
    cursor: pointer;
    list-style: none;
  }
  summary::-webkit-details-marker {
    display: none;
  }
  summary:hover {
    color: var(--fg);
  }
  .turn {
    display: inline-flex;
    flex: none;
    transition: transform var(--fast) var(--ease);
  }
  details[open] > summary > .turn {
    transform: rotate(90deg);
  }
  :global([data-phone]) summary {
    min-height: 44px;
  }
</style>
