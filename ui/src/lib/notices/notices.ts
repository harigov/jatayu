// The words the interface uses for notices: where one reached the person,
// how much it matters, how long a standing request holds, and which ones
// need them. Pure, with every clock passed in, so a test can say what time
// it is -- see `scripts/notices.test.mjs`. The store that holds the lists is
// `notices.svelte.ts`; the design is `docs/plans/notices.md`.
//
// Several of these mirror the core's own sentences (`jatayu_core::notice`):
// `requestText` is `StandingRequest::in_words` and `needsYou` is
// `Notice::needs_answer`. They are kept word for word, so what the assistant
// says back aloud and what Settings lists read the same.

import { friendlyDate, timeOfDay } from '../format'
import { agoLabel } from '../mail/mail'
import { addressForKey, openedBy, RECENT, type Opened } from '../shell/open-address'
import { isoDate } from '../time'
import type {
  Notice,
  NoticeAnswer,
  NoticeAway,
  NoticeChannel,
  NoticeDelivery,
  NoticeSettings,
  NoticeSource,
  NoticeState,
  NoticeUntil,
  NoticeUrgency,
  StandingRequest,
} from '../types'

/**
 * The keys a notice can be shown under on a phone, to clear once it has been
 * seen: the computer's push (its own key, else `notice-<id>`), and the one the
 * open app posts for what the router shows on the desktop (`notice:<id>`).
 */
export function noticeTags(n: Pick<Notice, 'id' | 'key'>): string[] {
  const tags = [`notice-${n.id}`, `notice:${n.id}`]
  return n.key ? [...tags, n.key] : tags
}

/** The part of Activity that opens on one notice. */
export const NOTICE_PART = 'notice:'

/** The part that opens Notices at `id`. */
export function noticePart(id: string): string {
  return `${NOTICE_PART}${id}`
}

/** The notice a part names, or null when it names none. */
export function noticeOfPart(part: string | null | undefined): string | null {
  return part?.startsWith(NOTICE_PART) && part.length > NOTICE_PART.length
    ? part.slice(NOTICE_PART.length)
    : null
}

/**
 * Where a row's Open goes: somewhere besides the notification itself, or null
 * when there is nowhere. The computer's `Notice::address`, less the two
 * answers that would lead back to the list it is read in.
 */
export function destinationOf(
  n: Pick<Notice, 'opens' | 'conversation' | 'key' | 'domain'>,
): string | null {
  const address =
    n.opens ??
    (n.conversation ? `/?conversation=${n.conversation}` : addressForKey(n.key, n.domain))
  if (!address || address === RECENT || address.startsWith('/?notice=')) return null
  return address
}

/** What the button says, for each app: its page, and one thing in it. */
const OPEN_APP: Readonly<Record<string, readonly [string, string]>> = {
  todo: ['Open Tasks', 'Open task'],
  mail: ['Open Mail', 'Open mail'],
  calendar: ['Open Calendar', 'Open event'],
  notes: ['Open Notes', 'Open note'],
  health: ['Open Health', 'Open Health'],
  money: ['Open Money', 'Open Money'],
  feed: ['Open Feed', 'Open source'],
  practice: ['Open in Practice', 'Open in Practice'],
  assistant: ['Open Assistant', 'Open'],
}

/** What an address opens, in two words. */
export function destinationLabel(address: string): string {
  const opened: Opened | null = openedBy(address, 'http://page')
  if (opened?.conversation) return 'Open chat'
  if (opened?.settings) {
    if (opened.settings.tab !== 'activity') return 'Open settings'
    return opened.settings.part === 'changes' ? 'Open changes' : 'Open Activity'
  }
  const words = opened?.app && Object.hasOwn(OPEN_APP, opened.app) ? OPEN_APP[opened.app] : null
  return words ? words[opened?.item ? 1 : 0] : 'Open'
}

/** Every urgency, least first: the order a picker lists them in. */
export const URGENCIES: readonly NoticeUrgency[] = ['low', 'normal', 'high', 'critical']

/**
 * The channels a person can choose for a source or a standing request. Not
 * the thread, which is a record rather than a way of being told, nor email,
 * which the router has no way to send yet.
 */
export const CHOOSABLE_CHANNELS: readonly NoticeChannel[] = [
  'voice',
  'push',
  'call',
  'desktop',
  'panel',
  'brief',
]

/** The ways a standing request can end that need no time picked. */
export const UNTIL_CHOICES: readonly NoticeUntil[] = [
  { type: 'voiceEnds' },
  { type: 'endOfDay' },
  { type: 'backAtDesk' },
  { type: 'stop' },
]

