import type { FileId } from './files'
import type { BlobId, EntryId, JournalId, NoteId, TrackerId } from './ids'
import type { Purpose } from './purpose'
import type { JournalTemplates } from './templates'
import type { Period } from './tracking'

// ── Journals, entries, notes and search ──────────────────────────────────

/** A ProseMirror document. Opaque to everything but the editor. */
export type RichDoc = { type: 'doc'; content?: unknown[] }

export interface Journal {
  id: JournalId
  name: string
  /** `#rrggbb`; drives the journal's accent throughout the interface. */
  color: string
  icon: string
  description: string
  sortOrder: number
  /**
   * Which of the vault's trackers this journal draws chips for.
   *
   * Ids, not definitions. A tracker is a vault record — see `Tracker` — so
   * "meditate" does not have to belong to the work journal or the personal
   * one. What stays here is the only part that really was a per-journal
   * setting: which chips this page offers.
   */
  shownTrackers: TrackerId[]
  /** Which template each day's entry starts from. Absent for a blank page. */
  templates?: JournalTemplates
  /**
   * The assistant's own journal: notes it leaves itself, filed under the day
   * they are about. At most one; only the backend sets it, and a save keeps
   * what is stored. Theirs to read, but not their writing.
   */
  assistant?: boolean
  /**
   * The journal of plans for a week, a month, a quarter or a year -- see
   * `EntryPlan`. At most one, made by the backend with the first plan. It
   * keeps its name and cannot be deleted; the assistant always reads it.
   */
  plans?: boolean
  /**
   * Whether the assistant may learn from this journal: read its entries while
   * it dreams, and remember and judge from what it reads. Off until opened
   * here; `AgentSettings.learnFromJournals` turns every journal off at once.
   */
  assistantLearns?: boolean
  createdAt: string
  updatedAt: string
}

export type MediaKind = 'image' | 'video' | 'audio' | 'file'

export interface Attachment {
  blob: BlobId
  kind: MediaKind
  mime: string
  filename: string
  byteLen: number
  width?: number
  height?: number
  durationMs?: number
  caption: string
}

export interface Location {
  latitude: number
  longitude: number
  placeName?: string
  locality?: string
  country?: string
}

/**
 * Which period an entry in the journal of plans is the plan for, and how far
 * it has got. Mirrors `jatayu_core::period_plan::EntryPlan`. Only the backend
 * sets it (`mark_entry_plan`): saving the entry keeps what is stored.
 */
export interface EntryPlan {
  period: Period
  /** The period's first day, `YYYY-MM-DD`; weeks start on Monday. */
  starts: string
  /** The day it was agreed to. Absent while it is a draft. */
  agreed?: string
  /** The day it was looked back on. */
  reviewed?: string
}

/** What `mark_entry_plan` can say of a page in the journal of plans. */
export type EntryPlanMark =
  | { is: 'for'; period: Period; /** Any day in the period. */ day: string }
  | { is: 'agreed' }
  | { is: 'draft' }
  | { is: 'notAPlan' }

export interface Entry {
  id: EntryId
  journalId: JournalId
  title: string
  body: RichDoc
  /** `YYYY-MM-DD`, in the author's local time. What the UI groups by. */
  localDate: string
  tz: string
  createdAt: string
  updatedAt: string
  tags: string[]
  starred: boolean
  location?: Location
  attachments: Attachment[]
  /**
   * What this is *for*: a goal, or an area directly. Optional everywhere and
   * never required by capture. See `Purpose`.
   */
  purpose?: Purpose | null
  plan?: EntryPlan
}

/**
 * Who started a note -- `jatayu_core::note::NoteOrigin`. Never changes
 * after: editing the assistant's report does not make it yours.
 */
export type NoteOrigin = 'own' | 'assistant' | 'meeting' | 'web'

/**
 * A note: writing that is not a day.
 *
 * An entry without a journal or a date. It has a title because notes are
 * looked for by name, and no date because the day a recipe was typed is not
 * how anybody finds it again. Everything else it shares with an entry, which
 * is why the same editor draws it.
 */
export interface Note {
  id: NoteId
  title: string
  body: RichDoc
  tags: string[]
  /** Kept at the top of the list. There is no starring as well. */
  pinned: boolean
  purpose?: Purpose | null
  attachments: Attachment[]
  /** Absent on a note saved before this was kept, and left absent when it
   *  is saved back -- `noteOrigin` in `note-list.ts` reads it from the tags,
   *  as the vault does, without the guess ever being stored. */
  origin?: NoteOrigin | null
  createdAt: string
  updatedAt: string
}

/** The condensed form the note list renders; never carries a full body. */
export interface NoteSummary {
  id: NoteId
  title: string
  excerpt: string
  tags: string[]
  pinned: boolean
  purpose?: Purpose | null
  wordCount: number
  attachmentCount: number
  cover?: BlobId
  /** The first picture in the body kept in Files, when `cover` has none. */
  coverFile?: FileId
  origin: NoteOrigin
  createdAt: string
  updatedAt: string
}

/** A tag in use on notes, and how many carry it. `note_tags` answers these
 *  most used first. */
export interface NoteTag {
  tag: string
  count: number
}

/** How a note list is ordered. Fewer choices than an entry list has. */
export type NoteSort = 'updatedDesc' | 'createdDesc' | 'titleAsc'

export interface NoteQuery {
  tags?: string[]
  pinned?: boolean | null
  sort?: NoteSort
  offset?: number
  limit?: number | null
}

/** The condensed form the list view renders; never carries a full body. */
export interface EntrySummary {
  id: EntryId
  journalId: JournalId
  title: string
  excerpt: string
  localDate: string
  createdAt: string
  updatedAt: string
  tags: string[]
  starred: boolean
  wordCount: number
  attachmentCount: number
  cover?: BlobId
  /** The first picture in the body kept in Files, when `cover` has none. */
  coverFile?: FileId
  place?: string
  /**
   * Carried so the list can say what an entry is filed under, and offer to
   * change it, without opening the entry to find out.
   */
  purpose?: Purpose | null
  plan?: EntryPlan
}

export type SortOrder = 'dateDesc' | 'dateAsc' | 'updatedDesc' | 'createdDesc' | 'titleAsc'

export interface EntryQuery {
  journalId?: JournalId | null
  /** Leave these out -- the assistant's own and the plans, for a view of their writing. */
  notJournals?: JournalId[]
  from?: string | null
  to?: string | null
  tags?: string[]
  starred?: boolean | null
  sort?: SortOrder
  offset?: number
  limit?: number | null
}

/** Which records a search should look at. */
export type SearchKind = 'entry' | 'note'

/**
 * A ranked search result.
 *
 * One index covers entries and notes both, so a half-remembered phrase is
 * found wherever it was written down. The fields that only make sense for one
 * of them hang off the variant that has them: an entry is filed under a day in
 * a journal, and a note is filed under nothing, which is the whole difference
 * between the two records.
 */
export type SearchHit = {
  title: string
  score: number
  snippet: string
  highlights: [number, number][]
} & (
  | { type: 'entry'; id: EntryId; journalId: JournalId; localDate: string }
  | { type: 'note'; id: NoteId }
)

/** A hit that is known to be an entry. What the journal's own search box gets. */
export type EntryHit = Extract<SearchHit, { type: 'entry' }>
/** A hit that is known to be a note. */
export type NoteHit = Extract<SearchHit, { type: 'note' }>
