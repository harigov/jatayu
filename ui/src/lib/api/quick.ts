import { call } from './transport'
import type {
  AreaId,
  EntryId,
  GoalId,
  ItemId,
  KindId,
  NoteId,
  SearchResult,
  TaskId,
} from '../types'

export const quickApi = {
  // ── The quick model ────────────────────────────────────────────────
  //
  // One call per flow that has a use for a small, fast model. Every one is a
  // read: nothing here writes a record. What comes back is a *proposal* that
  // some component draws beside a field, and it is the ordinary `updateTask`,
  // `saveItem` or `addReading` that applies it when somebody taps.
  //
  // Components should not call these directly -- go through `quick.svelte.ts`,
  // which owns the switch check, the cancellation and the rule that a failure
  // here is silence rather than an error.

  quickAsks: () => call('quickAsks', {}),
  setQuickAsk: (args: { name: string; on: boolean }) => call('setQuickAsk', args),

  /** The shelf's own declared fields, out of what a search found. */
  quickItemFields: (itemId: ItemId) => call('quickItemFields', { itemId }),

  /** Which result is the thing, or null when none of them is. */
  quickPickResult: (args: { kindId: KindId; query: string; results: SearchResult[] }) =>
    call('quickPickResult', args),

  /** A whole shelf, drafted from its name. */
  quickKindDraft: (name: string) => call('quickKindDraft', { name }),

  quickImportColumns: (args: { kindId: KindId; columns: string[]; sample?: string[] }) =>
    call('quickImportColumns', args),

  quickTaskLabels: (title: string) => call('quickTaskLabels', { title }),
  quickTaskFromLine: (line: string) => call('quickTaskFromLine', { line }),
  quickSubtasks: (taskId: TaskId) => call('quickSubtasks', { taskId }),
  quickEstimate: (taskId: TaskId) => call('quickEstimate', { taskId }),

  quickEventFromLine: (line: string) => call('quickEventFromLine', { line }),
  /** Display only: the feed's own record is never rewritten. */
  quickEventTitle: (title: string) => call('quickEventTitle', { title }),

  quickEntryReadings: (entryId: EntryId) => call('quickEntryReadings', { entryId }),
  quickEntryTitle: (entryId: EntryId) => call('quickEntryTitle', { entryId }),
  quickEntryLabels: (entryId: EntryId) => call('quickEntryLabels', { entryId }),

  quickNoteTitle: (noteId: NoteId) => call('quickNoteTitle', { noteId }),
  quickNoteTasks: (noteId: NoteId) => call('quickNoteTasks', { noteId }),
  quickNoteLabels: (noteId: NoteId) => call('quickNoteLabels', { noteId }),

  quickReadingFromLine: (line: string) => call('quickReadingFromLine', { line }),
  quickTrackerDraft: (args: { name: string; line?: string }) => call('quickTrackerDraft', args),

  quickGoalWording: (args: { title: string; areaId: AreaId }) => call('quickGoalWording', args),
  quickGoalBackfill: (goalId: GoalId) => call('quickGoalBackfill', { goalId }),

  quickWeekNote: (args: { thisWeek: string; lastWeek?: string }) => call('quickWeekNote', args),

  quickFrontMatter: (args: { ours: string[]; theirs: string[] }) => call('quickFrontMatter', args),
}
