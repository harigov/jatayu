import type { FileId } from './files'
import type { ConversationId, EntryId, NoteId, StoryId } from './ids'
import type { Purpose } from './purpose'

// ---- Practice -------------------------------------------------------------
//
// Topics, and the things to practise in them. Mirrors
// `jatayu_core::practice`; every rule about them -- what is due, what a
// session asks, when a card is stuck -- is there and never here.

export type PracticeTopicId = string
export type PracticeItemId = string

/** Something somebody wants to be better at. */
export interface PracticeTopic {
  id: PracticeTopicId
  name: string
  /** What good looks like, in the person's words. */
  aim: string
  /** The goal or area it is for. */
  purpose?: Purpose | null
  /** What its cases are judged on. */
  skills: string[]
  /** Gaps the assistant noticed. The person's to edit. */
  notes: string
  /** Set aside: nothing in it is asked. */
  paused: boolean
  createdAt: string
  updatedAt: string
}

export type PracticeMediaKind = 'picture' | 'audio' | 'video' | 'page'

/** A picture, a recording, a video or a page in Files. */
export interface PracticeMedia {
  fileId: FileId
  kind: PracticeMediaKind
  /** What it shows, in words: what is read out, and what stands in for it. */
  alt: string
  /** The part of a recording or a video to play, in seconds. */
  from?: number | null
  to?: number | null
}

export interface PracticeContent {
  /** Markdown. */
  text: string
  media?: PracticeMedia[]
}

/** One thing to practise. */
export interface PracticeItem {
  id: PracticeItemId
  /** Absent: Unsorted. */
  topicId?: PracticeTopicId | null
  origin: PracticeOrigin
  body: PracticeBody
  /** What a model still has to do to it. */
  work?: PracticeWork | null
  /** Why the last work was given up on, in a sentence. */
  failure?: string | null
  /** Cards it suggests keeping. */
  offers?: PracticeCardOffer[]
  /** Something was finished while nobody was looking. */
  unseen: boolean
  createdAt: string
  updatedAt: string
}

export type PracticeOrigin =
  | { type: 'kept' }
  | { type: 'written' }
  | { type: 'prepared' }
  | { type: 'imported'; from: string }
  | { type: 'again'; item: PracticeItemId }

/** `draw`: only a picture is still to come, and the item can be used. */
export type PracticeWork = 'prepare' | 'draw' | 'mark'

export type PracticeBody =
  | ({ type: 'card' } & PracticeCard)
  | ({ type: 'case' } & PracticeCase)
  | ({ type: 'gaps' } & PracticeGaps)
  | ({ type: 'import' } & PracticeImport)

export type PracticeKind = 'card' | 'case' | 'gaps' | 'import'

export type PracticePhase = 'preparing' | 'ready' | 'open' | 'marking' | 'done'

export interface PracticeCardOffer {
  statement: string
  question?: PracticeQuestion | null
  taken: boolean
}

export interface PracticeCard {
  /** One idea. Markdown. */
  statement: string
  /** The words it was kept from. */
  passage?: string
  source?: PracticeSource | null
  /** Up to one for each rung. None yet: still being written. */
  questions: PracticeQuestion[]
  state: PracticeCardState
  /** Absent until it has been asked once. */
  memory?: PracticeCardMemory | null
  /** Misses in a row. */
  misses: number
  /** Its latest answers, oldest first. */
  log: PracticeCardReview[]
  wanted?: PracticeWantedPage | null
}

export type PracticeCardState = 'waiting' | 'learning' | 'stuck' | 'retired'

export type PracticeRung = 'recall' | 'explain' | 'apply'

export type PracticeGrade = 'missed' | 'partly' | 'gotIt'

export interface PracticeQuestion {
  rung: PracticeRung
  ask: PracticeContent
  answer: PracticeContent
  mistakes: string[]
}

export interface PracticeCardMemory {
  stability: number
  difficulty: number
  due: string
  last: string
}

export interface PracticeCardReview {
  on: string
  rung: PracticeRung
  grade: PracticeGrade
  said?: string
}

export interface PracticeWantedPage {
  place: 'answer' | 'brief'
  what: string
}

export interface PracticeSource {
  /** "Rust for Rustaceans, chapter 4". */
  label: string
  link?: PracticeLink | null
}

export type PracticeLink =
  | {
      type: 'file'
      id: FileId
      page?: number | null
      block?: number | null
      seconds?: number | null
    }
  | { type: 'entry'; id: EntryId }
  | { type: 'note'; id: NoteId }
  | { type: 'story'; id: StoryId }
  | { type: 'conversation'; id: ConversationId }
  | { type: 'web'; url: string }
  | { type: 'item'; id: PracticeItemId }

