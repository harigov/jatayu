// Opening a settings page at one of its tabs.

import { untrack } from 'svelte'
import { panels } from '../ui/panels.svelte'

/**
 * Take the part of a page a link named (`panels.settingsPart`) when it is one
 * of this page's, and clear it, so that opening the page again later is the
 * page's own choice. Called once, while the page is being set up.
 */
export function takesPart<T extends string>(ids: readonly T[], pick: (id: T) => void) {
  $effect.pre(() => {
    const part = panels.settingsPart
    if (part === null || !(ids as readonly string[]).includes(part)) return
    panels.settingsPart = null
    untrack(() => pick(part as T))
  })
}