const CHANNEL_LABELS: Record<NoticeChannel, string> = {
  thread: 'The chat',
  desktop: 'Desktop',
  panel: 'Mini window',
  voice: 'Voice',
  call: 'A call',
  email: 'Email',
  brief: 'Your brief',
  push: 'Your phone',
}

/**
 * A channel's name, for a picker or a column: "Voice", "Your phone". No
 * channel is the router choosing, as `StandingRequest::in_words` says it.
 */
export function channelLabel(channel: NoticeChannel | null | undefined): string {
  return channel ? CHANNEL_LABELS[channel] : 'Wherever you are'
}

/** "by voice", "on your phone": the middle of `requestText`, word for word the core's. */
const CHANNEL_HOW: Record<NoticeChannel, string> = {
  voice: 'by voice',
  call: 'by calling you',
  desktop: 'on the desktop',
  panel: 'in the mini window',
  email: 'by email',
  brief: 'in your brief',
  thread: 'in the chat',
  push: 'on your phone',
}

function channelHow(channel: NoticeChannel | null | undefined): string {
  return channel ? CHANNEL_HOW[channel] : 'wherever you are'
}

/** What reaching the person on a channel is called once it has happened. */
const TOLD: Record<NoticeChannel, string> = {
  voice: 'Told by voice',
  call: 'Told on a call',
  desktop: 'Shown on the desktop',
  panel: 'Shown in the mini window',
  email: 'Sent by email',
  brief: 'Kept for your brief',
  thread: 'Written in the chat',
  push: 'Sent to your phone',
}

const URGENCY_LABELS: Record<NoticeUrgency, string> = {
  low: 'Low',
  normal: 'Normal',
  high: 'High',
  critical: 'Must reach you',
}

/** How much a notice or a source matters, in a word or two. */
export function urgencyLabel(urgency: NoticeUrgency | null | undefined): string {
  return URGENCY_LABELS[urgency ?? 'normal']
}

const URGENCY_HINTS: Record<NoticeUrgency, string> = {
  low: 'Never interrupts. Saved for your brief or your return.',
  normal: 'Sent right away, unless you’re away or it’s a busy hour. Then it’s bundled.',
  high: 'A question, a decision or something stuck.',
  critical: 'Computer, then phone, then a call if you allow calls, until you answer.',
}

/** What choosing an urgency does, in one line, for under a picker. */
export function urgencyHint(urgency: NoticeUrgency): string {
  return URGENCY_HINTS[urgency]
}

const STATE_LABELS: Record<NoticeState, string> = {
  open: 'Open',
  answered: 'Answered',
  resolved: 'Over',
  withdrawn: 'Taken back',
  expired: 'Expired',
}

/** Where a notice stands, in a word: "Answered", "Over". */
export function stateLabel(state: NoticeState): string {
  return STATE_LABELS[state]
}

/**
 * When something happened, in the few words a row has room for: "just now",
 * "3 min ago" and "2 hours ago" within the day (`agoLabel`'s words), then
 * the day and the time in the person's own clock, "Yesterday, 9:41 PM".
 */
export function whenText(iso: string, now = new Date()): string {
  const at = new Date(iso)
  if (Number.isNaN(at.getTime())) return ''
  if (now.getTime() - at.getTime() < 86_400_000) return agoLabel(iso, now)
  return `${friendlyDate(isoDate(at), now)}, ${timeOfDay(at)}`
}

/**
 * "until 6:40 PM" today, "until tomorrow 6:40 PM", else the day and the
 * time. Lower case, to sit at the end of a sentence.
 */
function untilTime(iso: string, now: Date): string {
  const at = new Date(iso)
  if (Number.isNaN(at.getTime())) return 'until a time'
  const time = timeOfDay(at)
  const day = friendlyDate(isoDate(at), now)
  if (day === 'Today') return `until ${time}`
  if (day === 'Tomorrow') return `until tomorrow ${time}`
  return `until ${day}, ${time}`
}

/**
 * When a standing request ends, as the core says it back
 * (`Until::in_words`): "until you end voice mode". A time is the person's
 * own clock, never a fixed 24-hour one.
 */
export function untilText(until: NoticeUntil, now = new Date()): string {
  switch (until.type) {
    case 'stop':
      return 'until you stop it'
    case 'endOfDay':
      return 'until the end of your day'
    case 'voiceEnds':
      return 'until you end voice mode'
    case 'backAtDesk':
      return 'until you’re back at your desk'
    case 'at':
      return untilTime(until.at, now)
  }
}

