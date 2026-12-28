// What is on screen right now, and what the bar at the top searches.
//
// Two questions every app answers for itself through `apps.ts` -- see
// `AppModule.onScreen` and `AppModule.search` -- asked from the one module
// that may import every store to hand them over. `apps.ts` cannot (see its
// header on the import cycle that would close), and neither the composer
// nor the bar should have to know which stores exist.
//
// Settings is the one thing answered here rather than by an app: it is drawn
// where the open app would be, not over it, so while it is showing the app
// underneath is not on screen at all -- even though `app.section` still
// names it, so that closing Settings goes back there.

import { activity } from '../activity/activity.svelte'
import { APPS, type AppDeps, type AppSearch } from '../apps'
import { calendar } from '../calendar/calendar.svelte'
import { feed } from '../feed/feed.svelte'
import { files } from '../files/files.svelte'
import { health } from '../health/health.svelte'
import { library } from '../library/library.svelte'
import { mail } from '../mail/mail.svelte'
import { money } from '../money/money.svelte'
import { notes } from '../notes/notes.svelte'
import type { Seen, Showing } from './onscreen'
import { overview } from '../overview/overview.svelte'
import { panels, type SettingsTab } from '../ui/panels.svelte'
import { player } from '../player/player.svelte'
import { practice } from '../practice/practice.svelte'
import { reader } from '../reader/reader.svelte'
import { screentime } from '../screentime/screentime.svelte'
import { app } from '../state.svelte'
import { todo } from '../todo/todo.svelte'
import type { OnScreenApp } from '../types'

/** Every app's store, as `apps.ts` asks for them. */
export const deps: AppDeps = {
  app,
  notes,
  todo,
  calendar,
  library,
  mail,
  feed,
  money,
  screentime,
  files,
  health,
  practice,
  overview,
}

/** Each Settings tab, as the model is told it. Not the drawn labels, which
 *  live with their icons in `SettingsView.svelte`; these only need to say
 *  which page it is. */
const SETTINGS_PAGES: Record<SettingsTab, string> = {
  activity:
    'the Activity page, what waits for their answer (questions and suggestions), what the assistant is working on and did, every notification, what it changed, and when Jatayu was used',
  general: 'the General page, which apps are on, the tray, their time zone, setup and updates',
  appearance: 'the Appearance page, the theme and the bird',
  notices:
    'the Notifications page, reminders, how each source reaches them, quiet times and their devices',
  keys: 'the Keyboard & voice page, shortcuts, voice typing, the voice assistant key, calling Jatayu by name and the microphone',
  profile:
    'the About you page, their profile, areas, what matters to them this month, week and today, feedback, and the days the assistant leaves them be',
  accounts: 'the Accounts page, their mailboxes and calendars',
  models: 'the Models page, which model each kind of work runs on',
  web: 'the Web search page, the search engine, what the assistant may do on the web, and the websites it can search by name',
  ai: 'the AI features page, what the models are used for: mail sorting and drafting, filing, and the little things done inside each app',
  assistant:
    "the Assistant page, the assistant's own settings, including the nightly review, whether and how hard it reaches out to them, and what it may do on this computer",
  memory: 'what the assistant remembers about them, and its picture of their life',
  skills: "the assistant's skills",
  routines: "the assistant's routines",
  briefs: 'the Briefs page, when each brief comes, what it covers and where it goes',
  connections:
    'the Connections page, the services (Slack, Linear, GitHub, …) the assistant can use, the other agents that may use this vault, and the browser extension',
  sorting: 'the Mail page, the categories their mail is sorted into, follow-ups and the Screener',
  writing: 'the Mail writing page, how they want mail written for them to sound',
  feed: 'the Feed page, what podcasts download and keep, how Recommended is ranked, and the player',
  money: 'the Money page, where the keys for linking banks through Plaid are kept',
  screentime:
    'the Screen time page, whether this computer records which app or site is in use, and their limits',
  files:
    'the Files page, where the files folder is, which apps keep their files encrypted, and what is read',
  health:
    'the Health page, where health data comes from and the units and goals it is shown against',
  meetings: 'the Meetings page',
  keepintouch: 'the Keeping in touch page, how often to keep up with people',
  templates:
    'the Templates page, the shapes their journal entries, notes and meeting notes start from',
  vault: 'the Security page, how the vault is locked and opened',
  devices: 'the Devices page, the phones, browsers and computers that can reach this vault',
  backup: 'the Backup page, where encrypted copies of the vault go and how the last one went',
  data: 'the Import & export page',
  trash: 'the Recently deleted page, what they deleted lately and can still put back',
  server:
    "the Server page, for whoever runs a shared server: the people on it, their devices, the shared models and each person's use of them",
}

/** `list` with every reference already in `told` taken out, and the rest
 *  recorded there: one record named by two lists is told once. */
function untold(list: Seen[] | undefined, told: Set<string>): Seen[] {
  return (list ?? []).filter((s) => {
    const key = `${s.kind}:${s.id}`
    if (told.has(key)) return false
    told.add(key)
    return true
  })
}

/**
 * What the app says it shows, with the document in the reader added to it.
 *
 * The reader is on the stage over whichever app it was opened from, so it is
 * not any one app's to describe -- Files, the library and the assistant's own
 * page all open it. What is open comes first, most specific first: the
 * document, then whatever the app itself had open. The item it was opened
 * from goes with what holds it, outermost first, unless the app already has
 * it open. Where in the document they are rides along as `reader`.
 */
function withReader(showing: Showing): Showing {
  const at = reader.at
  if (at === null || !reader.shown) return showing
  const mine = reader.showing
  const told = new Set<string>()
  const open = untold([...(mine.open ?? []), ...(showing.open ?? [])], told)
  const within = untold([...(showing.within ?? []), ...(mine.within ?? [])], told)
  return { ...showing, open, within, reader: at }
}

/**
 * Which app is in front of them, and what it shows.
 *
 * What is playing goes with every app, Settings included: a recording is
 * what they are talking about whichever page it is playing under. It is the
 * player's to say, not an app's -- the player outlives each of them -- so it
 * is added here, as the reader is.
 */
export function onScreenNow(): { app: OnScreenApp; showing: Showing } {
  const playing = player.playingAt()
  if (panels.settings !== null) {
    return { app: 'settings', showing: { view: SETTINGS_PAGES[panels.settings], playing } }
  }
  return { app: app.section, showing: { ...withReader(APPS[app.section].onScreen(deps)), playing } }
}

/** What the bar searches: the open app's own search, or Activity's, or
 *  `null` -- Settings included, which has nothing to search. */
export function searchNow(): AppSearch | null {
  if (panels.settings === 'activity') return activity.search
  if (panels.settings !== null) return null
  return APPS[app.section].search(deps)
}
