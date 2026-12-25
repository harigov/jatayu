import type { FileId } from './files'
import type { BlobId, EntryId, EventId, ItemId, KindId, LogId, TaskId } from './ids'
import type { ThreadId } from './mail'
import type { Purpose } from './purpose'

// ── The library domain ───────────────────────────────────────────────────
//
// Mirrors `jatayu-core`'s `library` module. Three records, and the middle
// one is the point:
//
//   Kind ────── Item ────── LogEntry
//  (Books)     (Dune)      started 3 Mar, finished 2 Apr, ★★★★½
//
// A *kind* is data rather than a variant, so "Board games" is something you
// add rather than something we ship; a *log entry* is a record rather than a
// field, so reading something twice does not overwrite the first time. See
// the core module's docs for both arguments in full.

/**
 * How a shelf's extra fields are written. Presentation, never validation.
 *
 * `list` is one entry per line -- a recipe's ingredients, its method -- and
 * is drawn as a section of its own rather than a row of the details.
 */
export type FieldType = 'text' | 'multiline' | 'number' | 'date' | 'url' | 'list'

export interface FieldDef {
  /** Stable key into `Item.facts`. Renaming the label never moves this. */
  key: string
  label: string
  fieldType: FieldType
  placeholder: string
  /** Offered as you type — "Hike", "Museum" — never enforced. */
  suggestions: string[]
}

/**
 * What a shelf calls the states an item can be in.
 *
 * A person *reads* a book, *watches* a series and *plays* a game, and an app
 * that insists on "in progress" for all three reads like a form.
 */
export interface Verbs {
  /** "To read", "To watch". */
  wishlist: string
  /** "Reading", "Watching", "Playing". */
  active: string
  /** "Read", "Watched", "Played". */
  done: string
  /** Lower case, for mid-sentence: "read on 4 March". */
  log: string
}

/** Where a shelf's metadata is looked up. Matches `websearch::Source`. */
export type SearchSource =
  | 'web'
  | 'wikipedia'
  | 'openLibrary'
  | 'itunes'
  | 'tvmaze'
  | 'musicBrainz'
  | 'steam'
  | 'nominatim'
  | 'crossref'

/** Who answers a plain web search (`Engine` in `jatayu_core::websearch::engine`). */
export type SearchEngine = 'duckduckgo' | 'brave' | 'exa'

/** Which engine a vault searches with and what it has for it. Never a key. */
export interface WebSearchInfo {
  engine: SearchEngine
  braveKeySet: boolean
  /** Its last four characters, or nothing for one too short to show them. */
  braveKeyHint: string
  exaKeySet: boolean
  exaKeyHint: string
}

/** A category of thing you keep track of. Data, not a variant. */
export interface Kind {
  id: KindId
  /** Stable machine name — `book`, `film` (shown as Movies). What lookups key on. */
  slug: string
  /** Plural: it names a shelf. */
  name: string
  /** Singular: the buttons say "Add a book". */
  singular: string
  icon: string
  /** `#rrggbb`; tints the shelf and every card on it. */
  color: string
  verbs: Verbs
  fields: FieldDef[]
  /**
   * A `SearchSource` slug. Anything unrecognised means a plain web search,
   * except `NO_SOURCE`, which means nothing on the shelf is ever looked up.
   */
  source: string
  /** "page", "episode", "hour". Empty means no notion of being part-way. */
  progressUnit: string
  sortOrder: number
  /** Seeded by the app rather than added by hand. */
  builtin: boolean
  visible: boolean
  /** Which of the app's shelf upgrades this shelf has seen. Passed back as is. */
  revision: number
  createdAt: string
  updatedAt: string
}

/** A shelf plus how much is on it. */
export interface KindInfo extends Kind {
  items: number
  /** Wishlist, active and paused together: everything still ahead of you. */
  open: number
}

