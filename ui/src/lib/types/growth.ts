import type { NoteId } from './ids'

// ── Feedback ─────────────────────────────────────────────────────────────
//
// The assistant as mentor: one small thing to try, grounded in what it
// noticed, at most as often as the person allows. Kept in the assistant's
// book. Mirrors `jatayu_core::agent::growth`; see `docs/plans/growth.md`.

export const GROWTH_CADENCES = ['off', 'weekly', 'fewAWeek', 'daily'] as const
/** How often feedback may come: a ceiling, never a quota. */
export type GrowthCadence = (typeof GROWTH_CADENCES)[number]

/** Where the assistant may look for feedback. Journal and health start off. */
export interface GrowthSources {
  mail: boolean
  meetings: boolean
  reading: boolean
  people: boolean
  habits: boolean
  time: boolean
  journal: boolean
  health: boolean
  /** How they communicate: their own words in mail, meetings and chats, read for patterns nightly. */
  writing: boolean
  /** Tasks planned against done, what keeps being put off, time set aside against what happened. */
  planning: boolean
  /** Promises made and kept, replies owed, delegated work, who reaches out. */
  followThrough: boolean
  /** Meeting load, switching between applications, the longest stretch on one thing. */
  focus: boolean
}

/** `AgentSettings.growth`. */
export interface GrowthSettings {
  cadence: GrowthCadence
  sources: GrowthSources
}

export const GROWTH_SOURCES = [
  'mail',
  'meetings',
  'reading',
  'people',
  'habits',
  'time',
  'journal',
  'health',
  'writing',
  'planning',
  'followThrough',
  'focus',
  'life',
] as const
/** What a note was drawn from; `life` is what they told the assistant themselves. */
export type GrowthSource = (typeof GROWTH_SOURCES)[number]

/** What a note is about, so it can be shown where it matters. */
export type GrowthAbout =
  | { type: 'person'; email: string; name?: string | null }
  | { type: 'meeting'; noteId: NoteId; title: string }
  | { type: 'story'; key: string; title: string }

export const GROWTH_STATUSES = [
  'offered',
  'trying',
  'helped',
  'notHelpful',
  'dismissed',
  'ignored',
] as const
/** Where a note stands. */
export type GrowthStatus = (typeof GROWTH_STATUSES)[number]

export const GROWTH_RESPONSES = ['try', 'notForMe', 'helped', 'notHelpful', 'stillTrying'] as const
/** The person's answer to a note, from a button. */
export type GrowthResponse = (typeof GROWTH_RESPONSES)[number]

/** One thing the person is working on, in their words. */
export interface GrowthFocus {
  id: string
  text: string
  /** YYYY-MM-DD. */
  setOn: string
}

/** One piece of feedback. */
export interface GrowthNote {
  id: string
  at: string
  /** The owner's day it was offered for, YYYY-MM-DD. */
  day: string
  source: GrowthSource
  /** A few words: "concise replies". */
  theme: string
  /** What the assistant noticed: the evidence. */
  observation: string
  /** The one small thing to try. */
  suggestion: string
  about?: GrowthAbout | null
  /** The focus it serves, by id. */
  focus?: string | null
  /** A check before sending to offer, as one tap that adds it to Mail writing's checks. */
  sendCheck?: string | null
  /** When it is looked back on, YYYY-MM-DD; set once they try it. */
  checkOn?: string | null
  /** The day they first said they would try it, YYYY-MM-DD. */
  triedOn?: string | null
  checkDays: number
  status: GrowthStatus
  answeredAt?: string | null
  /** What the look back found, in the assistant's words. */
  outcome?: string | null
  settledAt?: string | null
}

/** The week's one theme. */
export interface GrowthTheme {
  text: string
  why: string
  /** YYYY-MM-DD, the week's first day. */
  weekOf: string
  at: string
}

/** The month looked back on. */
export interface GrowthReview {
  markdown: string
  /** YYYY-MM-DD, the month's first day. */
  month: string
  at: string
}

/** `growth`: feedback in one read -- About you, the Home card and the hints. */
export interface GrowthView {
  /** Whether feedback can come at all: the assistant on, dreaming, and feedback not off. */
  on: boolean
  settings: GrowthSettings
  focus: GrowthFocus[]
  /** Today's note, still waiting for an answer. */
  current?: GrowthNote | null
  /** Being tried, with the look back due. */
  due: GrowthNote[]
  /** Being tried. */
  trying: GrowthNote[]
  /** The last thirty days, newest first. */
  recent: GrowthNote[]
  week?: GrowthTheme | null
  review?: GrowthReview | null
  /** Themes turned down enough to be dropped. */
  dropped: string[]
  /** The latest nightly read of how they write, while writing is a source. */
  writing?: WritingReview | null
}

export const WRITING_CHANNELS = ['mail', 'meetings', 'chat'] as const
/** Where their words were written. */
export type WritingChannel = (typeof WRITING_CHANNELS)[number]

export const WRITING_KINDS = ['clarity', 'structure', 'grammar', 'tone', 'length', 'other'] as const
/** What kind of writing pattern it is. */
export type WritingKind = (typeof WRITING_KINDS)[number]

/** One recurring pattern in how they write. */
export interface WritingPattern {
  kind: WritingKind
  pattern: string
  /** How many samples showed it, out of `of`. */
  count: number
  of: number
  channels: WritingChannel[]
  /** Short quotes of their own words. */
  examples: string[]
  suggestion: string
}

/** Something they said they would do. */
export interface WritingPromise {
  what: string
  to?: string | null
  /** YYYY-MM-DD, when they said by when. */
  due?: string | null
  /** YYYY-MM-DD. */
  madeOn: string
  channel: WritingChannel
  thread?: string | null
  note?: NoteId | null
}

/** One night's read of how they write: patterns and promises, over seven days. */
export interface WritingReview {
  /** YYYY-MM-DD, the owner's day it was made. */
  day: string
  at: string
  from: string
  to: string
  samples: { mail: number; meetings: number; chat: number }
  patterns: WritingPattern[]
  promises: WritingPromise[]
}
