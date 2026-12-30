// What Practice says and works out, without a store or a component: the words
// for its rows, the topics it suggests to somebody who has none, and what a
// kept passage becomes. Every rule about when a card comes back, what a session
// asks and how a case is marked is in the core (`jatayu_core::practice`) and
// not here.

import { friendlyDate, plural } from '../format'
import { isoDate } from '../time'
import type {
  PracticeCard,
  PracticeCase,
  PracticeCaseMode,
  PracticeGaps,
  PracticeGrade,
  PracticeImport,
  PracticeItem,
  PracticeMarkShown,
  PracticePace,
  PracticeQuestion,
  PracticeRow,
  PracticeRung,
  PracticeSessionPlan,
  PracticeSet,
  PracticeSetCard,
  PracticeSetLine,
  PracticeTopicId,
  PracticeTopicSummary,
} from '../types'

/** Where somebody is in Practice. `topic` with no id is Unsorted. */
export type PracticePlace =
  | { at: 'home' }
  | { at: 'topic'; id: PracticeTopicId | null }
  | { at: 'session' }
  | { at: 'item'; id: string }

/** A topic to begin with: what good looks like, and what its cases are judged
 *  on. Everything in one is the person's to change. */
export interface StarterTopic {
  name: string
  aim: string
  skills: string[]
}

export const STARTER_TOPICS: readonly StarterTopic[] = [
  {
    name: 'Decisions',
    aim: 'Decide well when the facts are incomplete and both choices cost something.',
    skills: [
      'Asks for what would change the answer',
      'Weighs more than two options',
      'Says what would change their mind',
      'Knows what can be undone and what cannot',
    ],
  },
  {
    name: 'Hard conversations',
    aim: 'Say the difficult thing clearly, and leave the other person heard.',
    skills: [
      'Says the point early and plainly',
      'Finds out what the other person needs',
      'Stays steady when it gets tense',
      'Ends with something agreed',
    ],
  },
  {
    name: 'Judging people',
    aim: 'Form a fair view of somebody from what they do, and know how sure to be.',
    skills: [
      'Asks for what somebody did, not what they think of themselves',
      'Tells evidence from impression',
      'Looks for what would prove them wrong',
      'Says how sure they are',
    ],
  },
  {
    name: 'Vocabulary',
    aim: 'Use the exact word when speaking and writing, not only recognize it.',
    skills: [],
  },
  {
    name: 'Music theory',
    aim: 'Know why a piece sounds the way it does, and say it in the right words.',
    skills: [],
  },
  {
    name: 'Poker',
    aim: 'Reason about ranges, position and price at the table, not only about my own cards.',
    skills: [
      'Puts the other player on a range',
      'Compares the price with the chance of winning',
      'Has a plan for the next card',
    ],
  },
]

export const GRADES: readonly { grade: PracticeGrade; label: string }[] = [
  { grade: 'missed', label: 'Missed' },
  { grade: 'partly', label: 'Partly' },
  { grade: 'gotIt', label: 'Got it' },
]

export function gradeLabel(grade: PracticeGrade): string {
  return GRADES.find((g) => g.grade === grade)!.label
}

export const RUNG_LABELS: Record<PracticeRung, string> = {
  recall: 'Recall',
  explain: 'Explain',
  apply: 'Apply',
}

export const MODE_LABELS: Record<PracticeCaseMode, string> = {
  decide: 'Decision',
  talk: 'Conversation',
  teach: 'Teach it back',
}

export const SHOWN_LABELS: Record<PracticeMarkShown, string> = {
  shown: 'Showed it',
  notShown: 'Missed it',
  notTested: 'Didn’t come up',
}

/** "5 cards · about 4 minutes". */
export function sessionLine(plan: PracticeSessionPlan): string {
  if (plan.cards === 0) return 'Nothing due today'
  return `${plural(plan.cards, 'card')} · about ${plural(Math.max(1, plan.minutes), 'minute')}`
}

