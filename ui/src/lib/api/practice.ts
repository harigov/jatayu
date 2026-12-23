import type {
  FileId,
  PracticeCardState,
  PracticeCaseMode,
  PracticeCheck,
  PracticeGrade,
  PracticeHome,
  PracticeImportMakes,
  PracticeImported,
  PracticeItem,
  PracticeItemId,
  PracticeMarkShown,
  PracticeQuestion,
  PracticeRow,
  PracticeRung,
  PracticeSessionCard,
  PracticeSource,
  PracticeTopic,
  PracticeTopicId,
  PracticeTurn,
} from '../types'
import { call } from './transport'

export const practiceApi = {
  // ── Practice: topics, and the cards and cases in them ────────────────
  practiceHome: (today: string): Promise<PracticeHome> => call('practiceHome', { today }),
  listPracticeTopics: (): Promise<PracticeTopic[]> => call('listPracticeTopics', {}),
  /** One with an id, not saved yet. */
  newPracticeTopic: (): Promise<PracticeTopic> => call('newPracticeTopic', {}),
  savePracticeTopic: (topic: PracticeTopic): Promise<PracticeTopic> =>
    call('savePracticeTopic', { topic }),
  /** With everything in it. */
  deletePracticeTopic: (id: PracticeTopicId): Promise<void> => call('deletePracticeTopic', { id }),
  /** `null`: what is in no topic. */
  listPracticeItems: (topicId: PracticeTopicId | null): Promise<PracticeRow[]> =>
    call('listPracticeItems', { topicId }),
  practiceItem: (id: PracticeItemId): Promise<PracticeItem> => call('practiceItem', { id }),
  deletePracticeItems: (ids: PracticeItemId[]): Promise<void> =>
    call('deletePracticeItems', { ids }),
  movePracticeItems: (ids: PracticeItemId[], topicId: PracticeTopicId | null): Promise<void> =>
    call('movePracticeItems', { ids, topicId }),
  /** Ask once more for the work that was given up on. */
  retryPracticeItem: (id: PracticeItemId): Promise<PracticeItem> =>
    call('retryPracticeItem', { id }),
  seenPracticeItem: (id: PracticeItemId): Promise<void> => call('seenPracticeItem', { id }),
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
  splitPracticeCard: (id: PracticeItemId, statements: string[]): Promise<void> =>
    call('splitPracticeCard', { id, statements }),
  setPracticeCardState: (ids: PracticeItemId[], state: PracticeCardState): Promise<void> =>
    call('setPracticeCardState', { ids, state }),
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
  finishPracticeGaps: (id: PracticeItemId): Promise<PracticeItem> =>
    call('finishPracticeGaps', { id }),
  newPracticeCase: (
    mode: PracticeCaseMode,
    topicId: PracticeTopicId | null,
    about: string,
  ): Promise<PracticeItem> => call('newPracticeCase', { mode, topicId, about }),
  tryPracticeCaseAgain: (id: PracticeItemId): Promise<PracticeItem> =>
    call('tryPracticeCaseAgain', { id }),
  sayInPracticeCase: (id: PracticeItemId, text: string): Promise<PracticeItem> =>
    call('sayInPracticeCase', { id, text }),
  /** `answer`: what was decided, and why. Empty in a conversation. */
  finishPracticeCase: (id: PracticeItemId, answer: string): Promise<PracticeItem> =>
    call('finishPracticeCase', { id, answer }),
  markPracticeCaseYourself: (id: PracticeItemId): Promise<PracticeItem> =>
    call('markPracticeCaseYourself', { id }),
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
  askAboutPracticeCase: (id: PracticeItemId, text: string): Promise<PracticeItem> =>
    call('askAboutPracticeCase', { id, text }),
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
}
