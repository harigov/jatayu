// The address a notification opens the app on, read apart from the page that
// acts on it (`calls.svelte.ts`) so a test can load it. The address comes
// from outside -- the system's notification, the service worker -- so only
// one of this page's own is taken, and every id in it is held to the shape
// ids have.

/** What a tapped notification was about. At most one of these is set. */
export interface Opened {
  /** A call to pick up; `token` is set when the web app's push carried one. */
  call?: { id: string; token: string | null }
  conversation?: string
  notice?: string
  /** An app to show, by its section id -- for the caller to know or not. */
  app?: string
  /** A record to show in that app, for the one app whose notifications name
   *  one: Practice. */
  item?: string
}

/** The shape every id has: letters, digits, dashes and underscores. */
const ID = /^[\w-]{1,100}$/

/** The `call` and `token` parameters of an address are not ids but secrets of the same alphabet, longer. */
const TOKEN = /^[\w-]{1,300}$/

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
  const params = url.searchParams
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
  const app = params.get('app')
  if (app && ID.test(app)) {
    const item = params.get('item')
    return app === 'practice' && item && ID.test(item) ? { app, item } : { app }
  }
  return null
}

/** The app each kind of notification key is about, as the computer's own
 *  `app_for_key` (`jatayu_core::notice`) has them, and the assistant for
 *  what it did: a job, a routine, an update. */
const APP_OF_KEY: Readonly<Record<string, string>> = {
  mail: 'mail',
  'mail-new': 'mail',
  'mail-deadline': 'mail',
  'mail-send': 'mail',
  reminder: 'todo',
  deadline: 'todo',
  'event-new': 'calendar',
  'calendar-new': 'calendar',
  'event-soon': 'calendar',
  calendars: 'calendar',
  dose: 'health',
  'health-stale': 'health',
  meeting: 'notes',
  'meeting-expiry': 'notes',
  money: 'money',
  news: 'feed',
  feed: 'feed',
  job: 'assistant',
  update: 'assistant',
  routine: 'assistant',
  contact: 'assistant',
  practice: 'practice',
}

/**
 * Where a tap goes on a notification this app posts itself, by the key it is
 * posted under: the notice it is, or the app it is about -- with the case or
 * round itself for one about Practice. Null for one about neither, which only
 * brings the app to the front.
 */
export function addressForKey(key: string | null): string | null {
  if (!key) return null
  const at = key.indexOf(':')
  const kind = at < 0 ? key : key.slice(0, at)
  const id = at < 0 ? '' : key.slice(at + 1)
  if (kind === 'notice') return ID.test(id) ? `/?notice=${id}` : null
  const app = Object.hasOwn(APP_OF_KEY, kind) ? APP_OF_KEY[kind] : undefined
  if (!app) return null
  return app === 'practice' && ID.test(id) ? `/?app=${app}&item=${id}` : `/?app=${app}`
}

/** `search` without what has been acted on, for the page's own address afterwards. */
export function withoutOpening(search: string): string {
  const params = new URLSearchParams(search)
  for (const key of ['call', 'token', 'conversation', 'notice', 'app', 'item']) {
    params.delete(key)
  }
  const rest = params.toString()
  return rest ? `?${rest}` : ''
}

/** Whether a page's address carries something to open. */
export function hasOpening(search: string): boolean {
  const params = new URLSearchParams(search)
  return ['call', 'conversation', 'notice', 'app'].some((key) => params.has(key))
}
