<script lang="ts">
  // What each card of the Overview store draws: the lookup.
  //
  // A card is a component in `../cards/`, one of its own or one of a small
  // family, named for its type in `../cards/registry.ts` -- a table the
  // compiler holds to the catalogue, so a card cannot be added and draw
  // nothing. The frame, the handles and the menu are `WidgetCard`; this is
  // only the contents.
  //
  // The editorial rule the four fixed panes were built under still holds and
  // is the reason the catalogue is a closed set: nothing is drawn that does
  // not change what somebody does next. Where a widget can be acted on it is
  // -- the habit chips log a reading, the goal meters open the goal in the
  // todo app, the timer stops -- because a number you cannot act on is a
  // number people stop reading.

  import type { Component } from 'svelte'
  import { proposals } from '../../lib/assistant/proposals.svelte'
  import type { OverviewCardType, Widget } from '../../lib/boards/dashboard'
  import { proposedTomorrow } from '../../lib/cards/tomorrow'
  import { OVERVIEW_CARDS } from '../cards/registry'

  const { widget }: { widget: Widget } = $props()

  // `PanelBody` sends an app's panel elsewhere, so the type here is one of
  // the table's. A card that declares no props is handed the widget all the
  // same.
  const Card = $derived(
    OVERVIEW_CARDS[widget.type as OverviewCardType] as Component<{
      widget: Widget
    }>,
  )

  // Here rather than in "Plan for tomorrow": every card on a page marks what
  // is proposed for tomorrow as seen, whether or not that card is on it.
  const tomorrowProposals = $derived(proposedTomorrow())

  $effect(() => {
    if (tomorrowProposals.length > 0) void proposals.markSeen(tomorrowProposals)
  })
</script>

<Card {widget} />
