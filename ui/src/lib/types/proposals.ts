import type { Memory, Skill } from './assistant'
import type { ConversationId, ItemId, NoteId, ProposalId, RoutineRunId } from './ids'
import type { Note } from './journal'
import type { Item, LogEntry } from './library'
import type { DraftId } from './mail'
import type { Task, TimeBlock } from './tasks'
import type { Routine } from './templates'

// ── Proposals ────────────────────────────────────────────────────────────
//
// Work the assistant prepared and did not do. Mirrors
// `jatayu_core::proposal`. A proposal carries a whole record, never a tool
// call, so it reads the same after an upgrade. See docs/plans/dreaming.md.

export const PROPOSAL_KINDS = [
  'task',
  'block',
  'memory',
  'routine',
  'note',
  'mail',
  'skill',
  'log',
] as const
export type ProposalKind = (typeof PROPOSAL_KINDS)[number]

/** A catch-up the journal described, waiting to be told who with. */
export interface ProposedLog {
  log: LogEntry
  /** The card to make, when the name is nobody on the shelf yet. */
  newContact?: Item | null
  /** Who the name might mean, when it fits several. Accepting picks one. */
  candidates?: { itemId: ItemId; name: string }[]
  askedAs: string
}

export type ProposedRecord =
  | { kind: 'task'; value: Task }
  | { kind: 'block'; value: TimeBlock }
  | { kind: 'memory'; value: Memory }
  | { kind: 'routine'; value: Routine }
  | { kind: 'note'; value: Note }
  | { kind: 'skill'; value: Skill }
  | { kind: 'log'; value: ProposedLog }

export type ProposalPayload =
  /** Save a record that does not exist yet. */
  | { type: 'create'; record: ProposedRecord }
  /** Overwrite a record, only if it has not changed since `expectedUpdatedAt`. */
  | { type: 'replace'; record: ProposedRecord; expectedUpdatedAt: string }
  /** Remove a record. `id` is the record's own id. */
  | { type: 'delete'; kind: ProposalKind; id: string }
  /** Send a mail draft that is already written. `fingerprint` is what it
   *  said then; a suggestion saved without one has none. */
  | { type: 'sendMail'; draftId: DraftId; fingerprint?: string }

export const ABOUT_KINDS = [
  'task',
  'block',
  'event',
  'note',
  'entry',
  'thread',
  'memory',
  'routine',
  'goal',
  'item',
] as const
export type AboutKind = (typeof ABOUT_KINDS)[number]

export interface ProposalAbout {
  kind: AboutKind
  id: string
}

export type ProposalSource =
  | { type: 'run'; runId: RoutineRunId }
  | { type: 'conversation'; conversationId: ConversationId }
  /** Keeping in touch's nightly pass. */
  | { type: 'keepInTouch' }
  | { type: 'meeting'; noteId: NoteId }

/** Why somebody said no. Optional, and one tap. */
export type DeclineReason =
  | { type: 'notNow' }
  | { type: 'wrongTime' }
  | { type: 'neverThis' }
  | { type: 'other'; text: string }

export type ProposalOutcome =
  | { type: 'pending' }
  | { type: 'accepted'; at: string; savedAs: string; edited: boolean }
  | { type: 'declined'; at: string; reason?: DeclineReason | null }
  | { type: 'expired'; at: string }

export const PROPOSAL_STATES = ['pending', 'accepted', 'declined', 'expired'] as const
export type ProposalState = (typeof PROPOSAL_STATES)[number]

export interface Proposal {
  id: ProposalId
  kind: ProposalKind
  payload: ProposalPayload
  /** The sentence to draw on the row: "Create task: Book the dentist". */
  caption: string
  /** One line from the assistant: why this is here. */
  why: string
  /** What the task it proposes was made from: a step as the notes put it. */
  words?: string
  about?: ProposalAbout | null
  madeBy?: ProposalSource | null
  /** `YYYY-MM-DD`: the day this is drawn on, for a task or a block. */
  targetDate?: string | null
  madeAt: string
  expiresAt: string
  outcome: ProposalOutcome
  seen: boolean
  updatedAt: string
}

export interface ProposalQuery {
  kinds?: ProposalKind[]
  states?: ProposalState[]
  /** `YYYY-MM-DD`, inclusive. Proposals with no day are excluded when set. */
  from?: string | null
  to?: string | null
  madeSince?: string | null
  aboutKind?: AboutKind | null
  aboutId?: string | null
  runId?: RoutineRunId | null
  unseen?: boolean | null
  limit?: number | null
}

/** Which kinds may be proposed. Everything but what is denied. */
export interface ProposalPolicy {
  denied?: ProposalKind[]
}
