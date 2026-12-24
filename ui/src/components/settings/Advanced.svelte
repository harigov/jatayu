<script lang="ts">
  // What most people never need, folded away at the foot of a card: ports,
  // addresses, budgets, protocols.

  import type { Snippet } from 'svelte'
  import Icon from '../ui/Icon.svelte'

  let {
    label = 'Advanced',
    open = false,
    children,
  }: { label?: string; open?: boolean; children: Snippet } = $props()
</script>

<details class="set-advanced" {open}>
  <summary><span class="set-turn"><Icon name="chevron" size={13} /></span>{label}</summary>
  <div class="set-rows">{@render children()}</div>
</details>