/** A source's name from the list the service gave: "Agents and helpers". */
export function sourceName(key: string, sources: readonly NoticeSource[]): string {
  if (key === '*') return 'Everything'
  return sources.find((s) => s.key === key)?.name ?? key
}

/**
 * A standing request in a line, the core's `StandingRequest::in_words` word
 * for word: "Agents and helpers, by voice, until you end voice mode".
 */
export function requestText(
  request: Pick<StandingRequest, 'source' | 'about' | 'channel' | 'until'>,
  sources: readonly NoticeSource[],
  now = new Date(),
): string {
  const about = request.about?.trim() ?? ''
  const info = sources.find((s) => s.key === request.source)
  let what: string
  if (info) what = about ? `${info.name} (${about})` : info.name
  else what = request.source === '*' ? 'everything' : request.source
  return `${what}, ${channelHow(request.channel)}, ${untilText(request.until, now)}`
}

/** The standing requests that still hold, newest first. `NoticeSettings::active`. */
export function activeRequests(settings: NoticeSettings | null | undefined): StandingRequest[] {
  return (settings?.standing ?? [])
    .filter((r) => !r.endedAt)
    .sort((a, b) => b.createdAt.localeCompare(a.createdAt))
}

/** Whether the person is away now: said so, and the time they gave has not come. */
export function isAway(settings: NoticeSettings | null | undefined, now = new Date()): boolean {
  const away = settings?.away
  if (!away) return false
  if (!away.until) return true
  return now.getTime() < Date.parse(away.until)
}

/** "Away until 3:00 PM", or "Away since 1:15 PM" with no time to be back. */
export function awayText(away: NoticeAway, now = new Date()): string {
  if (away.until) {
    const until = untilText({ type: 'at', at: away.until }, now)
    return `Away ${until}`
  }
  return `Away since ${whenSince(away.since, now)}`
}

function whenSince(iso: string, now: Date): string {
  const at = new Date(iso)
  if (Number.isNaN(at.getTime())) return 'a while'
  const day = friendlyDate(isoDate(at), now)
  return day === 'Today' ? timeOfDay(at) : `${day}, ${timeOfDay(at)}`
}

/** The newest of `list`, by when it happened. */
function newest(list: NoticeDelivery[]): NoticeDelivery | undefined {
  let best: NoticeDelivery | undefined
  for (const d of list) if (!best || d.at > best.at) best = d
  return best
}

/**
 * Where a notice went, for the row under it: "Told by voice · 2 min ago",
 * "Kept for your brief", "Delivered as before" (today's own path delivered
 * it and recorded nowhere in particular), "Couldn’t reach you by voice".
 *
 * The newest place that counts as telling them wins (a thread line and the
 * brief do not, as in `Notice::reached`). Only then is a notice still held
 * "kept"; only then is one today's path delivered "as before"; a failure is
 * named only when nothing else happened.
 */
export function deliveryLine(n: Notice, now = new Date()): string {
  const deliveries = n.deliveries ?? []
  const ok = deliveries.filter((d) => d.ok)
  const told = newest(ok.filter((d) => d.channel !== 'thread' && d.channel !== 'brief'))
  if (told) return `${TOLD[told.channel]} · ${whenText(told.at, now)}`
  if (n.held || ok.some((d) => d.channel === 'brief')) return TOLD.brief
  if (n.legacy) return 'Delivered as before'
  const failed = newest(deliveries.filter((d) => !d.ok))
  if (failed) {
    const why = failed.detail?.trim()
    return `Couldn’t reach you ${CHANNEL_HOW[failed.channel]}${why ? `: ${why}` : ''}`
  }
  const thread = newest(ok)
  if (thread) return `${TOLD[thread.channel]} · ${whenText(thread.at, now)}`
  return 'Not told yet'
}

/**
 * How the person answered, for a notice that is answered: "You answered
 * “Allow”", with what came of it when the reply action said.
 */
export function answeredText(n: Notice): string {
  const answer = n.answer
  if (!answer) return ''
  const label = n.answers?.find((a) => a.value === answer.value)?.label ?? answer.value
  const outcome = answer.outcome?.trim()
  return outcome ? `You answered “${label}” · ${outcome}` : `You answered “${label}”`
}

/**
 * Whether a notice needs the person: still open and asking for an answer,
 * either with answers to pick from or because it matters that much.
 * `Notice::needs_answer`.
 */
