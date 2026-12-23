// The subscriptions' rules that need no store: which part of the pane each
// one belongs in, and the sentences about the ones worth a look. What counts
// as news is `money::subscriptions::news`'s, so the pane and the notices
// agree.

import { formatMoney } from './money'
import { shortDay } from './stocks'
import { daysApart, todayIso } from '../time'
import type { Cadence, Subscription, SubscriptionVerdict } from '../types'

/** A change of price is worth a look for this long. */
const PRICE_NEWS_DAYS = 45

export type SectionId = 'going' | 'stopped' | 'cancelled' | 'dismissed'
export type Sections = Record<SectionId, Subscription[]>

export function sectionOf(s: Subscription): SectionId {
  if (s.state === 'cancelled') return 'cancelled'
  if (s.state === 'dismissed') return 'dismissed'
  return s.next === null ? 'stopped' : 'going'
}

/**
 * The list in its parts, in the report's order. `held` keeps one where it
 * was: a row just answered stays put, so its undo is where the answer was.
 */
export function sections(list: Subscription[], held: Record<string, SectionId> = {}): Sections {
  const out: Sections = { going: [], stopped: [], cancelled: [], dismissed: [] }
  for (const s of list) out[held[s.key] ?? sectionOf(s)].push(s)
  return out
}

export type WorthKind = 'afterCancel' | 'priceUp' | 'new'

export interface Worth {
  id: string
  kind: WorthKind
  subscription: Subscription
}

/** What is worth a look, the charges that should not have happened first. */
export function worthALook(list: Subscription[], today: string = todayIso()): Worth[] {
  const after: Worth[] = []
  const up: Worth[] = []
  const fresh: Worth[] = []
  for (const s of list) {
    if (s.state === 'cancelled' && s.chargedAfterCancel) {
      after.push({ id: `after:${s.key}`, kind: 'afterCancel', subscription: s })
    }
    if (
      s.state !== 'cancelled' &&
      s.state !== 'dismissed' &&
      s.previousAmount !== null &&
      s.changedOn !== null &&
      s.amount > s.previousAmount &&
      daysApart(s.changedOn, today) <= PRICE_NEWS_DAYS
    ) {
      up.push({ id: `up:${s.key}`, kind: 'priceUp', subscription: s })
    }
    if (s.state === 'found' && s.isNew) {
      fresh.push({ id: `new:${s.key}`, kind: 'new', subscription: s })
    }
  }
  return [...after, ...up, ...fresh]
}

const EVERY: Record<Cadence, string> = {
  weekly: 'a week',
  biweekly: 'every two weeks',
  monthly: 'a month',
  quarterly: 'every three months',
  yearly: 'a year',
}

/** `$15.49 a month`. */
export function priceWords(s: Subscription): string {
  return `${formatMoney(s.amount, s.currency)} ${EVERY[s.cadence]}`
}

export function worthSentence(w: Worth, today: string = todayIso()): string {
  const s = w.subscription
  switch (w.kind) {
    case 'new':
      return `${s.payee} is new: ${priceWords(s)}, first charged ${shortDay(s.first, today)}.`
    case 'priceUp':
      return `${s.payee} went up from ${formatMoney(s.previousAmount ?? 0, s.currency)} to ${formatMoney(s.amount, s.currency)} on ${shortDay(s.changedOn ?? s.last, today)}.`
    case 'afterCancel':
      return `${s.payee} charged you on ${shortDay(s.chargedAfterCancel ?? s.last, today)}, after you cancelled it.`
  }
}

/** When it is next expected, or when it was last seen. */
export function whenWords(s: Subscription, today: string = todayIso()): string {
  if (s.state === 'cancelled' || s.state === 'dismissed' || s.next === null) {
    return `Last charged ${shortDay(s.last, today)}`
  }
  return s.next < today ? `Expected ${shortDay(s.next, today)}` : `Next ${shortDay(s.next, today)}`
}

/** What a row says once answered, beside its undo. */
export function answeredWords(verdict: SubscriptionVerdict | null): string {
  switch (verdict) {
    case 'confirmed':
      return 'Keeping it.'
    case 'dismissed':
      return 'Marked as not a subscription.'
    case 'cancelled':
      return 'Marked as cancelled.'
    case null:
      return 'Brought back.'
  }
}

/** The verdict that puts a subscription back as it is now. */
export function verdictOf(s: Subscription): SubscriptionVerdict | null {
  return s.state === 'found' ? null : s.state
}
