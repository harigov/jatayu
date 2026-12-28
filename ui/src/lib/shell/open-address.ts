// The address a notification opens the app on, read apart from the page that
// acts on it (`calls.svelte.ts`) so a test can load it. The address comes
// from outside -- the system's notification, the service worker -- so only
// one of this page's own is taken. Ids are held to the shape ids have; an
// `item` can be a calendar's uid, which has no shape, and is only ever looked
// up.
//
// The other half is `jatayu_core::notice::address_for_key`, which makes the
// same addresses on the computer; `crates/jatayu-core/tests/fixtures/
// notice_addresses.json` is the table both are tested against.

import { SETTINGS_TABS, type SettingsTab } from '../settings/settings-map'

/** What a tapped notification was about. At most one of these is set. */
export interface Opened {
  /** A call to pick up; `token` is set when the web app's push carried one. */
  call?: { id: string; token: string | null }
  conversation?: string
  notice?: string
  /** The session under way, or the list of them. */
  sessions?: true
  /** A page of Settings, and the tab of it to show first. */
  settings?: { tab: SettingsTab; part: string | null }
  /** An app to show, by its section id -- for the caller to know or not. */
  app?: string
  /** A record to show in that app, in the words `address_for_key` lists. */
  item?: string
  /** The notice whose notification was tapped, to say why this opened. Only
   *  ever beside one of the others. */
  from?: string
}

/** The list of recent notifications: where a tap goes when there is nothing
 *  better to open, so that no tap opens the app on nothing. */
export const RECENT = '/?settings=activity&part=recent'

/** What Jatayu changed on its own, with Undo beside each. */
export const CHANGES = '/?settings=activity&part=changes'

/** The shape every id has: letters, digits, dashes and underscores. */
const ID = /^[\w-]{1,100}$/

/** A part of a page: an id, or one notice or one row of Activity by its id. */
const PART = /^(?:(?:notice|row):)?[\w-]{1,100}$/

/** The `call` and `token` parameters of an address are not ids but secrets of the same alphabet, longer. */
const TOKEN = /^[\w-]{1,300}$/

/** A record's name: anything short with no control characters. */
const ITEM = /^\P{Cc}{1,300}$/u

/** The longest address a phone takes, as the computer's side holds to. */
const MAX_ADDRESS = 500

/**
 * What `address` opens, or null when it opens nothing here: not one of this
 * page's own addresses (another site, another scheme, `//host`), or one that
 * names nothing known. `base` is the page's origin.
 */
export function openedBy(address: string, base: string): Opened | null {
  let url: URL
  try {
    url = new URL(address, base)
  } catch {
    return null
  }
  if (url.origin !== new URL(base).origin) return null
  const opened = named(url.searchParams)
  if (!opened) return null
  const from = url.searchParams.get('from')
  return from && ID.test(from) ? { ...opened, from } : opened
}

/** What an address's parameters name to be opened. */
function named(params: URLSearchParams): Opened | null {
  const call = params.get('call')
  const token = params.get('token')
  if (call && ID.test(call)) {
    if (!token) return { call: { id: call, token: null } }
    return TOKEN.test(token) ? { call: { id: call, token } } : null
  }
  const conversation = params.get('conversation')
  if (conversation && ID.test(conversation)) return { conversation }
  const notice = params.get('notice')
  if (notice && ID.test(notice)) return { notice }
  if (params.get('sessions') === '1') return { sessions: true }
  const tab = SETTINGS_TABS.find((t) => t === params.get('settings'))
  if (tab) {
    const part = params.get('part')
    return { settings: { tab, part: part && PART.test(part) ? part : null } }
  }
  const app = params.get('app')
  if (app && ID.test(app)) {
    const item = params.get('item')
    return item && ITEM.test(item) ? { app, item } : { app }
  }
  return null
}

/** The app each kind of notification key is about, as the computer's
 *  `app_for_key` has them: `null` is a kind about no one app, which its
 *  domain does not get to say otherwise. */
const APP_OF_KEY: Readonly<Record<string, string | null>> = {
  mail: 'mail',
  'mail-new': 'mail',
  'mail-send': null,
  'mail-ask': null,
  'mail-deadline': 'mail',
  reminder: 'todo',
  deadline: 'todo',
  timer: null,
  'event-new': 'calendar',
  'calendar-new': 'calendar',
  'event-soon': 'calendar',
  dose: 'health',
  'health-stale': 'health',
  account: null,
  feed: 'feed',
  calendars: null,
  remote: null,
  job: null,
  update: null,
  practice: 'practice',
  routine: null,
  meeting: 'notes',
  'meeting-expiry': 'notes',
  money: 'money',
  news: 'feed',
  backup: null,
  'app-version': null,
  'browser-extension': null,
  helpers: null,
  question: null,
  questions: null,
  ask: null,
  confirm: null,
  contact: null,
  schedule: null,
  notice: null,
}

