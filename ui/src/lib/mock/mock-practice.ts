// Seed practice for the mock backend, and the one function `mock.ts` hands
// every Practice command to.
//
// One person's Practice: decisions with a case half asked and another already
// marked, a conversation that has to be had, a language they are learning to
// write (Rust's async half), a few words, and music theory set aside for now.
// Between them the cards are in every state a card can be in, so that the
// page, a topic's page, a session, a case and a result can all be seen with
// no vault and no model.
//
// The rules are the core's (`jatayu_core::practice`), imitated simply. A
// session is five cards with at most two never asked; four misses in a row
// make a card stuck; two misses stop a part of a round; a case keeps the
// guide, the facts nobody asked about and what the other side hides until it
// has been marked. When a card comes back is not FSRS here: a next date from
// the grade is enough to show every state.
//
// What the real service does in the background is played with short timers: a
// card gets its questions, a case is written, a round is written and a chapter
// is read about a second after being asked for, and a finished case is marked
// a second later. Each is announced as a change, so the page reads again. What
// a model would say is made from the words in front of it, and a sentence with
// the word "fail" in it is turned away the way an unreachable model turns
// everything away, so that those states can be seen and tested.
//
// Nothing here runs at module load: the seed is built the first time Practice
// is asked for anything, counted back from today, and no timer starts until a
// command asks for work.

import { mockFileUsed, mockTextFile } from './mock-files'
import { mockRaiseChange } from './mock-jobs'
import { addDays, daysApart, todayIso } from '../time'
import type {
  PracticeBody,
  PracticeCard,
  PracticeCardCounts,
  PracticeCardOffer,
  PracticeCardState,
  PracticeCase,
  PracticeCaseMode,
  PracticeCheck,
  PracticeContent,
  PracticeFact,
  PracticeGapPart,
  PracticeGaps,
  PracticeGrade,
  PracticeHome,
  PracticeImportMakes,
  PracticeItem,
  PracticeItemId,
  PracticeMarkShown,
  PracticeOrigin,
  PracticeQuestion,
  PracticeRow,
  PracticeRung,
  PracticeSessionCard,
  PracticeSessionPlan,
  PracticeSource,
  PracticeTopic,
  PracticeTopicId,
  PracticeTopicSummary,
  PracticeTurn,
} from '../types'
import { VaultError } from '../types'

/** Cards in a session, and how many of them may never have been asked. */
const CARDS = 5
const NEW_CARDS = 2
/** More due than this and no new card is begun. */
const FULL = 35
/** Misses in a row that take a card out of the queue. */
const STUCK_AFTER = 4
/** Misses that stop a part of a round. */
const STOP_AFTER = 2
const MAX_LOG = 20
const SECONDS_A_CARD = 45
const MAX_SKILLS = 8

/** How long the work a model would do takes here. */
const WRITE_MS = 1_000

const CASE_IS_SILENT = 'The case does not say.'

interface Db {
  topics: PracticeTopic[]
  items: PracticeItem[]
  counter: number
}

let store: Db | null = null

function db(): Db {
  if (!store) store = seed()
  return store
}

/** What crosses the wire, crossed: a copy through JSON, which drops what is
 *  undefined and leaves the store's own records out of reach. */
function wire<T>(value: T): T {
  return value === undefined ? value : (JSON.parse(JSON.stringify(value)) as T)
}

function nowIso(): string {
  return new Date().toISOString()
}

/** `days` ago, at `hour` in the person's own time. */
function ago(days: number, hour = 9): string {
  const at = new Date()
  at.setDate(at.getDate() - days)
  at.setHours(hour, 0, 0, 0)
  return at.toISOString()
}

function str(v: unknown): string {
  return typeof v === 'string' ? v : ''
}

function invalid(message: string): VaultError {
  return new VaultError('invalid', message)
}

function newId(kind: 'topic' | 'item'): string {
  return `practice-${kind}-${++db().counter}`
}

/** What `say`, a check and a question answer with when no model can be
 *  reached: nothing is kept, so it can simply be sent again. */
function reach(text: string): void {
  if (/\bfail\b/i.test(text)) {
    throw new VaultError(
      'unreachable',
      'The model could not be reached. Nothing you wrote has been lost; try again.',
    )
  }
}

function announce(
  kind: 'practiceTopic' | 'practiceItem',
  op: 'created' | 'updated' | 'deleted',
  id: string,
): void {
  mockRaiseChange({ kind, op, id, origin: 'mock-practice' })
}

// ── Finding and changing ────────────────────────────────────────────────

function findTopic(id: unknown): PracticeTopic {
  const found = db().topics.find((t) => t.id === id)
  if (!found) throw new VaultError('not_found', 'That topic is no longer there.')
  return found
}

function findItem(id: unknown): PracticeItem {
  const found = db().items.find((i) => i.id === id)
  if (!found) throw new VaultError('not_found', 'That is no longer there.')
  return found
}

function touch(item: PracticeItem): void {
  item.updatedAt = nowIso()
}

function cardBody(item: PracticeItem): PracticeCard {
  if (item.body.type !== 'card') throw invalid('that is not a card')
  return item.body
}

function caseBody(item: PracticeItem): PracticeCase {
  if (item.body.type !== 'case') throw invalid('that is not a case')
  return item.body
}

function gapsBody(item: PracticeItem): PracticeGaps {
  if (item.body.type !== 'gaps') throw invalid('that is not a round of questions')
  return item.body
}

/** The item as an interface may have it: a case that has not been marked
 *  keeps its answers to itself. Facts keep their places, emptied, because the
 *  conversation points at them by number. */
function forPerson(item: PracticeItem): PracticeItem {
  const shown = wire(item)
  if (shown.body.type !== 'case' || shown.body.phase === 'done') return shown
  const body = shown.body
  body.guide = { text: '' }
  if (body.mode === 'teach') body.judgedOn = []
  if (body.counterpart) {
    body.counterpart.wants = ''
    body.counterpart.hides = ''
  }
  for (const fact of body.facts ?? []) {
    if (fact.revealed) continue
    fact.label = ''
    fact.body = { text: '' }
  }
  return shown
}

function makeItem(
  topicId: PracticeTopicId | null,
  origin: PracticeOrigin,
  body: PracticeBody,
  id = newId('item'),
  created = nowIso(),
): PracticeItem {
  return {
    id,
    topicId: topicId ?? undefined,
    origin,
    body,
    unseen: false,
    createdAt: created,
    updatedAt: created,
  }
}

function addItem(item: PracticeItem): PracticeItem {
  db().items.push(item)
  if (item.work) schedule(item.id)
  return forPerson(item)
}

function removeItem(id: PracticeItemId): void {
  const items = db().items
  const at = items.findIndex((i) => i.id === id)
  if (at >= 0) items.splice(at, 1)
}

// ── Cards ───────────────────────────────────────────────────────────────

function newCard(statement: string, state: PracticeCardState = 'learning'): PracticeCard {
  return { statement, questions: [], state, misses: 0, log: [] }
}

/** How much to ask of a card: more the better it is remembered. */
function rungOf(card: PracticeCard): PracticeRung {
  const stability = card.memory?.stability ?? 0
  if (stability > 60) return 'apply'
  return stability > 7 ? 'explain' : 'recall'
}

const RUNG_ORDER: readonly PracticeRung[] = ['recall', 'explain', 'apply']

/** The question to ask now: the one for its rung, else the nearest below,
 *  else the nearest above, else the card put in the person's own words. */
function questionOf(card: PracticeCard): PracticeQuestion {
  const rung = RUNG_ORDER.indexOf(rungOf(card))
  const sorted = [...card.questions].sort(
    (a, b) => RUNG_ORDER.indexOf(a.rung) - RUNG_ORDER.indexOf(b.rung),
  )
  const below = sorted.filter((q) => RUNG_ORDER.indexOf(q.rung) <= rung).at(-1)
  return below ?? sorted[0] ?? standIn(card, card.statement)
}

/** The question whose words were on the screen, which may not be the one it
 *  would be asked now: its own can have been written since. */
function questionShown(card: PracticeCard, ask: string): PracticeQuestion {
  const own = card.questions.find((q) => q.ask.text === ask)
  if (own) return own
  return ask.startsWith(STAND_IN) ? standIn(card, ask.slice(STAND_IN.length)) : questionOf(card)
}

const STAND_IN = 'In your own words, what does this mean, and why does it matter?\n\n'

