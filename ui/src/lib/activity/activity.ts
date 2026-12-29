// The rules of the Activity page: what a link into it names, how rows are
// grouped, folded and said, and how a stretch of use reads minute by minute.
// Pure, with every clock passed in -- see `scripts/activity.test.mjs`. What
// holds the rows is `activity.svelte.ts`; the design is
// `docs/plans/activity.md`.

import { formatMinutes, friendlyDate, plural, timeOfDay } from '../format'
import { isoDate } from '../time'
import type {
  ActivityRow,
  ActivityCursor,
  ActivityKind,
  ActivityPage,
  ActivityPart,
  ActivityRecord,
  Job,
} from '../types'

export type ActivityViewId = 'recent' | 'notifications' | 'changes' | 'work' | 'security'

/** The views that are lists of the record's own rows. */
export type ListView = 'recent' | 'notifications' | 'security'

export const VIEWS: readonly { id: ActivityViewId; label: string }[] = [
  { id: 'recent', label: 'Recent' },
  { id: 'notifications', label: 'Notifications' },
  { id: 'changes', label: 'Changes' },
  { id: 'work', label: 'Background work' },
  { id: 'security', label: 'Security' },
]

export const KINDS: Record<ListView, ActivityKind[]> = {
  recent: ['notice', 'work', 'chat', 'tool', 'mailRule', 'other'],
  notifications: ['notice'],
  security: ['use', 'security'],
}

export function isListView(view: ActivityViewId): view is ListView {
  return view === 'recent' || view === 'notifications' || view === 'security'
}

/** Names the tabs had when this was a page of Settings. */
const OLD_PARTS: Record<string, ActivityViewId> = {
  needs: 'recent',
  did: 'work',
  mail: 'changes',
}

/** Where a link's part leads: a view, and perhaps a row or a notice to open. */
export interface Place {
  view: ActivityViewId
  row?: string
  notice?: string
}

export function placeOfPart(part: string | null | undefined): Place | null {
  if (!part) return null
  if (part.startsWith('notice:')) {
    const id = part.slice('notice:'.length)
    return id ? { view: 'notifications', notice: id } : null
  }
  if (part.startsWith('row:')) {
    const id = part.slice('row:'.length)
    return id ? { view: 'recent', row: id } : null
  }
  if (Object.hasOwn(OLD_PARTS, part)) return { view: OLD_PARTS[part]! }
  const view = VIEWS.find((v) => v.id === part)
  return view ? { view: view.id } : null
}

// ── Days and folding ─────────────────────────────────────────────────────

export interface Day {
  key: string
  label: string
  rows: ActivityRow[]
}

/** The days present, in the order the rows came, each with its rows. The day
 *  here, not the day in UTC. */
export function byDay(rows: readonly ActivityRow[], now = new Date()): Day[] {
  const days: Day[] = []
  for (const row of rows) {
    const key = isoDate(new Date(row.at))
    let day = days.at(-1)
    if (day?.key !== key) {
      day = { key, label: friendlyDate(key, now), rows: [] }
      days.push(day)
    }
    day.rows.push(row)
  }
  return days
}

/** One line of the list: a row, or neighbours drawn as one. */
export type Entry =
  { fold: false; id: string; row: ActivityRow } | { fold: true; id: string; rows: ActivityRow[] }

/** How many neighbours make one line. */
export const FOLD_FROM = 3

/** What neighbours have in common, or null for a row that is never folded:
 *  work, what failed or asks, and what sends, deletes or is urgent. */
export function foldKey(row: ActivityRow): string | null {
  if (row.kind === 'work' || row.kind === 'use' || row.kind === 'security') return null
  if (row.outcome === 'failed' || row.asks || row.weighty) return null
  const from =
    row.kind === 'tool' ? row.by : row.conversation ? `chat ${row.conversation}` : row.source
  return from ? `${row.kind}|${from}` : null
}

/** One day's rows with runs of `FOLD_FROM` or more alike made one. Drawing
 *  only: the record is as it was. */
export function fold(rows: readonly ActivityRow[]): Entry[] {
  const out: Entry[] = []
  let at = 0
  while (at < rows.length) {
    const key = foldKey(rows[at]!)
    let end = at + 1
    if (key) while (end < rows.length && foldKey(rows[end]!) === key) end++
    const run = rows.slice(at, end)
    // By its oldest, which stays put as newer ones join at the top.
    if (run.length >= FOLD_FROM) {
      out.push({ fold: true, id: `fold-${run.at(-1)!.id}`, rows: run })
    } else for (const row of run) out.push({ fold: false, id: row.id, row })
    at = end
  }
  return out
}