/** The same for a notification whose key says nothing: by its domain. */
const APP_OF_DOMAIN: Readonly<Record<string, string | null>> = {
  mail: 'mail',
  accounts: null,
  calendars: 'calendar',
  tasks: 'todo',
  health: 'health',
  agent: null,
  meetings: 'notes',
  money: 'money',
  news: 'feed',
  practice: 'practice',
  files: 'files',
}

function appAddress(app: string): string {
  return `/?app=${app}`
}

/** Something in an app; one too long to send opens the app. */
function itemAddress(app: string, item: string): string {
  const address = `${appAddress(app)}&item=${encodeURIComponent(item)}`
  return address.length > MAX_ADDRESS ? appAddress(app) : address
}

/** A key's id is a background job's, rather than a watch's name. */
const UUID = /^\{?[0-9a-f]{8}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{12}\}?$/i

/**
 * The address of what the notification under `key`, about `domain`, is about,
 * or null when neither says. The twin of the computer's `address_for_key`,
 * for what this page posts itself and for the rows of Activity.
 */
export function addressForKey(
  key: string | null | undefined,
  domain?: string | null,
): string | null {
  const whole = (key ?? '').trim()
  const prefix = whole.split(':', 1)[0]!
  const rest = whole.slice(prefix.length).replace(/^:/, '')
  // The id a key goes on with, up to the next colon.
  const id = rest.split(':', 1)[0]!
  const item = (app: string, what: string, of: string) =>
    of ? itemAddress(app, `${what}${of}`) : appAddress(app)
  switch (prefix) {
    case 'notice':
      if (id) return `/?notice=${encodeURIComponent(id)}`
      break
    case 'mail':
      return item('mail', 'message:', id)
    case 'mail-send':
    case 'mail-ask':
      return item('mail', 'draft:', id)
    // A deadline found in a mail is a task by the time it is told.
    case 'mail-deadline':
    case 'reminder':
    case 'deadline':
      return item('todo', '', id)
    // The calendar's id, then a uid that may hold colons of its own.
    case 'event-new':
    case 'event-soon':
      return rest.includes(':') ? item('calendar', 'uid:', rest) : appAddress('calendar')
    case 'calendar-new':
    case 'calendars':
    case 'feed':
      return appAddress('calendar')
    case 'dose':
      return item('health', '', 'medications')
    case 'body-checkin':
      return item('health', '', 'body')
    case 'health-stale':
      return item('health', '', 'sources')
    case 'meeting':
    case 'meeting-expiry':
      return item('notes', 'recording:', id)
    case 'practice':
      return item('practice', '', id)
    case 'news':
      return item('feed', 'source:', id)
    case 'money':
      if (!id) return appAddress('money')
      if (id === 'subscription') return item('money', '', 'subscriptions')
      if (id === 'stock') return item('money', 'stock:', rest.split(':')[1] ?? '')
      if (id === 'prices-key') return '/?settings=money'
      return item('money', '', 'accounts')
    case 'job':
      return item('assistant', 'job:', id)
    case 'update':
      return UUID.test(id) ? item('assistant', 'job:', id) : appAddress('assistant')
    case 'routine':
      return item('assistant', 'routine:', id)
    case 'schedule':
      return CHANGES
    case 'account':
      return '/?settings=accounts'
    case 'backup':
      return '/?settings=backup'
    case 'app-version':
      return '/?settings=general'
    case 'browser-extension':
      return '/?settings=connections&part=browser'
  }
  if (prefix.startsWith('health-connector-')) return item('health', '', 'sources')
  const app = Object.hasOwn(APP_OF_KEY, prefix)
    ? APP_OF_KEY[prefix]
    : Object.hasOwn(APP_OF_DOMAIN, domain ?? '')
      ? APP_OF_DOMAIN[domain ?? '']
      : null
  return app ? appAddress(app) : null
}

/** Every parameter an address can carry. */
const PARAMETERS = [
  'call',
  'token',
  'conversation',
  'notice',
  'sessions',
  'settings',
  'part',
  'app',
  'item',
  'from',
] as const

/** `search` without what has been acted on, for the page's own address afterwards. */
export function withoutOpening(search: string): string {
  const params = new URLSearchParams(search)
  for (const key of PARAMETERS) params.delete(key)
  const rest = params.toString()
  return rest ? `?${rest}` : ''
}

/** Whether a page's address carries something to open. */
export function hasOpening(search: string): boolean {
  const params = new URLSearchParams(search)
  return ['call', 'conversation', 'notice', 'sessions', 'settings', 'app'].some((key) =>
    params.has(key),
  )
}
