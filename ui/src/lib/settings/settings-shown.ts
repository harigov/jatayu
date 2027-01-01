/**
 * Which pages of Settings this window offers.
 *
 * A page is left out only when nothing on it could be set here: a page with
 * something for everybody stays, and leaves out the rows that need what is
 * missing -- the search engine is the library's and a meeting brief's too, so
 * Web search is there with no assistant. An empty page that explains why it is
 * empty is worse than no page.
 */
import { admin } from '../admin/admin.svelte'
import { agent } from '../assistant/agent.svelte'
import { isWeb, mobileShell } from '../api'
import { badge } from '../shell/badge.svelte'
import { files } from '../files/files.svelte'
import { meetings } from '../meetings/meetings.svelte'
import { isIOS } from '../platform'
import type { SettingsEntry, SettingsTab } from './settings-map'
import { app } from '../state.svelte'

/** A phone that keeps the vault itself, with no computer behind it. */
export const phoneVault = () => app.vaultOnThisPhone

/** A window onto a vault another computer serves, or a phone: Devices says so
 *  where its sections would be. */
export const servesNothing = () => isWeb || !!app.remote || !app.can('serveOthers')

export function settingsTabShown(tab: SettingsTab): boolean {
  switch (tab) {
    case 'models':
    case 'ai':
    case 'assistant':
    case 'memory':
    case 'skills':
      return agent.supported
    case 'routines':
    case 'briefs':
      return agent.supported && app.supportsRoutines
    case 'accounts':
      // A phone's own contacts and calendars are there whatever apps are on.
      return mobileShell || app.canShow('mail') || app.canShow('calendar')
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

/**
 * Whether a page that is offered offers its tab `part` here. The pages with
 * tabs that come and go filter them with this, so that search never leads to
 * one that is not drawn. What only the shell can answer -- whether there is a
 * microphone -- is left to the page.
 */
export function settingsPartShown(tab: SettingsTab, part: string): boolean {
  switch (`${tab}/${part}`) {
    case 'activity/work':
      return app.supportsRoutines || app.supportsJobs
    case 'activity/changes':
      // Mail's own actions are listed under the changes.
      return app.supportsRoutines || app.supportsJobs || app.canShow('mail')
    case 'ai/mail':
      return app.canShow('mail')
    case 'activity/notifications':
    case 'notices/reminders':
    case 'notices/sources':
    case 'notices/quiet':
    case 'keys/typing':
    case 'keys/talk':
    case 'keys/microphone':
    case 'web/access':
      return agent.supported
    case 'web/sites':
      return agent.supported && app.can('runPrograms')
    case 'profile/areas':
      return app.supportsOverview
    case 'profile/now':
    case 'profile/feedback':
      return app.supportsAssistant
    case 'assistant/proactive':
      return app.supportsProposals || agent.settings?.dreaming === true
    case 'assistant/computer':
      // The host can, but only a desktop window has a desk to lend it.
      return app.can('runPrograms') && !isWeb && !mobileShell
    case 'meetings/calls':
      // These are the vault's, for the computer that records: every window
      // onto it changes them.
      return app.can('recordMeetings')
    case 'connections/browser':
      return !isWeb && !mobileShell && app.supportsScreenTime
    default:
      return true
  }
}

/** Where models run is set on the computer that runs them, in its own app. */
export const modelPlaceShown = () => !isWeb && !mobileShell && !app.remote

/** The same for a section that is not always drawn on its page. */
function sectionShown(tab: SettingsTab, title: string): boolean {
  switch (`${tab}/${title}`) {
    case 'general/Time zone':
    case 'appearance/Young Jatayu':
    case 'notices/Your phones':
    case 'keys/Writing help':
      return agent.supported
    case 'general/This computer':
      return !isWeb && !mobileShell
    case 'models/Where models run':
      return modelPlaceShown()
    case 'notices/Mail':
      return app.canShow('mail')
    case 'notices/Icon badge':
      return badge.supported
    case 'vault/Locking':
    case 'vault/Opening':
    case 'vault/Password':
    case 'vault/Recovery code':
      return app.status?.encrypted === true
    case 'files/Encryption':
      return !files.sealsEverything
    case 'files/On this computer':
      return !!app.remote
    case 'devices/Use Jatayu from another computer':
      return !servesNothing() || phoneVault()
    case 'devices/Open in a browser':
      return !servesNothing()
    case 'web/Sites read in your browser':
      return app.can('serveOthers')
    // A phone with its own vault runs neither kind of model itself.
    case 'models/Speech and voice together':
      return !phoneVault()
    case 'meetings/Meeting notes':
      return app.can('recordMeetings')
    case 'feed/Downloads':
      return phoneVault()
    default:
      return true
  }
}

/** Whether the search box should offer `entry` here. */
export function settingsEntryShown(entry: SettingsEntry): boolean {
  if (entry.only === 'desktop' && (isWeb || mobileShell)) return false
  if (entry.only === 'phone' && !mobileShell) return false
  if (entry.only === 'iphone' && !(mobileShell && isIOS())) return false
  if (!settingsTabShown(entry.tab)) return false
  // One row of a section that is otherwise everybody's.
  if (entry.tab === 'data' && entry.label === 'Cards' && !app.canShow('practice')) return false
  if (entry.part && !settingsPartShown(entry.tab, entry.part)) return false
  return !entry.at || sectionShown(entry.tab, entry.at)
}
