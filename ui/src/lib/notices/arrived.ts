// Why a tapped notification opened what it did, in the words of the toast
// that says so (`docs/plans/activity.md`, "The tap explains itself"). Pure;
// `arrived.svelte.ts` finds the record of it and puts the toast up.

import { settingsPlace } from '../settings/settings-map'
import type { Opened } from '../shell/open-address'
import type { Notice } from '../types'
import { needsYou } from './notices'

/** What the explanation is made from. */
export interface Told {
  source: string
  title: string
  text: string
  /** Still open, and wants an answer (`wantsAnswer`). */
  asks: boolean
  /** What it is about went wrong: there may well be something to do. */
  failed?: boolean
  /** High or critical, as a reminder, a dose or an error is: the same. */
  urgent?: boolean
}

export interface Explanation {
  title: string
  body: string
  /** Stays longer: an answer is wanted. */
  sticky: boolean
  /** Drawn as a failure. */
  failed: boolean
}

/**
 * Whether a notice is still waiting for an answer: it needs the person, and
 * there is something to say back. A plain urgent one needs no answer, and a
 * question the phone or a turn put is one whatever its urgency.
 */
export function wantsAnswer(
  n: Pick<Notice, 'state' | 'answers' | 'urgency' | 'legacy' | 'reply'>,
): boolean {
  if (n.state !== 'open') return false
  const reply = n.reply?.type ?? 'none'
  if ((n.answers?.length ?? 0) > 0 || reply === 'ask' || reply === 'question') return true
  return reply !== 'none' && needsYou(n)
}

/** The app whose own record is explanation enough, by the notice's source. */
const SPEAKS_FOR_ITSELF: Readonly<Record<string, string>> = {
  mail: 'mail',
  'mail-waiting': 'mail',
  calendar: 'calendar',
}

/** Text that ends a sentence, so another can follow it. */
const ENDED = /[.!?…:][”’")\]]?$/

/** `text` as compared with a title: a full stop or a capital is no difference. */
function plain(text: string): string {
  return text.trim().replace(/\.$/, '').toLowerCase()
}

/**
 * What to say about `told` now that `opened` is on screen, or null when
 * nothing needs saying: Activity was opened, which has the words, or the
 * message or event it is about, which explains itself.
 */
export function explanationFor(opened: Opened, told: Told): Explanation | null {
  if (opened.notice) return null
  if (opened.settings && settingsPlace(opened.settings.tab).tab === 'activity') return null
  if (
    opened.item &&
    Object.hasOwn(SPEAKS_FOR_ITSELF, told.source) &&
    SPEAKS_FOR_ITSELF[told.source] === opened.app
  ) {
    return null
  }
  let text = told.text.trim()
  if (plain(text) === plain(told.title)) text = ''
  if (text && !ENDED.test(text)) text += '.'
  const expected = told.asks
    ? 'Needs your answer.'
    : told.failed || told.urgent
      ? ''
      : 'Nothing for you to do.'
  return {
    title: told.title,
    body: [text, expected].filter(Boolean).join(' '),
    sticky: told.asks,
    failed: told.failed === true,
  }
}
