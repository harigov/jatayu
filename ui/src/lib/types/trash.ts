import type { TrashId } from './ids'

// ---- Recently deleted (`jatayu_core::trash`) --------------------------------

/** What kind of thing an entry in Recently deleted holds. */
export type TrashKind =
  | 'note'
  | 'template'
  | 'writingAssist'
  | 'entry'
  | 'journal'
  | 'project'
  | 'task'
  | 'block'
  | 'goal'
  | 'area'
  | 'tracker'
  | 'reading'
  | 'memory'
  | 'skill'
  | 'routine'
  | 'conversation'
  | 'shelf'
  | 'item'
  | 'log'
  | 'album'
  | 'medication'
  | 'dose'
  | 'allergy'
  | 'condition'
  | 'lab'
  | 'meal'
  | 'bodyCheckin'
  | 'food'
  | 'workout'
  | 'moneyCategory'
  | 'moneyRule'
  | 'event'
  | 'practiceTopic'
  | 'practiceItem'
  | 'practiceCards'
  | 'customCard'
  | 'savedSession'

/** One thing in Recently deleted, as the list shows it. */
export interface TrashSummary {
  id: TrashId
  kind: TrashKind
  /** The id the record had, and will have again once put back. */
  recordId: string
  title: string
  /** What else went with it: "with 5 tasks". */
  detail?: string
  deletedAt: string
  /** When it will be deleted for good. Absent when nothing is ever purged. */
  purgeAt?: string
}
