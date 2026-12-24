// Senders as lists of them show and act on them: Quick cleanup's rows and the
// panel's noisy senders. Which to narrow to, in what order, what to say of
// each, and the one menu of what can be done with them. Pure, so
// `scripts/senders.test.mjs` can check it; the lists do the doing.

import { plural } from '../format'
import { SEP, tidyMenu, type MenuItem } from '../ui/menu'
import type { InboxSender } from '../types'

// ── Narrowing ───────────────────────────────────────────────────────────

export type SenderFilter =
  | 'likelySpam'
  | 'neverRead'
  | 'neverAnswered'
  | 'unusualDomain'
  | 'ignoredUnsubscribe'
  | 'wroteOnce'
  | 'mailingList'
  | 'goneQuiet'

interface FilterRule {
  id: SenderFilter
  label: string
  /** For a tooltip: what it lets through, where the label is not enough. */
  title?: string
  /** Asks about every email they ever sent, so it waits for the count. */
  history?: boolean
  test: (sender: InboxSender, now: number) => boolean
}

/** How long without a word counts as gone quiet. */
const QUIET_MS = 90 * 86_400_000

export const SENDER_FILTERS: readonly FilterRule[] = [
  {
    id: 'likelySpam',
    label: 'Likely spam',
    title: 'Several signs of spam at once, from nobody you have written to',
    history: true,
    test: (s) => s.likelySpam && !s.blocked,
  },
  {
    id: 'neverRead',
    label: 'Never read',
    title: 'You have not opened one email of theirs, in any folder',
    history: true,
    test: (s) => s.history?.read === 0,
  },
  {
    id: 'neverAnswered',
    label: 'Never answered',
    title: 'You have never written to them',
    history: true,
    test: (s) => !!s.history && !s.answered,
  },
  {
    id: 'unusualDomain',
    label: 'Unusual domain',
    title: 'Not .com, .org, .ai or another ending mail usually comes from',
    test: (s) => s.unusualDomain,
  },
  {
    id: 'ignoredUnsubscribe',
    label: 'Ignored unsubscribe',
    title: 'Still writing days after you asked them to stop',
    test: (s) => s.ignoredUnsubscribe,
  },
  {
    id: 'mailingList',
    label: 'Mailing lists',
    title: 'Their mail offers a way to unsubscribe',
    test: (s) => !!s.unsubscribe || !!s.unsubscribedAt,
  },
  {
    id: 'wroteOnce',
    label: 'Wrote once',
    title: 'One email, and nothing before or since',
    history: true,
    test: (s) => s.history?.received === 1,
  },
  {
    id: 'goneQuiet',
    label: 'Gone quiet',
    title: 'Nothing new from them in three months',
    test: (s, now) => now - Date.parse(s.latest) > QUIET_MS,
  },
]

/** Does `sender` pass every one of `on`? */
export function passes(
  sender: InboxSender,
  on: ReadonlySet<SenderFilter>,
  now = Date.now(),
): boolean {
  return SENDER_FILTERS.every((rule) => !on.has(rule.id) || rule.test(sender, now))
}

/** How many of `senders` each filter would leave with the ones already on:
 *  for one that is on, how many there are now. */
export function filterCounts(
  senders: readonly InboxSender[],
  on: ReadonlySet<SenderFilter>,
  now = Date.now(),
): Record<SenderFilter, number> {
  const left = senders.filter((s) => passes(s, on, now))
  return Object.fromEntries(
    SENDER_FILTERS.map((rule) => [rule.id, left.filter((s) => rule.test(s, now)).length]),
  ) as Record<SenderFilter, number>
}

// ── Order ───────────────────────────────────────────────────────────────

export type SenderSort = 'emails' | 'unread' | 'quiet' | 'space'

export const SENDER_SORTS: readonly { id: SenderSort; label: string }[] = [
  { id: 'emails', label: 'Most emails' },
  { id: 'unread', label: 'Most unread' },
  { id: 'quiet', label: 'Quiet longest' },
  { id: 'space', label: 'Most space' },
]

/** `senders` in order. They arrive with the most emails first, which is what
 *  ties keep. */
