<script lang="ts">
  // What draws a card, wherever it is placed: an app's own panel component,
  // reading that app's store, or `OverviewWidget`, reading the Overview
  // store -- see `panelHost` in `dashboard.ts`. The frame around it (the
  // heading, the handles) is `WidgetCard`'s, the same on every page.

  import type { Board } from '../../lib/boards/board.svelte'
  import { panelHost, type Widget } from '../../lib/boards/dashboard'
  import FeedPanel from '../feed/FeedPanel.svelte'
  import HealthPanel from '../health/HealthPanel.svelte'
  import MailPanel from '../mail/MailPanel.svelte'
  import MoneyPanel from '../money/MoneyPanel.svelte'
  import OverviewWidget from '../overview/OverviewWidget.svelte'
  import ScreenTimePanel from '../screentime/ScreenTimePanel.svelte'

  const { widget, board }: { widget: Widget; board: Board } = $props()

  const host = $derived(panelHost(widget.type))
</script>

{#if host === 'health'}
  <HealthPanel {widget} {board} />
{:else if host === 'mail'}
  <MailPanel {widget} {board} />
{:else if host === 'feed'}
  <FeedPanel {widget} {board} />
{:else if host === 'money'}
  <MoneyPanel {widget} {board} />
{:else if host === 'screentime'}
  <ScreenTimePanel {widget} {board} />
{:else}
  <OverviewWidget {widget} />
{/if}
