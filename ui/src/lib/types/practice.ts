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
  /** How much of it there is in a day. Absent: five cards a session, two of
   *  them new. */
  pace?: PracticePace | null
  /** Its cards are thought about and turned over, not answered in words. */
  flip?: boolean
  /** Spelling and accents count in an answer that is typed. */
  spelling?: boolean
  createdAt: string
  updatedAt: string
}

export interface PracticePace {
  /** How many cards that were never asked may be begun in a day: 0 to 200. */
  newADay: number
  /** How many cards may be asked in a day, the new ones among them: 1 to
   *  2,000. */
  mostADay: number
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
  | ({ type: 'set' } & PracticeSet)

export type PracticeKind = 'card' | 'case' | 'gaps' | 'import' | 'set'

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
  /** Asked with the questions it came with and no others. */
  asIs?: boolean
  tags?: string[]
  /** What it was brought in with: a set or a deck. */
  batch?: PracticeCardBatch | null
}

export interface PracticeCardBatch {
  /** The same for everything that came in at once. */
  id: string
  note?: string
  ord?: number
  /** What the deck had on it, as a short hash. */
  said?: string
  /** How often it had been asked before it came. */
  asked?: number
  changed?: boolean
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

/** Many cards on one subject: planned, looked at, written, looked at, and
 *  then added all at once. */
export interface PracticeSet {
  /** What they want to learn, in their words. */
  about: string
  known?: string
  /** How many cards they asked for. Absent: Jatayu decides. */
  wanted?: number | null
  from: PracticeSetFrom
  straightOn?: boolean
  stage: PracticeSetStage
  title?: string
  /** What it gets them to, and why this many. */
  why?: string
  /** What they asked to have changed in the plan. */
  wish?: string
  /** The file it is written from was too long to use whole. */
  cut?: boolean
  /** What was read on the web for it. */
  material?: { label: string; url?: string; text: string }[]
  parts?: PracticeSetPart[]
  /** How many were dropped for saying word for word what another one does. */
  repeats: number
}

export type PracticeSetFrom =
  | { type: 'nothing' }
  | { type: 'web' }
  | { type: 'file'; fileId: FileId; section?: number | null; label: string }

/** `planned` and `ready` wait for the person; `added` is over; in the others a
 *  model is at work. */
export type PracticeSetStage =
  'research' | 'plan' | 'lines' | 'planned' | 'write' | 'last' | 'ready' | 'added'

export interface PracticeSetPart {
  name: string
  covers?: string
  /** How many cards it is to have, while its lines are still to be planned. */
  wanted?: number | null
  lines: PracticeSetLine[]
}

/** One card: first what it is to teach, and then the card. */
export interface PracticeSetLine {
  text: string
  /** The words of the material it rests on. */
  quote?: string
  from?: number | null
  /** The person wrote or changed it. */
  theirs?: boolean
  /** It was not in the plan: the last look found it missing. */
  extra?: boolean
  tries?: number
  card?: PracticeSetCard | null
}

export interface PracticeSetCard {
  statement: string
  questions: PracticeQuestion[]
  /** Why somebody should look at it. Empty for most. */
  note?: string
  /** Not to be added. */
  leftOut?: boolean
  reviewed?: boolean
}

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
  /** What a card came in with, by its id. */
  batch: string | null
  /** Where a card came from, in words: a set's or a deck's title. */
  from: string | null
  tags: string[]
  /** A set's. */
  stage: PracticeSetStage | null
  /** How many of a set's cards are written, */
  written: number
  /** and how many it is to have. */
  planned: number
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
  /** How many are still to be asked today, this session's among them, */
  left: number
  /** and roughly how long that takes. */
  minutesLeft: number
}

export interface PracticeCardCounts {
  /** All but the ones put away. */
  cards: number
  /** Not begun: they wait for the person to say so. */
  waiting: number
  /** Missed too often, and waiting to be rewritten. */
  stuck: number
  /** Of `cards`, how many were never asked, */
  unasked: number
  /** and how many would still be remembered after three weeks. The rest are
   *  being learned. */
  known: number
}

export interface PracticeTopicSummary {
  topic: PracticeTopic
  counts: PracticeCardCounts
  /** What there is of it today, started by itself. */
  today: PracticeSessionPlan
  /** How many cases, rounds and sets are ready to begin or under way. */
  open: number
  /** There is anything in it at all, what is put away or done included. */
  any: boolean
}

export interface PracticeHome {
  session: PracticeSessionPlan
  /** How many cards come due on each of the next 14 days, today first with
   *  everything overdue in it. New cards are not in it. */
  ahead: number[]
  /** Cases, rounds, sets and chapters with something left to do or to look
   *  at. */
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
  /** Its topic's cards are turned over rather than answered in words. */
  flip: boolean
  /** In how many days each grade would bring it back: missed, partly, got
   *  it. */
  days: [number, number, number]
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

/** What the Deep model makes of a card somebody thinks is wrong. */
export interface PracticeRecheck {
  /** It is right as it is. */
  stands: boolean
  /** Why, in a sentence or two. */
  why: string
  /** The card put right, when it does not stand. */
  statement: string
  questions: PracticeQuestion[]
}

/** Where a deck comes from: a file that has been sent, by its transfer's
 *  handle, or a text somebody pasted. */
export type PracticeDeckSource = { handle: string } | { text: string }

/** What of a deck to bring in. */
export interface PracticeDeckChoice {
  /** Which of the decks in it, by name. Empty: all of them. */
  decks: string[]
  /** A table's columns. Null: the ones that were worked out. */
  columns: PracticeDeckColumns | null
}

export interface PracticeDeckColumns {
  front: number
  back: number
  tags: number | null
}

export interface PracticeDeckPreview {
  kind: 'anki' | 'table' | 'list'
  name: string
  /** How many would be added or changed, with the choice made. */
  cards: number
  /** The decks in it, when it has more than one. */
  decks: { name: string; cards: number }[]
  /** Its first rows and which columns are used, for a table or a list. */
  table: { rows: string[][]; columns: PracticeDeckColumns } | null
  /** A few cards, as they would be asked. */
  sample: PracticeDeckSample[]
  pictures: number
  sounds: number
  /** All its media together. */
  mediaBytes: number
  /** How many have been learned before, and keep their days. */
  begun: number
  /** How many are suspended, and come put away. */
  away: number
  /** Against what the topic has already. Null for a new topic. */
  again: { fresh: number; changed: number; same: number } | null
  /** What cannot come, and how much of it. */
  leftOut: { what: PracticeDeckLeftOut; count: number }[]
  /** More cards than can come at once: some of the decks have to be chosen. */
  tooMany: boolean
}

export type PracticeDeckLeftOut =
  'occlusion' | 'blank' | 'halfRow' | 'missingMedia' | 'otherMedia' | 'remoteMedia'

export interface PracticeDeckSample {
  front: string
  back: string
  pictures: number
  sounds: number
}

export interface PracticeDeckProgress {
  /** `media`: keeping pictures and sound; `cards`: adding the cards. */
  stage: 'media' | 'cards' | 'done' | 'failed'
  done: number
  of: number
  added: PracticeAdded | null
  failure: string | null
}

/** What came in, from a set or a deck. */
export interface PracticeAdded {
  topicId: PracticeTopicId
  /** What it is taken out by. */
  batch: string
  added: number
  /** Cards that were there already and got the deck's new words. */
  changed: number
}
