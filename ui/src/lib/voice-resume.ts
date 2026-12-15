// When a voice conversation ends because the page was hidden, and when it
// carries on by itself.
//
// An iPhone suspends a page while the phone is locked. Its microphone stops,
// its socket is dropped by the network, and the session ends with an error
// that is nobody's doing -- often only once the page is awake again, when it
// hears of a socket closed long ago. The conversation is then picked up where
// it was, once, rather than leaving the person to start it over.
//
// Pure functions, with the clock and the page's state handed in, so that
// `scripts/voice-resume.test.mjs` can check every rule without a page.

/** How long after the end a conversation may still be carried on. */
export const CARRY_ON_WITHIN_MS = 15 * 60_000

/** A page that became visible less than this long ago may have been frozen
 *  until just now: it hears of a closed socket only on waking. */
export const FROZEN_FOR_MS = 5_000

/** What is kept of a conversation that ended while the page was hidden. */
export interface Remembered {
  conversation: string
  /** When it ended. */
  at: number
  /** Whether the microphone was off, which carries over. */
  muted: boolean
  /** Which time the page was hidden it ended in (see `Hiding`). */
  hiding: number
  /** What it ended with, shown if carrying on cannot happen after all. */
  error: string
}

/**
 * Whether a session that has just ended did so because the page was hidden:
 * it ended with an error (a stop the person asked for, or a lock, never
 * does), and the page was hidden at the time, or became visible so shortly
 * before that it was likely asleep until then.
 */
export function endedWhileHidden(p: {
  error: string | null
  /** The page is hidden now. */
  hidden: boolean
  /** When the page last became visible; `null` while it is hidden. */
  visibleSince: number | null
  now: number
}): boolean {
  if (p.error === null) return false
  if (p.hidden) return true
  return p.visibleSince !== null && p.now - p.visibleSince < FROZEN_FOR_MS
}

/** What the page is like at the moment of deciding to carry on. */
export interface Situation {
  remembered: Remembered | null
  now: number
  /** The page is visible. */
  visible: boolean
  /** The conversation open in the assistant now. */
  openConversation: string | null
  /** Anything else is using the microphone or the speakers: a voice session,
   *  dictation. */
  busy: boolean
  /** The vault is locked, or being locked. */
  locked: boolean
  /** The hiding that carrying on was last tried in, so it is tried once for
   *  each and a session that ends again at once cannot loop. */
  triedHiding: number | null
}

/** Whether to start the remembered conversation again, now. */
export function shouldCarryOn(s: Situation): boolean {
  const r = s.remembered
  if (!r || !s.visible || s.busy || s.locked) return false
  if (s.now - r.at > CARRY_ON_WITHIN_MS) return false
  if (s.openConversation !== r.conversation) return false
  return s.triedHiding !== r.hiding
}

/** Whether what was remembered is of no use any more, so the error it ended
 *  with is what to show: it is too old, or another conversation is open. */
export function carryOnExpired(s: Situation): boolean {
  const r = s.remembered
  if (!r) return false
  return s.now - r.at > CARRY_ON_WITHIN_MS || s.openConversation !== r.conversation
}
