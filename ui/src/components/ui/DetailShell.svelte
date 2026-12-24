<script lang="ts">
  // Where an open thing's action pane goes: above it beside a pointer, at its
  // foot on a phone. Written here once, so a screen cannot put its bar in the
  // wrong place on one of the two.
  //
  // Use it around whatever the pane acts on, inside the screen's own element
  // (an `aside`, a column): it draws no element of its own, so the screen's
  // CSS sees the pane and the content as its own children. Not for a pane
  // that is drawn in one place only (the ticked files, a practice page), or
  // that hangs something from the pane itself (a story's reading settings):
  // those write `ActionPane`.

  import type { Snippet } from 'svelte'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import { phone } from '../../lib/phone/phone.svelte'
  import ActionPane from './ActionPane.svelte'

  let {
    spec,
    label,
    children,
  }: {
    /** `null` while there is nothing to act on: no pane, only the content. */
    spec: ActionPaneSpec | null | false | undefined
    /** The pane's name, for a screen reader. */
    label: string
    children: Snippet
  } = $props()
</script>

{#if spec && !phone.on}
  <ActionPane {spec} {label} />
{/if}
{@render children()}
{#if spec && phone.on}
  <ActionPane {spec} {label} />
{/if}
