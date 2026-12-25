// Keeping in touch, in words.
//
// The arithmetic is the backend's (`jatayu_core::keepintouch`): who is due,
// how late, and in what order. This is only how the interface says it. See
// docs/plans/keep-in-touch.md.

import type {
  CatchUpVia,
  Circle,
  Item,
  KindInfo,
  LogSource,
  PersonDue,
  ProposedLog,
} from '../types'

/** The slug of the shelf of people. */
export const CONTACT_SLUG = 'contact'

export function isContactShelf(kind: KindInfo | null | undefined): boolean {
  return kind?.slug === CONTACT_SLUG
}

/** What a log row's means is called in a menu. */
export const VIA_LABELS: Record<CatchUpVia, string> = {
  call: 'Call',
  video: 'Video call',
  message: 'Message',
  email: 'Email',
  inPerson: 'In person',
  other: 'Other',
}

/** The same, mid-sentence: "last caught up 3 Oct by phone". */
const VIA_PHRASES: Record<CatchUpVia, string> = {
  call: 'by phone',
  video: 'on video',
  message: 'by message',
  email: 'by email',
  inPerson: 'in person',
  other: '',
}

/** "1 day", "2 weeks", "3 months": the coarsest unit that is still honest. */
export function span(days: number): string {
  const n = Math.abs(Math.round(days))
  const unit = (count: number, word: string) => `${count} ${word}${count === 1 ? '' : 's'}`
  if (n < 14) return unit(n, 'day')
  if (n < 60) return unit(Math.floor(n / 7), 'week')
  return unit(Math.floor(n / 30), 'month')
}

/** Where somebody stands: "Due today", "2 weeks late", "Due in 4 days". */
export function lateness(p: Pick<PersonDue, 'daysOver'>): string {
  if (p.daysOver === 0) return 'Due today'
  if (p.daysOver > 0) return `${span(p.daysOver)} late`
  return `Due in ${span(-p.daysOver)}`
}

/** "Every 2 weeks", "Every 30 days", from a frequency in days. */
export function every(days: number): string {
  if (days % 7 === 0 && days < 60) return days === 7 ? 'Every week' : `Every ${days / 7} weeks`
  return days === 1 ? 'Every day' : `Every ${days} days`
}

/** "Last caught up 3 Oct by phone", or "No catch-up yet". */
export function lastLine(
  p: Pick<PersonDue, 'lastContact' | 'lastVia'>,
  friendly: (iso: string) => string,
): string {
  if (!p.lastContact) return 'Not caught up yet'
  const how = p.lastVia ? VIA_PHRASES[p.lastVia] : ''
  return `Last caught up ${friendly(p.lastContact)}${how ? ` ${how}` : ''}`
}

/** Where an automatic row came from, for the line under it. */
export function catchUpSource(source: LogSource | null | undefined): string {
  switch (source?.type) {
    case 'entry':
      return 'From your journal'
    case 'thread':
      return 'From mail you sent'
    case 'event':
      return 'From your calendar'
    case 'task':
      return 'From a task you checked off'
    default:
      return ''
  }
}

/**
 * A "which Rafa?" proposal answered with one of them: the record to accept,
 * naming the person chosen. `null` for somebody who is not one of the choices.
 */
export function choose(proposed: ProposedLog, itemId: string): ProposedLog | null {
  if (!proposed.candidates?.some((c) => c.itemId === itemId)) return null
  return { ...proposed, log: { ...proposed.log, itemId } }
}

// ── Choosing who matters ─────────────────────────────────────────────────

/** The circles offered before the settings have been read. */
const CIRCLE_NAMES = ['Inner circle', 'Close', 'Occasional']

/** Everybody nobody has placed yet: no circle and no number of days, by name.
 *  Somebody given up on is left alone. */
export function unchosen(items: readonly Item[]): Item[] {
  return items
    .filter(
      (i) =>
        i.status !== 'abandoned' &&
        !(i.facts.circle ?? '').trim() &&
        !(i.facts.every_days ?? '').trim(),
    )
    .sort((a, b) => a.title.localeCompare(b.title))
}

/** What tells two people of one name apart: where they work, else an email,
 *  else a telephone. */
export function personLine(item: Pick<Item, 'facts'>): string {
  const { company, email, phone } = item.facts
  const first = (list: string | undefined) => (list ?? '').split(/[,;\n]/)[0]?.trim() ?? ''
  return (company ?? '').trim() || first(email) || first(phone)
}

/** Whether `item` answers a search for `query`, by anything its row shows or
 *  could have shown. */
export function personMatches(item: Pick<Item, 'title' | 'facts'>, query: string): boolean {
  const needle = query.trim().toLowerCase()
  if (!needle) return true
  const { aliases, company, email, phone } = item.facts
  return [item.title, aliases, company, email, phone].some((v) =>
    (v ?? '').toLowerCase().includes(needle),
  )
}

/** The circles as a menu offers them, each with how often it means. */
export function circleOptions(circles: readonly Circle[]): { value: string; label: string }[] {
  if (circles.length === 0) return CIRCLE_NAMES.map((name) => ({ value: name, label: name }))
  return circles.map((c) => ({
    value: c.name,
    label: `${c.name} (${every(c.everyDays).toLowerCase()})`,
  }))
}