/** "Dr. Rao, Ana Costa and 10 more". */
export function foldTitle(rows: readonly ActivityRow[]): string {
  const said = [...new Set(rows.map((r) => r.text))]
  if (said.length === 1) return said[0]!
  const rest = rows.length - 2
  return rest > 0 ? `${said[0]}, ${said[1]} and ${rest} more` : `${said[0]} and ${said[1]}`
}

/** "12 notifications from Mail". `source` is the source's name. */
export function foldDetail(rows: readonly ActivityRow[], source: string): string {
  const first = rows[0]!
  const n = rows.length
  switch (first.kind) {
    case 'notice':
      return `${plural(n, 'notification')} from ${source}`
    case 'tool':
      return `${plural(n, 'thing')} done by ${first.by || 'another AI tool'}`
    case 'chat':
      return `${plural(n, 'thing')} done in a chat`
    case 'mailRule':
      return `${plural(n, 'batch', 'batches')} of mail moved by rules`
    default:
      return plural(n, 'thing')
  }
}

// ── What a row says ──────────────────────────────────────────────────────

/** Who did it, or where it came from. `source` is a notice's source by name. */
export function who(row: ActivityRow, source: string): string {
  switch (row.kind) {
    case 'notice':
      return source
    case 'tool':
      return row.by || 'Another AI tool'
    case 'chat':
      return 'In a chat'
    case 'mailRule':
      return 'A mail rule'
    case 'security':
      return row.device ?? ''
    default:
      return ''
  }
}

/** The quiet line under a row's sentence. */
export function under(row: ActivityRow, source: string): string {
  if (row.outcome === 'failed') return ['Failed', row.detail].filter(Boolean).join(' · ')
  if (row.kind === 'notice') return row.detail || source
  const parts = row.kind === 'use' ? [] : (row.parts ?? []).filter((p) => p.text)
  const first = parts[0]?.text
  const rest = parts.length - 1 + (row.more ?? 0)
  const did = first && first !== row.text ? (rest > 0 ? `${first}, and ${rest} more` : first) : ''
  const said = did || row.why || row.detail || ''
  return [who(row, source), row.outcome === 'stopped' ? 'Stopped' : '', said]
    .filter(Boolean)
    .join(' · ')
}

/** The time at the end of a row, under a heading that has said the day. A
 *  stretch of use says both ends. */
export function rowTime(row: ActivityRow): string {
  const at = timeOfDay(new Date(row.at))
  if (row.kind !== 'use' || !row.until) return at
  const until = timeOfDay(new Date(row.until))
  return until === at ? at : `${at} – ${until}`
}

/** A part's words: what was done, or the app that was on screen. `apps` are
 *  the apps' names by section. */
export function partName(part: ActivityPart, apps: Readonly<Record<string, string>>): string {
  if (part.text) return part.text
  return (part.app && apps[part.app]) || 'Jatayu'
}

// ── A stretch of use, minute by minute ───────────────────────────────────

/** A quiet this long is drawn: somebody else may have sat down. */
export const QUIET_MS = 2 * 60_000

export type TimelineItem =
  | { type: 'screens'; id: string; spans: ActivityPart[] }
  | { type: 'done'; id: string; part: ActivityPart }
  | { type: 'quiet'; id: string; minutes: number }

/** Apps on screen (a part with `app` and `until` and no words) as lines, what
 *  was done under the line it happened during, and the quiet between. */
export function timeline(parts: readonly ActivityPart[]): TimelineItem[] {
  const sorted = [...parts].sort((a, b) => Date.parse(a.at) - Date.parse(b.at))
  const out: TimelineItem[] = []
  let spans: ActivityPart[] = []
  let done: ActivityPart[] = []
  let end: number | null = null
  const close = () => {
    if (spans.length > 0) out.push({ type: 'screens', id: `screens-${out.length}`, spans })
    for (const part of done) out.push({ type: 'done', id: `done-${out.length}`, part })
    spans = []
    done = []
  }
  for (const part of sorted) {
    const at = Date.parse(part.at)
    if (end !== null && at - end >= QUIET_MS) {
      close()
      out.push({
        type: 'quiet',
        id: `quiet-${out.length}`,
        minutes: Math.floor((at - end) / 60_000),
      })
    }
    if (part.text) done.push(part)
    else spans.push(part)
    // The same thing edited again is one line until its last edit, which says
    // nothing of the time between.
    const till = part.until && !part.text ? Date.parse(part.until) : at
    end = end === null ? till : Math.max(end, till)
  }
  close()
  return out
}