export const ITEM_STATUSES = ['wishlist', 'active', 'paused', 'done', 'abandoned'] as const
export type ItemStatus = (typeof ITEM_STATUSES)[number]

/** Still something you intend to get to. `abandoned` is not. */
export function isAhead(status: ItemStatus): boolean {
  return status === 'wishlist' || status === 'active' || status === 'paused'
}

/** Somebody else's score, normalised to 0–100 so two sources can be compared. */
export interface ExternalRating {
  source: string
  score: number
  count?: number | null
  url: string
}

export interface Link {
  label: string
  url: string
}

/** How far through you are. `total` is absent when there is no finish line. */
export interface Progress {
  position: number
  total?: number | null
  unit: string
}

export interface Item {
  id: ItemId
  kindId: KindId
  title: string
  subtitle: string
  /** Author, director, artist, developer, chef. */
  creator: string
  year?: number | null
  status: ItemStatus
  /** Yours, 0–100. `stars()` in `lib/ui/rating.ts` is the display conversion. */
  rating?: number | null
  external: ExternalRating[]
  /** A blob id. Covers are downloaded into the vault, never hot-linked. */
  cover?: BlobId | null
  /** Where the cover came from, kept so it can be fetched again. */
  coverUrl: string
  /** The blurb, in the source's words. A re-fetch replaces it. */
  summary: string
  /** Yours. Nothing a lookup does can touch this. */
  notes: string
  tags: string[]
  /** The shelf's extra fields, keyed by `FieldDef.key`. */
  facts: Record<string, string>
  links: Link[]
  /** The thing itself, when it is a file: the book's EPUB, the article's
   *  PDF. The first is the one the reader opens and the assistant reads. */
  files: FileId[]
  progress?: Progress | null
  favourite: boolean
  /** `YYYY-MM-DD`. Denormalised from the log for the card and the sort. */
  startedOn?: string | null
  finishedOn?: string | null
  /** Which source filled this in; empty for something typed by hand. */
  source: string
  /**
   * What this is *for*: a goal, or an area directly. Optional everywhere
   * and never required by capture. See `Purpose`.
   */
  purpose?: Purpose | null
  sortOrder: number
  createdAt: string
  updatedAt: string
}

/** What sort of thing happened, on a day. */
export const LOG_EVENTS = [
  'started',
  'progress',
  'finished',
  'revisited',
  'note',
  'stopped',
  /** A catch-up with somebody on the Contacts shelf. Not a completion. */
  'contact',
] as const
export type LogEvent = (typeof LOG_EVENTS)[number]

/** Both ways of getting to the end of something. */
export function isCompletion(event: LogEvent): boolean {
  return event === 'finished' || event === 'revisited'
}

/** One occasion on which you did something about an item. */
export interface LogEntry {
  id: LogId
  itemId: ItemId
  event: LogEvent
  /** `YYYY-MM-DD`, in `tz`. A day, because a day is what a person knows. */
  date: string
  tz: string
  note: string
  /** What you thought *at the time*, 0–100. */
  rating?: number | null
  position?: number | null
  minutes?: number | null
  /** On a shelf of people, how this catch-up happened. */
  via?: CatchUpVia | null
  /** What wrote this row, when the person did not type it. */
  source?: LogSource | null
  createdAt: string
  updatedAt: string
}

// ── Keeping in touch ─────────────────────────────────────────────────────
//
// Mirrors `jatayu_core::keepintouch`. A person is an item on the Contacts
// shelf and a catch-up is a row in its log. See docs/plans/keep-in-touch.md.

/** How a catch-up happened. `Via` on the Rust side. */
export const VIAS = ['call', 'video', 'message', 'email', 'inPerson', 'other'] as const
export type CatchUpVia = (typeof VIAS)[number]

export type LogSource =
  | { type: 'entry'; id: EntryId }
  | { type: 'thread'; id: ThreadId }
  | { type: 'event'; id: EventId }
  | { type: 'task'; id: TaskId }

