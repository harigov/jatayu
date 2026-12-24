<script lang="ts">
  // What draws a card, wherever it is placed: an app's own panel component,
  // reading that app's store, or `OverviewWidget`, reading the Overview
  // store -- see `panelHost` in `dashboard.ts`. The frame around it (the
  // heading, the handles) is `WidgetCard`'s, the same on every page. The
  // table names every host `panelHost` can answer, so a new app's page
  // without a panel here does not compile.

  import type { Component } from 'svelte'
  import type { Board } from '../../lib/boards/board.svelte'
  import { panelHost, type BoardApp, type Widget } from '../../lib/boards/dashboard'
  import FeedPanel from '../feed/FeedPanel.svelte'
  import HealthPanel from '../health/HealthPanel.svelte'
  import MailPanel from '../mail/MailPanel.svelte'
  import MoneyPanel from '../money/MoneyPanel.svelte'
  import OverviewWidget from '../overview/OverviewWidget.svelte'
  import ScreenTimePanel from '../screentime/ScreenTimePanel.svelte'

  const { widget, board }: { widget: Widget; board: Board } = $props()

  const HOSTS = {
    health: HealthPanel,
    mail: MailPanel,
    feed: FeedPanel,
    money: MoneyPanel,
    screentime: ScreenTimePanel,
    // Takes no `board`: its cards read and change the Overview store.
    overview: OverviewWidget,
  } satisfies Record<BoardApp | 'overview', Component<{ widget: Widget; board: Board }>>

  const Host = $derived(HOSTS[panelHost(widget.type)])
</script>

<Host {widget} {board} />
