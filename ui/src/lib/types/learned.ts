// ── What Jatayu has learned ──────────────────────────────────────────────
//
// Mirrors `jatayu_core::learning::view` and the few records it carries; see
// docs/plans/learned-prompts.md.

/** One line, learned or their own. */
export type LessonId = string

/** The prompts that learn, in the order the page shows them. */
export const LEARNABLES = [
  'meetingSteps',
  'mailReplies',
  'dayPlan',
  'weekPlan',
  'suggestions',
] as const
export type Learnable = (typeof LEARNABLES)[number]

/** A learned line, with what it takes to say where it is from. */
export interface LineView {
  id: LessonId
  text: string
  why: string
  since: string
  /** How many things they did it was learned from. */
  cases: number
}

/** One change, as it is told. */
export interface ChangeView {
  /** What will be different, and why. */
  said: string
  /** The line it is now, for striking it out. Absent for one dropped. */
  line?: LineView
  /** The lines it was. */
  before: string[]
  undoneAt?: string
}

/** What a pass wrote and nobody has been told of yet. */
export interface WaitingView {
  madeAt: string
  changes: ChangeView[]
}

/** An earlier change to a section, as it was told. */
export interface VersionView {
  number: number
  toldAt: string
  changes: ChangeView[]
  /** Lines only put in other words. */
  same: number
  undoneAt?: string
}

/** A line the person wrote. It wins over what was learned. */
export interface OwnLine {
  id: LessonId
  text: string
  at: string
  /** The learned line they rewrote, when it was one. */
  insteadOf?: LessonId
}

export type StruckBy = 'struck' | 'undone' | 'changed'

/** A learned line they took out. */
export interface Struck {
  id: LessonId
  text: string
  at: string
  by: StruckBy
}

/** How many of what Jatayu made were kept, changed and turned down. */
export interface LearnedCounts {
  kept: number
  changed: number
  dismissed: number
}

/** One prompt that learns, on the page. */
export interface LearnedView {
  prompt: Learnable
  name: string
  about: string
  on: boolean
  lines: LineView[]
  own: OwnLine[]
  waiting?: WaitingView
  /** The latest first. */
  struck: Struck[]
  /** The latest first. */
  versions: VersionView[]
  /** What became of what was made in the last 30 days. */
  counts: LearnedCounts
  lastPass?: string
  /** Why nothing is being learned, when it is switched on and cannot. */
  cannot?: string
}
