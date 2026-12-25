// The library: shelves, items, their logs and keeping in touch. The records
// other parts of the mock read too are in `mock-db.ts`.

import type {
  AddedItem,
  Item,
  ItemQuery,
  ItemStatus,
  Kind,
  KeepInTouchSettings,
  KeepInTouchStatus,
  KindInfo,
  LibraryStats,
  LogEntry,
  LogEvent,
  LogQuery,
  SearchResult,
  SourceInfo,
  PassReport,
  PersonDue,
  PhoneContact,
  PhoneContactsReport,
} from '../types'
import { VaultError, isAhead } from '../types'
import { DEFAULT_COLORS } from '../colors'
import { mockDocumentFields } from './mock-documents'
import { mockPhoneContacts } from './mock-phone'
import { str, day, verbs, kinds, seedItem, items, logs, fakeResults, articleShelf } from './mock-db'

// ── The library domain ───────────────────────────────────────────────────
//
// Enough of a shelf to design against: covers in four ratios, every status,
// rated and unrated items side by side, and a history with more than one
// line in it. The metadata lookup is faked further down -- see `web_search`
// -- so the add sheet can be exercised in a browser with no network.

/** A portrait "cover", so the grid has something to be a grid of. */
function jacket(a: string, b: string, label: string): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="600" height="900">
    <defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="${a}"/><stop offset="100%" stop-color="${b}"/>
    </linearGradient></defs>
    <rect width="600" height="900" fill="url(#g)"/>
    <text x="48" y="820" font-family="Georgia,serif" font-size="46"
          fill="rgba(255,255,255,.86)">${label}</text>
  </svg>`
  return `data:image/svg+xml;base64,${btoa(unescape(encodeURIComponent(svg)))}`
}

export const COVERS: Record<string, string> = {
  ['1'.repeat(64)]: jacket('#c98a3a', '#5b3410', 'Dune'),
  ['2'.repeat(64)]: jacket('#3f6f8f', '#16283a', 'Arrival'),
  ['3'.repeat(64)]: jacket('#7a5aa8', '#2c1b46', 'Pnin'),
  ['4'.repeat(64)]: jacket('#4d7c4a', '#1e3320', 'Outer Wilds'),
  ['5'.repeat(64)]: jacket('#a6455e', '#3d1522', 'Kind of Blue'),
}

// ── Keeping in touch ──────────────────────────────────────────────────

const keepInTouch: KeepInTouchStatus = {
  settings: {
    enabled: true,
    readJournal: true,
    circles: [
      { name: 'Inner circle', everyDays: 14 },
      { name: 'Close', everyDays: 30 },
      { name: 'Occasional', everyDays: 90 },
    ],
    perWeek: 3,
    leadDays: 2,
  },
  lastRun: day(0),
  lastReport: { entriesRead: 2, logged: 1, asked: 1, suggested: 1, occasions: 0 },
}

/** Who is due, worked out the way `jatayu_core::keepintouch` does. */
function peopleDue(): PersonDue[] {
  const s = keepInTouch.settings
  const today = new Date(day(0)).getTime()
  const out: PersonDue[] = []
  for (const item of items.filter((i) => i.kindId === 'k-contact')) {
    if (item.status === 'paused' || item.status === 'abandoned') continue
    const own = Number.parseInt(item.facts.every_days ?? '', 10)
    const circle = (item.facts.circle ?? '').trim()
    const every = Number.isFinite(own)
      ? own
      : s.circles.find((c) => c.name.toLowerCase() === circle.toLowerCase())?.everyDays
    if (!every) continue
    const last = logs
      .filter((l) => l.itemId === item.id && (l.event === 'contact' || l.event === 'revisited'))
      .sort((a, b) => b.date.localeCompare(a.date))[0]
    const since = new Date(last?.date ?? item.createdAt.slice(0, 10)).getTime()
    const daysSince = Math.round((today - since) / 86_400_000)
    out.push({
      itemId: item.id,
      name: item.title,
      circle,
      everyDays: every,
      lastContact: last?.date ?? null,
      lastVia: last?.via ?? null,
      lastNote: last?.note ?? '',
      lastSource: last?.source ?? null,
      daysSince,
      daysOver: daysSince - every,
    })
  }
  return out.sort(
    (a, b) => b.daysSince * a.everyDays - a.daysSince * b.everyDays || a.name.localeCompare(b.name),
  )
}

/** A log row dated today, as `new_log` mints one. */
function newLogEntry(itemId: string, event: LogEvent): LogEntry {
  const now = new Date().toISOString()
  return {
    id: `l-${Math.random().toString(36).slice(2, 10)}`,
    itemId,
    event,
    date: day(0),
    tz: Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC',
    note: '',
    rating: null,
    position: null,
    minutes: null,
    createdAt: now,
    updatedAt: now,
  }
}

/** Shelf counts, recomputed the way the backend does rather than cached. */
function kindCounts(): KindInfo[] {
  return kinds.map((k) => ({
    ...k,
    items: items.filter((i) => i.kindId === k.id).length,
    open: items.filter((i) => i.kindId === k.id && isAhead(i.status)).length,
  }))
}

function applyItemQuery(q: ItemQuery): Item[] {
  let rows = items.filter((i) => {
    if (q.kindId && i.kindId !== q.kindId) return false
    if (q.statuses?.length && !q.statuses.includes(i.status)) return false
    if (q.favourite !== null && q.favourite !== undefined && i.favourite !== q.favourite)
      return false
    // An unrated item is not a zero-rated one. Same rule as the core.
    if (q.ratingAtLeast != null && (i.rating == null || i.rating < q.ratingAtLeast)) return false
    if (q.finishedFrom && (!i.finishedOn || i.finishedOn < q.finishedFrom)) return false
    if (q.finishedTo && (!i.finishedOn || i.finishedOn > q.finishedTo)) return false
    if (q.tags?.length) {
      const have = i.tags.map((t) => t.toLowerCase())
      if (!q.tags.every((t) => have.includes(t.toLowerCase()))) return false
    }
    const needle = (q.text ?? '').trim().toLowerCase()
    if (!needle) return true
    const hay = [
      i.title,
      i.subtitle,
      i.creator,
      i.summary,
      i.notes,
      ...i.tags,
      ...Object.values(i.facts),
    ]
      .join('\n')
      .toLowerCase()
    return hay.includes(needle)
  })

  const byTitle = (a: Item, b: Item) => a.title.toLowerCase().localeCompare(b.title.toLowerCase())
  const nullsLast = <T>(a: T | null | undefined, b: T | null | undefined) =>
    (a == null ? 1 : 0) - (b == null ? 1 : 0)
  rows = rows.slice().sort((a, b) => {
    // Favourites float, exactly as `sort_items` does.
    const star = Number(b.favourite) - Number(a.favourite)
    if (star) return star
    switch (q.sort ?? 'addedDesc') {
      case 'addedAsc':
        return a.createdAt.localeCompare(b.createdAt) || byTitle(a, b)
      case 'updatedDesc':
        return b.updatedAt.localeCompare(a.updatedAt) || byTitle(a, b)
      case 'titleAsc':
        return byTitle(a, b)
      case 'ratingDesc':
        return (b.rating ?? 0) - (a.rating ?? 0) || byTitle(a, b)
      case 'finishedDesc':
        return (
          nullsLast(a.finishedOn, b.finishedOn) ||
          (b.finishedOn ?? '').localeCompare(a.finishedOn ?? '') ||
          byTitle(a, b)
        )
      case 'yearAsc':
        return nullsLast(a.year, b.year) || (a.year ?? 0) - (b.year ?? 0) || byTitle(a, b)
      case 'yearDesc':
        return nullsLast(a.year, b.year) || (b.year ?? 0) - (a.year ?? 0) || byTitle(a, b)
      case 'manual':
        return a.sortOrder - b.sortOrder || byTitle(a, b)
      default:
        return b.createdAt.localeCompare(a.createdAt) || byTitle(a, b)
    }
  })

  const from = q.offset ?? 0
  return rows.slice(from, q.limit == null ? undefined : from + q.limit)
}

function libraryStats(): LibraryStats {
  const year = new Date().getFullYear().toString()
  const rated = items.filter((i) => i.rating != null)
  return {
    kinds: kinds.length,
    items: items.length,
    wishlist: items.filter((i) => i.status === 'wishlist').length,
    active: items.filter((i) => i.status === 'active').length,
    done: items.filter((i) => i.status === 'done').length,
    finishedThisYear: logs.filter(
      (l) => (l.event === 'finished' || l.event === 'revisited') && l.date.startsWith(year),
    ).length,
    rated: rated.length,
    meanRating: rated.length
      ? Math.round(rated.reduce((sum, i) => sum + (i.rating ?? 0), 0) / rated.length)
      : null,
    byKind: kindCounts().map((k) => ({
      kindId: k.id,
      items: k.items,
      open: k.open,
      active: items.filter((i) => i.kindId === k.id && i.status === 'active').length,
    })),
  }
}

/**
 * A stand-in for the metadata sources.
 *
 * Deliberately not a network call: the point of this file is that the whole
 * interface runs in a browser with nothing behind it. It answers anything
 * with something plausible, so the add sheet, the suggestion list and the
 * "look this up again" panel can all be designed against.
 */
/**
 * What reading a picked web page adds, faked: the mock's one recipe page.
 * Only for a result from a plain web search, which is the only kind the
 * service reads a page for.
 */
function fakePage(hit: SearchResult): SearchResult {
  if (hit.source !== 'web' || !/^https?:\/\//i.test(hit.url)) return hit
  return {
    ...hit,
    title: 'Spiced lentil soup',
    creator: 'The Mock Kitchen',
    summary: 'A weeknight soup from the cupboard, written by the mock backend.',
    facts: {
      ...hit.facts,
      course: 'Soup',
      serves: '4',
      time: '40',
      source: 'The Mock Kitchen',
      url: hit.url,
      ingredients: '1 onion, chopped\n2 garlic cloves\n1 tsp cumin\n200g red lentils\n1l stock',
      method:
        'Soften the onion and garlic.\nAdd the cumin, then the lentils and stock.\nSimmer for 25 minutes and blend.',
    },
  }
}

// ── The contacts on a phone ──────────────────────────────────────────

/** Which card each contact of the phone's became, as the vault's `PhoneBook`
 *  remembers, so that sending them again adds nobody twice. */
const phoneBook = new Map<string, string>()

/** A card nobody has done anything with since the phone sent it. */
function untouched(item: Item): boolean {
  return (
    item.source === 'phone' &&
    !item.facts.circle &&
    !item.facts.every_days &&
    item.updatedAt === item.createdAt &&
    !logs.some((l) => l.itemId === item.id)
  )
}

/** As `record_phone_contacts` does, without the matching of somebody already
 *  on the shelf. */
function recordPhoneContacts(contacts: PhoneContact[]): PhoneContactsReport {
  const report = { added: 0, updated: 0, unchanged: 0, skipped: 0, cleared: 0 }
  for (const c of contacts) {
    const id = phoneBook.get(c.id)
    if (id && items.some((i) => i.id === id)) {
      report.unchanged++
      continue
    }
    const now = new Date().toISOString()
    const facts: Record<string, string> = {}
    if (c.emails.length) facts.email = c.emails.join(', ')
    if (c.phones.length) facts.phone = c.phones.join(', ')
    if (c.company) facts.company = c.company
    if (c.birthday?.length === 10) facts.birthday = c.birthday
    else if (c.birthday) facts.key_dates = `Birthday: ${c.birthday}`
    const item = seedItem({
      kindId: 'k-contact',
      title: c.name,
      status: 'active',
      facts,
      source: 'phone',
      createdAt: now,
      updatedAt: now,
    })
    items.unshift(item)
    phoneBook.set(c.id, item.id)
    report.added++
  }
  return report
}

function removePhoneContacts(): { removed: number } {
  let removed = 0
  for (let i = items.length - 1; i >= 0; i--) {
    if (!untouched(items[i]!)) continue
    items.splice(i, 1)
    removed++
  }
  // Forgotten, so that turning it on again brings them back.
  for (const [contact, id] of phoneBook) {
    if (!items.some((i) => i.id === id)) phoneBook.delete(contact)
  }
  return { removed }
}

mockPhoneContacts({
  record: (contacts) => void recordPhoneContacts(contacts),
  count: () => items.filter((i) => i.source === 'phone').length,
  remove: () => void removePhoneContacts(),
})

export const MOCK_LIBRARY_COMMANDS: ReadonlySet<string> = new Set([
  'list_kinds',
  'new_kind',
  'save_kind',
  'delete_kind',
  'list_items',
  'get_item',
  'add_item',
  'create_item_from_file',
  'save_item',
  'save_items',
  'delete_item',
  'set_item_status',
  'set_item_progress',
  'list_logs',
  'new_log',
  'save_log',
  'delete_log',
  'library_stats',
  'keep_in_touch_status',
  'save_keep_in_touch_settings',
  'list_people_due',
  'run_keep_in_touch',
  'lookup_metadata',
  'apply_metadata',
  'fetch_image',
  'shrink_cover',
  'record_phone_contacts',
  'remove_phone_contacts',
])

export const MOCK_LIBRARY_SHELL_COMMANDS: ReadonlySet<string> = new Set(['search_sources'])

/** Answers the commands above, as the service would. */
export function mockLibrary(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    // ── The library domain ───────────────────────────────────────────

    case 'list_kinds':
      return kindCounts()

    case 'new_kind': {
      const name = str(args.name, 'Shelf')
      const singular = str(args.singular) || name
      const now = new Date().toISOString()
      return {
        id: `k-${Math.random().toString(36).slice(2, 8)}`,
        slug:
          singular
            .toLowerCase()
            .replace(/[^a-z0-9]/g, '')
            .slice(0, 24) || 'custom',
        name,
        singular,
        icon: '\u{1f516}',
        color: DEFAULT_COLORS[kinds.length % DEFAULT_COLORS.length]!,
        verbs: verbs('To try', 'Underway', 'Done', 'finished'),
        fields: [],
        source: '',
        progressUnit: '',
        sortOrder: kinds.length,
        builtin: false,
        visible: true,
        revision: 0,
        createdAt: now,
        updatedAt: now,
      } satisfies Kind
    }

    case 'save_kind': {
      const kind = args.kind as Kind
      const at = kinds.findIndex((k) => k.id === kind.id)
      const withCounts: KindInfo = { ...kind, items: 0, open: 0 }
      if (at >= 0) kinds[at] = { ...kinds[at]!, ...kind }
      else kinds.push(withCounts)
      return undefined
    }

    case 'delete_kind': {
      const id = str(args.id)
      // The cascade the real backend makes: the shelf, its items, their log.
      const doomed = new Set(items.filter((i) => i.kindId === id).map((i) => i.id))
      for (let i = logs.length - 1; i >= 0; i--) if (doomed.has(logs[i]!.itemId)) logs.splice(i, 1)
      for (let i = items.length - 1; i >= 0; i--) if (doomed.has(items[i]!.id)) items.splice(i, 1)
      const at = kinds.findIndex((k) => k.id === id)
      if (at >= 0) kinds.splice(at, 1)
      return undefined
    }

    case 'list_items': {
      const q = (args.query ?? {}) as ItemQuery
      return applyItemQuery(q)
    }

    case 'record_phone_contacts':
      return recordPhoneContacts((args.contacts ?? []) as PhoneContact[])

    case 'remove_phone_contacts':
      return removePhoneContacts()

    case 'get_item': {
      const item = items.find((i) => i.id === args.id)
      if (!item) throw new VaultError('not_found', 'no such item')
      return item
    }

    case 'add_item': {
      const title = str(args.title).trim()
      if (!title) throw new VaultError('invalid', 'give it a name and it will be added')
      const item = seedItem({
        kindId: str(args.kindId),
        title,
        createdAt: new Date().toISOString(),
        updatedAt: new Date().toISOString(),
      })
      // The lookup is best-effort in the real backend too: the item lands
      // either way, and `lookedUp` says whether anything was found.
      const hit = args.lookup ? fakeResults(title, 1)[0] : undefined
      if (hit) {
        item.creator = hit.creator
        item.year = hit.year ?? null
        item.summary = hit.summary
        item.source = hit.source
        item.external = hit.rating
          ? [{ source: 'Open Library', score: hit.rating, count: hit.ratingCount, url: hit.url }]
          : []
        item.links = [{ label: 'Open Library', url: hit.url }]
      }
      items.unshift(item)
      return { item, lookedUp: Boolean(hit) } satisfies AddedItem
    }

    // An item made from a document in the files catalog, filled from what the
    // file says about itself: an EPUB goes on Books and anything else on
    // Articles, unless a shelf is named. One already made from the file is
    // answered as it is, as the service does.
    case 'create_item_from_file': {
      const file = str(args.file)
      const fields = mockDocumentFields(file)
      const have = items.find((i) => i.files.includes(file))
      if (have) return have
      const shelf =
        kinds.find((k) => k.id === str(args.kindId)) ??
        (fields.format === 'epub' ? kinds.find((k) => k.slug === 'book') : undefined) ??
        articleShelf()
      const now = new Date().toISOString()
      const item = seedItem({
        kindId: shelf.id,
        title: fields.title,
        creator: fields.creator,
        year: fields.year,
        summary: fields.summary,
        files: [file],
        source: 'file',
        createdAt: now,
        updatedAt: now,
      })
      items.unshift(item)
      return item
    }

    case 'save_item': {
      const item = args.item as Item
      const at = items.findIndex((i) => i.id === item.id)
      if (at >= 0) items[at] = item
      else items.unshift(item)
      return undefined
    }

    case 'save_items': {
      for (const item of args.items as Item[]) {
        const at = items.findIndex((i) => i.id === item.id)
        if (at >= 0) items[at] = item
        else items.unshift(item)
      }
      return undefined
    }

    case 'delete_item': {
      const id = str(args.id)
      for (let i = logs.length - 1; i >= 0; i--) if (logs[i]!.itemId === id) logs.splice(i, 1)
      const at = items.findIndex((i) => i.id === id)
      if (at >= 0) items.splice(at, 1)
      return undefined
    }

    case 'set_item_status': {
      const item = items.find((i) => i.id === args.id)
      if (!item) throw new VaultError('not_found', 'no such item')
      const status = args.status as ItemStatus
      const today = day(0)
      item.status = status
      // The same date bookkeeping `Item::set_status` does: fill a blank,
      // never overwrite what somebody set.
      if (status === 'active' && !item.startedOn) item.startedOn = today
      if (status === 'done') {
        item.startedOn ??= today
        item.finishedOn ??= today
      }
      if (status === 'wishlist') {
        item.startedOn = null
        item.finishedOn = null
      }
      item.updatedAt = new Date().toISOString()
      const event: LogEvent | null =
        status === 'active'
          ? 'started'
          : status === 'done'
            ? 'finished'
            : status === 'paused' || status === 'abandoned'
              ? 'stopped'
              : null
      if (args.log && event) logs.push(newLogEntry(item.id, event))
      return item
    }

    case 'set_item_progress': {
      const item = items.find((i) => i.id === args.id)
      if (!item) throw new VaultError('not_found', 'no such item')
      const position = Number(args.position) || 0
      const kind = kinds.find((k) => k.id === item.kindId)
      const total = (args.total as number | null) ?? item.progress?.total ?? null
      item.progress = { position, total, unit: item.progress?.unit || kind?.progressUnit || 'step' }
      if (item.status === 'wishlist') {
        item.status = 'active'
        item.startedOn ??= day(0)
      }
      item.updatedAt = new Date().toISOString()
      if (args.log) {
        const entry = newLogEntry(item.id, 'progress')
        entry.position = position
        logs.push(entry)
      }
      return item
    }

    case 'list_logs': {
      const q = (args.query ?? {}) as LogQuery
      const rows = logs
        .filter((l) => {
          if (q.itemId && l.itemId !== q.itemId) return false
          if (q.from && l.date < q.from) return false
          if (q.to && l.date > q.to) return false
          return !q.events?.length || q.events.includes(l.event)
        })
        .sort((a, b) => b.date.localeCompare(a.date) || b.createdAt.localeCompare(a.createdAt))
      return q.limit == null ? rows : rows.slice(0, q.limit)
    }

    case 'new_log':
      return newLogEntry(str(args.itemId), args.event as LogEvent)

    case 'save_log': {
      const entry = args.log as LogEntry
      const at = logs.findIndex((l) => l.id === entry.id)
      if (at >= 0) logs[at] = entry
      else logs.push(entry)
      return undefined
    }

    case 'delete_log': {
      const at = logs.findIndex((l) => l.id === args.id)
      if (at >= 0) logs.splice(at, 1)
      return undefined
    }

    case 'library_stats':
      return libraryStats()

    case 'keep_in_touch_status':
      return structuredClone(keepInTouch)

    case 'save_keep_in_touch_settings':
      keepInTouch.settings = structuredClone(args.settings as KeepInTouchSettings)
      return undefined

    case 'list_people_due':
      return peopleDue()

    case 'run_keep_in_touch': {
      if (!keepInTouch.settings.enabled) {
        throw new VaultError('unsupported', 'keeping in touch is switched off')
      }
      const report: PassReport = { entriesRead: 1, logged: 0, asked: 0, suggested: 0, occasions: 0 }
      keepInTouch.lastRun = day(0)
      keepInTouch.lastReport = report
      return report
    }

    case 'lookup_metadata': {
      // As the service does: a shelf that looks nothing up answers nothing.
      if (kinds.find((k) => k.id === args.kindId)?.source === 'none') return []
      // And a pasted address is answered with itself, unread until picked.
      const query = str(args.query).trim()
      if (/^https?:\/\/[^\s/]+\S*$/i.test(query)) {
        return [
          {
            ...fakeResults('x', 1)[0]!,
            title: query,
            creator: '',
            year: null,
            summary: '',
            rating: null,
            ratingCount: null,
            facts: {},
            url: query,
            source: 'web',
          },
        ]
      }
      return fakeResults(query, (args.limit as number) ?? 8)
    }

    case 'search_sources':
      return [
        { id: 'web', label: 'the web', hasImages: false },
        { id: 'wikipedia', label: 'Wikipedia', hasImages: true },
        { id: 'openLibrary', label: 'Open Library', hasImages: true },
        { id: 'itunes', label: 'iTunes', hasImages: true },
        { id: 'tvmaze', label: 'TVmaze', hasImages: true },
        { id: 'musicBrainz', label: 'MusicBrainz', hasImages: true },
        { id: 'steam', label: 'Steam', hasImages: true },
        { id: 'nominatim', label: 'OpenStreetMap', hasImages: false },
        { id: 'crossref', label: 'Crossref', hasImages: false },
      ] satisfies SourceInfo[]

    case 'apply_metadata': {
      const item = items.find((i) => i.id === args.id)
      if (!item) throw new VaultError('not_found', 'no such item')
      // A web result is read from its own page on the way in, as the
      // service does; here the "page" is always the same recipe.
      const hit = fakePage(args.result as SearchResult)
      const overwrite = Boolean(args.overwrite)
      // The rule the core enforces and this has to mirror or the mock lies:
      // metadata fills gaps, and never touches notes, your rating or status.
      const fill = (current: string, next: string) =>
        next.trim() && (overwrite || !current.trim()) ? next.trim() : current
      // An address for a title is a placeholder, as the core treats it.
      item.title = /^https?:\/\/\S+$/i.test(item.title.trim())
        ? hit.title
        : fill(item.title, hit.title)
      item.creator = fill(item.creator, hit.creator)
      item.summary = hit.summary || item.summary
      if (hit.year != null && (overwrite || item.year == null)) item.year = hit.year
      const kind = kinds.find((k) => k.id === item.kindId)
      for (const [key, value] of Object.entries(hit.facts)) {
        const field = kind?.fields.find((f) => f.key === key)
        if (!field) continue
        // A list somebody has written in is theirs, even on a re-fetch.
        const written = Boolean(item.facts[key]?.trim())
        if (written && (!overwrite || field.fieldType === 'list')) continue
        item.facts[key] = value
      }
      if (hit.rating != null) {
        const label = 'Open Library'
        const existing = item.external.find((r) => r.source === label)
        const rating = { source: label, score: hit.rating, count: hit.ratingCount, url: hit.url }
        if (existing) Object.assign(existing, rating)
        else item.external.push(rating)
      }
      if (hit.url && !item.links.some((l) => l.url === hit.url)) {
        item.links.push({ label: 'Open Library', url: hit.url })
      }
      item.source = item.source && !overwrite ? item.source : hit.source
      item.updatedAt = new Date().toISOString()
      return item
    }

    case 'fetch_image':
      // Any of the seeded jackets, so the "get the cover" button visibly
      // does something without a network.
      return Object.keys(COVERS)[0] ?? '1'.repeat(64)

    case 'shrink_cover':
      // The mock's pictures are already cover-sized; the real one shrinks and
      // re-encodes, and hands back the same id when there was nothing to do.
      return str(args.blob)
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}