/** `decide`: ask, then choose. `talk`: a hard conversation. `teach`: explain
 *  something to a beginner. */
export type PracticeCaseMode = 'decide' | 'talk' | 'teach'

/** A case. Until it is done, what the person has to find for themselves comes
 *  empty: `guide`, the facts not yet asked about, and what the counterpart
 *  wants and hides. */
export interface PracticeCase {
  mode: PracticeCaseMode
  phase: PracticePhase
  /** What was asked for. */
  about: string
  title: string
  role: string
  brief: PracticeContent
  facts?: PracticeFact[]
  counterpart?: PracticeCounterpart | null
  guide: PracticeContent
  judgedOn: string[]
  turns: PracticeTurn[]
  /** `decide`: what was decided, and why. */
  answer?: string
  result?: PracticeResult | null
  wanted?: PracticeWantedPage | null
}

export interface PracticeFact {
  label: string
  body: PracticeContent
  revealed: boolean
}

export interface PracticeCounterpart {
  name: string
  who: string
  wants: string
  hides: string
}

export interface PracticeTurn {
  who: 'me' | 'them'
  text: string
  /** The facts this answer turned over, by their places in the case's own
   *  list. An answer with facts has no text. */
  facts?: number[]
  at: string
}

export interface PracticeResult {
  summary: string
  marks: PracticeMark[]
  /** `decide`: the best argument against what was decided. */
  counter?: string
  /** `talk`: lines that could have been said. */
  lines?: string[]
  /** Marked by the person, because no model could. */
  bySelf: boolean
  /** What was asked about it afterwards. */
  after?: PracticeTurn[]
  at: string
}

export type PracticeMarkShown = 'shown' | 'notShown' | 'notTested'

export interface PracticeMark {
  on: string
  shown: PracticeMarkShown
  /** The person's own words. */
  quote?: string
  stronger?: string
  /** The person disagrees. */
  struck: boolean
}

/** One round of questions across a topic. */
export interface PracticeGaps {
  phase: PracticePhase
  about: string
  parts: PracticeGapPart[]
}

export interface PracticeGapPart {
  name: string
  questions: PracticeGapQuestion[]
}

export interface PracticeGapQuestion {
  question: PracticeQuestion
  statement: string
  said?: string
  /** Absent until answered, and for good when its part was stopped. */
  grade?: PracticeGrade | null
}

/** A chapter being read into cards or cases. */
export interface PracticeImport {
  fileId: FileId
  section?: number | null
  label: string
  make: PracticeImportMakes
}

export type PracticeImportMakes = 'cards' | 'cases'

/** One item, as a list shows it. */
export interface PracticeRow {
  id: PracticeItemId
  topicId: PracticeTopicId | null
  kind: PracticeKind
  title: string
  /** A card's. */
  state: PracticeCardState | null
  /** When a card is next asked. Null when it never has been. */
  due: string | null
  phase: PracticePhase | null
  mode: PracticeCaseMode | null
  /** How many things the person has said in a case, or answered in a round. */
  said: number
  work: PracticeWork | null
  failure: string | null
  unseen: boolean
  createdAt: string
  updatedAt: string
}

export interface PracticeSessionPlan {
  cards: number
  minutes: number
  /** Everything due today, whether or not it fits in one session. */
  due: number
  /** So much is due that no new card is begun. */
  full: boolean
}

export interface PracticeCardCounts {
  /** All but the retired. */
  cards: number
  waiting: number
  stuck: number
}

export interface PracticeTopicSummary {
  topic: PracticeTopic
  counts: PracticeCardCounts
  /** How many cases and rounds are ready to begin or under way. */
  open: number
  /** There is anything in it at all, what is put away or done included. */
  any: boolean
}

export interface PracticeHome {
  session: PracticeSessionPlan
  /** Cases, rounds and chapters with something left to do or to look at. */
  open: PracticeRow[]
  topics: PracticeTopicSummary[]
  /** The cards in no topic. */
  unsorted: PracticeCardCounts
  /** There is anything at all in no topic, what is put away included. */
  unsortedAny: boolean
}

/** One card of a session, with the question it is to be asked now. */
export interface PracticeSessionCard {
  item: PracticeItem
  question: PracticeQuestion
  topic: string | null
}

/** What a model makes of an answer. The grade is the person's to settle. */
export interface PracticeCheck {
  grade: PracticeGrade
  /** The one thing that would most improve it. May be empty. */
  missing: string
}

export interface PracticeImported {
  cards: number
  cases: number
}