export function needsYou(
  n: Pick<Notice, 'state' | 'answers' | 'urgency' | 'legacy' | 'reply'>,
): boolean {
  if (n.state !== 'open') return false
  if ((n.answers?.length ?? 0) > 0) return true
  // A plain notification today's path already showed (a calendar reminder,
  // a medication's) is high by its source's default and is never settled by
  // anyone: counting it would leave it in "needs you" for good. As the
  // core's `Notice::needs_answer`.
  const plainLegacy = n.legacy === true && (!n.reply || n.reply.type === 'none')
  return (n.urgency === 'high' || n.urgency === 'critical') && !plainLegacy
}

/**
 * Whether a notice may be one the router keeps carrying from the desktop to
 * the phone to a call (`escalates` in the service): open, unanswered, and
 * critical by its own urgency, the person's choice for its source, or a
 * standing request for it that held when it came.
 *
 * Wider than the router on purpose. The router stops escalating once a
 * notice is seen, so Settings must never mark one seen on its own: only an
 * answer, or the person saying they have seen it, may stop it. Erring wide
 * costs nothing -- `seen` is not drawn anywhere -- while erring narrow lets
 * a page left open on a covered window stop the one thing "Must reach you"
 * promises. So the request's `about` is not weighed, nor whether the notice
 * is held for now (it escalates once let go), nor whether the core lets a
 * legacy notice's own default count.
 */
export function mayEscalate(
  n: Pick<Notice, 'state' | 'answer' | 'urgency' | 'source' | 'createdAt'>,
  settings: NoticeSettings | null | undefined,
): boolean {
  if (n.state !== 'open' || n.answer) return false
  if (n.urgency === 'critical') return true
  if (settings?.prefs.some((p) => p.source === n.source && p.urgency === 'critical')) return true
  // Ended requests too, when they still held as the notice came: the router
  // decided then and keeps to it. Compared as instants, not as text: two
  // stamps in the same second need not carry the same digits.
  const came = Date.parse(n.createdAt)
  return (settings?.standing ?? []).some(
    (r) =>
      (r.source === n.source || r.source === '*') &&
      r.urgency === 'critical' &&
      !(Date.parse(r.createdAt) > came) &&
      !(r.endedAt && Date.parse(r.endedAt) < came),
  )
}

/**
 * How a notice is answered from Settings: with its answers as buttons (and
 * words as well, for a question that takes them), with words typed for a
 * helper or a question that takes them, or not here at all -- with
 * where instead, or that there is nothing to answer.
 */
export type AnswerWay =
  { way: 'buttons'; words: boolean } | { way: 'words' } | { way: 'none'; note: string }

/**
 * How a notice is answered from Settings, by the rules the router answers
 * by (`refuse_elsewhere` and `value_of` in the service), so a row offers
 * only what the router would take. The notes are the router's own refusals,
 * said before a press rather than after.
 */
export function answerWay(n: Pick<Notice, 'answers' | 'reply'>): AnswerWay {
  const asksWords = n.reply?.type === 'ask' && n.reply.words
  if ((n.answers?.length ?? 0) > 0) return { way: 'buttons', words: asksWords }
  switch (n.reply?.type) {
    case 'helper':
      return { way: 'words' }
    case 'ask':
      return n.reply.words
        ? { way: 'words' }
        : {
            way: 'none',
            note: 'Answer on the notification, or in Jatayu.',
          }
    case 'question':
      return { way: 'none', note: 'Answer on the card, or in Jatayu.' }
    case 'conversation':
      return { way: 'none', note: 'Answer in its chat.' }
    case 'job':
      return {
        way: 'none',
        note: 'It’s about background work. Reply in Jatayu and say what to do.',
      }
    default:
      return { way: 'none', note: 'Nothing to answer. It clears on its own.' }
  }
}

const URGENCY_RANK: Record<NoticeUrgency, number> = { low: 0, normal: 1, high: 2, critical: 3 }

/**
 * The order to list notices in: those that need the person first, the most
 * urgent of them first and then the newest (`NoticeLog::needing_answer`),
 * then everything else, newest first. A new array; `list` is left alone.
 */
export function sortNotices<T extends Notice>(list: readonly T[]): T[] {
  return [...list].sort((a, b) => {
    const na = needsYou(a)
    const nb = needsYou(b)
    if (na !== nb) return na ? -1 : 1
    if (na) {
      const rank = URGENCY_RANK[b.urgency] - URGENCY_RANK[a.urgency]
      if (rank !== 0) return rank
    }
    return b.createdAt.localeCompare(a.createdAt)
  })
}

/** The answer Jatayu would pick, if the notice names one. */
export function recommendedAnswer(
  n: Pick<Notice, 'answers' | 'recommended'>,
): NoticeAnswer | undefined {
  if (n.recommended == null) return undefined
  return n.answers?.[n.recommended]
}
