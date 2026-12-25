import { call } from './transport'
import type {
  BriefKind,
  BriefTap,
  ConversationId,
  DeclineReason,
  HouseRules,
  JobId,
  JobQuery,
  ProposalId,
  ProposalQuery,
  ProposedRecord,
  RoutineId,
  RoutineRunId,
  RunQuery,
} from '../types'

export const jobsApi = {
  /** The assistant's standing work, with when each next runs. */
  routines: () => call('listRoutines', {}),
  /** A blank routine with an id. The core allocates it; see `newEntry`. */
  newRoutine: () => call('newRoutine', {}),
  /**
   * Ask for a routine to run now.
   *
   * Queued rather than run: the scheduler carries it out on its next tick, so
   * that runs stay serial however many times the button is pressed. Pressing it
   * twice returns the same queued run rather than paying for two model calls.
   */
  runRoutine: (id: RoutineId) => call('runRoutine', { id }),
  /**
   * The run log. `slim` leaves each brief out: a list of runs never draws one,
   * and a fortnight of them is most of what the answer would weigh. A server
   * too old to know the flag ignores it and sends them anyway.
   */
  runs: (query: RunQuery = {}, slim = false) => call('listRuns', { query, slim }),
  run: (id: RoutineRunId) => call('getRun', { id }),
  /** Mark runs as looked at. An empty list means all of them. */
  markRunsSeen: (ids: RoutineRunId[] = []) => call('markRunsSeen', { ids }),
  /** How many runs nobody has looked at. The number on the app bar. */
  unseenRuns: () => call('unseenRuns', {}),

  /**
   * Switch a daily brief on or off. The first time makes its routine; after
   * that only `enabled` moves -- everything else is `saveRoutine`.
   */
  setBrief: (kind: BriefKind, on: boolean) => call('setBrief', { kind, on }),
  /** What the briefs wrote, newest first: finished runs, each with its brief. */
  briefs: (kind: BriefKind | null = null, limit = 14) => call('briefs', { kind, limit }),
  /** The house rules, and what has been tapped on a brief. */
  briefBook: () => call('briefBook', {}),
  saveHouseRules: (rules: HouseRules) => call('saveHouseRules', { rules }),
  /** "In hand", "Not them" or a quiet day, or the undoing of one. */
  tapBrief: (tap: BriefTap) => call('tapBrief', { tap }),

  /**
   * Work the assistant took on in the background. See `jobs.svelte.ts`.
   *
   * Newest first, like the run log beside it.
   */
  jobs: (query: JobQuery = {}) => call('listJobs', { query }),
  job: (id: JobId) => call('getJob', { id }),
  /**
   * Start research by hand, rather than the assistant starting it.
   *
   * Queued rather than run: the worker picks it up. `conversationId` is where
   * the answer comes back to; leave it off and the job just makes its note.
   */
  startResearch: (question: string, brief?: string, conversationId?: ConversationId) =>
    call('startResearch', { question, brief, conversationId }),
  /** Stop a queued or running job. Whatever it wrote is kept. */
  cancelJob: (id: JobId) => call('cancelJob', { id }),
  /** Delete a finished job and its transcript. The note it made stays. */
  deleteJob: (id: JobId) => call('deleteJob', { id }),
  /** Mark jobs as looked at. An empty list means all of them. */
  markJobsSeen: (ids: JobId[] = []) => call('markJobsSeen', { ids }),
  /** How many jobs nobody has looked at. Added to the number on the app bar. */
  unseenJobs: () => call('unseenJobs', {}),
  /** Have the follow-up in the conversation that asked run again. */
  answerJob: (id: JobId) => call('answerJob', { id }),

  /** Work the assistant prepared. See `proposals.svelte.ts`. */
  proposals: (query: ProposalQuery = {}) => call('listProposals', { query }),
  proposal: (id: ProposalId) => call('getProposal', { id }),
  /**
   * Say yes. `edited` is the record as changed before accepting; `confirm`
   * is for a memory accepted as true from the memory list.
   */
  acceptProposal: (id: ProposalId, edited: ProposedRecord | null = null, confirm = false) =>
    call('acceptProposal', { id, edited, confirm }),
  declineProposal: (id: ProposalId, reason: DeclineReason | null = null) =>
    call('declineProposal', { id, reason }),
  /** Mark proposals as looked at. An empty list means every pending one. */
  markProposalsSeen: (ids: ProposalId[] = []) => call('markProposalsSeen', { ids }),
  /** Pending proposals nobody has looked at. Half the number on the app bar. */
  unseenProposals: () => call('unseenProposals', {}),
}
