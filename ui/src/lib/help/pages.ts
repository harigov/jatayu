// Every help page, read into the chunk that draws them (`HelpPanel.svelte`,
// loaded the first time help is opened).

import { GROUPS, parsePage, type HelpPage } from './help'

const files = import.meta.glob<string>('../../help/*.md', {
  query: '?raw',
  import: 'default',
  eager: true,
})

/** In the order of the topics: by group, and by `order` within one. */
export const PAGES: HelpPage[] = Object.entries(files)
  .map(([path, source]) => ({
    page: parsePage(path.replace(/^.*\/|\.md$/g, ''), source),
    order: Number(/^order: *(\d+)$/m.exec(source)?.[1] ?? 99),
  }))
  .sort(
    (a, b) =>
      GROUPS.indexOf(a.page.group) - GROUPS.indexOf(b.page.group) ||
      a.order - b.order ||
      a.page.title.localeCompare(b.page.title),
  )
  .map(({ page }) => page)

export function pageOf(id: string): HelpPage | undefined {
  return PAGES.find((p) => p.id === id)
}

/** What is on screen: a page of Settings, an app, or one of the screens before
 *  either, which name their page themselves. */
export interface Here {
  settings: string | null
  app: string | null
  page?: string
}

export function pageFor(at: Here): HelpPage | undefined {
  if (at.page) return pageOf(at.page)
  if (at.settings) return PAGES.find((p) => p.settings.includes(at.settings!))
  return at.app ? PAGES.find((p) => p.app === at.app) : undefined
}
