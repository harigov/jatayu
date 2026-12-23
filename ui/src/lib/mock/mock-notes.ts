// Notes. The records other parts of the mock read too are in `mock-db.ts`.

import type { Note, NoteQuery, NoteSummary } from '../types'
import { VaultError } from '../types'
import { noteOrigin } from '../notes/note-list'
import { mockRenderTemplate, mockTemplate } from './mock-templates'
import { day, notes, plainText, noteTitle, takeId } from './mock-db'

function summarizeNote(n: Note): NoteSummary {
  const text = plainText(n.body)
  return {
    id: n.id,
    title: noteTitle(n),
    excerpt: text.slice(0, 240),
    tags: n.tags,
    pinned: n.pinned,
    purpose: n.purpose,
    wordCount: text.split(/\s+/).filter(Boolean).length,
    attachmentCount: n.attachments.length,
    cover: n.attachments.find((a) => a.kind === 'image')?.blob,
    // Read from the tags for a note older than the field, as the vault
    // reads every list row.
    origin: noteOrigin(n),
    createdAt: n.createdAt,
    updatedAt: n.updatedAt,
  }
}

export const MOCK_NOTE_COMMANDS: ReadonlySet<string> = new Set([
  'list_notes',
  'get_note',
  'new_note',
  'save_note',
  'save_note_force',
  'delete_note',
  'note_tags',
])

/** Answers the commands above, as the service would. */
export function mockNotes(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'list_notes': {
      const q = (args.query ?? {}) as NoteQuery
      let rows = notes.map(summarizeNote)
      if (q.pinned != null) rows = rows.filter((r) => r.pinned === q.pinned)
      for (const want of q.tags ?? []) {
        rows = rows.filter((r) => r.tags.some((t) => t.toLowerCase() === want.toLowerCase()))
      }
      rows.sort((a, b) => {
        if (a.pinned !== b.pinned) return a.pinned ? -1 : 1
        if (q.sort === 'titleAsc') return a.title.localeCompare(b.title)
        if (q.sort === 'createdDesc') return b.createdAt.localeCompare(a.createdAt)
        return b.updatedAt.localeCompare(a.updatedAt)
      })
      return rows.slice(0, q.limit ?? rows.length)
    }

    case 'get_note': {
      const found = notes.find((n) => n.id === args.id)
      if (!found) throw new VaultError('not_found', 'no such note')
      return found
    }

    case 'new_note': {
      const blank = {
        id: `n-${takeId()}`,
        title: '',
        body: { type: 'doc', content: [{ type: 'paragraph' }] },
        tags: [],
        pinned: false,
        attachments: [],
        origin: 'own',
        createdAt: new Date().toISOString(),
        updatedAt: new Date().toISOString(),
      } satisfies Note
      const templateId = args.templateId as string | null | undefined
      if (!templateId) return blank
      const template = mockTemplate(templateId)
      if (!template) throw new VaultError('notFound', 'template not found')
      const filled = mockRenderTemplate(template, day(0), null)
      return { ...blank, title: filled.title, body: filled.body, tags: filled.tags }
    }

    case 'save_note':
    case 'save_note_force': {
      const next = args.note as Note
      const at = notes.findIndex((n) => n.id === next.id)
      if (at < 0) notes.unshift(next)
      else notes[at] = next
      return undefined
    }

    case 'delete_note': {
      const at = notes.findIndex((n) => n.id === args.id)
      if (at >= 0) notes.splice(at, 1)
      return undefined
    }

    case 'note_tags': {
      // Counted and ordered the way `note_tags` answers: most used first,
      // ties alphabetical.
      const counts = new Map<string, number>()
      for (const tag of notes.flatMap((n) => n.tags)) counts.set(tag, (counts.get(tag) ?? 0) + 1)
      return [...counts]
        .map(([tag, count]) => ({ tag, count }))
        .sort((a, b) => b.count - a.count || a.tag.localeCompare(b.tag))
    }
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}
