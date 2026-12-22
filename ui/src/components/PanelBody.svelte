<script lang="ts">
  // What draws a card, wherever it is placed: an app's own panel component,
  // reading that app's store, or `OverviewWidget`, reading the Overview
  // store -- see `panelHost` in `dashboard.ts`. The frame around it (the
  // heading, the handles) is `WidgetCard`'s, the same on every page.

  import type { Board } from '../lib/board.svelte'
  import { panelHost, type Widget } from '../lib/dashboard'
  import FeedPanel from './FeedPanel.svelte'
  import HealthPanel from './HealthPanel.svelte'
  import MailPanel from './MailPanel.svelte'
  import MoneyPanel from './MoneyPanel.svelte'
  import OverviewWidget from './OverviewWidget.svelte'
  import ScreenTimePanel from './ScreenTimePanel.svelte'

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
