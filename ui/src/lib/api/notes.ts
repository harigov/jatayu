import type {
  JournalId,
  Note,
  NoteId,
  NoteQuery,
  Template,
  TemplateId,
  TemplateUse,
} from '../types'
import { call } from './transport'

export const notesApi = {
  notes: (query: NoteQuery = {}) => call('listNotes', { query }),
  note: (id: NoteId) => call('getNote', { id }),
  /** A note to start: blank, or from a template filled in for today. */
  newNote: (templateId: TemplateId | null = null) => call('newNote', { templateId }),
  /**
   * Save a note, refusing to overwrite an edit made since `expect` was read.
   *
   * The same contract `saveEntry` has, for the same reason: a note is typed
   * into and autosaved, so two windows on one vault find each other -- and
   * `requestId` is the caller's for the same reason again. This minted its own
   * with `newRequestId()` here, which is the one thing that function's own
   * doc comment says not to do: a fresh id per attempt is an id the retry
   * cannot be recognised by.
   */
  saveNote: (note: Note, expect: string | null, requestId?: string) =>
    call('saveNote', { note, expect }, requestId),
  saveNoteForce: (note: Note) => call('saveNoteForce', { note }),
  deleteNote: (id: NoteId) => call('deleteNote', { id }),
  noteTags: () => call('noteTags', {}),

  // ── Templates ──
  //
  // One list for the journal, notes and meeting notes. Applying one is not
  // here: `newEntry` and `newNote` fill a template in themselves.

  templates: () => call('listTemplates', {}),
  /** A template with an id and starting text, not saved. */
  newTemplate: (uses: TemplateUse[] = []) => call('newTemplate', { uses }),
  saveTemplate: (template: Template) => call('saveTemplate', { template }),
  deleteTemplate: (id: TemplateId) => call('deleteTemplate', { id }),
  /** What is wrong with it, in words. Never a reason a save is refused. */
  lintTemplate: (template: Template) => call('lintTemplate', { template }),
  /** Filled in for `date` (today when null), as "Insert template" puts it. */
  renderTemplate: (
    template: Template,
    date: string | null = null,
    journalId: JournalId | null = null,
  ) => call('renderTemplate', { template, date, journalId }),

  /** All tags in use, most frequent first. */
  tags: () => call('listTags', {}),
}