/** What is asked of a statement until there is a question for it. */
function standIn(card: PracticeCard, statement: string): PracticeQuestion {
  const passage = card.passage?.trim()
  const quoted =
    passage && passage !== statement
      ? `\n\n${passage
          .split('\n')
          .map((line) => `> ${line}`)
          .join('\n')}`
      : ''
  return {
    rung: 'explain',
    ask: { text: `${STAND_IN}${statement}` },
    answer: { text: `${statement}${quoted}` },
    mistakes: [],
  }
}

/** Start asking a card, and have the questions it is missing written. */
function beginCard(item: PracticeItem): void {
  const card = cardBody(item)
  if (card.state === 'stuck') card.misses = 0
  card.state = 'learning'
  if (card.questions.length < RUNG_ORDER.length) {
    item.work = 'prepare'
    item.failure = undefined
    schedule(item.id)
  }
}

/** The questions a model would write for a card that has none yet. */
function prepareCard(card: PracticeCard): void {
  const opening = card.statement.split(/\s+/).slice(0, 5).join(' ')
  const written: Record<PracticeRung, [string, string]> = {
    recall: [`What did you keep that begins “${opening}…”?`, card.statement],
    explain: [`Why is this so? “${card.statement}”`, card.statement],
    apply: [
      `Give a case of your own where this changes what you would do: “${card.statement}”`,
      `An answer names a real situation, says what you would do in it and why, and rests on this: ${card.statement}`,
    ],
  }
  for (const rung of RUNG_ORDER) {
    if (card.questions.some((q) => q.rung === rung)) continue
    const [ask, answer] = written[rung]
    card.questions.push({ rung, ask: { text: ask }, answer: { text: answer }, mistakes: [] })
  }
  card.questions.sort((a, b) => RUNG_ORDER.indexOf(a.rung) - RUNG_ORDER.indexOf(b.rung))
}

/** Settle an answer: write it down, work out when the card comes back, and
 *  take it out of the queue when it has been missed too often. */
function settle(
  card: PracticeCard,
  rung: PracticeRung,
  grade: PracticeGrade,
  said: string,
  today: string,
): void {
  if (card.state === 'waiting') throw invalid('that card has not been begun')
  if (card.state !== 'learning') throw invalid('that card is not being asked any more')
  const before = card.memory?.stability
  const stability =
    grade === 'missed'
      ? Math.max(0.5, (before ?? 1) * 0.3)
      : grade === 'partly'
        ? (before ?? 0.8) * 1.3
        : (before ?? 1.2) * 2.5
  card.memory = {
    stability,
    difficulty: card.memory?.difficulty ?? 5,
    due: addDays(today, grade === 'missed' ? 1 : Math.max(1, Math.round(stability))),
    last: today,
  }
  card.misses = grade === 'missed' ? card.misses + 1 : 0
  if (card.misses >= STUCK_AFTER) card.state = 'stuck'
  const line =
    said
      .split('\n')
      .map((l) => l.trim())
      .find(Boolean) ?? ''
  card.log = [...card.log, { on: today, rung, grade, said: line.slice(0, 300) }].slice(-MAX_LOG)
}

/** The next session, in the order to ask: the likeliest to have been
 *  forgotten first, then the oldest of what was never asked. */
function queue(only: PracticeTopicId | null, today: string) {
  const paused = new Set(
    db()
      .topics.filter((t) => t.paused)
      .map((t) => t.id),
  )
  const learning = db().items.filter((i) => i.body.type === 'card' && i.body.state === 'learning')
  const going = learning.filter(
    (i) => i.topicId === (only ?? undefined) || !i.topicId || !paused.has(i.topicId),
  )
  const asked = only ? going.filter((i) => i.topicId === only) : going
  const isDue = (item: PracticeItem): boolean => {
    const { memory } = cardBody(item)
    return !!memory && memory.due <= today
  }
  const overdue = (item: PracticeItem): number => {
    const memory = cardBody(item).memory!
    return daysApart(memory.last, today) / memory.stability
  }
  const due = asked
    .filter(isDue)
    .sort((a, b) => overdue(b) - overdue(a) || a.id.localeCompare(b.id))
  const fresh = asked
    .filter((i) => !cardBody(i).memory)
    .sort((a, b) => a.createdAt.localeCompare(b.createdAt) || a.id.localeCompare(b.id))
  // Over everything that is going, and not only the topic asked for.
  const full = going.filter(isDue).length >= FULL
  const next = due.slice(0, CARDS)
  if (!full) next.push(...fresh.slice(0, Math.min(NEW_CARDS, CARDS - next.length)))
  return { next, due: due.length, full }
}

function sessionCards(only: PracticeTopicId | null, today: string): PracticeSessionCard[] {
  return queue(only, today).next.map((item) => ({
    item: wire(item),
    question: wire(questionOf(cardBody(item))),
    topic: db().topics.find((t) => t.id === item.topicId)?.name ?? null,
  }))
}

// ── Rows and the page ───────────────────────────────────────────────────