/** All of today, for a page: "about 12 minutes". */
export function todayLine(plan: PracticeSessionPlan): string {
  return `about ${plural(Math.max(1, plan.minutesLeft), 'minute')}`
}

/** The quiet line on a topic's row: "34 cards · 20 waiting". */
export function topicLine(summary: PracticeTopicSummary): string {
  const { any, counts, open, topic } = summary
  const parts: string[] = []
  if (topic.paused) parts.push('Paused')
  if (open > 0) parts.push(`${open} in progress`)
  if (counts.cards > 0) parts.push(plural(counts.cards, 'card'))
  if (counts.unasked > 0) parts.push(`${counts.unasked.toLocaleString('en-US')} not started`)
  if (counts.stuck > 0) parts.push(plural(counts.stuck, 'needs rewriting', 'need rewriting'))
  if (parts.length > 0) return parts.join(' · ')
  return any ? 'Nothing in progress' : 'Nothing here yet'
}

/** Whether the work on something was given up on, so that somebody has to
 *  press Try again. With work still on it, its failure only says what it is
 *  waiting for. */
export function gaveUp(of: Pick<PracticeItem, 'failure' | 'work'>): boolean {
  return !!of.failure && !of.work
}

/** What a row says under its title. */
export function rowLine(row: PracticeRow, now = new Date()): string {
  if (row.failure) return row.failure
  if (row.kind === 'card') return cardLine(row, now)
  if (row.kind === 'import') return 'Being read'
  if (row.kind === 'set') return setLine(row)
  switch (row.phase) {
    case 'preparing':
      return 'Being written'
    case 'marking':
      return 'Being marked'
    case 'ready':
      return row.kind === 'gaps' ? 'Ready to answer' : 'Ready to begin'
    case 'open': {
      const said =
        row.kind === 'gaps'
          ? `${plural(row.said, 'question')} answered`
          : row.mode === 'decide'
            ? `You have asked ${plural(row.said, 'thing')}`
            : `You have said ${plural(row.said, 'thing')}`
      return `${said} · started ${midSentence(isoDate(new Date(row.createdAt)), now)}`
    }
    default:
      return row.kind === 'gaps' ? 'See what you know' : 'See how it went'
  }
}

/** How far a set has got. */
export function setLine(row: Pick<PracticeRow, 'stage' | 'written' | 'planned'>): string {
  switch (row.stage) {
    case 'planned':
      return `Plan ready to look at · ${plural(row.planned, 'card')}`
    case 'write':
      return `Writing cards · ${row.written} of ${row.planned}`
    case 'last':
      return 'Being looked over'
    case 'ready':
      return `${plural(row.written, 'card')} ready to look at`
    case 'added':
      return plural(row.written, 'card') + ' added'
    default:
      return row.stage === 'research' ? 'Reading about it' : 'Being planned'
  }
}

/** Whether a set waits for the person rather than for a model. */
export function setWaits(set: Pick<PracticeSet, 'stage'>): boolean {
  return set.stage === 'planned' || set.stage === 'ready'
}

function cardLine(row: PracticeRow, now: Date): string {
  switch (row.state) {
    case 'waiting':
      return 'Not started'
    case 'stuck':
      return 'Missed too often'
    case 'retired':
      return 'Put away'
    default:
      if (!row.due) return 'Not started'
      return row.due <= isoDate(now) ? 'Due' : `Next asked ${midSentence(row.due, now)}`
  }
}

/** A day as it reads inside a sentence: "today", "Tuesday", "on 4 January". */
function midSentence(iso: string, now: Date): string {
  const day = friendlyDate(iso, now)
  if (day === 'Today' || day === 'Yesterday' || day === 'Tomorrow') return day.toLowerCase()
  return `on ${day}`
}

/** A card's own part of an item, or null for anything else. */
export function cardOf(item: PracticeItem | null): PracticeCard | null {
  return item?.body.type === 'card' ? item.body : null
}

export function caseOf(item: PracticeItem | null): PracticeCase | null {
  return item?.body.type === 'case' ? item.body : null
}