export function quietText(minutes: number): string {
  return `Quiet for ${minutes < 60 ? plural(minutes, 'minute') : formatMinutes(minutes)}`
}

// ── Opening and undoing ──────────────────────────────────────────────────

/** Where a part's record is opened, as `openRecord` names it; null for a kind
 *  with no page of its own. */
export function recordPlace(record: ActivityRecord | undefined): {
  section: 'todo' | 'calendar' | 'notes' | 'journal' | 'mail' | 'practice'
  item: string
} | null {
  if (!record?.id) return null
  const { kind, id } = record
  switch (kind) {
    case 'task':
      return { section: 'todo', item: id }
    case 'event':
    case 'block':
      return { section: 'calendar', item: `${kind}:${id}` }
    case 'note':
      return { section: 'notes', item: `note:${id}` }
    case 'entry':
      return { section: 'journal', item: `entry:${id}` }
    case 'thread':
    case 'message':
    case 'draft':
      return { section: 'mail', item: `${kind}:${id}` }
    case 'practiceItem':
      return { section: 'practice', item: id }
    default:
      return null
  }
}

/** How long a change is kept, and so can be undone. */
export const UNDO_DAYS = 30

export type UndoState = 'undo' | 'undone' | 'gone' | null

/** Whether the change a part was can still be undone. `changes` are the ones
 *  still kept. */
export function undoState(
  part: ActivityPart,
  changes: readonly { id: string; undoneAt?: string | null }[],
  now = new Date(),
): UndoState {
  if (!part.change) return null
  const change = changes.find((c) => c.id === part.change)
  if (change) return change.undoneAt ? 'undone' : 'undo'
  return now.getTime() - Date.parse(part.at) > UNDO_DAYS * 86_400_000 ? 'gone' : null
}

// ── Pages ────────────────────────────────────────────────────────────────

/** Whether `a` is further down the list than `b`. */
function olderThan(a: ActivityCursor, b: ActivityCursor): boolean {
  const gap = Date.parse(a.at) - Date.parse(b.at)
  return gap < 0 || (gap === 0 && a.id < b.id)
}

/** The list after its first page is read again: the new page, then whatever
 *  had been read beyond it, so that a refresh takes nothing off the screen and
 *  a search goes on from where it had got to. `size` is how many rows a page
 *  holds: a full one that stops short of the old rows leaves some unread
 *  between, and the list begins again from it. */
export function mergeFirst(
  old: readonly ActivityRow[],
  oldNext: ActivityCursor | null,
  page: ActivityPage,
  size: number,
): { rows: ActivityRow[]; next: ActivityCursor | null } {
  const next = page.next ?? null
  if (!next) return { rows: page.rows, next }
  const meets = page.rows.length < size || old.some((r) => !olderThan(r, next))
  if (!meets) return { rows: page.rows, next }
  return {
    rows: [...page.rows, ...old.filter((r) => olderThan(r, next))],
    next: oldNext && olderThan(next, oldNext) ? next : oldNext,
  }
}

/** "Searched back to September 14". */
export function searchedBack(at: string, now = new Date()): string {
  const day = friendlyDate(isoDate(new Date(at)), now)
  const said = day === 'Today' || day === 'Yesterday' ? day.toLowerCase() : day
  return `Searched back to ${said}`
}

// ── Working now ──────────────────────────────────────────────────────────

/** One line for background work under way: "Research: heat pumps · reading
 *  energy.gov". */
export function workingLine(job: Pick<Job, 'kind' | 'progress'>): string {
  const kind = job.kind
  const what =
    kind.type === 'research'
      ? `Research: ${kind.question}`
      : kind.type === 'task'
        ? kind.title
        : kind.type === 'watch'
          ? `Watching: ${kind.what}`
          : kind.type === 'project'
            ? kind.goal
            : `Following ${kind.connection}`
  return [what, job.progress.trim()].filter(Boolean).join(' · ')
}