function firstLine(text: string): string {
  const line =
    text
      .split('\n')
      .map((l) => l.trim())
      .find(Boolean) ?? ''
  return line.replace(/^[#>\-* ]+/, '').slice(0, 160)
}

function titleOf(item: PracticeItem): string {
  const body = item.body
  switch (body.type) {
    case 'card':
      return firstLine(body.statement) || 'Untitled card'
    case 'case':
      return body.title.trim() || firstLine(body.about) || 'A case'
    case 'gaps':
      return firstLine(body.about) || 'Find my gaps'
    case 'import':
      return body.label.trim() || 'A chapter'
  }
}

function phaseOf(item: PracticeItem) {
  const body = item.body
  if (body.type === 'card') return null
  return body.type === 'import' ? ('preparing' as const) : body.phase
}

function saidIn(body: PracticeBody): number {
  if (body.type === 'case') return Math.floor(body.turns.length / 2)
  if (body.type !== 'gaps') return 0
  return body.parts.flatMap((p) => p.questions).filter((q) => q.grade).length
}

function rowOf(item: PracticeItem): PracticeRow {
  const card = item.body.type === 'card' ? item.body : null
  return {
    id: item.id,
    topicId: item.topicId ?? null,
    kind: item.body.type,
    title: titleOf(item),
    state: card?.state ?? null,
    due: card?.memory?.due ?? null,
    phase: phaseOf(item),
    mode: item.body.type === 'case' ? item.body.mode : null,
    said: saidIn(item.body),
    work: item.work ?? null,
    failure: item.failure ?? null,
    unseen: item.unseen,
    createdAt: item.createdAt,
    updatedAt: item.updatedAt,
  }
}

function countsOf(topicId: PracticeTopicId | undefined): PracticeCardCounts {
  const counts = { cards: 0, waiting: 0, stuck: 0 }
  for (const item of db().items) {
    if (item.topicId !== topicId || item.body.type !== 'card') continue
    const { state } = item.body
    if (state === 'retired') continue
    if (state === 'waiting') counts.waiting++
    if (state === 'stuck') counts.stuck++
    counts.cards++
  }
  return counts
}

function home(today: string): PracticeHome {
  const next = queue(null, today)
  const session: PracticeSessionPlan = {
    cards: next.next.length,
    minutes: Math.ceil((next.next.length * SECONDS_A_CARD) / 60),
    due: next.due,
    full: next.full,
  }
  const open = db()
    .items.filter((item) => {
      const phase = phaseOf(item)
      return phase !== null && (phase !== 'done' || item.unseen)
    })
    .sort((a, b) => b.updatedAt.localeCompare(a.updatedAt) || a.id.localeCompare(b.id))
    .map(rowOf)
  const anyIn = (topicId: PracticeTopicId | null) =>
    db().items.some((i) => (i.topicId ?? null) === topicId && i.body.type !== 'import')
  const topics: PracticeTopicSummary[] = [...db().topics]
    .sort(
      (a, b) =>
        Number(a.paused) - Number(b.paused) ||
        a.name.toLowerCase().localeCompare(b.name.toLowerCase()),
    )
    .map((topic) => ({
      topic,
      counts: countsOf(topic.id),
      open: open.filter(
        (r) => r.topicId === topic.id && (r.phase === 'ready' || r.phase === 'open'),
      ).length,
      any: anyIn(topic.id),
    }))
  const unsortedAny = anyIn(null)
  return { session, open, topics, unsorted: countsOf(undefined), unsortedAny }
}

// ── What a model would say ──────────────────────────────────────────────

/** Words too common to say anything about what an answer covers. */
const COMMON = new Set(
  'about after also all and any are because been before being but can does each for from had has have how into its itself more most much not now only other our over same some such than that the their them then there these they this those very was what when where which while who why will with would you your'.split(
    ' ',
  ),
)

function wordsOf(text: string): string[] {
  return (text.toLowerCase().match(/[\p{L}\p{N}]{3,}/gu) ?? []).filter((w) => !COMMON.has(w))
}

/** The grade is how much of the guide's own words the answer covers; the one
 *  thing missing is the sentence of the guide it covers least. */
function check(said: string, guide: string): PracticeCheck {
  const mine = new Set(wordsOf(said))
  const wanted = [...new Set(wordsOf(guide))]
  const covered = wanted.filter((w) => mine.has(w)).length / Math.max(1, wanted.length)
  const grade: PracticeGrade = covered >= 0.6 ? 'gotIt' : covered >= 0.2 ? 'partly' : 'missed'
  if (grade === 'gotIt') return { grade, missing: '' }
  const share = (sentence: string) => {
    const words = wordsOf(sentence)
    return words.filter((w) => mine.has(w)).length / Math.max(1, words.length)
  }
  const [least] = guide
    .split(/(?<=[.!?])\s+/)
    .filter((s) => wordsOf(s).length > 0)
    .sort((a, b) => share(a) - share(b))
  return { grade, missing: least ? `It leaves this out: ${least}` : '' }
}

function guideFor(item: PracticeItem, args: Record<string, unknown>): string {
  const { part, question } = args
  if (item.body.type === 'card') return questionShown(item.body, str(args.shown)).answer.text
  const asked = gapsBody(item).parts[Number(part)]?.questions[Number(question)]
  if (!asked) throw invalid('there is no such question')
  return asked.question.answer.text
}

function aboutCard(item: PracticeItem, text: string): string {
  const card = cardBody(item)
  if (/another way|differently|rephrase/i.test(text)) {
    return `Put another way: suppose somebody new to this asked you why it matters. You would tell them that ${card.statement.charAt(0).toLowerCase()}${card.statement.slice(1)}`
  }
  const explained = card.questions.find((q) => q.rung === 'explain')?.answer.text
  return explained ?? `It comes down to this: ${card.statement}`
}

// ── Cases ───────────────────────────────────────────────────────────────

/** Is there a fact this is asking after? Its label is what it is matched by. */
function factsAsked(facts: PracticeFact[], said: string): number[] {
  const asked = new Set(wordsOf(said))
  return facts.flatMap((fact, i) => (wordsOf(fact.label).some((w) => asked.has(w)) ? [i] : []))
}

/** What the person across the table says next, in order, the last one held. */
const TALK_REPLIES = [
  'Right. I was wondering when we would get to this. Say what you mean, plainly.',
  'I hear that. But you should know how it looks from here: I have already told two people the old date.',
  'What I actually need is to not look as if I did not know. Can you give me that?',
  'All right. If you send me the new plan by tomorrow, I will tell them myself.',
]

const TEACH_REPLIES = [
  'Okay, but why? I thought the thing just ran on its own once you wrote it.',
  'So something has to keep asking it? But then why does it not ask all the time?',
  'I think I see. So if nobody asks, it just sits there, holding whatever it had?',
]

/** The lines of one exchange, as `PracticeCase::exchange` writes them. */
function exchange(body: PracticeCase, said: string): void {
  const at = nowIso()
  const turned = body.mode === 'decide' ? factsAsked(body.facts ?? [], said) : []
  for (const i of turned) body.facts![i]!.revealed = true
  let reply = ''
  if (body.mode !== 'decide') {
    const replies = body.mode === 'talk' ? TALK_REPLIES : TEACH_REPLIES
    reply = replies[Math.min(body.turns.length / 2, replies.length - 1)]!
  } else if (turned.length === 0) {
    reply = CASE_IS_SILENT
  }
  body.phase = 'open'
  body.turns.push(
    { who: 'me', text: said, at },
    { who: 'them', text: reply, ...(turned.length ? { facts: turned } : {}), at },
  )
}

/** Marks for a finished case: the first shown, the next missed, the rest not
 *  called for, each with the person's own words where it has one. */
function markCase(item: PracticeItem): void {
  const body = caseBody(item)
  const said = [...body.turns.filter((t) => t.who === 'me').map((t) => t.text), body.answer ?? '']
    .map((line) => line.split(/(?<=[.!?])\s+/)[0]!.trim())
    .filter(Boolean)
  const shown: PracticeMarkShown[] = ['shown', 'notShown', 'notTested']
  body.result = {
    summary:
      body.mode === 'decide'
        ? 'You asked before you answered, and your reasons follow from what you learned. You stopped short of saying what would change your mind.'
        : 'You got to the point and stayed with it. The other person was left to guess what you wanted agreed.',
    marks: body.judgedOn.map((on, i) => {
      const mark = shown[i % shown.length]!
      return {
        on,
        shown: mark,
        ...(mark === 'shown' && said.length ? { quote: said[i % said.length]! } : {}),
        ...(mark === 'notShown'
          ? { stronger: `Say it in so many words: ${on.toLowerCase()}.` }
          : {}),
        struck: false,
      }
    }),
    ...(body.mode === 'decide'
      ? {
          counter:
            'The case against you: the choice you made is the harder one to undo, and you took it on the facts you happened to ask for.',
        }
      : {}),
    ...(body.mode === 'talk'
      ? {
          lines: [
            '“I am going to miss the date, and I would rather you heard it from me today.”',
            '“What would you need from me to tell the others without it costing you?”',
          ],
        }
      : {}),
    bySelf: false,
    at: nowIso(),
  }
  body.phase = 'done'
  item.offers = [
    offer(
      'Before deciding, say what would have to be true for you to change your mind.',
      'What should you be able to say before you commit to a choice?',
    ),
  ]
}

function offer(statement: string, ask: string): PracticeCardOffer {
  return {
    statement,
    question: { rung: 'recall', ask: { text: ask }, answer: { text: statement }, mistakes: [] },
    taken: false,
  }
}

/** A case the way a model would write it, from what was asked for. */
function writeCase(item: PracticeItem): void {
  const body = caseBody(item)
  const skills = db().topics.find((t) => t.id === item.topicId)?.skills ?? []
  const about = body.about.trim()
  body.phase = 'ready'
  if (body.mode === 'decide') {
    body.title = about || 'The price rise'
    body.role = 'You run a small software business with four people in it.'
    body.brief = {
      text: 'Costs have gone up and the prices have not moved in three years. Your one salesperson says a rise now will lose customers. Your accountant says waiting will lose the business. You have to decide by the end of the month.',
    }
    body.facts = [
      fact('How much customers pay now', 'The average customer pays 40 a month.'),
      fact('Cancellations after the last rise', 'Three in a hundred left, and two came back.'),
      fact('Runway and money in the bank', 'Seven months at today’s costs.'),
    ]
    body.guide = {
      text: 'A strong answer asks what a rise did last time, separates new customers from old, and says what would be undone and how if it went badly.',
    }
    body.judgedOn = skills.length ? skills.slice(0, 4) : ['Asks before deciding']
  } else {
    body.title = about || (body.mode === 'talk' ? 'Saying no' : 'Explaining it')
    if (body.mode === 'talk') {
      body.role = 'You lead a small team.'
      body.brief = {
        text: 'Ravi has asked you, for the second time, to take on a project your team has no room for. He is waiting for an answer today.',
      }
      body.counterpart = {
        name: 'Ravi',
        who: 'A colleague from sales, friendly and persistent.',
        wants: 'A yes, or a date he can repeat to a customer.',
        hides: 'He has half promised it already.',
      }
      body.judgedOn = skills.length ? skills.slice(0, 4) : ['Says the point early and plainly']
    } else {
      body.role = 'You are explaining this to somebody who is new to it.'
      body.brief = { text: `Explain ${about || 'the idea'} so that a beginner could use it.` }
      body.counterpart = {
        name: 'Mina',
        who: 'A beginner who keeps asking why.',
        wants: 'To be able to say it back.',
        hides: 'She believes it happens by itself.',
      }
      body.judgedOn = [
        'Says what it is for before how it works',
        'Gives an example somebody could picture',
        'Corrects the wrong idea',
      ]
    }
    body.guide = {
      text: 'Start from what the other person needs, say the thing once and plainly, then check what they took from it.',
    }
  }
}

function fact(label: string, text: string): PracticeFact {
  return { label, body: { text }, revealed: false }
}

// ── Rounds of questions ─────────────────────────────────────────────────

/** One question of a round: what is asked, the strong answer, and the card it
 *  would make. */
function gapQuestion(ask: string, answer: string, statement: string) {
  return {
    question: {
      rung: 'explain' as const,
      ask: { text: ask },
      answer: { text: answer },
      mistakes: [],
    },
    statement,
  }
}

function musicParts(): PracticeGapPart[] {
  return [
    {
      name: 'Intervals',
      questions: [
        gapQuestion(
          'How many semitones are in a perfect fifth, and why is it called a fifth?',
          'Seven semitones. It spans five letter names of the scale, counting both ends, as C to G does.',
          'A perfect fifth is seven semitones and spans five letter names.',
        ),
        gapQuestion(
          'Which interval splits the octave exactly in half?',
          'The tritone, six semitones, such as F to B. It is an augmented fourth or a diminished fifth.',
          'The tritone is six semitones, half an octave.',
        ),
        gapQuestion(
          'What happens to a major third when you turn it upside down?',
          'It becomes a minor sixth. Inverted intervals add to nine, and major and minor change places.',
          'Inverting an interval makes the numbers add to nine and swaps major with minor.',
        ),
      ],
    },
    {
      name: 'Cadences',
      questions: [
        gapQuestion(
          'Why does a dominant seventh chord want to resolve?',
          'It holds a tritone between its third and seventh, and both notes move by step into the tonic chord.',
          'The tritone inside a dominant seventh resolves by step into the tonic.',
        ),
        gapQuestion(
          'What is a deceptive cadence?',
          'The dominant goes to the sixth chord where the ear expected the tonic, usually V to vi.',
          'A deceptive cadence goes from V to vi instead of to I.',
        ),
        gapQuestion(
          'Where would you expect to hear a half cadence?',
          'At the middle of a phrase pair: it stops on the dominant, so the music has to carry on.',
          'A half cadence stops on the dominant and asks for more.',
        ),
      ],
    },
  ]
}

function rustParts(): PracticeGapPart[] {
  return [
    {
      name: 'Pinning',
      questions: [
        gapQuestion(
          'What does Pin<&mut T> promise about the value behind it?',
          'That it will not be moved again before it is dropped, unless T is Unpin.',
          'Pin promises a value will not move again unless its type is Unpin.',
        ),
        gapQuestion(
          'Why do the futures made by async blocks need that promise?',
          'They may hold references into their own state across an await, and moving them would leave those pointing at the old place.',
          'An async future can borrow from itself, so it must not be moved once polled.',
        ),
      ],
    },
    {
      name: 'Cancellation',
      questions: [
        gapQuestion(
          'How is a future cancelled?',
          'By dropping it. It stops at the await where it was waiting, and its locals are dropped.',
          'Dropping a future cancels it at the await where it stood.',
        ),
        gapQuestion(
          'Why can select! lose data in a loop?',
          'The branches that did not finish are dropped, so anything a dropped future had already read is gone.',
          'A branch dropped by select! loses whatever it had part read.',
        ),
      ],
    },
  ]
}

function roundFor(about: string): PracticeGapPart[] {
  return /music|interval|chord|cadence|harmony/i.test(about) ? musicParts() : rustParts()
}

function partMissed(part: PracticeGapPart): number {
  return part.questions.filter((q) => q.grade === 'missed').length
}

/** The next question worth asking, by part and place in it. */
function nextQuestion(gaps: PracticeGaps): [number, number] | null {
  for (const [p, part] of gaps.parts.entries()) {
    if (partMissed(part) >= STOP_AFTER) continue
    const q = part.questions.findIndex((asked) => !asked.grade)
    if (q >= 0) return [p, q]
  }
  return null
}

/** Solid is nothing missed and at most one half right. Null: none of it was
 *  asked. */
function solid(part: PracticeGapPart): boolean | null {
  const grades = part.questions.flatMap((q) => (q.grade ? [q.grade] : []))
  if (grades.length === 0) return null
  return !grades.includes('missed') && grades.filter((g) => g === 'partly').length <= 1
}

/** A finished round offers cards for the shaky parts and says what it found
 *  in the topic's notes. */
function finishRound(item: PracticeItem): void {
  const gaps = gapsBody(item)
  gaps.phase = 'done'
  item.offers = gaps.parts
    .filter((part) => solid(part) === false)
    .flatMap((part) => part.questions)
    .filter((q) => q.grade !== 'gotIt')
    .map((q) => ({ statement: q.statement, question: wire(q.question), taken: false }))
  const named = (want: boolean) =>
    gaps.parts
      .filter((part) => solid(part) === want)
      .map((part) => part.name)
      .join(', ')
  const found = [
    named(true) && `solid on ${named(true)}`,
    named(false) && `shaky on ${named(false)}`,
  ].filter(Boolean)
  const topic = db().topics.find((t) => t.id === item.topicId)
  if (!topic || found.length === 0) return
  const day = new Date().toLocaleDateString('en-GB', {
    day: 'numeric',
    month: 'long',
    year: 'numeric',
  })
  topic.notes = [topic.notes.trimEnd(), `- ${day}: ${found.join('; ')}.`].filter(Boolean).join('\n')
  announce('practiceTopic', 'updated', topic.id)
}

// ── Work in the background ──────────────────────────────────────────────

function schedule(id: PracticeItemId): void {
  setTimeout(() => work(id), WRITE_MS)
}

/** Do what is written on an item, as the service's one worker does. An item
 *  deleted meanwhile, or with nothing left to do, is passed over. */
function work(id: PracticeItemId): void {
  const item = db().items.find((i) => i.id === id)
  if (!item?.work) return
  const body = item.body
  item.work = undefined
  if (body.type === 'import') {
    readChapter(item)
    return
  }
  if (body.type === 'card') {
    prepareCard(body)
  } else if (body.type === 'gaps') {
    body.parts = roundFor(body.about)
    body.phase = 'ready'
    item.unseen = true
  } else if (body.phase === 'marking') {
    markCase(item)
    item.unseen = true
  } else {
    writeCase(item)
    item.unseen = true
  }
  touch(item)
  announce('practiceItem', 'updated', id)
}

/** A chapter becomes cards that wait to be begun, or a case, and the import
 *  itself goes. */
function readChapter(item: PracticeItem): void {
  if (item.body.type !== 'import') return
  const { label, make } = item.body
  const topicId = item.topicId ?? null
  const origin: PracticeOrigin = { type: 'imported', from: label }
  const made =
    make === 'cards'
      ? [
          'The idea the chapter opens with, and what it replaces.',
          'The one condition under which its method does not work.',
          'What the worked example shows that the definition does not.',
        ].map((statement) =>
          makeItem(topicId, origin, {
            type: 'card',
            ...newCard(`${label}: ${statement}`, 'waiting'),
          }),
        )
      : [
          makeItem(topicId, origin, {
            type: 'case',
            ...emptyCase('decide', label),
          }),
        ]
  for (const one of made) {
    if (one.body.type === 'case') writeCase(one)
    db().items.push(one)
    announce('practiceItem', 'created', one.id)
  }
  removeItem(item.id)
  announce('practiceItem', 'deleted', item.id)
}

function emptyCase(mode: PracticeCaseMode, about: string): PracticeCase {
  return {
    mode,
    phase: 'preparing',
    about,
    title: '',
    role: '',
    brief: { text: '' },
    guide: { text: '' },
    judgedOn: [],
    turns: [],
  }
}

// ── The seed ────────────────────────────────────────────────────────────

function topic(
  id: string,
  name: string,
  aim: string,
  skills: string[],
  more: Partial<PracticeTopic> = {},
): PracticeTopic {
  return {
    id: `practice-topic-${id}`,
    name,
    aim,
    skills,
    notes: '',
    paused: false,
    createdAt: ago(60),
    updatedAt: ago(3),
    ...more,
  }
}

interface SeedCard {
  id: string
  topic: string | null
  statement: string
  state?: PracticeCardState
  /** Days since it was last asked, its stability in days, and when it is due
   *  from today. Absent for a card never asked. */
  memory?: [number, number, number]
  misses?: number
  age?: number
  ask?: [string, string][]
  passage?: string
  source?: PracticeSource
  origin?: PracticeOrigin
}

function seedCard(today: string, card: SeedCard): PracticeItem {
  const body = newCard(card.statement, card.state ?? 'learning')
  body.misses = card.misses ?? 0
  body.passage = card.passage
  body.source = card.source
  body.questions = (card.ask ?? []).map(([ask, answer], i) => ({
    rung: RUNG_ORDER[i]!,
    ask: { text: ask },
    answer: { text: answer },
    mistakes: [],
  }))
  if (card.memory) {
    const [since, stability, dueIn] = card.memory
    body.memory = {
      stability,
      difficulty: 5,
      due: addDays(today, dueIn),
      last: addDays(today, -since),
    }
    body.log = [
      {
        on: addDays(today, -since),
        rung: rungOf(body),
        grade: body.misses > 0 ? 'missed' : 'gotIt',
      },
    ]
  }
  return makeItem(
    card.topic ? `practice-topic-${card.topic}` : null,
    card.origin ?? { type: 'written' },
    { type: 'card', ...body },
    `practice-${card.id}`,
    ago(card.age ?? 20),
  )
}

/** The page drawn for one card, and the document another was kept from, as
 *  files in the folder. */
function seedFiles() {
  const page = mockTextFile(
    'How a future is cancelled.html',
    `<!doctype html><meta charset="utf-8"><title>Cancelling a future</title>
<body style="font:16px system-ui;margin:16px">
<h2>A future is cancelled by dropping it</h2>
<ol><li>It runs until an await that is not ready.</li><li>It returns Pending and waits to be polled.</li>
<li>If it is dropped there, nothing after that await ever runs.</li></ol>`,
    'Assistant/Practice',
    'assistant',
  )
  const book = mockTextFile(
    'Async Rust, chapter 2.md',
    '# Futures are lazy\n\nA future does nothing until something polls it. Calling an async function builds the future and runs none of its body.\n',
    'Documents/Books',
    'files',
  )
  return { page: page.id, book: book.id }
}

function rustCards(today: string, files: { page: string; book: string }): PracticeItem[] {
  const cancel = seedCard(today, {
    id: 'rust-cancel',
    topic: 'rust',
    statement: 'Dropping a future cancels it at the await where it stood.',
    memory: [5, 3, -2],
    ask: [
      [
        'What happens to an async task when its future is dropped?',
        'It is cancelled at the await where it was waiting. Its locals are dropped, and nothing after that await runs.',
      ],
      [
        'Why is there no separate cancel method on a future?',
        'A future only makes progress when polled, so not polling it again and dropping it is all that cancelling needs.',
      ],
      [
        'A request handler writes a row and then awaits sending a receipt. The client hangs up. What can go wrong?',
        'The handler may be dropped between the two, leaving the row written and no receipt. Move the pair onto its own task, or make sending repeatable.',
      ],
    ],
  })
  const answer = cardBody(cancel).questions
  const picture: PracticeContent['media'] = [
    {
      fileId: files.page,
      kind: 'page',
      alt: 'Three steps: a future runs to an await, waits to be polled, and is dropped there.',
    },
  ]
  for (const question of answer) question.answer.media = picture

  return [
    cancel,
    seedCard(today, {
      id: 'rust-lock',
      topic: 'rust',
      statement:
        'A future holding a lock guard keeps the lock for as long as the future is not resumed or dropped.',
      memory: [1, 0.5, 0],
      misses: 3,
      ask: [
        [
          'Why can a future that is never polled again still hold a lock?',
          'The guard is a value inside the future. It is released only when it is dropped, which happens when the future resumes past it or is dropped itself.',
        ],
      ],
    }),
    seedCard(today, {
      id: 'rust-lazy',
      topic: 'rust',
      statement: 'A future does nothing until it is polled.',
      memory: [8, 12, 4],
      passage:
        'A future does nothing until something polls it. Calling an async function builds the future and runs none of its body.',
      origin: { type: 'kept' },
      source: {
        label: 'Async Rust, chapter 2',
        link: { type: 'file', id: files.book, block: 1 },
      },
      ask: [
        [
          'What does calling an async function run?',
          'None of its body. It returns a future, which runs only when polled.',
        ],
        [
          'Why does forgetting .await mean the work silently does not happen?',
          'The call only built a future. Nothing polled it, so none of its body ran.',
        ],
      ],
    }),
    seedCard(today, {
      id: 'rust-send',
      topic: 'rust',
      statement:
        'A future spawned on a multi-threaded runtime must be Send, because any worker may resume it.',
      memory: [90, 90, 0],
      age: 200,
      ask: [
        [
          'Why must a spawned future be Send?',
          'A worker thread other than the first may poll it next.',
        ],
        [
          'Why does holding an Rc across an await make a future not Send?',
          'Everything live across an await is stored in the future, and Rc is not Send.',
        ],
        [
          'A spawn fails to compile because of a MutexGuard held across an await. How do you fix it?',
          'End the guard’s scope before the await, or use an async mutex if the lock has to span it.',
        ],
      ],
    }),
    seedCard(today, {
      id: 'rust-pin',
      topic: 'rust',
      statement: 'Pin promises that a value will not move again unless its type is Unpin.',
      state: 'stuck',
      memory: [2, 0.5, -1],
      misses: 4,
      ask: [
        [
          'What does Pin<&mut T> promise?',
          'That T will not be moved again before it is dropped, unless T is Unpin.',
        ],
      ],
    }),
    seedCard(today, {
      id: 'rust-select',
      topic: 'rust',
      statement: 'tokio::select! drops the branches that did not finish first.',
      state: 'waiting',
      age: 6,
    }),
    seedCard(today, {
      id: 'rust-blocking',
      topic: 'rust',
      statement: 'spawn_blocking moves blocking work off the runtime’s async worker threads.',
      state: 'waiting',
      age: 6,
    }),
    seedCard(today, {
      id: 'rust-join',
      topic: 'rust',
      statement: 'Dropping a JoinHandle detaches the task; it does not stop it.',
      state: 'waiting',
      age: 6,
    }),
    seedCard(today, {
      id: 'rust-async-fn',
      topic: 'rust',
      statement: 'An async fn returns a future in place of its result.',
      state: 'retired',
      memory: [30, 120, 90],
      age: 120,
    }),
    seedCard(today, {
      id: 'rust-waker',
      topic: 'rust',
      statement: 'A waker is how a future asks to be polled again.',
      age: 2,
      ask: [
        [
          'A future returns Pending. How does the runtime learn that it is worth polling again?',
          'The future keeps the waker from its context and calls wake when what it waits for is ready.',
        ],
      ],
    }),
  ]
}

function vocabularyCards(today: string): PracticeItem[] {
  const words: [string, string, string, [number, number, number]?][] = [
    ['laconic', 'Laconic: using very few words.', 'Using very few words.', [4, 4, 0]],
    [
      'perfunctory',
      'Perfunctory: done as a duty, with little care or interest.',
      'Done out of duty, with little care.',
      [12, 30, 18],
    ],
    [
      'equivocate',
      'Equivocate: to use vague words so as not to commit yourself.',
      'To speak vaguely on purpose, to avoid committing to a view.',
      [6, 9, 3],
    ],
    [
      'sanguine',
      'Sanguine: hopeful, especially when things look bad.',
      'Optimistic in a difficult situation.',
      [20, 45, 25],
    ],
    ['inimical', 'Inimical: harmful or unfriendly to something.', 'Harmful or hostile to it.'],
  ]
  return words.map(([word, statement, answer, memory]) =>
    seedCard(today, {
      id: `word-${word}`,
      topic: 'words',
      statement,
      memory,
      age: memory ? 40 : 1,
      ask: [[`What does “${word}” mean?`, answer]],
    }),
  )
}

function musicCards(today: string): PracticeItem[] {
  return [
    seedCard(today, {
      id: 'music-relative',
      topic: 'music',
      statement: 'A major key and its relative minor share a key signature.',
      memory: [15, 21, -1],
      ask: [
        [
          'What is the relative minor of C major, and what do they share?',
          'A minor. They share a key signature, with no sharps or flats.',
        ],
      ],
    }),
    seedCard(today, {
      id: 'music-tritone',
      topic: 'music',
      statement: 'A dominant seventh chord contains a tritone between its third and seventh.',
      memory: [10, 14, 4],
      ask: [
        ['Which two notes of a G7 chord make a tritone?', 'B and F, its third and its seventh.'],
      ],
    }),
  ]
}

function unsortedCards(today: string): PracticeItem[] {
  return [
    seedCard(today, {
      id: 'loose-fence',
      topic: null,
      statement: 'Do not remove a fence until you know why it was put up.',
      memory: [9, 16, 7],
      origin: { type: 'kept' },
      source: {
        label: 'Chesterton’s fence',
        link: { type: 'web', url: 'https://en.wikipedia.org/wiki/G._K._Chesterton' },
      },
    }),
    seedCard(today, {
      id: 'loose-mean',
      topic: null,
      statement:
        'An unusually good or bad result is likely to be followed by one nearer the average, whatever you do about it.',
      memory: [3, 8, 5],
    }),
  ]
}

function offerCase(): PracticeItem {
  const facts: PracticeFact[] = [
    { ...fact('Runway and money in the bank', 'Nine months at today’s spending.'), revealed: true },
    {
      ...fact('Anyone else bidding', 'One other company asked for a meeting and then went quiet.'),
      revealed: true,
    },
    {
      ...fact(
        'What happens to the team after the sale',
        'The buyer guarantees roles for one year.',
      ),
      revealed: true,
    },
    fact(
      'Founder and investor wishes',
      'Your co-founder wants to sell. The lead investor does not.',
    ),
    fact('Churn and growth of revenue', 'Revenue grew 4% last month; a year ago it grew 11%.'),
    fact('When the offer expires', 'It lapses in twelve days and may be extended once.'),
  ]
  const item = makeItem(
    'practice-topic-decisions',
    { type: 'prepared' },
    {
      type: 'case',
      ...emptyCase('decide', 'an offer to buy the company'),
      phase: 'open',
      title: 'The acquisition offer',
      role: 'You are the CTO of a company of forty people.',
      brief: {
        text: 'A larger company has offered to buy yours for about three times this year’s revenue. The chief executive is on leave for a week and has asked you to come back with a recommendation: take it, turn it down, or ask for something else.',
      },
      facts,
      guide: {
        text: 'Ask about runway, growth, the other bidder and who has a veto before weighing the price. Selling cannot be undone; turning it down can sometimes be revisited.',
      },
      judgedOn: [
        'Asks for what would change the answer',
        'Weighs more than two options',
        'Says what would change their mind',
        'Knows what can be undone and what cannot',
      ],
    },
    'practice-case-offer',
    ago(4, 11),
  )
  const asked: [string, number][] = [
    ['What is our runway?', 0],
    ['Is anybody else bidding?', 1],
    ['What happens to the team?', 2],
    ['What does the buyer’s board think of the deal?', -1],
  ]
  caseBody(item).turns = asked.flatMap(([text, at], i): PracticeTurn[] => [
    { who: 'me', text, at: ago(4 - i, 12) },
    at < 0
      ? { who: 'them', text: CASE_IS_SILENT, at: ago(4 - i, 12) }
      : { who: 'them', text: '', facts: [at], at: ago(4 - i, 12) },
  ])
  item.updatedAt = ago(1, 18)
  return item
}

function contractCase(): PracticeItem {
  const item = makeItem(
    'practice-topic-decisions',
    { type: 'prepared' },
    {
      type: 'case',
      ...emptyCase('decide', 'a customer who costs more than they pay'),
      phase: 'done',
      title: 'Letting the contract go',
      role: 'You run operations for a small design studio.',
      brief: {
        text: 'Your largest customer pays a third of the bills and takes more than half of everybody’s time. Their contract is up for renewal on Friday.',
      },
      facts: [
        {
          ...fact('Profit on the contract', 'After salaries it loses a little every month.'),
          revealed: true,
        },
        {
          ...fact('Other work waiting', 'Two smaller clients asked for more and were turned away.'),
          revealed: true,
        },
        {
          ...fact('Notice period', 'Either side may leave with three months’ notice.'),
          revealed: false,
        },
      ],
      guide: {
        text: 'The strong answer sees a third option: renew at a price and scope that pays for itself, with the notice period as the way out.',
      },
      judgedOn: [
        'Asks for what would change the answer',
        'Weighs more than two options',
        'Says what would change their mind',
        'Knows what can be undone and what cannot',
      ],
      turns: [
        { who: 'me', text: 'Do we make money on this contract?', at: ago(12) },
        { who: 'them', text: '', facts: [0], at: ago(12) },
        { who: 'me', text: 'Is there other work we could be doing instead?', at: ago(12) },
        { who: 'them', text: '', facts: [1], at: ago(12) },
      ],
      answer:
        'I would not renew. It loses money and it is crowding out work that pays. We can tell them now so they have time to move.',
      result: {
        summary:
          'You found the two facts that matter most and drew a clear line from them. You treated it as renew or leave, and did not ask how hard either would be to reverse.',
        marks: [
          {
            on: 'Asks for what would change the answer',
            shown: 'shown',
            quote: 'Do we make money on this contract?',
            struck: false,
          },
          {
            on: 'Weighs more than two options',
            shown: 'notShown',
            stronger:
              'Put a third choice on the table: renew for three months at a price that pays for itself.',
            struck: false,
          },
          {
            on: 'Says what would change their mind',
            shown: 'notShown',
            stronger:
              '“If they accept a rate that covers the work, I would keep them.” One sentence is enough.',
            struck: false,
          },
          { on: 'Knows what can be undone and what cannot', shown: 'notTested', struck: false },
        ],
        counter:
          'A third of the income is leaving, and the two clients you turned away may not still be waiting. Losing a little each month is survivable for longer than losing a third at once.',
        bySelf: false,
        at: ago(11),
      },
    },
    'practice-case-contract',
    ago(14),
  )
  item.offers = [
    offer(
      'Before choosing between two options, look for a third that changes the terms.',
      'What should you look for before choosing between two options?',
    ),
    {
      ...offer(
        'Say what would change your mind at the moment you decide, not afterwards.',
        'When should you say what would change your mind?',
      ),
      taken: true,
    },
  ]
  item.updatedAt = ago(11)
  return item
}

function deadlineCase(): PracticeItem {
  return makeItem(
    'practice-topic-talk',
    { type: 'prepared' },
    {
      type: 'case',
      ...emptyCase('talk', 'telling somebody a date will slip'),
      phase: 'ready',
      title: 'Moving the deadline',
      role: 'You lead the team building a new booking system.',
      brief: {
        text: 'The system will be three weeks late. Dana, who runs the front desk, has planned the switch around the old date and trained two new people for it. You have asked for twenty minutes.',
      },
      counterpart: {
        name: 'Dana',
        who: 'Runs the front desk. Direct, and tired of being told late.',
        wants: 'Not to be the one who has to explain it to her staff without warning.',
        hides: 'One of the new hires leaves if the switch slips into the busy month.',
      },
      guide: {
        text: 'Say the date has moved in the first two sentences. Ask what the change costs her before offering anything.',
      },
      judgedOn: [
        'Says the point early and plainly',
        'Finds out what the other person needs',
        'Stays steady when it gets tense',
        'Ends with something agreed',
      ],
    },
    'practice-case-deadline',
    ago(2),
  )
}

function seed(): Db {
  const today = todayIso()
  const files = seedFiles()
  const topics = [
    topic(
      'decisions',
      'Decisions',
      'Decide well when the facts are incomplete and both choices cost something.',
      [
        'Asks for what would change the answer',
        'Weighs more than two options',
        'Says what would change their mind',
        'Knows what can be undone and what cannot',
      ],
      { notes: '- Tends to treat a choice as two options when there is a third.' },
    ),
    topic(
      'talk',
      'Hard conversations',
      'Say the difficult thing clearly, and leave the other person heard.',
      [
        'Says the point early and plainly',
        'Finds out what the other person needs',
        'Stays steady when it gets tense',
        'Ends with something agreed',
      ],
    ),
    topic(
      'rust',
      'Rust async',
      'Read and write async code knowing what runs, when, and what is dropped.',
      [],
    ),
    topic(
      'words',
      'Vocabulary',
      'Use the exact word when speaking and writing, not only recognise it.',
      [],
    ),
    topic(
      'music',
      'Music theory',
      'Know why a piece sounds the way it does, and say it in the right words.',
      [],
      { paused: true },
    ),
  ]

  const writing = makeItem(
    'practice-topic-rust',
    { type: 'prepared' },
    { type: 'gaps', phase: 'preparing', about: 'Streams and backpressure', parts: [] },
    'practice-gaps-streams',
    ago(0, 8),
  )
  writing.work = 'prepare'

  const answered: PracticeGrade[] = ['gotIt', 'gotIt', 'partly', 'missed', 'partly']
  const parts = musicParts()
  parts
    .flatMap((p) => p.questions)
    .forEach((q, i) => {
      if (answered[i]) q.grade = answered[i]
      if (answered[i] === 'missed') q.said = 'I am not sure.'
    })
  const round = makeItem(
    'practice-topic-music',
    { type: 'prepared' },
    { type: 'gaps', phase: 'done', about: 'Intervals and cadences', parts },
    'practice-gaps-music',
    ago(25),
  )
  round.offers = parts[1]!.questions
    .filter((q) => q.grade !== 'gotIt')
    .map((q) => ({ statement: q.statement, question: q.question, taken: false }))

  const items = [
    ...rustCards(today, files),
    ...vocabularyCards(today),
    ...musicCards(today),
    ...unsortedCards(today),
    offerCase(),
    contractCase(),
    deadlineCase(),
    writing,
    round,
  ]
  for (const item of items) {
    for (const id of fileIds(item)) {
      mockFileUsed(id, {
        owner: { kind: 'practiceItem', id: item.id },
        title: titleOf(item),
        when: item.createdAt,
      })
    }
  }
  return { topics, items, counter: 100 }
}

/** The files a card points at. */
function fileIds(item: PracticeItem): string[] {
  if (item.body.type !== 'card') return []
  const ids = item.body.questions.flatMap((q) => (q.answer.media ?? []).map((m) => m.fileId))
  const link = item.body.source?.link
  if (link?.type === 'file') ids.push(link.id)
  return [...new Set(ids)]
}

// ── The commands ────────────────────────────────────────────────────────

/** Every command this file answers, all wanting the vault open. */
export const MOCK_PRACTICE_COMMANDS: ReadonlySet<string> = new Set([
  'practice_home',
  'list_practice_topics',
  'new_practice_topic',
  'save_practice_topic',
  'delete_practice_topic',
  'list_practice_items',
  'practice_item',
  'delete_practice_items',
  'move_practice_items',
  'retry_practice_item',
  'seen_practice_item',
  'practice_session',
  'keep_practice_card',
  'save_practice_card',
  'split_practice_card',
  'set_practice_card_state',
  'check_practice_answer',
  'answer_practice_card',
  'ask_about_practice_card',
  'take_practice_offers',
  'find_practice_gaps',
  'answer_practice_gap',
  'finish_practice_gaps',
  'new_practice_case',
  'try_practice_case_again',
  'say_in_practice_case',
  'finish_practice_case',
  'mark_practice_case_yourself',
  'set_practice_mark',
  'ask_about_practice_case',
  'import_practice_chapter',
  'import_practice_text',
])

/** A new topic's id, which the person has not yet saved. */
function mintTopic(): PracticeTopic {
  const now = nowIso()
  return {
    id: newId('topic'),
    name: '',
    aim: '',
    skills: [],
    notes: '',
    paused: false,
    createdAt: now,
    updatedAt: now,
  }
}

function saveTopic(input: PracticeTopic): PracticeTopic {
  if (!str(input.name).trim()) throw invalid('a topic needs a name')
  if (input.skills.length > MAX_SKILLS) {
    throw invalid(`a topic may have at most ${MAX_SKILLS} skills`)
  }
  if (input.skills.some((s) => !s.trim())) throw invalid('a skill needs a name')
  const saved = { ...wire(input), updatedAt: nowIso() }
  const { topics } = db()
  const at = topics.findIndex((t) => t.id === saved.id)
  if (at >= 0) topics[at] = saved
  else topics.push(saved)
  return wire(saved)
}

/** Change one item, and answer with what the person may see of it. */
function change(id: unknown, edit: (item: PracticeItem) => void): PracticeItem {
  const item = findItem(id)
  edit(item)
  touch(item)
  return forPerson(item)
}

/** Change several; one deleted meanwhile is passed over. */
function changeEach(ids: unknown, edit: (item: PracticeItem) => void): void {
  for (const id of Array.isArray(ids) ? ids : []) {
    if (db().items.some((i) => i.id === id)) change(id, edit)
  }
}

function keepCard(args: Record<string, unknown>): PracticeItem {
  const statement = str(args.statement).trim()
  if (!statement) throw invalid('a card needs something on it')
  const source = (args.source as PracticeSource | null | undefined) ?? undefined
  const card = newCard(statement)
  card.passage = str(args.passage).trim() || undefined
  card.source = source
  if (args.question) card.questions = [wire(args.question as PracticeQuestion)]
  const topicId = str(args.topicId) || null
  if (topicId) findTopic(topicId)
  const item = makeItem(topicId, { type: source ? 'kept' : 'written' }, { type: 'card', ...card })
  db().items.push(item)
  beginCard(item)
  return forPerson(item)
}

function saveCard(args: Record<string, unknown>): PracticeItem {
  const topicId = str(args.topicId) || null
  if (topicId) findTopic(topicId)
  const statement = str(args.statement).trim()
  if (!statement) throw invalid('a card needs something on it')
  return change(args.id, (item) => {
    const card = cardBody(item)
    card.statement = statement
    if (args.questions) {
      card.questions = wire(args.questions as PracticeQuestion[]).sort(
        (a, b) => RUNG_ORDER.indexOf(a.rung) - RUNG_ORDER.indexOf(b.rung),
      )
    }
    item.topicId = topicId ?? undefined
    const waiting = card.state === 'waiting'
    if (args.restart) {
      card.memory = undefined
      card.misses = 0
      card.log = []
      card.state = 'learning'
    }
    // One that has not been begun is written for when it is.
    if (args.restart || !waiting) {
      const state = card.state
      beginCard(item)
      if (!args.restart) card.state = state
    }
  })
}

function splitCard(args: Record<string, unknown>): void {
  const whole = findItem(args.id)
  const card = cardBody(whole)
  const statements = (Array.isArray(args.statements) ? args.statements : [])
    .map((s) => str(s).trim())
    .filter(Boolean)
  if (statements.length < 2 || statements.length > 6) {
    throw invalid('split a card into between two and six others')
  }
  for (const statement of statements) {
    const part = newCard(statement)
    part.passage = card.passage
    part.source = card.source
    const item = makeItem(whole.topicId ?? null, whole.origin, { type: 'card', ...part })
    db().items.push(item)
    beginCard(item)
  }
  removeItem(whole.id)
}

/** A chapter, or cards and cases written by another program. */
function importText(args: Record<string, unknown>): { cards: number; cases: number } {
  let parsed: unknown
  try {
    parsed = JSON.parse(str(args.text))
  } catch {
    throw invalid('that is not JSON: paste a list of cards, or an object with cards and cases')
  }
  const whole = (Array.isArray(parsed) ? { cards: parsed } : (parsed ?? {})) as {
    cards?: Record<string, unknown>[]
    cases?: Record<string, unknown>[]
  }
  const topicId = str(args.topicId) || null
  const origin: PracticeOrigin = { type: 'imported', from: 'pasted text' }
  const { cards = [], cases = [] } = whole
  if (cards.length === 0 && cases.length === 0) {
    throw invalid('there are no cards or cases in that')
  }
  if ([...cards, ...cases].some((one) => typeof one !== 'object' || one === null)) {
    throw invalid('that is not a file of cards or cases')
  }
  const skills = topicId ? findTopic(topicId).skills : []
  // All of it or none of it, so everything is read before any is kept.
  const made = [
    ...cards.map((c) => {
      const answer = str(c.answer).trim()
      const card = newCard(str(c.statement).trim() || answer, 'waiting')
      if (!card.statement) throw invalid('a card needs something to remember')
      const ask = str(c.ask).trim()
      if (ask && answer) {
        const words = { ask: { text: ask }, answer: { text: answer } }
        card.questions = [{ rung: 'explain', ...words, mistakes: [] }]
      }
      return makeItem(topicId, origin, { type: 'card', ...card })
    }),
    ...cases.map((c) => {
      const [title, brief, guide] = [c.title, c.brief, c.guide].map((text) => str(text).trim())
      const own = Array.isArray(c.judgedOn) ? c.judgedOn.map(str).filter(Boolean) : []
      const judgedOn = skills.length > 0 ? skills : own
      if (!title || !brief) throw invalid('a case needs a title and a brief')
      if (!guide) throw invalid('a case needs a guide to be marked against')
      if (judgedOn.length === 0) {
        throw invalid(
          'a case needs three to five skills to be judged on, unless its topic has them',
        )
      }
      const body: PracticeCase = {
        ...emptyCase('decide', ''),
        phase: 'ready',
        title,
        role: str(c.role).trim(),
        brief: { text: brief },
        guide: { text: guide },
        judgedOn,
        facts: [],
      }
      return makeItem(topicId, origin, { type: 'case', ...body })
    }),
  ]
  db().items.push(...made)
  return { cards: cards.length, cases: cases.length }
}

/**
 * Every Practice command, by its wire name. `mock.ts` has already checked the
 * vault is unlocked; this only narrows what arrived and does the work.
 */
export function mockPractice(cmd: string, args: Record<string, unknown>): unknown {
  const today = str(args.today) || todayIso()
  switch (cmd) {
    case 'practice_home':
      return wire(home(today))
    case 'list_practice_topics':
      return wire(db().topics)
    case 'new_practice_topic':
      return mintTopic()
    case 'save_practice_topic':
      return saveTopic(args.topic as PracticeTopic)
    case 'delete_practice_topic': {
      const { id } = findTopic(args.id)
      const data = db()
      data.topics = data.topics.filter((t) => t.id !== id)
      data.items = data.items.filter((i) => i.topicId !== id)
      return undefined
    }

    case 'list_practice_items': {
      const topicId = str(args.topicId) || undefined
      return wire(
        db()
          .items.filter((i) => i.topicId === topicId)
          .sort((a, b) => a.createdAt.localeCompare(b.createdAt) || a.id.localeCompare(b.id))
          .map(rowOf),
      )
    }
    case 'practice_item':
      return forPerson(findItem(args.id))
    case 'delete_practice_items':
      for (const id of Array.isArray(args.ids) ? args.ids : []) removeItem(str(id))
      return undefined
    case 'move_practice_items': {
      const to = str(args.topicId) || undefined
      if (to) findTopic(to)
      changeEach(args.ids, (item) => (item.topicId = to))
      return undefined
    }
    case 'retry_practice_item':
      return change(args.id, (item) => {
        if (!item.failure) return
        item.failure = undefined
        item.work = phaseOf(item) === 'marking' ? 'mark' : 'prepare'
        schedule(item.id)
      })
    case 'seen_practice_item':
      change(args.id, (item) => (item.unseen = false))
      return undefined

    case 'practice_session':
      return sessionCards(str(args.topicId) || null, today)
    case 'keep_practice_card':
      return keepCard(args)
    case 'save_practice_card':
      return saveCard(args)
    case 'split_practice_card':
      splitCard(args)
      return undefined
    case 'set_practice_card_state': {
      const state = args.state as PracticeCardState
      if (state === 'stuck') throw invalid('only missing a card makes it stuck')
      changeEach(args.ids, (item) => {
        if (state === 'learning') return beginCard(item)
        cardBody(item).state = state
        item.work = undefined
      })
      return undefined
    }
    case 'check_practice_answer': {
      const said = str(args.said).trim()
      if (!said) throw invalid('there is nothing in that answer')
      reach(said)
      return check(said, guideFor(findItem(args.id), args))
    }
    case 'answer_practice_card':
      return change(args.id, (item) =>
        settle(
          cardBody(item),
          args.rung as PracticeRung,
          args.grade as PracticeGrade,
          str(args.said),
          today,
        ),
      )
    case 'ask_about_practice_card': {
      const text = str(args.text).trim()
      reach(text)
      return aboutCard(findItem(args.id), text)
    }
    case 'take_practice_offers':
      return change(args.id, (item) => {
        for (const index of Array.isArray(args.offers) ? args.offers : []) {
          const taken = item.offers?.[Number(index)]
          if (!taken || taken.taken) continue
          taken.taken = true
          const card = newCard(taken.statement, 'waiting')
          card.source = { label: '', link: { type: 'item', id: item.id } }
          if (taken.question) card.questions = [wire(taken.question)]
          const origin =
            item.origin.type === 'imported' ? item.origin : { type: 'prepared' as const }
          db().items.push(makeItem(item.topicId ?? null, origin, { type: 'card', ...card }))
        }
      })

    case 'find_practice_gaps': {
      const topicId = str(args.topicId) || null
      let about = str(args.about).trim()
      if (!about) {
        if (!topicId) throw invalid('say what to ask about')
        about = findTopic(topicId).name
      }
      const item = makeItem(
        topicId,
        { type: 'prepared' },
        { type: 'gaps', phase: 'preparing', about, parts: [] },
      )
      item.work = 'prepare'
      return addItem(item)
    }
    case 'answer_practice_gap':
      return change(args.id, (item) => {
        const gaps = gapsBody(item)
        if (gaps.phase !== 'ready' && gaps.phase !== 'open') {
          throw invalid('that round is not being asked')
        }
        const asked = gaps.parts[Number(args.part)]?.questions[Number(args.question)]
        if (!asked) throw invalid('there is no such question')
        if (asked.grade) throw invalid('that question has been answered')
        asked.said = str(args.said).trim()
        asked.grade = args.grade as PracticeGrade
        gaps.phase = 'open'
        if (!nextQuestion(gaps)) finishRound(item)
      })
    case 'finish_practice_gaps':
      return change(args.id, (item) => {
        const { phase } = gapsBody(item)
        if (phase !== 'ready' && phase !== 'open') throw invalid('there is no round to finish')
        finishRound(item)
      })

    case 'new_practice_case': {
      const topicId = str(args.topicId) || null
      const about = str(args.about).trim()
      if (!topicId && !about) throw invalid('say what it should be about')
      const item = makeItem(
        topicId,
        { type: 'prepared' },
        { type: 'case', ...emptyCase(args.mode as PracticeCaseMode, about) },
      )
      item.work = 'prepare'
      return addItem(item)
    }
    case 'try_practice_case_again': {
      const done = findItem(args.id)
      const before = caseBody(done)
      if (before.phase === 'preparing') throw invalid('that case is still being written')
      const again = wire(before)
      again.phase = 'ready'
      again.turns = []
      delete again.answer
      delete again.result
      for (const one of again.facts ?? []) one.revealed = false
      return addItem(
        makeItem(
          done.topicId ?? null,
          done.origin.type === 'imported' ? done.origin : { type: 'again', item: done.id },
          { type: 'case', ...again },
        ),
      )
    }
    case 'say_in_practice_case': {
      const text = str(args.text).trim()
      if (!text) throw invalid('there is nothing to say')
      reach(text)
      return change(args.id, (item) => {
        const body = caseBody(item)
        if (body.phase !== 'ready' && body.phase !== 'open') {
          throw invalid('that case is not open')
        }
        exchange(body, text)
      })
    }
    case 'finish_practice_case':
      return change(args.id, (item) => {
        const body = caseBody(item)
        if (body.phase !== 'ready' && body.phase !== 'open') {
          throw invalid('that case is not open')
        }
        const answer = str(args.answer).trim()
        if (body.mode === 'decide') {
          if (!answer) throw invalid('say what you would do, and why')
          body.answer = answer
        } else if (body.turns.length === 0) {
          throw invalid('there is nothing to mark yet')
        }
        body.phase = 'marking'
        item.work = 'mark'
        item.failure = undefined
        schedule(item.id)
      })
    case 'mark_practice_case_yourself':
      return change(args.id, (item) => {
        const body = caseBody(item)
        if (body.phase !== 'marking') throw invalid('finish the case before you mark it')
        body.result = {
          summary: '',
          marks: body.judgedOn.map((on) => ({ on, shown: 'notTested', struck: false })),
          bySelf: true,
          at: nowIso(),
        }
        body.phase = 'done'
        item.work = undefined
        item.failure = undefined
      })
    case 'set_practice_mark':
      return change(args.id, (item) => {
        const mark = caseBody(item).result?.marks[Number(args.mark)]
        if (!mark) throw invalid('there is no such mark')
        if (typeof args.struck === 'boolean') mark.struck = args.struck
        if (args.shown) mark.shown = args.shown as PracticeMarkShown
      })
    case 'ask_about_practice_case': {
      const text = str(args.text).trim()
      if (!text) throw invalid('there is nothing to ask')
      reach(text)
      return change(args.id, (item) => {
        const result = caseBody(item).result
        if (!result) throw invalid('that case has not been marked')
        const at = nowIso()
        result.after = [
          ...(result.after ?? []),
          { who: 'me', text, at },
          {
            who: 'them',
            text: 'The mark rests on what you said, not on what you chose. If you meant more than the words show, strike it.',
            at,
          },
        ]
      })
    }

    case 'import_practice_chapter': {
      const label = str(args.label).trim()
      const item = makeItem(
        str(args.topicId) || null,
        { type: 'imported', from: label },
        {
          type: 'import',
          fileId: str(args.fileId),
          section: typeof args.section === 'number' ? args.section : null,
          label,
          make: args.make as PracticeImportMakes,
        },
      )
      item.work = 'prepare'
      return addItem(item)
    }
    case 'import_practice_text':
      return importText(args)

    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}
