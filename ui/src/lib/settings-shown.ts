/**
 * Which pages of Settings this window offers.
 *
 * A page is left out only when nothing on it could be set here: a page with
 * something for everybody stays, and leaves out the rows that need what is
 * missing -- the search engine is the library's and a meeting brief's too, so
 * Web search is there with no assistant. An empty page that explains why it is
 * empty is worse than no page.
 */
import { admin } from './admin.svelte'
import { agent } from './agent.svelte'
import { isWeb, mobileShell } from './api'
import { files } from './files.svelte'
import { meetings } from './meetings.svelte'
import type { SettingsEntry, SettingsTab } from './settings-map'
import { app } from './state.svelte'

/** A phone that keeps the vault itself, with no computer behind it. */
export const phoneVault = () => mobileShell && !!app.boot?.local

export function settingsTabShown(tab: SettingsTab): boolean {
  switch (tab) {
    case 'activity':
    case 'models':
    case 'ai':
    case 'assistant':
    case 'memory':
    case 'skills':
      return agent.supported
    case 'routines':
    case 'briefs':
      return agent.supported && app.supportsRoutines
    // The keys are the computer's; on a phone, its own keyboard, which types
    // through the computer that holds the vault.
    case 'keys':
      return !isWeb && !phoneVault()
    case 'accounts':
      return app.canShow('mail') || app.canShow('calendar')
    case 'sorting':
      return app.canShow('mail')
    case 'writing':
      return agent.supported && app.canShow('mail')
    case 'feed':
    case 'money':
    case 'screentime':
    case 'health':
      return app.canShow(tab)
    case 'files':
      return files.supported && app.canShow('files')
    case 'meetings':
      return meetings.supported && app.canShow('notes')
    case 'keepintouch':
      return app.canShow('library')
    case 'templates':
      return app.supportsNotes
    case 'server':
      return admin.visible
    default:
      return true
  }
}

/** Whether the search box should offer `entry` here. */
export function settingsEntryShown(entry: SettingsEntry): boolean {
  if (entry.only === 'desktop' && (isWeb || mobileShell)) return false
  if (entry.only === 'phone' && !mobileShell) return false
  return settingsTabShown(entry.tab)
}
