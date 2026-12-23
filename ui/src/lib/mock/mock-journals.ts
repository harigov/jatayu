// Journals, their entries and searching them. The records other parts of
// the mock read too are in `mock-db.ts`.

import type {
  Entry,
  EntryPlan,
  EntryPlanMark,
  EntryQuery,
  EntrySummary,
  Journal,
  SearchHit,
} from '../types'
import { VaultError } from '../types'
import { DEFAULT_COLORS } from '../colors'
import { periodStart, periodText } from '../goals/plans'
import { mockStartEntry } from './mock-templates'
import {
  str,
  day,
  iso,
  para,
  journals,
  entries,
  notes,
  plainText,
  noteTitle,
  takeId,
} from './mock-db'

// `?longjournal` (or `?longjournal=N`): sixty-four more entries -- N, if given --
// all older than the rest, so a list
// long enough to need scrolling for a good while can be measured -- the
// phone check's scroll timing (docs/mobile.md). Off by default, so nothing
// else in the demo vault, or any other screen's picture of it, changes.
const longJournal = new URLSearchParams(location.search).get('longjournal')
if (longJournal !== null) {
  const places = ['Lisbon', 'Porto', 'Sintra', 'Hackney', undefined, undefined]
  const tagSets = [['walking'], ['rest', 'family'], [], ['work'], ['books', 'rain', 'train'], []]
  const count = Number(longJournal) || 64
  for (let i = 0; i < count; i++) {
    const place = places[i % places.length]
    entries.push({
      id: `e-long-${i}`,
      journalId: 'j-daily',
      title:
        i % 5 === 4
          ? ''
          : `Day ${i + 1}: ${['the market', 'a long walk', 'rain', 'the ferry', 'bread'][i % 5]}`,
      body: {
        type: 'doc',
        content: [
          ...para(
            `Entry ${i + 1}. The morning was slow and the afternoon was not. I wrote some of it down at the kitchen table before the light went, and kept the rest for later.`,
          ),
          ...para('A second paragraph, so the excerpt has something to cut off at two lines.'),
        ],
      },
      localDate: day(30 + (i % 300) * 3 + Math.floor(i / 300)),
      tz: 'Europe/London',
      createdAt: iso(30 + i * 3),
      updatedAt: iso(30 + i * 3),
      tags: tagSets[i % tagSets.length]!,
      starred: i % 9 === 0,
      attachments: [],
      ...(place ? { location: { placeName: place, locality: place } } : {}),
    } as Entry)
  }
}

function summarize(e: Entry): EntrySummary {
  const text = plainText(e.body)
  return {
    id: e.id,
    journalId: e.journalId,
    title: e.title || text.slice(0, 60) || 'Untitled entry',
    excerpt: text.slice(0, 240),
    localDate: e.localDate,
    createdAt: e.createdAt,
    updatedAt: e.updatedAt,
    tags: e.tags,
    starred: e.starred,
    wordCount: text.split(/\s+/).filter(Boolean).length,
    attachmentCount: e.attachments.length,
    cover: e.attachments.find((a) => a.kind === 'image')?.blob,
    place: e.location?.placeName ?? e.location?.locality,
    plan: e.plan,
  }
}

/** A save never sets or clears a plan's marks: the stored ones stay, and go
 *  once the page leaves Plans. */
function keepingPlan(e: Entry, stored: Entry | undefined): Entry {
  const kept = structuredClone(e)
  const inPlans = journals.some((j) => j.plans && j.id === e.journalId)
  if (stored?.plan && inPlans) kept.plan = structuredClone(stored.plan)
  else delete kept.plan
  return kept
}

