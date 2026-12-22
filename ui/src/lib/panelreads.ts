// Reading again the panels that load themselves.
//
// An app's own panels read their app's store when they mount (`SELF_LOADING`
// in `dashboard.ts`), and the Overview's store never reads for them -- so
// asking the Overview to refresh would leave every one of them as it was.
// This is the other half of that Refresh: each app with a panel on the page,
// asked once however many of its panels are there.

import { panelHost, type BoardApp, type Widget } from './dashboard'
import { feedHome } from './feedhome.svelte'
import { health } from './health.svelte'
import { mailHome } from './mailhome.svelte'
import { screentimeHome } from './screentimehome.svelte'

/** How each app's panels are read again, now, without blanking them. */
const REREAD: Record<BoardApp, () => Promise<unknown>> = {
  health: () => {
    // `ensureDashboard` draws what it has unless something says it is behind.
    health.markStale()
    return health.ensureDashboard()
  },
  mail: () => mailHome.refresh({ quiet: true }),
  feed: () => feedHome.refresh({ quiet: true }),
  screentime: () => screentimeHome.refresh(),
}

export async function rereadPanels(widgets: readonly Widget[]): Promise<void> {
  const hosts = new Set(widgets.map((w) => panelHost(w.type)))
  await Promise.all([...hosts].flatMap((host) => (host === 'overview' ? [] : [REREAD[host]()])))
}
