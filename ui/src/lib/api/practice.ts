import type {
  FileId,
  PracticeAdded,
  PracticeCardMemory,
  PracticeCardState,
  PracticeCaseMode,
  PracticeCheck,
  PracticeDeckChoice,
  PracticeDeckPreview,
  PracticeDeckProgress,
  PracticeDeckSource,
  PracticeGrade,
  PracticeHome,
  PracticeImportMakes,
  PracticeImported,
  PracticeItem,
  PracticeItemId,
  PracticeMarkShown,
  PracticePace,
  PracticeQuestion,
  PracticeRecheck,
  PracticeRow,
  PracticeRung,
  PracticeSessionCard,
  PracticeSetFrom,
  PracticeSetPart,
  PracticeSource,
  PracticeTopic,
  PracticeTopicId,
  PracticeTurn,
} from '../types'
import { call } from './transport'

export const practiceApi = {
  // ── Practice: topics, and the cards and cases in them ────────────────
  practiceHome: (today: string): Promise<PracticeHome> => call('practiceHome', { today }),
  /** One with an id, not saved yet. */
  newPracticeTopic: (): Promise<PracticeTopic> => call('newPracticeTopic', {}),
  /** With everything in it. */
  deletePracticeTopic: (id: PracticeTopicId): Promise<void> => call('deletePracticeTopic', { id }),
  /** `null`: what is in no topic. */
  listPracticeItems: (topicId: PracticeTopicId | null): Promise<PracticeRow[]> =>
    call('listPracticeItems', { topicId }),
  movePracticeItems: (ids: PracticeItemId[], topicId: PracticeTopicId | null): Promise<void> =>
    call('movePracticeItems', { ids, topicId }),
  /** Ask once more for the work that was given up on. */
  retryPracticeItem: (id: PracticeItemId): Promise<PracticeItem> =>
    call('retryPracticeItem', { id }),
  /** The cards to ask now, each with its question. `topicId`: only its cards. */
  practiceSession: (
    today: string,
    topicId: PracticeTopicId | null,
  ): Promise<PracticeSessionCard[]> => call('practiceSession', { topicId, today }),
  keepPracticeCard: (card: {
    statement: string
    passage?: string
    topicId?: PracticeTopicId | null
    source?: PracticeSource | null
    question?: PracticeQuestion | null
  }): Promise<PracticeItem> => call('keepPracticeCard', card),
  savePracticeCard: (card: {
    id: PracticeItemId
    statement: string
    topicId: PracticeTopicId | null
    /** Null leaves them as they are. */
    questions: PracticeQuestion[] | null
    /** Ask it afresh, as if it had never been asked. */
    restart?: boolean
  }): Promise<PracticeItem> => call('savePracticeCard', card),
  /** What a model makes of an answer. Writes nothing. `to`: the words of the
   *  question a card was showing, or which question of a round. */
  checkPracticeAnswer: (
    id: PracticeItemId,
    said: string,
    to: { shown: string } | { part: number; question: number },
  ): Promise<PracticeCheck> => call('checkPracticeAnswer', { id, said, ...to }),
  answerPracticeCard: (answer: {
    id: PracticeItemId
    rung: PracticeRung
    grade: PracticeGrade
    said: string
    today: string
  }): Promise<PracticeItem> => call('answerPracticeCard', answer),
  askAboutPracticeCard: (about: {
    id: PracticeItemId
    /** The words of the question that was answered. */
    shown: string
    said: string
    turns: PracticeTurn[]
    text: string
  }): Promise<string> => call('askAboutPracticeCard', about),
  /** Keep cards that were offered, by their places in the list. */
  takePracticeOffers: (id: PracticeItemId, offers: number[]): Promise<PracticeItem> =>
    call('takePracticeOffers', { id, offers }),
  findPracticeGaps: (topicId: PracticeTopicId | null, about: string): Promise<PracticeItem> =>
    call('findPracticeGaps', { topicId, about }),
  answerPracticeGap: (answer: {
    id: PracticeItemId
    part: number
    question: number
    said: string
    grade: PracticeGrade
  }): Promise<PracticeItem> => call('answerPracticeGap', answer),
  newPracticeCase: (
    mode: PracticeCaseMode,
    topicId: PracticeTopicId | null,
    about: string,
  ): Promise<PracticeItem> => call('newPracticeCase', { mode, topicId, about }),
  /** `answer`: what was decided, and why. Empty in a conversation. */
  finishPracticeCase: (id: PracticeItemId, answer: string): Promise<PracticeItem> =>
    call('finishPracticeCase', { id, answer }),
  setPracticeMark: (
    id: PracticeItemId,
    mark: number,
    change: { struck?: boolean; shown?: PracticeMarkShown },
  ): Promise<PracticeItem> =>
    call('setPracticeMark', {
      id,
      mark,
      struck: change.struck ?? null,
      shown: change.shown ?? null,
    }),
  importPracticeChapter: (chapter: {
    fileId: FileId
    /** Its place in the document's outline. `null`: all of it. */
    section: number | null
    label: string
    make: PracticeImportMakes
    topicId: PracticeTopicId | null
  }): Promise<PracticeItem> => call('importPracticeChapter', chapter),
  importPracticeText: (text: string, topicId: PracticeTopicId | null): Promise<PracticeImported> =>
    call('importPracticeText', { text, topicId }),
  /** Take back the last answer to a card. The rest is what the card was before
   *  it was given. */
  undoPracticeAnswer: (before: {
    id: PracticeItemId
    memory: PracticeCardMemory | null
    misses: number
    state: PracticeCardState
  }): Promise<PracticeItem> => call('undoPracticeAnswer', before),
  /** Have the Deep model look at a card again. Writes nothing. */
  recheckPracticeCard: (id: PracticeItemId): Promise<PracticeRecheck> =>
    call('recheckPracticeCard', { id }),

  // ── sets of cards ────────────────────────────────────────────────────
  newPracticeSet: (set: {
    about: string
    known: string
    /** Null: Jatayu decides. 5 to 300. */
    wanted: number | null
    from: PracticeSetFrom
    /** Write the cards without showing the plan first. */
    straightOn: boolean
    /** Null: a topic of its own, when it is added. */
    topicId: PracticeTopicId | null
  }): Promise<PracticeItem> => call('newPracticeSet', set),
  /** The plan as it was edited. Only the names, what they cover and the lines
   *  are read. */
  savePracticePlan: (
    id: PracticeItemId,
    title: string,
    parts: PracticeSetPart[],
  ): Promise<PracticeItem> => call('savePracticePlan', { id, title, parts }),
  /** Ask for another plan, with what should be different. */
  replanPracticeSet: (id: PracticeItemId, wish: string): Promise<PracticeItem> =>
    call('replanPracticeSet', { id, wish }),
  writePracticeSet: (id: PracticeItemId): Promise<PracticeItem> => call('writePracticeSet', { id }),
  /** Change one of a set's cards, leave it out or put it back. Null leaves
   *  that much of it as it is. */
  savePracticeSetCard: (card: {
    id: PracticeItemId
    part: number
    line: number
    statement: string | null
    questions: PracticeQuestion[] | null
    leftOut: boolean | null
  }): Promise<PracticeItem> => call('savePracticeSetCard', card),
  /** Add its cards to `topicId`, or to a new topic of its own. */
  addPracticeSet: (
    id: PracticeItemId,
    topicId: PracticeTopicId | null,
    pace: PracticePace | null,
  ): Promise<PracticeAdded> => call('addPracticeSet', { id, topicId, pace }),

  // ── decks from elsewhere ─────────────────────────────────────────────
  previewPracticeDeck: (
    source: PracticeDeckSource,
    choice: PracticeDeckChoice,
    topicId: PracticeTopicId | null,
  ): Promise<PracticeDeckPreview> => call('previewPracticeDeck', { source, choice, topicId }),
  /** Begin bringing a deck in. Answers what to ask `practiceDeckProgress`
   *  about; it goes on when nobody is looking. */
  addPracticeDeck: (deck: {
    source: PracticeDeckSource
    choice: PracticeDeckChoice
    /** What the deck, and a new topic, is called. */
    name: string
    topicId: PracticeTopicId | null
    pace: PracticePace | null
    flip: boolean
  }): Promise<string> => call('addPracticeDeck', deck),
  practiceDeckProgress: (job: string): Promise<PracticeDeckProgress> =>
    call('practiceDeckProgress', { job }),
  /** Take out everything that came in together, to Recently deleted. `undo`:
   *  just now, so that a topic made for it goes too and a set is as it was
   *  before it was added. */
  /** All of it just after it came in, or the cards of it in one topic. */
  removePracticeBatch: (
    batch: string,
    which: { undo: true } | { topicId: PracticeTopicId | null },
  ): Promise<number> => call('removePracticeBatch', { batch, ...which }),
}
