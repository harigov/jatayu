import { call } from './transport'
import type {
  Entry,
  EntryId,
  EntryPlanMark,
  EntryQuery,
  Journal,
  JournalId,
  SearchKind,
} from '../types'

export const journalApi = {
  journals: () => call('listJournals', {}),
  newJournal: (name: string) => call('newJournal', { name }),
  saveJournal: (journal: Journal) => call('saveJournal', { journal }),
  deleteJournal: (id: JournalId) => call('deleteJournal', { id }),

  entries: (query: EntryQuery) => call('listEntries', { query }),
  entry: (id: EntryId) => call('getEntry', { id }),
  newEntry: (journalId: JournalId) => call('newEntry', { journalId }),
  /**
   * Save an entry, refusing to overwrite a change made since it was loaded.
   *
   * `expect` is the `updatedAt` this window last read for the entry, or
   * `null` for one it has just created. A mismatch rejects with code
   * `conflict` and writes nothing.
   *
   * `requestId` identifies one logical write. Pass the *same* one when
   * retrying, so a save that landed and whose answer was lost is answered from
   * the record rather than refused as a conflict against itself. See
   * `newRequestId`.
   */
  saveEntry: (entry: Entry, expect: string | null, requestId?: string) =>
    call('saveEntry', { entry, expect }, requestId),

  /** Save regardless of what is stored. The "keep mine" on a conflict. */
  saveEntryForce: (entry: Entry) => call('saveEntryForce', { entry }),

  /** Say which period a page in Plans is for, or how far the plan has got. */
  markEntryPlan: (id: EntryId, mark: EntryPlanMark) => call('markEntryPlan', { id, mark }),
  deleteEntry: (id: EntryId) => call('deleteEntry', { id }),

  /**
   * Search entries and notes.
   *
   * `kind` narrows to one of them; naming a journal narrows to entries
   * whatever `kind` says, because a note is in no journal. Both absent means
   * both kinds, which is what the palette wants.
   */
  search: (
    query: string,
    journalId: JournalId | null,
    limit: number,
    kind: SearchKind | null = null,
  ) => call('search', { query, journalId, kind, limit }),
}