export function sortSenders(senders: readonly InboxSender[], by: SenderSort): InboxSender[] {
  if (by === 'emails') return [...senders]
  const rank: Record<Exclude<SenderSort, 'emails'>, (a: InboxSender, b: InboxSender) => number> = {
    unread: (a, b) => b.unread - a.unread,
    quiet: (a, b) => Date.parse(a.latest) - Date.parse(b.latest),
    space: (a, b) => b.bytes - a.bytes,
  }
  return [...senders].sort(rank[by])
}

// ── What a row says ─────────────────────────────────────────────────────

/** What is worth knowing about a sender before acting on them, the most
 *  telling first. */
export function senderFacts(sender: InboxSender): string[] {
  const signs = new Set(sender.spamSigns ?? [])
  const { history } = sender
  const ending = sender.email.split('.').at(-1)
  return [
    sender.blocked && 'Blocked',
    sender.ignoredUnsubscribe && 'Still writing after you unsubscribed',
    signs.has('borrowedName') && 'Named after another address',
    signs.has('notVerified') && 'Sender not verified',
    signs.has('inSpam') && 'Some already in Spam',
    sender.unusualDomain && `.${ending} address`,
    signs.has('generatedAddress') && 'Address made by a machine',
    history &&
      (history.read === 0
        ? 'Never read'
        : `Read ${history.read.toLocaleString()} of ${history.received.toLocaleString()}`),
    history && (sender.answered ? 'You have written to them' : 'Never answered'),
  ].filter((fact): fact is string => !!fact)
}

/** Several senders' names in a line: "Petra Raman, The Economist and 3
 *  others". */
export function nameSenders(names: readonly string[]): string {
  if (names.length <= 1) return names[0] ?? ''
  if (names.length <= 3) return `${names.slice(0, -1).join(', ')} and ${names.at(-1)}`
  return `${names.slice(0, 2).join(', ')} and ${names.length - 2} others`
}

// ── What can be done with one, or several ───────────────────────────────

/** What a list can do with the senders a menu is raised on. Whatever it
 *  leaves out is not offered. */
export interface SenderDeeds {
  /** One sender's name; for several, how many. */
  who: string | number
  show?: () => unknown
  markRead?: () => unknown
  /** The categories to file their mail under. */
  categories?: MenuItem[]
  unsubscribe?: (() => unknown) | null
  archive?: () => unknown
  spam?: () => unknown
  block?: () => unknown
  /** Everybody at their domain. */
  blockDomain?: { domain: string; run: () => unknown } | null
  /** Off this list until they write again. */
  putAway?: () => unknown
  removeAll?: () => unknown
  trash?: () => unknown
}

/**
 * The menu on a sender, the same wherever one is listed: a right click, a
 * long press, or its ⋯. What moves their mail out of the Inbox is together at
 * the end, what deletes last.
 */
export function senderMenu(deeds: SenderDeeds): MenuItem[] {
  const { who, categories, blockDomain } = deeds
  const them = typeof who === 'string' ? who : plural(who, 'sender')
  const run = (label: string, icon: string, act: unknown, extra = {}) =>
    act ? ({ label, icon, run: act, ...extra } as MenuItem) : null
  return tidyMenu([
    run('Show their mail', 'search', deeds.show),
    run('Mark read', 'check', deeds.markRead),
    categories && categories.length > 0
      ? { label: 'Move to category', icon: 'inbox', items: categories }
      : null,
    run('Leave off this list', 'close', deeds.putAway),
    SEP,
    run('Unsubscribe…', 'mail-x', deeds.unsubscribe),
    run('Archive', 'archive', deeds.archive),
    SEP,
    run('Mark as spam', 'alert', deeds.spam),
    run(`Block ${them}`, 'ban', deeds.block),
    run(`Block everyone at ${blockDomain?.domain}`, 'ban', blockDomain?.run),
    SEP,
    run(`Remove all from ${them}…`, 'trash', deeds.removeAll, { danger: true }),
    run('Trash', 'trash', deeds.trash, { danger: true }),
  ])
}
