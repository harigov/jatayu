<script lang="ts">
  // A card somebody wrote themselves, in its frame. What the card around it
  // does for one that is gone is `WidgetCard`'s, which can take it off the page.

  import { customCards } from '../../lib/boards/custom-cards.svelte'
  import type { Widget } from '../../lib/boards/dashboard'
  import CustomFrame from './CustomFrame.svelte'

  const { widget }: { widget: Widget } = $props()

  const own = $derived(customCards.get(widget.subject))
</script>

{#if own}
  <CustomFrame name={own.card.name} body={own.body} style={own.style} />
{/if}