export interface Circle {
  name: string
  everyDays: number
}

export interface KeepInTouchSettings {
  enabled: boolean
  readJournal: boolean
  circles: Circle[]
  perWeek: number
  leadDays: number
}

/** What the last pass did. */
export interface PassReport {
  entriesRead: number
  logged: number
  asked: number
  suggested: number
  occasions: number
  journalProblem?: string | null
}

export interface KeepInTouchStatus {
  settings: KeepInTouchSettings
  lastRun: string | null
  lastReport: PassReport | null
}

/** Somebody with a frequency, and where they stand against it. */
export interface PersonDue {
  itemId: ItemId
  name: string
  circle: string
  everyDays: number
  lastContact?: string | null
  lastVia?: CatchUpVia | null
  lastNote: string
  /** What wrote the last catch-up. */
  lastSource?: LogSource | null
  daysSince: number
  /** Days past due. Negative while there is still time. */
  daysOver: number
}

export type ItemSort =
  | 'addedDesc'
  | 'addedAsc'
  | 'updatedDesc'
  | 'titleAsc'
  | 'ratingDesc'
  | 'finishedDesc'
  | 'yearAsc'
  | 'yearDesc'
  | 'manual'

export interface ItemQuery {
  kindId?: KindId | null
  /** Empty means any status. */
  statuses?: ItemStatus[]
  tags?: string[]
  text?: string
  favourite?: boolean | null
  /** 0–100. An unrated item never passes a lower bound. */
  ratingAtLeast?: number | null
  finishedFrom?: string | null
  finishedTo?: string | null
  sort?: ItemSort
  offset?: number
  limit?: number | null
}

export interface LogQuery {
  itemId?: ItemId | null
  from?: string | null
  to?: string | null
  /** Empty means any event. */
  events?: LogEvent[]
  limit?: number | null
}

/** What is on one shelf. Counted by the backend over the whole vault. */
export interface KindCount {
  kindId: KindId
  items: number
  open: number
  active: number
}

export interface LibraryStats {
  kinds: number
  items: number
  wishlist: number
  active: number
  done: number
  /** Log rows meaning "got to the end of it" dated in the current year. */
  finishedThisYear: number
  rated: number
  /** Mean of your ratings on the 0–100 scale; absent if you have rated none. */
  meanRating?: number | null
  byKind: KindCount[]
}

/** What `addItem` hands back: the item, and whether the web knew it. */
export interface AddedItem {
  item: Item
  lookedUp: boolean
}

// ── The contacts on a phone ──────────────────────────────────────────────
//
// Mirrors `jatayu_core::phonebook`. The phone shell sends these to
// `record_phone_contacts`; the interface never builds one. See
// docs/plans/phone-contacts.md.

/** One person as the phone's address book has them. */
export interface PhoneContact {
  /** `CNContact.identifier` on an iPhone, the lookup key on Android. */
  id: string
  /** The whole name, as the phone shows it. Never empty. */
  name: string
  nicknames: string[]
  emails: string[]
  phones: string[]
  company: string
  /** One address, its lines separated by newlines. */
  address: string
  url: string
  /** `1984-03-09`, or `03-09` with no year. */
  birthday: string | null
  dates: PhoneDate[]
}

/** A date the phone keeps for somebody, such as an anniversary. */
export interface PhoneDate {
  label: string
  /** The same two forms as a birthday. */
  date: string
}

/** What `record_phone_contacts` did with one call's worth. */
export interface PhoneContactsReport {
  added: number
  updated: number
  unchanged: number
  skipped: number
  /** How often the cards nobody touched have been taken away: when it moves,
   *  every phone sends its contacts again. */
  cleared: number
}

/** What `remove_phone_contacts` did. */
export interface RemovedContacts {
  /** The cards taken off the shelf: the ones nobody had touched. */
  removed: number
}
