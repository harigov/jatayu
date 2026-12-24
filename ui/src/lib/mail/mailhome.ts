// Pure wording for the mail home: the one sentence under the arrival chart,
// each suggestion in the person's own words, and the row a noisy sender
// carries. Nothing here touches the network, the vault or a component --
// tested from `scripts/mailhome.test.mjs`.

import { plural } from '../format'
import type { HomeDay, MailHome, MailRecommendationKind, NoisySender, TidySummary } from '../types'

/** How much of the last week's mail was bulk, in one sentence. Empty when
 *  nothing arrived in the last seven days. */
export function bulkSentence(days: readonly HomeDay[]): string {
  const week = days.slice(-7)
  let personal = 0
  let bulk = 0
  for (const day of week) {
    personal += day.personal
    bulk += day.bulk
  }
  const total = personal + bulk
  if (total === 0) return ''
  const bulkShare = Math.round((bulk / total) * 100)
  if (bulk > personal) return `Most of it was bulk mail: ${bulkShare}% this week.`
  if (personal > bulk) {
    return `Most of it was personal mail: ${100 - bulkShare}% this week.`
  }
  return `Half of it was bulk mail: ${bulkShare}% this week.`
}

/** A suggestion's headline, mapped from its typed kind -- never a string the
 *  server sent. */
export function recommendationText(kind: MailRecommendationKind): string {
  switch (kind.type) {
    case 'archiveOld': {
      const old = kind.days === 7 ? 'a week' : kind.days === 1 ? 'a day' : `${kind.days} days`
      const name = (kind.name || kind.category).toLowerCase()
      return `${kind.count.toLocaleString()} ${name} older than ${old}`
    }
    case 'archiveAutomatically':
      return `You archived ${kind.name} by hand ${plural(kind.byHand, 'time')} this week`
    case 'unsubscribe': {
      const name = (kind.name ?? '').trim() || kind.email
      return `You haven't opened ${name}'s last ${kind.unopened}`
    }
    case 'clearCodes':
      return `${kind.count.toLocaleString()} old sign-in codes`
    case 'archiveInvites':
      return `${plural(kind.count, 'invitation')} still in your Inbox`
    case 'turnOnScreener':
      return 'Hold mail from new senders until you say yes'
  }
}

export interface HomeAction {
  id:
    | 'archiveOld'
    | 'auto'
    | 'unsubscribe'
    | 'trash'
    | 'autoTrash'
    | 'archiveInvites'
    | 'turnOnScreener'
  label: string
  primary?: boolean
}

/** The buttons one suggestion offers, in the order drawn. */
export function recommendationActions(kind: MailRecommendationKind): HomeAction[] {
  switch (kind.type) {
    case 'archiveOld':
      return [
        { id: 'archiveOld', label: 'Archive them', primary: true },
        { id: 'auto', label: 'Do this automatically' },
      ]
    case 'archiveAutomatically':
      return [
        {
          id: 'auto',
          label: `Archive them after ${kind.days} ${kind.days === 1 ? 'day' : 'days'}`,
          primary: true,
        },
      ]
    case 'unsubscribe':
      return [{ id: 'unsubscribe', label: 'Unsubscribe', primary: true }]
    case 'clearCodes':
      return [
        { id: 'trash', label: 'Move to Trash' },
        { id: 'autoTrash', label: 'Automatically after a day' },
      ]
    case 'archiveInvites':
      return [{ id: 'archiveInvites', label: 'Archive them', primary: true }]
    case 'turnOnScreener':
      return [{ id: 'turnOnScreener', label: 'Turn on the Screener', primary: true }]
  }
}

/** "42 this week · opened 3", and whether they were asked to stop. */
export function noisyLine(
  sender: Pick<NoisySender, 'count' | 'opened' | 'ignoredUnsubscribe'>,
): string {
  const said = `${sender.count.toLocaleString()} this week · opened ${sender.opened.toLocaleString()}`
  return sender.ignoredUnsubscribe ? `${said} · still writing after you unsubscribed` : said
}

/** How many noisy senders the card shows. More are read, so the next is there
 *  the moment one of these is dealt with. */
export const NOISY_SHOWN = 5

/** What putting a noisy sender's row away is kept under: they come back once
 *  they write again. Named as `jatayu_service::mail::home::noisy_id` does. */
export function noisyId(sender: Pick<NoisySender, 'account' | 'email'>): string {
  return `noisy:${sender.account}:${sender.email}`
}

/** "Tidied 214 today", or empty when nothing was tidied today. */
export function tidiedLine(summary: Pick<TidySummary, 'today'>): string {
  if (summary.today <= 0) return ''
  return `Tidied ${summary.today.toLocaleString()} today`
}

/** One search value, quoted when it has a space or a quote in it. A double
 *  quote inside would end the quoting early, so it is left out; a plus or a
 *  dot in an address is no trouble and stays as it is. */
export function searchValue(value: string): string {
  const clean = value.replace(/"/g, '').replace(/\s+/g, ' ').trim()
  return /\s/.test(clean) ? `"${clean}"` : clean
}

/** Where clicking a suggestion's text goes: a search for the mail it is
 *  about, or -- where no search operator can say it -- the list that holds
 *  it. `categoryName` is the sorting list's name for a `clearCodes` category,
 *  which carries only the id. */
export type HomeTarget = { type: 'search'; query: string } | { type: 'screener' }

/** What a noisy sender's row shows: everything from that address. */
export function noisyQuery(sender: Pick<NoisySender, 'email'>): string {
  return `from:${searchValue(sender.email)}`
}

/** What a suggestion's row shows. */
export function recommendationTarget(
  kind: MailRecommendationKind,
  categoryName?: string,
): HomeTarget {
  const category = (name: string | undefined, id: string) =>
    `category:${searchValue((name ?? '').trim() || id)}`
  switch (kind.type) {
    case 'archiveOld':
      return {
        type: 'search',
        query: `${category(kind.name, kind.category)} in:inbox older_than:${kind.days}d`,
      }
    case 'archiveAutomatically':
      return { type: 'search', query: `${category(kind.name, kind.category)} in:inbox` }
    case 'unsubscribe':
      return { type: 'search', query: `from:${searchValue(kind.email)}` }
    case 'clearCodes':
      return {
        type: 'search',
        query: `${category(categoryName, kind.category)} older_than:1d`,
      }
    case 'archiveInvites':
      return { type: 'search', query: 'has:invite in:inbox' }
    case 'turnOnScreener':
      return { type: 'screener' }
  }
}

/** Whether a mail card has anything to show, so a page hides the ones that
 *  would only say "nothing here" -- while arranging, every card shows. */
export function mailPanelHasContent(type: string, data: MailHome | null): boolean {
  if (!data) return true
  switch (type) {
    case 'mailNoisy':
      return data.noisy.length > 0
    case 'mailSuggestions':
      return data.recommendations.length > 0
    case 'mailWorthALook':
      return (data.worthALook ?? []).length > 0
    default:
      return true
  }
}