/** `mark_entry_plan`, with the vault's refusals. */
function markEntryPlan(id: string, mark: EntryPlanMark): Entry {
  const e = entries.find((x) => x.id === id)
  if (!e) throw new VaultError('not_found', 'entry not found')
  if (mark.is === 'for') {
    if (!journals.some((j) => j.plans && j.id === e.journalId)) {
      throw new VaultError(
        'invalid',
        'only a page in Plans can be the plan for a period: move it there first',
      )
    }
    const starts = periodStart(mark.period, mark.day)
    const same = (p?: EntryPlan) => p?.period === mark.period && p.starts === starts
    if (!same(e.plan)) {
      if (entries.some((x) => x.journalId === e.journalId && same(x.plan))) {
        throw new VaultError(
          'invalid',
          `there is already a plan for ${periodText({ period: mark.period, starts })}`,
        )
      }
      e.plan = { period: mark.period, starts }
      e.localDate = starts
    }
  } else if (mark.is === 'notAPlan') {
    delete e.plan
  } else {
    if (!e.plan) {
      throw new VaultError(
        'invalid',
        'that page is not the plan for any period: say which period it is for first',
      )
    }
    if (mark.is === 'agreed') e.plan.agreed = day(0)
    else {
      delete e.plan.agreed
      delete e.plan.reviewed
    }
  }
  e.updatedAt = new Date().toISOString()
  return structuredClone(e)
}

export const MOCK_JOURNAL_COMMANDS: ReadonlySet<string> = new Set([
  'list_journals',
  'new_journal',
  'save_journal',
  'delete_journal',
  'list_entries',
  'get_entry',
  'new_entry',
  'save_entry',
  'save_entry_force',
  'mark_entry_plan',
  'delete_entry',
  'search',
  'list_tags',
])