export function gapsOf(item: PracticeItem | null): PracticeGaps | null {
  return item?.body.type === 'gaps' ? item.body : null
}

export function setOf(item: PracticeItem | null): PracticeSet | null {
  return item?.body.type === 'set' ? item.body : null
}

/** A set's cards, each with where it is, in order. */
export function setCards(
  set: PracticeSet,
): { part: number; line: number; of: PracticeSetLine; card: PracticeSetCard }[] {
  return (set.parts ?? []).flatMap(({ lines }, part) =>
    lines.flatMap((of, line) => (of.card ? [{ part, line, of, card: of.card }] : [])),
  )
}

/** How many of a set's cards would be added as it stands. */
export function toAdd(set: PracticeSet): number {
  return setCards(set).filter(({ card }) => !card.leftOut).length
}

/** The pace suggested for what came from a set, and from a deck. */
export const SET_PACE: PracticePace = { newADay: 5, mostADay: 50 }
export const DECK_PACE: PracticePace = { newADay: 10, mostADay: 100 }

/** "2,000 cards at 10 a day take about 7 months." Empty when nothing new is
 *  begun. */
export function paceLine(cards: number, newADay: number): string {
  if (cards <= 0 || newADay <= 0) return ''
  const days = Math.ceil(cards / newADay)
  const takes =
    days <= 14
      ? plural(days, 'day')
      : days <= 60
        ? plural(Math.round(days / 7), 'week')
        : days <= 700
          ? plural(Math.round(days / 30.4), 'month')
          : `${Math.round(days / 36.5) / 10} years`
  const about = days <= 14 ? '' : 'about '
  return `${cards.toLocaleString('en-US')} cards at ${newADay} a day take ${about}${takes}.`
}

export function importOf(item: PracticeItem | null): PracticeImport | null {
  return item?.body.type === 'import' ? item.body : null
}

/**
 * The question a round asks next: the first unanswered one of the first part
 * that has not been stopped by two misses. Mirrors `PracticeGaps::next`, which
 * decides; this only draws what it would say.
 */
export function nextGap(
  gaps: PracticeGaps,
): { part: number; question: number; asked: PracticeQuestion } | null {
  for (const [part, { questions }] of gaps.parts.entries()) {
    if (questions.filter((q) => q.grade === 'missed').length >= GAP_STOP) continue
    const question = questions.findIndex((q) => !q.grade)
    if (question >= 0) return { part, question, asked: questions[question]!.question }
  }
  return null
}

/** Misses that stop a part of a round: `gaps::STOP_AFTER`. */
const GAP_STOP = 2

/** The longest passage kept whole as a card's statement; a longer one is kept
 *  beside it, and the statement is written from it. */
const SHORT = 320
/** The most kept of a passage, in characters: under the core's own limit in
 *  bytes for any script. */
const LONGEST = 5_000

/**
 * What somebody chose to keep, as a card: a sentence or two is the card, and
 * anything longer is what it is written from, with its first sentence to know
 * it by until it has been.
 */
export function kept(text: string): { statement: string; passage: string } {
  const passage = text.trim().slice(0, LONGEST)
  if (passage.length <= SHORT) return { statement: passage, passage: '' }
  const flat = passage.replace(/\s+/g, ' ')
  const end = flat.slice(0, SHORT).search(/[.!?](?=\s[^.!?]*$)/)
  const statement = end > 40 ? flat.slice(0, end + 1) : `${flat.slice(0, SHORT).trimEnd()}…`
  return { statement, passage }
}

/** A card's words as the cards they could be split into: its paragraphs, or
 *  its sentences when it has only one. */
export function parts(statement: string): string[] {
  const clean = (list: string[]) => list.map((p) => p.trim()).filter(Boolean)
  const paragraphs = clean(statement.split(/\n\s*\n|\n(?=\s*[-*•\d])/))
  if (paragraphs.length > 1) return paragraphs.slice(0, 6)
  // Not a lookbehind, which iOS has only since 16.4.
  return clean(statement.replace(/([.!?])\s+/g, '$1\0').split('\0')).slice(0, 6)
}