/** Answers the commands above, as the service would. */
export function mockJournals(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'list_journals':
      return [...journals].sort((a, b) => a.sortOrder - b.sortOrder)

    case 'new_journal': {
      const now = new Date().toISOString()
      return {
        id: `j-${takeId()}`,
        name: args.name as string,
        color: DEFAULT_COLORS[journals.length % DEFAULT_COLORS.length]!,
        icon: '\u{1f4d3}',
        description: '',
        sortOrder: journals.length,
        trackers: [],
        createdAt: now,
        updatedAt: now,
      }
    }

    case 'save_journal': {
      const j = args.journal as Journal
      const i = journals.findIndex((x) => x.id === j.id)
      // Whose journal it is is the backend's to say: a save keeps it.
      const stored = journals[i]
      if (stored?.plans && j.name !== stored.name) {
        throw new VaultError(
          'invalid',
          `${stored.name} keeps its name: it is where your plans are kept`,
        )
      }
      const kept = { ...j, assistant: stored?.assistant ?? false, plans: stored?.plans }
      if (i >= 0) journals[i] = kept
      else journals.push(kept)
      return undefined
    }

    case 'delete_journal': {
      const id = args.id as string
      if (journals.some((j) => j.id === id && j.plans)) {
        throw new VaultError(
          'invalid',
          'Plans cannot be deleted: it is where your plans are kept. Delete the plans you no ' +
            'longer want instead',
        )
      }
      journals.splice(
        journals.findIndex((j) => j.id === id),
        1,
      )
      for (let i = entries.length - 1; i >= 0; i--) {
        if (entries[i]!.journalId === id) entries.splice(i, 1)
      }
      return undefined
    }

    case 'list_entries': {
      const q = (args.query ?? {}) as EntryQuery
      let rows = entries.map(summarize)
      if (q.journalId) rows = rows.filter((r) => r.journalId === q.journalId)
      if (q.notJournals?.length) {
        rows = rows.filter((r) => !q.notJournals!.includes(r.journalId))
      }
      if (q.starred) rows = rows.filter((r) => r.starred)
      // Both bounds are inclusive, as the core's `EntryQuery` documents.
      // Dates are `YYYY-MM-DD`, so a string comparison is a date comparison.
      if (q.from) rows = rows.filter((r) => r.localDate >= q.from!)
      if (q.to) rows = rows.filter((r) => r.localDate <= q.to!)
      if (q.tags?.length) {
        rows = rows.filter((r) =>
          q.tags!.every((t) => r.tags.some((x) => x.toLowerCase() === t.toLowerCase())),
        )
      }
      rows.sort((a, b) => {
        if (q.sort === 'dateAsc') return a.localDate.localeCompare(b.localDate)
        if (q.sort === 'titleAsc') return a.title.localeCompare(b.title)
        if (q.sort === 'updatedDesc') return b.updatedAt.localeCompare(a.updatedAt)
        return b.localDate.localeCompare(a.localDate)
      })
      return rows.slice(q.offset ?? 0, q.limit ? (q.offset ?? 0) + q.limit : undefined)
    }

    case 'get_entry': {
      const e = entries.find((x) => x.id === args.id)
      if (!e) throw new VaultError('not_found', 'entry not found')
      return structuredClone(e)
    }

    case 'new_entry': {
      const now = new Date()
      const blank = {
        id: `e-${takeId()}`,
        journalId: args.journalId as string,
        title: '',
        body: { type: 'doc', content: [{ type: 'paragraph' }] },
        localDate: day(0),
        tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
        createdAt: now.toISOString(),
        updatedAt: now.toISOString(),
        tags: [],
        starred: false,
        attachments: [],
      } satisfies Entry
      // Started from the journal's template for the day, as the real
      // `new_entry` does.
      return mockStartEntry(
        blank,
        journals.find((j) => j.id === blank.journalId),
      )
    }

    case 'save_entry': {
      const e = args.entry as Entry
      const expect = args.expect as string | null
      const stored = entries.find((x) => x.id === e.id)
      // The same version check the real backend makes, so the mock can drive
      // the conflict banner without a Rust build behind it.
      if (stored ? stored.updatedAt !== expect : expect !== null) {
        throw new VaultError('conflict', 'entry was changed elsewhere since you loaded it')
      }
      const i = entries.findIndex((x) => x.id === e.id)
      if (i >= 0) entries[i] = keepingPlan(e, stored)
      else entries.unshift(keepingPlan(e, stored))
      return undefined
    }

    case 'save_entry_force': {
      const e = args.entry as Entry
      const i = entries.findIndex((x) => x.id === e.id)
      if (i >= 0) entries[i] = keepingPlan(e, entries[i])
      else entries.unshift(keepingPlan(e, undefined))
      return undefined
    }

    case 'mark_entry_plan':
      return markEntryPlan(args.id as string, args.mark as EntryPlanMark)

    case 'delete_entry': {
      entries.splice(
        entries.findIndex((e) => e.id === args.id),
        1,
      )
      return undefined
    }

    case 'search': {
      const q = str(args.query).trim().toLowerCase()
      if (!q) return []
      const hits: SearchHit[] = []
      /** The window of text around a match, and where in it the match is. */
      const around = (text: string) => {
        const at = text.toLowerCase().indexOf(q)
        if (at < 0) return null
        const start = Math.max(0, at - 60)
        const snippet = (start > 0 ? '…' : '') + text.slice(start, at + 140)
        // In UTF-8 bytes, the way the vault's search counts (see `pieces`).
        const bytes = (s: string) => new TextEncoder().encode(s).length
        const rel = bytes(snippet.slice(0, at - start + (start > 0 ? 1 : 0)))
        const end = rel + bytes(text.slice(at, at + q.length))
        return { snippet, highlights: [[rel, end]] as [number, number][] }
      }
      // Naming a journal narrows to entries as well, because a note is in no
      // journal. Same rule as the real one.
      const wantEntries = args.kind !== 'note'
      const wantNotes = args.kind !== 'entry' && !args.journalId
      if (wantEntries) {
        for (const e of entries) {
          if (args.journalId && e.journalId !== args.journalId) continue
          const hit = around(`${e.title}\n${plainText(e.body)}\n${e.tags.join(' ')}`)
          if (!hit) continue
          hits.push({
            type: 'entry',
            id: e.id,
            journalId: e.journalId,
            title: e.title,
            localDate: e.localDate,
            score: 1,
            ...hit,
          })
        }
      }
      if (wantNotes) {
        for (const n of notes) {
          const hit = around(`${n.title}\n${plainText(n.body)}\n${n.tags.join(' ')}`)
          if (!hit) continue
          hits.push({ type: 'note', id: n.id, title: noteTitle(n), score: 1, ...hit })
        }
      }
      return hits.slice(0, Number(args.limit ?? 10))
    }

    case 'list_tags':
      return [...new Set(entries.flatMap((e) => e.tags))].sort()
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}
