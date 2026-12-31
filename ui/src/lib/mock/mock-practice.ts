// Seed practice for the mock backend, and the one function `mock.ts` hands
// every Practice command to.
//
// One person's Practice: decisions with a case half asked and another already
// marked, a conversation that has to be had, a language they are learning to
// write (Rust's async half), a few words, Spanish from a deck with a daily
// pace, sets of cards at each stage, and music theory set aside for now.
// Between them the cards are in every state a card can be in, so that the
// page, a topic's page, a session, a case and a result can all be seen with
// no vault and no model.
//
// The rules are the core's (`jatayu_core::practice`), imitated simply. A
// session is five cards with at most two never asked, or twenty when a topic
// with a pace has some in it; four misses in a row (eight for a card asked as
// it is) make a card stuck; two misses stop a part of a round; a case keeps the
// guide, the facts nobody asked about and what the other side hides until it
// has been marked. When a card comes back is not FSRS here: a next date from
// the grade is enough to show every state.
//
// What the real service does in the background is played with short timers: a
// card gets its questions, a case is written, a round is written and a chapter
// is read about a second after being asked for, and a finished case is marked
// a second later. A set of cards is planned in a few seconds and written in
// steps, and a deck goes in over a few more. Each is announced as a change, so the page reads again. What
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
  PracticeAdded,
  PracticeBody,
  PracticeCard,
  PracticeCardCounts,
  PracticeCardOffer,
  PracticeCardState,
  PracticeCase,
  PracticeCaseMode,
  PracticeCheck,
  PracticeContent,
  PracticeDeckChoice,
  PracticeDeckPreview,
  PracticeDeckProgress,
  PracticeDeckSource,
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
  PracticePace,
  PracticeQuestion,
  PracticeRecheck,
  PracticeRow,
  PracticeRung,
  PracticeSessionCard,
  PracticeSessionPlan,
  PracticeSet,
  PracticeSetCard,
  PracticeSetFrom,
  PracticeSetLine,
  PracticeSetPart,
  PracticeSetStage,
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
const STUCK_AFTER_AS_IS = 8
/** A session with cards of a topic that has a pace in it. */
const PACED_CARDS = 20
/** A card that lasts this many days is known. */
const KNOWN_DAYS = 21
const AHEAD_DAYS = 14
/** Misses that stop a part of a round. */
const STOP_AFTER = 2
const MAX_LOG = 20
const SECONDS_A_CARD = 45
const SECONDS_A_FLIP = 12
const MAX_SKILLS = 8

/** How long the work a model would do takes here. */
const WRITE_MS = 1_000
/** And one step of a set, or of a deck on its way in. */
const SET_MS = 1_500
const DECK_MS = 300

const CASE_IS_SILENT = 'The case does not say.'

interface Db {
  topics: PracticeTopic[]
  items: PracticeItem[]
  counter: number
  /** Decks on their way in, by job. */
  jobs: Map<string, PracticeDeckProgress>
  /** Topics that were made for what came in, by batch, so that Undo can take
   *  them out again. */
  made: Map<string, PracticeTopicId>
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

/** `days` ago, at `hour` in the person's own time. Before that hour, today's is
 *  a minute ago: nothing here is made later than now. */
function ago(days: number, hour = 9): string {
  const at = new Date()
  at.setDate(at.getDate() - days)
  at.setHours(hour, 0, 0, 0)
  return new Date(Math.min(at.getTime(), Date.now() - 60_000)).toISOString()
}

function str(v: unknown): string {
  return typeof v === 'string' ? v : ''
}

function invalid(message: string): VaultError {
  return new VaultError('invalid', message)
}

function newId(kind: 'topic' | 'item' | 'batch'): string {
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

function setBody(item: PracticeItem): PracticeSet {
  if (item.body.type !== 'set') throw invalid('that is not a set of cards')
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
  if (!card.asIs && card.questions.length < RUNG_ORDER.length) {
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
  if (card.misses >= (card.asIs ? STUCK_AFTER_AS_IS : STUCK_AFTER)) card.state = 'stuck'
  const line =
    said
      .split('\n')
      .map((l) => l.trim())
      .find(Boolean) ?? ''
  card.log = [...card.log, { on: today, rung, grade, said: line.slice(0, 300) }].slice(-MAX_LOG)
}

/** The cards that share a day: one topic with a pace, or all the others. */
interface Pile {
  pace: PracticePace | null
  due: PracticeItem[]
  fresh: PracticeItem[]
  /** Asked today already, and how many of those for the first time. */
  answered: number
  begun: number
}

/** One list of several, each spread evenly through it and in its own order. */
function spread(lists: PracticeItem[][]): PracticeItem[] {
  return lists
    .flatMap((list) => list.map((item, n) => ({ item, at: (n + 0.5) / list.length })))
    .sort((a, b) => a.at - b.at)
    .map((placed) => placed.item)
}

/** What of a pile there is to ask today. */
function dayOf(pile: Pile, full: boolean, met: Set<string>, today: string) {
  const { pace } = pile
  const room = pace ? Math.max(0, pace.mostADay - pile.answered) : Infinity
  const newRoom = pace ? Math.max(0, pace.newADay - pile.begun) : full ? 0 : NEW_CARDS
  const overdue = (item: PracticeItem): number => {
    const memory = cardBody(item).memory!
    return daysApart(memory.last, today) / memory.stability
  }
  // The likeliest to have been forgotten first.
  pile.due.sort((a, b) => overdue(b) - overdue(a) || a.id.localeCompare(b.id))
  pile.fresh.sort((a, b) => a.createdAt.localeCompare(b.createdAt) || a.id.localeCompare(b.id))
  // Two cards of one note give each other away: one of them a day.
  const take = (from: PracticeItem[], most: number): PracticeItem[] => {
    const taken: PracticeItem[] = []
    for (const item of from) {
      if (taken.length >= most) break
      const note = cardBody(item).batch?.note
      if (note && met.has(note)) continue
      if (note) met.add(note)
      taken.push(item)
    }
    return taken
  }
  let due = take(pile.due, Infinity)
  // The other way round for a day that cannot hold them all.
  const behind = due.length > room
  if (behind) due = due.reverse().slice(0, room)
  const fresh = take(pile.fresh, Math.min(newRoom, room - due.length))
  return {
    cards: pace ? spread([due, fresh]) : [...due, ...fresh],
    full: pile.fresh.length > 0 && (pace ? behind : full),
  }
}

/** The next session, and all there is of today. `only` keeps it to one topic,
 *  which may be a paused one. */
function queue(only: PracticeTopicId | null, today: string) {
  const topics = new Map(db().topics.map((t) => [t.id, t]))
  const topicOf = (item: PracticeItem) => topics.get(item.topicId ?? '')
  const piles = new Map<string, Pile>()
  const pileOf = (key: string, pace: PracticePace | null): Pile => {
    const pile = piles.get(key) ?? { pace, due: [], fresh: [], answered: 0, begun: 0 }
    piles.set(key, pile)
    return pile
  }
  pileOf('', null)
  const met = new Set<string>()
  // Over everything that is going, and not only the topic asked for.
  let dueInAll = 0
  for (const item of db().items) {
    if (item.body.type !== 'card') continue
    const card = item.body
    const topic = topicOf(item)
    const going = !topic?.paused
    const wanted = only ? item.topicId === only : going
    if (!going && !wanted) continue
    const answered = card.log.at(-1)?.on === today
    if (answered && card.batch?.note) met.add(card.batch.note)
    const due = card.state === 'learning' && !!card.memory && card.memory.due <= today
    const pace = topic?.pace ?? null
    if (due && !pace) dueInAll++
    if (!wanted) continue
    const pile = pileOf(pace ? topic!.id : '', pace)
    if (answered) pile.answered++
    if (answered && !card.batch?.asked && card.log.length === 1) pile.begun++
    if (card.state !== 'learning') continue
    if (due) pile.due.push(item)
    else if (!card.memory) pile.fresh.push(item)
  }
  const due = [...piles.values()].reduce((sum, pile) => sum + pile.due.length, 0)
  const full = dueInAll >= FULL
  const days = [...piles.entries()]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([, pile]) => dayOf(pile, full, met, today))
  const size = days.slice(1).some((day) => day.cards.length > 0) ? PACED_CARDS : CARDS
  // Each gives as much of the session as it has of the day.
  const cards = spread(days.map((day) => day.cards))
  const next = cards.slice(0, size)
  const minutes = (list: PracticeItem[]) =>
    Math.ceil(
      list.reduce((s, i) => s + (topicOf(i)?.flip ? SECONDS_A_FLIP : SECONDS_A_CARD), 0) / 60,
    )
  const plan: PracticeSessionPlan = {
    cards: next.length,
    minutes: minutes(next),
    due,
    // One topic's can wait while another begins its own.
    full: days.some((day) => day.full) && cards.every((item) => cardBody(item).memory),
    left: cards.length,
    minutesLeft: minutes(cards),
  }
  return { next, plan }
}

/** In how many days each grade would bring a card back. */
function daysFor(card: PracticeCard, today: string): [number, number, number] {
  const days = (grade: PracticeGrade) => {
    const copy: PracticeCard = { ...card, state: 'learning', log: [] }
    settle(copy, rungOf(card), grade, '', today)
    return daysApart(today, copy.memory!.due)
  }
  return [days('missed'), days('partly'), days('gotIt')]
}

function sessionCards(only: PracticeTopicId | null, today: string): PracticeSessionCard[] {
  return queue(only, today).next.map((item) => {
    const topic = db().topics.find((t) => t.id === item.topicId)
    return {
      item: wire(item),
      question: wire(questionOf(cardBody(item))),
      topic: topic?.name ?? null,
      flip: topic?.flip ?? false,
      days: daysFor(cardBody(item), today),
    }
  })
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
    case 'set':
      return body.title?.trim() || firstLine(body.about) || 'A set of cards'
  }
}

function phaseOf(item: PracticeItem) {
  const body = item.body
  if (body.type === 'card') return null
  if (body.type === 'import') return 'preparing' as const
  if (body.type !== 'set') return body.phase
  if (body.stage === 'added') return 'done' as const
  return isWorking(body.stage) ? ('preparing' as const) : ('ready' as const)
}

function saidIn(body: PracticeBody): number {
  if (body.type === 'case') return Math.floor(body.turns.length / 2)
  if (body.type !== 'gaps') return 0
  return body.parts.flatMap((p) => p.questions).filter((q) => q.grade).length
}

function linesOf(set: PracticeSet): PracticeSetLine[] {
  return (set.parts ?? []).flatMap((part) => part.lines)
}

function rowOf(item: PracticeItem): PracticeRow {
  const card = item.body.type === 'card' ? item.body : null
  const set = item.body.type === 'set' ? item.body : null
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
    batch: card?.batch?.id ?? null,
    from: card?.source?.label || null,
    tags: card?.tags ?? [],
    stage: set?.stage ?? null,
    written: set ? linesOf(set).filter((l) => l.card).length : 0,
    planned: (set?.parts ?? []).reduce(
      (sum, p) => sum + (p.lines.length === 0 ? (p.wanted ?? 0) : p.lines.length),
      0,
    ),
    work: item.work ?? null,
    failure: item.failure ?? null,
    unseen: item.unseen,
    createdAt: item.createdAt,
    updatedAt: item.updatedAt,
  }
}

function countsOf(topicId: PracticeTopicId | undefined): PracticeCardCounts {
  const counts = { cards: 0, waiting: 0, stuck: 0, unasked: 0, known: 0 }
  for (const item of db().items) {
    if (item.topicId !== topicId || item.body.type !== 'card') continue
    const { state, memory } = item.body
    if (state === 'retired') continue
    if (state === 'waiting') counts.waiting++
    if (state === 'stuck') counts.stuck++
    counts.cards++
    if (!memory) counts.unasked++
    else if (memory.stability >= KNOWN_DAYS) counts.known++
  }
  return counts
}

/** How many cards come due on each of the next days, today first with what is
 *  overdue in it. */
function aheadOf(today: string): number[] {
  const days = Array<number>(AHEAD_DAYS).fill(0)
  const paused = new Set(
    db()
      .topics.filter((t) => t.paused)
      .map((t) => t.id),
  )
  for (const item of db().items) {
    if (item.body.type !== 'card' || item.body.state !== 'learning') continue
    const { memory } = item.body
    if (!memory || paused.has(item.topicId ?? '')) continue
    const day = Math.max(0, daysApart(today, memory.due))
    if (day < AHEAD_DAYS) days[day]!++
  }
  return days
}

function home(today: string): PracticeHome {
  const session = queue(null, today).plan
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
      today: queue(topic.id, today).plan,
      open: open.filter(
        (r) => r.topicId === topic.id && (r.phase === 'ready' || r.phase === 'open'),
      ).length,
      any: anyIn(topic.id),
    }))
  const unsortedAny = anyIn(null)
  const ahead = aheadOf(today)
  return { session, ahead, open, topics, unsorted: countsOf(undefined), unsortedAny }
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

function schedule(id: PracticeItemId, ms = WRITE_MS): void {
  setTimeout(() => work(id), ms)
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
  if (body.type === 'set') {
    advanceSet(item, body)
  } else if (body.type === 'card') {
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

// ── Sets of cards ───────────────────────────────────────────────────────

/** A model is at work on a set at this stage. */
function isWorking(stage: PracticeSetStage): boolean {
  return stage !== 'planned' && stage !== 'ready' && stage !== 'added'
}

function setAt(set: PracticeSet, stage: PracticeSetStage): void {
  if (set.stage !== stage) throw invalid('that set is not at that step any more')
}

const PART_NAMES = ['The basics', 'How it works', 'Putting it to use', 'Where people go wrong']
const LINE_ABOUT = [
  'What it is, in one sentence',
  'The word people use first, and what it means',
  'Why it matters',
  'The rule that holds most of the time',
  'The exception to that rule',
  'What it is often confused with',
  'A worked example',
  'What to check first',
  'The most common mistake',
  'How to tell that it has worked',
  'What it costs',
  'When to leave it alone',
]

function partLines(set: PracticeSet, name: string, count: number): PracticeSetLine[] {
  const about = firstLine(set.about)
  return Array.from({ length: count }, (_, i) => ({
    text: `${LINE_ABOUT[i % LINE_ABOUT.length]} (${name.toLowerCase()}${
      i < LINE_ABOUT.length ? '' : `, ${Math.floor(i / LINE_ABOUT.length) + 1}`
    }): ${about}.`,
  }))
}

/** A plan made from the words that asked for it, or the one there is with
 *  what was wished for taken out. */
function planSet(set: PracticeSet): void {
  if (set.parts?.length) {
    const unwanted = wordsOf(set.wish ?? '').filter((w) => !/^(less|more|fewer|cards?)$/.test(w))
    for (const part of set.parts) {
      part.lines = part.lines.filter(
        (line, i) =>
          line.theirs || i === 0 || !wordsOf(line.text).some((w) => unwanted.includes(w)),
      )
    }
  } else {
    const count = set.wanted ?? 18
    const of = Math.min(20, Math.max(3, Math.ceil(count / 15)))
    set.parts = Array.from({ length: of }, (_, p) => {
      const name = PART_NAMES[p] ?? `Further on, ${p - PART_NAMES.length + 1}`
      const size = Math.floor(count / of) + (p < count % of ? 1 : 0)
      return count > 100
        ? { name, wanted: size, lines: [] }
        : { name, lines: partLines(set, name, size) }
    })
    const title = firstLine(set.about).replace(/[.?!]+$/, '')
    set.title = (title.charAt(0).toUpperCase() + title.slice(1)).slice(0, 60)
    set.why = `${count} cards cover what comes up most, without padding.`
  }
  set.wish = ''
  set.stage = set.parts.some((p) => p.lines.length === 0) ? 'lines' : afterPlan(set)
}

function afterPlan(set: PracticeSet): PracticeSetStage {
  return set.straightOn ? 'write' : 'planned'
}

function writeLine(line: PracticeSetLine): PracticeSetCard {
  const opening = line.text.split(/\s+/).slice(0, 6).join(' ')
  return {
    statement: line.text,
    questions: [
      {
        rung: 'recall',
        ask: { text: `What is the point about “${opening}…”?` },
        answer: { text: line.text },
        mistakes: [],
      },
    ],
    reviewed: true,
  }
}

/** One step of a set, as the service's pass does one and leaves the work on. */
function advanceSet(item: PracticeItem, set: PracticeSet): void {
  if (set.stage === 'research') {
    set.material = [
      {
        label: `An introduction to ${firstLine(set.about)}`,
        url: 'https://example.org/introduction',
        text: `A short introduction to ${firstLine(set.about)}.`,
      },
    ]
    set.stage = 'plan'
  } else if (set.stage === 'plan') {
    planSet(set)
  } else if (set.stage === 'lines') {
    const part = set.parts?.find((p) => p.lines.length === 0)
    if (part) {
      part.lines = partLines(set, part.name, part.wanted ?? 0)
      delete part.wanted
    }
    if (!set.parts?.some((p) => p.lines.length === 0)) set.stage = afterPlan(set)
  } else if (set.stage === 'write') {
    const lines = linesOf(set)
    const todo = lines.filter((l) => !l.card)
    for (const line of todo.slice(0, Math.max(5, Math.ceil(lines.length / 4)))) {
      line.card = writeLine(line)
    }
    if (linesOf(set).every((l) => l.card)) set.stage = 'last'
  } else if (set.stage === 'last') {
    set.stage = 'ready'
  }
  if (isWorking(set.stage)) {
    item.work = 'prepare'
    schedule(item.id, SET_MS)
  } else {
    item.unseen = true
  }
}

function newSet(args: Record<string, unknown>): PracticeItem {
  const about = str(args.about).trim()
  if (!about) throw invalid('say what you want to learn')
  reach(about)
  const wanted = typeof args.wanted === 'number' ? args.wanted : null
  if (wanted !== null && (wanted < 5 || wanted > 300)) {
    throw invalid('a set may have between 5 and 300 cards')
  }
  const topicId = str(args.topicId) || null
  if (topicId) findTopic(topicId)
  const from = (args.from as PracticeSetFrom | undefined) ?? { type: 'nothing' }
  const item = makeItem(
    topicId,
    { type: 'prepared' },
    {
      type: 'set',
      about,
      known: str(args.known).trim(),
      wanted,
      from: wire(from),
      straightOn: args.straightOn === true,
      stage: from.type === 'web' ? 'research' : 'plan',
      parts: [],
      repeats: 0,
    },
  )
  item.work = 'prepare'
  db().items.push(item)
  schedule(item.id, SET_MS)
  return forPerson(item)
}

/** The plan as it was edited: a line that is new or reworded is the person's,
 *  and rests on nothing but their word. */
function savePlan(args: Record<string, unknown>): PracticeItem {
  return change(args.id, (item) => {
    const set = setBody(item)
    setAt(set, 'planned')
    const was = new Set(linesOf(set).map((l) => l.text))
    const parts = wire((args.parts as PracticeSetPart[] | undefined) ?? [])
    set.parts = parts
      .map((part) => ({
        name: part.name.trim() || 'Cards',
        covers: part.covers,
        lines: part.lines
          .map((line): PracticeSetLine => {
            const text = line.text.trim()
            const theirs = line.theirs || !was.has(text)
            return theirs
              ? { text, theirs }
              : { text, quote: line.quote, from: line.from, extra: line.extra }
          })
          .filter((line) => line.text),
      }))
      .filter((part) => part.lines.length > 0)
    set.title = str(args.title).trim()
  })
}

function moveSet(id: unknown, edit: (set: PracticeSet) => void): PracticeItem {
  return change(id, (item) => {
    const set = setBody(item)
    setAt(set, 'planned')
    edit(set)
    item.work = 'prepare'
    item.failure = undefined
    schedule(item.id, SET_MS)
  })
}

function saveSetCard(args: Record<string, unknown>): PracticeItem {
  return change(args.id, (item) => {
    const set = setBody(item)
    setAt(set, 'ready')
    const card = set.parts?.[Number(args.part)]?.lines[Number(args.line)]?.card
    if (!card) throw invalid('there is no such card in the set')
    const statement = typeof args.statement === 'string' ? args.statement.trim() : null
    if (statement === '') throw invalid('a card needs something to remember')
    if (statement !== null) card.statement = statement
    if (args.questions) card.questions = wire(args.questions as PracticeQuestion[])
    if (statement !== null || args.questions || args.leftOut === false) delete card.note
    if (typeof args.leftOut === 'boolean') card.leftOut = args.leftOut
  })
}

/** A topic made for what is coming in. */
function topicFor(batch: string, name: string, more: Partial<PracticeTopic>): PracticeTopic {
  const made = { ...mintTopic(), name, ...more }
  db().topics.push(made)
  db().made.set(batch, made.id)
  announce('practiceTopic', 'created', made.id)
  return made
}

function checkPace(pace: PracticePace | null | undefined): void {
  if (!pace) return
  if (pace.newADay < 0 || pace.newADay > 200) {
    throw invalid('a pace begins between 0 and 200 new cards a day')
  }
  if (pace.mostADay < 1 || pace.mostADay > 2_000) {
    throw invalid('a pace asks between 1 and 2,000 cards a day')
  }
}

function addSet(args: Record<string, unknown>): PracticeAdded {
  const item = findItem(args.id)
  const set = setBody(item)
  setAt(set, 'ready')
  const cards = linesOf(set).flatMap((line) =>
    line.card && !line.card.leftOut ? [{ line, card: line.card }] : [],
  )
  if (cards.length === 0) throw invalid('there are no cards to add')
  const pace = (args.pace as PracticePace | null | undefined) ?? null
  checkPace(pace)
  const to = str(args.topicId) || item.topicId || null
  const topic = to ? findTopic(to) : topicFor(item.id, titleOf(item), { aim: set.about })
  if (pace) topic.pace = wire(pace)
  const at = Date.now()
  cards.forEach(({ line, card }, n) => {
    const body: PracticeBody = {
      type: 'card',
      ...newCard(card.statement),
      passage: line.quote,
      questions: wire(card.questions),
      asIs: true,
      source: { label: titleOf(item), link: { type: 'item', id: item.id } },
      batch: { id: item.id },
    }
    const created = new Date(at + n).toISOString()
    const made = makeItem(topic.id, { type: 'prepared' }, body, newId('item'), created)
    db().items.push(made)
  })
  set.stage = 'added'
  item.topicId = topic.id
  item.unseen = false
  touch(item)
  announce('practiceItem', 'updated', item.id)
  return { topicId: topic.id, batch: item.id, added: cards.length, changed: 0 }
}

/** What came in together and is in one topic. `undo`: all of it, a topic made
 *  for it goes too, and a set is as it was before. */
function removeBatch(batch: string, undo: boolean, topicId: PracticeTopicId | null): number {
  const data = db()
  const here = (i: PracticeItem) => undo || (i.topicId ?? null) === topicId
  const gone = data.items.filter(
    (i) => i.body.type === 'card' && i.body.batch?.id === batch && here(i),
  )
  data.items = data.items.filter((i) => !gone.includes(i))
  if (undo) {
    const made = data.made.get(batch)
    const set = data.items.find((i) => i.id === batch)
    if (set?.body.type === 'set') {
      set.body.stage = 'ready'
      if (made && set.topicId === made) set.topicId = undefined
    }
    if (made && !data.items.some((i) => i.topicId === made)) {
      data.topics = data.topics.filter((t) => t.id !== made)
      announce('practiceTopic', 'deleted', made)
    }
    data.made.delete(batch)
  }
  if (gone[0]) announce('practiceItem', 'deleted', gone[0].id)
  return gone.length
}

/** What the Deep model would say: a card that claims always or never is put
 *  less flatly, and any other stands. */
function recheck(id: unknown): PracticeRecheck {
  const card = cardBody(findItem(id))
  reach(card.statement)
  if (!/\b(always|never)\b/i.test(card.statement)) {
    return {
      stands: true,
      why: 'It is right as it is, and says no more than it can stand behind.',
      statement: '',
      questions: [],
    }
  }
  const soften = (text: string) =>
    text.replace(/\balways\b/gi, 'usually').replace(/\bnever\b/gi, 'rarely')
  return {
    stands: false,
    why: 'It is put too strongly: there are cases where it does not hold.',
    statement: soften(card.statement),
    questions: card.questions.map((q) => ({
      ...wire(q),
      answer: { ...wire(q.answer), text: soften(q.answer.text) },
    })),
  }
}

// ── Decks from elsewhere ────────────────────────────────────────────────

interface DeckCard {
  front: string
  back: string
  tags: string[]
  note: string
  ord: number
}

/** The made-up deck's Spanish: words and phrases, both ways round, and
 *  regular verbs with their present tense. */
const SPANISH_WORDS: [string, string, string][] = [
  ['la manzana', 'apple', 'food'],
  ['el pan', 'bread', 'food'],
  ['el agua', 'water', 'food'],
  ['la leche', 'milk', 'food'],
  ['el queso', 'cheese', 'food'],
  ['el huevo', 'egg', 'food'],
  ['la cuenta', 'the bill', 'food'],
  ['el desayuno', 'breakfast', 'food'],
  ['la cena', 'dinner', 'food'],
  ['el pescado', 'fish (to eat)', 'food'],
  ['la cerveza', 'beer', 'food'],
  ['el arroz', 'rice', 'food'],
  ['la estación', 'station', 'travel'],
  ['el billete', 'ticket', 'travel'],
  ['la calle', 'street', 'travel'],
  ['el aeropuerto', 'airport', 'travel'],
  ['la playa', 'beach', 'travel'],
  ['la farmacia', 'pharmacy', 'travel'],
  ['la casa', 'house', 'home'],
  ['la ventana', 'window', 'home'],
  ['la puerta', 'door', 'home'],
  ['la llave', 'key', 'home'],
  ['la cocina', 'kitchen', 'home'],
  ['la cama', 'bed', 'home'],
  ['la mesa', 'table', 'home'],
  ['la silla', 'chair', 'home'],
]

const SPANISH_PHRASES: [string, string][] = [
  ['¿Cuánto cuesta?', 'How much does it cost?'],
  ['¿Dónde está el baño?', 'Where is the bathroom?'],
  ['No entiendo', 'I don’t understand'],
  ['Por favor', 'Please'],
  ['De nada', 'You’re welcome'],
  ['Lo siento', 'I’m sorry'],
  ['¿Qué hora es?', 'What time is it?'],
  ['Me llamo Ana', 'My name is Ana'],
  ['Hasta mañana', 'See you tomorrow'],
  ['Mucho gusto', 'Nice to meet you'],
  ['¿Habla inglés?', 'Do you speak English?'],
  ['La cuenta, por favor', 'The bill, please'],
]

/** Regular in the present tense, every one, so that code can conjugate them. */
const SPANISH_VERBS: [string, string][] = [
  ['hablar', 'to speak'],
  ['trabajar', 'to work'],
  ['estudiar', 'to study'],
  ['comprar', 'to buy'],
  ['caminar', 'to walk'],
  ['cocinar', 'to cook'],
  ['escuchar', 'to listen'],
  ['mirar', 'to look at'],
  ['llegar', 'to arrive'],
  ['tomar', 'to take'],
  ['cantar', 'to sing'],
  ['bailar', 'to dance'],
  ['viajar', 'to travel'],
  ['ayudar', 'to help'],
  ['desayunar', 'to have breakfast'],
  ['limpiar', 'to clean'],
  ['comer', 'to eat'],
  ['beber', 'to drink'],
  ['leer', 'to read'],
  ['aprender', 'to learn'],
  ['vender', 'to sell'],
  ['correr', 'to run'],
  ['comprender', 'to understand'],
  ['vivir', 'to live'],
  ['escribir', 'to write'],
  ['abrir', 'to open'],
  ['recibir', 'to receive'],
  ['subir', 'to go up'],
]

const PERSONS = ['yo', 'tú', 'él or ella', 'nosotros', 'vosotros', 'ellos or ellas']
const ENDINGS: Record<string, string[]> = {
  ar: ['o', 'as', 'a', 'amos', 'áis', 'an'],
  er: ['o', 'es', 'e', 'emos', 'éis', 'en'],
  ir: ['o', 'es', 'e', 'imos', 'ís', 'en'],
}

const SPANISH_DECKS = ['Everyday words', 'Phrases', 'Verbs'] as const

function spanish(deck: (typeof SPANISH_DECKS)[number]): DeckCard[] {
  const both = (es: string, en: string, note: string, tag: string): DeckCard[] => [
    { front: es, back: en, tags: [tag], note, ord: 0 },
    { front: en, back: es, tags: [tag], note, ord: 1 },
  ]
  if (deck === 'Everyday words') {
    return SPANISH_WORDS.flatMap(([es, en, kind]) => both(es, en, es, `words::${kind}`))
  }
  if (deck === 'Phrases') {
    return SPANISH_PHRASES.flatMap(([es, en]) => both(es, en, es, 'phrases'))
  }
  return SPANISH_VERBS.flatMap(([verb, meaning]) => {
    const kind = verb.slice(-2)
    const tag = `verbs::${kind}`
    return [
      ...both(verb, meaning, verb, tag),
      ...PERSONS.map((person, i) => ({
        front: `${verb} (${meaning}), ${person}, present`,
        back: `${verb.slice(0, -2)}${ENDINGS[kind]![i]}`,
        tags: [tag],
        note: `${verb} ${person}`,
        ord: 0,
      })),
    ]
  })
}

/** A deck's card as ours: asked as it is, the front its name. */
function deckCard(one: DeckCard, batch: string, label: string): PracticeCard {
  return {
    ...newCard(one.front),
    asIs: true,
    tags: one.tags,
    source: { label },
    batch: { id: batch, note: one.note, ord: one.ord },
    questions: [
      { rung: 'recall', ask: { text: one.front }, answer: { text: one.back }, mistakes: [] },
    ],
  }
}

/** A pasted text's rows, by the first separator most of its lines have. */
function readText(text: string, choice: PracticeDeckChoice) {
  const lines = text.split('\n').filter((l) => l.trim() && !l.startsWith('#'))
  const separator = ['\t', ' - ', ': ', ','].find(
    (s) => lines.filter((l) => l.includes(s)).length * 2 > lines.length,
  )
  if (!separator || /^\s*[[{]/.test(text)) {
    throw invalid(
      'No cards could be read from that. Put one on each line, with a tab, a comma or a dash ' +
        'between the question and the answer.',
    )
  }
  const table = separator === '\t' || separator === ','
  const rows = lines.map((line) => {
    const cells = line.split(separator)
    const list = table || cells.length < 2 ? cells : [cells[0]!, cells.slice(1).join(separator)]
    return list.map((cell) => cell.trim())
  })
  const columns = choice.columns ?? {
    front: 0,
    back: 1,
    tags: table && rows.every((r) => r.length <= 3) && rows.some((r) => r[2]) ? 2 : null,
  }
  const cards: DeckCard[] = []
  let half = 0
  for (const row of rows) {
    const front = row[columns.front] ?? ''
    const back = row[columns.back] ?? ''
    const tags = columns.tags === null ? [] : (row[columns.tags] ?? '').split(/\s+/).filter(Boolean)
    if (front && back) cards.push({ front, back, tags, note: '', ord: 0 })
    else half++
  }
  if (cards.length === 0) throw invalid('No cards could be read from that: no line has both sides.')
  return { kind: table ? ('table' as const) : ('list' as const), rows, columns, cards, half }
}

/** What of a deck is there, and what would come of it with the choice made. */
function readDeck(source: PracticeDeckSource, choice: PracticeDeckChoice) {
  if ('text' in source) {
    const { kind, rows, columns, cards, half } = readText(source.text, choice)
    return {
      kind,
      name: 'Pasted list',
      cards,
      decks: [] as PracticeDeckPreview['decks'],
      table: { rows: rows.slice(0, 5), columns },
      pictures: 0,
      sounds: 0,
      begun: 0,
      away: 0,
      leftOut: half ? [{ what: 'halfRow' as const, count: half }] : [],
    }
  }
  const name = 'Spanish A1'
  const chosen = SPANISH_DECKS.filter(
    (d) => choice.decks.length === 0 || choice.decks.includes(`${name}::${d}`),
  )
  const media = {
    'Everyday words': { pictures: 26, sounds: 52, begun: 30, away: 1 },
    Phrases: { pictures: 0, sounds: 24, begun: 8, away: 0 },
    Verbs: { pictures: 0, sounds: 56, begun: 40, away: 2 },
  }
  const sum = (key: 'pictures' | 'sounds' | 'begun' | 'away') =>
    chosen.reduce((total, d) => total + media[d][key], 0)
  return {
    kind: 'anki' as const,
    name,
    cards: chosen.flatMap(spanish),
    decks: SPANISH_DECKS.map((d) => ({ name: `${name}::${d}`, cards: spanish(d).length })),
    table: null,
    pictures: sum('pictures'),
    sounds: sum('sounds'),
    begun: sum('begun'),
    away: sum('away'),
    leftOut: [
      { what: 'occlusion' as const, count: 3 },
      { what: 'remoteMedia' as const, count: 2 },
    ],
  }
}

/** Which of a deck's cards the topic has, by what they ask. */
function against(cards: DeckCard[], topicId: PracticeTopicId | null) {
  const there = new Map<string, PracticeItem>()
  for (const item of db().items) {
    if (topicId && item.topicId === topicId && item.body.type === 'card') {
      there.set(item.body.statement, item)
    }
  }
  const fresh: DeckCard[] = []
  const changed: [PracticeItem, DeckCard][] = []
  let same = 0
  for (const one of cards) {
    const item = there.get(one.front)
    if (!item) fresh.push(one)
    else if (cardBody(item).questions[0]?.answer.text === one.back) same++
    else changed.push([item, one])
  }
  return { fresh, changed, same }
}

function previewDeck(args: Record<string, unknown>): PracticeDeckPreview {
  const deck = readDeck(args.source as PracticeDeckSource, args.choice as PracticeDeckChoice)
  const topicId = str(args.topicId) || null
  const { fresh, changed, same } = against(deck.cards, topicId)
  const { cards, ...rest } = deck
  return {
    ...rest,
    cards: fresh.length + changed.length,
    sample: cards.slice(0, 3).map((c) => ({
      front: c.front,
      back: c.back,
      pictures: deck.pictures ? 1 : 0,
      sounds: deck.sounds ? 1 : 0,
    })),
    mediaBytes: deck.pictures * 60_000 + deck.sounds * 22_000,
    again: topicId ? { fresh: fresh.length, changed: changed.length, same } : null,
    tooMany: cards.length > 10_000,
  }
}

function addDeck(args: Record<string, unknown>): string {
  const deck = readDeck(args.source as PracticeDeckSource, args.choice as PracticeDeckChoice)
  const name = str(args.name).trim() || deck.name
  const to = str(args.topicId) || null
  if (to) findTopic(to)
  const pace = (args.pace as PracticePace | null | undefined) ?? null
  checkPace(pace)
  const batch = newId('batch')
  const job = `practice-job-${batch}`
  const { jobs } = db()
  const media = deck.pictures + deck.sounds
  const total = deck.cards.length
  const step = (progress: Partial<PracticeDeckProgress>): PracticeDeckProgress => ({
    stage: 'media',
    done: 0,
    of: media,
    added: null,
    failure: null,
    ...progress,
  })
  const steps: (() => PracticeDeckProgress)[] = [
    ...(media ? [() => step({ done: Math.round(media / 2) }), () => step({ done: media })] : []),
    () => step({ stage: 'cards', of: total }),
    () => step({ stage: 'cards', done: Math.round(total / 2), of: total }),
    () => {
      const topic = to ? findTopic(to) : topicFor(batch, name, { flip: args.flip === true })
      topic.pace = pace ? wire(pace) : undefined
      const { fresh, changed } = against(deck.cards, topic.id)
      const at = Date.now()
      fresh.forEach((one, n) => {
        const body = { type: 'card' as const, ...deckCard(one, batch, name) }
        const created = new Date(at + n).toISOString()
        const origin: PracticeOrigin = { type: 'imported', from: name }
        db().items.push(makeItem(topic.id, origin, body, newId('item'), created))
      })
      for (const [item, one] of changed) {
        cardBody(item).questions = deckCard(one, batch, name).questions
        touch(item)
      }
      announce('practiceTopic', 'updated', topic.id)
      const added = { topicId: topic.id, batch, added: fresh.length, changed: changed.length }
      return step({ stage: 'done', done: total, of: total, added })
    },
  ]
  jobs.set(job, step({}))
  const run = (at: number) =>
    setTimeout(() => {
      try {
        jobs.set(job, steps[at]!())
      } catch (e) {
        jobs.set(job, step({ stage: 'failed', failure: (e as Error).message }))
        return
      }
      if (at + 1 < steps.length) run(at + 1)
    }, DECK_MS)
  run(0)
  return job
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

/** A card of a seeded set: what the plan says, the question and the answer. */
type Written = [string, string, string]

function writtenLine([text, ask, answer]: Written): PracticeSetLine {
  return {
    text,
    card: {
      statement: text,
      questions: [{ rung: 'recall', ask: { text: ask }, answer: { text: answer }, mistakes: [] }],
      reviewed: true,
    },
  }
}

function seedSet(
  id: string,
  topicId: PracticeTopicId | null,
  set: Omit<PracticeSet, 'from' | 'repeats'>,
  daysOld: number,
): PracticeItem {
  const item = makeItem(
    topicId,
    { type: 'prepared' },
    { type: 'set', from: { type: 'nothing' }, repeats: 0, ...set },
    `practice-set-${id}`,
    ago(daysOld),
  )
  item.updatedAt = ago(daysOld, 10)
  return item
}

/** Planned, and waiting to be looked at. */
function pokerSet(): PracticeItem {
  const part = (name: string, covers: string, lines: string[]): PracticeSetPart => ({
    name,
    covers,
    lines: lines.map((text) => ({ text })),
  })
  return seedSet(
    'poker',
    null,
    {
      about: 'Playing no-limit hold’em better in a home game',
      known: 'I know the hand rankings and how the betting works.',
      stage: 'planned',
      title: 'Poker: price, position and ranges',
      why:
        'Forty cards cover the decisions that come up in almost every hand. More would be ' +
        'about spots a home game seldom reaches.',
      parts: [
        part('Price and odds', 'What a call costs and how often a draw arrives.', [
          'Call when your chance of winning is at least the amount to call divided by the pot after you call.',
          'Facing a bet of half the pot, you need to win at least 25% of the time to call.',
          'Facing a bet the size of the pot, you need to win at least 33% of the time to call.',
          'Facing a bet of a third of the pot, you need to win at least 20% of the time to call.',
          'A flush draw on the flop has 9 outs and arrives by the river about 35% of the time.',
          'An open-ended straight draw has 8 outs and arrives by the river about 31% of the time.',
          'A gutshot has 4 outs and arrives by the river about 17% of the time from the flop.',
          'With one card to come, each out is worth a little over 2%.',
          'On the flop, outs times 4 estimates your chance by the river, if you will see both cards without paying again.',
          'Implied odds are what you expect to win later if you hit, and can justify a call the pot alone does not.',
        ]),
        part('Position', 'Why the seat changes which hands are worth playing.', [
          'Acting last after the flop is an advantage, because you see what the others do first.',
          'The button acts last on every street after the flop.',
          'At a full table the small blind acts first after the flop whenever it is still in the hand.',
          'Open more hands from the cutoff and the button than from the early seats.',
          'Out of position, continue with fewer hands than you would in position.',
          'In position, you can check behind and see the next card for nothing.',
          'The big blind gets a better price to call than anyone else, because a blind is already in.',
          'Stealing the blinds works best from late position, with few players left to act.',
          'A three-bet from out of position is usually made larger than one in position.',
          'Under the gun acts first before the flop and should play the fewest hands.',
        ]),
        part('Ranges', 'Everything the other player could hold, and how it narrows.', [
          'Think of every hand an opponent could hold here, not of one.',
          'There are 1,326 different two-card starting hands.',
          'A pocket pair can be dealt 6 ways, and two different ranks 16 ways, 4 of them suited.',
          'Every card you can see takes combinations away from what the others can hold.',
          'A raise from an early seat usually means a stronger range than a raise from the button.',
          'Each check, call and raise rules some hands out of a range.',
          'A tight player’s big bet on the river is mostly strong hands.',
          'When you hold an ace, another player can have a pair of aces only 3 ways instead of 6.',
          'A polarized range holds very strong hands and bluffs, with little between.',
          'A range that only calls seldom holds the very strongest hands.',
        ]),
        part('Betting and bluffing', 'What a bet is for.', [
          'Bet for value when worse hands will call.',
          'Bluff when better hands will fold.',
          'A bluff the size of the pot has to work more than half the time to make money.',
          'A bluff of half the pot has to work more than a third of the time to make money.',
          'A semi-bluff is a bet with a draw: it can win at once, or improve later.',
          'A continuation bet is a bet on the flop by the player who raised before it.',
          'Continuation bets succeed less often against several players than against one.',
          'Against a player who rarely folds, bluff less and bet your good hands bigger.',
          'Before betting the river, name the worse hands that call or the better hands that fold.',
          'Bring to a game only money you can afford to lose.',
        ]),
      ],
    },
    1,
  )
}

/** Half written. No timer moves it, so it stays to be looked at. */
function indexSet(): PracticeItem {
  const written: Written[][] = [
    [
      [
        'B-tree is the default index type and serves equality, ranges and sorted output.',
        'Which index type do you get when you name none, and what can it serve?',
        'A B-tree: equality, range comparisons and output in order.',
      ],
      [
        'A hash index serves only equality comparisons.',
        'What can a hash index be used for?',
        'Equality comparisons only.',
      ],
      [
        'GIN suits values made of many elements, such as arrays, jsonb and full-text search.',
        'Which index suits searching inside arrays or jsonb?',
        'GIN, which indexes the elements inside each value.',
      ],
      [
        'GiST supports overlap and nearest-neighbor searches, as on geometry and range types.',
        'Which index would you use to find ranges that overlap?',
        'GiST. It also serves nearest-neighbor searches.',
      ],
      [
        'BRIN keeps a summary for each run of table pages, so it is tiny and helps when values follow the order rows are stored in.',
        'When is a BRIN index a good choice?',
        'On a large table whose values follow the order of its rows, such as timestamps that are only appended.',
      ],
      [
        'SP-GiST suits data that divides into parts that do not overlap, as in quadtrees and prefix trees.',
        'What kind of structure is SP-GiST for?',
        'Ones that divide the data into parts that do not overlap, such as quadtrees and prefix trees.',
      ],
    ],
    [
      [
        'A multicolumn B-tree works best when the query constrains its leading columns.',
        'An index is on (a, b). Which queries use it well?',
        'Those that constrain a, the leading column, with or without b.',
      ],
      [
        'A query that puts a column inside a function needs an index on that expression.',
        'Why might a search on lower(email) ignore an index on email?',
        'The index holds email, not lower(email). Index the expression.',
      ],
      [
        'A partial index holds only the rows that match its WHERE clause.',
        'What is a partial index, and why use one?',
        'An index of only the rows matching a WHERE clause: smaller, and cheaper to keep up.',
      ],
      [
        'An index-only scan needs every column the query uses to be in the index, and pages known to be visible to all.',
        'What does an index-only scan need?',
        'All the columns in the index, and a visibility map that says the pages are all-visible.',
      ],
      [
        'INCLUDE adds columns to an index without making them part of its key.',
        'What is INCLUDE for?',
        'To carry extra columns for index-only scans without adding them to the key.',
      ],
      [
        'For a query that returns much of a table, a sequential scan is often cheaper than an index.',
        'Why might the planner skip an index you expected it to use?',
        'The query returns much of the table, so reading it straight through is cheaper.',
      ],
    ],
  ]
  const rest = [
    [
      'LIKE with a leading prefix can use a B-tree only under the C collation or a pattern operator class.',
      'The planner chooses from statistics, which ANALYZE refreshes.',
    ],
    [
      'Every index adds work to inserts and updates, and takes disk space.',
      'CREATE INDEX CONCURRENTLY does not block writes, takes longer and cannot run inside a transaction block.',
      'A concurrent build that fails leaves an invalid index, to be dropped or rebuilt.',
      'An update that changes no indexed column can be heap-only when the page has room.',
      'A unique constraint is enforced by a unique B-tree index.',
      'Postgres does not index the referencing columns of a foreign key by itself.',
      'pg_stat_user_indexes shows how often each index has been scanned.',
      'REINDEX CONCURRENTLY rebuilds a bloated index without blocking writes.',
      'EXPLAIN ANALYZE runs the query and shows which indexes it used and how long each step took.',
      'Dropping an index nothing uses makes writes faster and frees space.',
    ],
  ]
  const lines = (list: string[]) => list.map((text) => ({ text }))
  const item = seedSet(
    'indexes',
    null,
    {
      about: 'Postgres indexes: which to use and when',
      known: 'I write SQL every week and add indexes by guesswork.',
      stage: 'write',
      title: 'Postgres indexes',
      why: 'Twenty-four cards: the kinds of index, when one is used, and what each costs.',
      parts: [
        {
          name: 'The kinds',
          covers: 'What each type of index can do.',
          lines: written[0]!.map(writtenLine),
        },
        {
          name: 'When one is used',
          covers: 'What the planner needs.',
          lines: [...written[1]!.map(writtenLine), ...lines(rest[0]!)],
        },
        { name: 'What it costs', covers: 'Writes, space and building.', lines: lines(rest[1]!) },
      ],
    },
    0,
  )
  item.work = 'prepare'
  return item
}

/** Written and reviewed, and waiting to be added. */
function firstAidSet(): PracticeItem {
  const before: Written[] = [
    [
      'Check that it is safe for you before you go to help.',
      'What do you do before going to somebody who is hurt?',
      'Check for danger to yourself: traffic, fire, electricity, water.',
    ],
    [
      'Call emergency services early, with the phone on speaker so your hands are free.',
      'Why put the phone on speaker when you call for an ambulance?',
      'Your hands stay free, and the call handler can guide you.',
    ],
    [
      'To find out whether somebody responds, speak loudly and gently shake their shoulders.',
      'How do you check whether somebody is responsive?',
      'Speak loudly to them and gently shake their shoulders.',
    ],
    [
      'Check breathing with the head tilted back and the chin lifted, looking, listening and feeling for up to 10 seconds.',
      'How do you check an unresponsive person’s breathing?',
      'Tilt the head back, lift the chin, and look, listen and feel for up to 10 seconds.',
    ],
    [
      'Somebody unresponsive but breathing normally goes on their side, in the recovery position.',
      'Somebody will not wake but is breathing normally. What position?',
      'On their side, in the recovery position, while you watch their breathing.',
    ],
    [
      'Occasional gasps are not normal breathing: start CPR.',
      'Somebody unresponsive gasps now and then. What does it mean?',
      'It is not normal breathing. Start CPR.',
    ],
  ]
  const heart: Written[] = [
    [
      'For an adult, press in the middle of the chest, 5 to 6 cm deep.',
      'How deep are chest compressions for an adult?',
      '5 to 6 cm, in the middle of the chest.',
    ],
    [
      'Give compressions at 100 to 120 a minute.',
      'How fast are chest compressions?',
      '100 to 120 a minute.',
    ],
    [
      'Trained rescuers give 30 compressions and then 2 breaths; if you are not trained, keep pressing without stopping.',
      'What is the rhythm of CPR, and what if you cannot give breaths?',
      '30 compressions to 2 breaths. Without breaths, press without stopping.',
    ],
    [
      'Let the chest come all the way up after each compression.',
      'What should the chest do between compressions?',
      'Come all the way back up, so the heart can fill.',
    ],
    [
      'Use a defibrillator as soon as one arrives, and do what it says.',
      'When do you use a defibrillator?',
      'As soon as one is there. Turn it on and follow what it says.',
    ],
    [
      'Encourage a choking adult who can still cough to keep coughing.',
      'Somebody is choking but coughing strongly. What do you do?',
      'Encourage them to keep coughing, and watch them.',
    ],
    [
      'When a choking adult cannot cough, give up to 5 back blows, then up to 5 abdominal thrusts, in turn.',
      'A choking adult cannot cough or speak. What do you do?',
      'Up to 5 back blows, then up to 5 abdominal thrusts, and repeat. Call for help.',
    ],
    [
      'For a choking baby under one, use back blows and chest thrusts, never abdominal thrusts.',
      'What replaces abdominal thrusts for a choking baby?',
      'Chest thrusts, along with back blows.',
    ],
  ]
  const wounds: Written[] = [
    [
      'Press firmly on a bleeding wound, and keep pressing.',
      'What is the first thing to do for a bleeding wound?',
      'Press firmly and directly on it, and do not let up.',
    ],
    [
      'Do not pull out something stuck in a wound; press around it.',
      'A shard of glass is stuck in a cut. What do you do?',
      'Leave it in, and press around it.',
    ],
    [
      'If the cloth on a wound soaks through, put more on top and keep pressing.',
      'Blood soaks through the cloth. What now?',
      'Add more on top and keep pressing.',
    ],
    [
      'When pressure will not stop dangerous bleeding from a limb, a tourniquet goes above the wound.',
      'When is a tourniquet used, and where?',
      'For dangerous bleeding from a limb that pressure will not stop, above the wound.',
    ],
    [
      'For a nosebleed, lean forward and pinch the soft part of the nose for 10 to 15 minutes.',
      'How do you stop a nosebleed?',
      'Sit leaning forward and pinch the soft part of the nose for 10 to 15 minutes.',
    ],
    [
      'Cool a burn under cool running water for 20 minutes.',
      'How long do you cool a burn, and with what?',
      '20 minutes under cool running water.',
    ],
    [
      'Put no ice, butter or cream on a fresh burn.',
      'What should not go on a fresh burn?',
      'Ice, butter and creams.',
    ],
    [
      'Take off rings and tight things near a burn before it swells, but leave what is stuck to the skin.',
      'What do you remove from around a burn?',
      'Rings and tight things before it swells. Leave anything stuck to the skin.',
    ],
    [
      'Cover a cooled burn loosely with cling film or a clean dressing that does not shed.',
      'What do you cover a cooled burn with?',
      'Cling film laid loosely, or a clean dressing that does not shed fibers.',
    ],
    [
      'A burn larger than the person’s hand, or on the face, hands, feet or genitals, needs medical care.',
      'Which burns need medical care?',
      'Those larger than the person’s own hand, and those on the face, hands, feet or genitals.',
    ],
  ]
  const illness: Written[] = [
    [
      'A drooping face, a weak arm or slurred speech can be a stroke: call at once.',
      'What are the quick signs of a stroke?',
      'Face drooping, arm weakness, speech difficulty. Time to call.',
    ],
    [
      'With a suspected heart attack, call, keep them sitting and resting, and give aspirin to chew only if they can safely take it.',
      'What do you do for a suspected heart attack?',
      'Call, sit them down to rest, and let them chew an aspirin if they can safely take it.',
    ],
    [
      'For a severe allergic reaction, use the adrenaline injector in the outer thigh at once, then call.',
      'Where does an adrenaline auto-injector go?',
      'Into the outer thigh. Then call emergency services.',
    ],
    [
      'During a seizure, move hard things away and cushion the head; do not hold them down or put anything in their mouth.',
      'What do you do, and not do, during a seizure?',
      'Clear hard things and cushion the head. Do not restrain them or put anything in the mouth.',
    ],
    [
      'Call for help when a seizure lasts longer than 5 minutes.',
      'How long may a seizure last before you call?',
      'Call when it passes 5 minutes.',
    ],
    [
      'Lay somebody who has fainted flat on their back and raise their legs.',
      'What do you do for somebody who has fainted and is breathing?',
      'Lay them on their back and raise their legs.',
    ],
    ['Stay calm.', 'What should you stay?', 'Calm.'],
  ]
  const tooth: Written = [
    'Put a knocked-out adult tooth back in its socket or into milk, and get to a dentist within the hour.',
    'An adult tooth is knocked out. How do you keep it alive?',
    'Back in its socket, or in milk, and see a dentist within the hour.',
  ]
  const lines = illness.map(writtenLine)
  const calm = lines.at(-1)!.card!
  calm.leftOut = true
  calm.note = 'It says nothing that can be asked about.'
  lines.push({ ...writtenLine(tooth), extra: true })
  const bleeding = wounds.map(writtenLine)
  bleeding[2]!.card!.note =
    'Some courses say to replace a soaked cloth instead. Check what yours teaches.'
  bleeding[9]!.card!.note =
    'Services differ on the size. This is the rule most first aid courses use.'
  return seedSet(
    'first-aid',
    null,
    {
      about: 'First aid for the things that happen at home',
      stage: 'ready',
      title: 'First aid at home',
      why: 'About thirty cards for a kitchen, a garden and a walk. More would be for trained rescuers.',
      parts: [
        {
          name: 'Before anything',
          covers: 'Safety, response and breathing.',
          lines: before.map(writtenLine),
        },
        { name: 'Heart and breathing', covers: 'CPR and choking.', lines: heart.map(writtenLine) },
        { name: 'Bleeding and burns', covers: 'Wounds, noses and burns.', lines: bleeding },
        { name: 'Sudden illness', covers: 'Stroke, heart, allergy, seizure and fainting.', lines },
      ],
    },
    2,
  )
}

/** A set that has been added, with its cards, in the topic set aside. */
function modesSet(today: string): PracticeItem[] {
  const topicId = 'practice-topic-music'
  const written: Written[] = [
    ['The Ionian mode is the major scale.', 'Which mode is the major scale?', 'Ionian.'],
    [
      'The Dorian mode is a minor scale with a raised sixth.',
      'How does Dorian differ from natural minor?',
      'Its sixth is raised.',
    ],
    [
      'The Phrygian mode is a minor scale with a lowered second.',
      'How does Phrygian differ from natural minor?',
      'Its second is lowered.',
    ],
    [
      'The Lydian mode is a major scale with a raised fourth.',
      'How does Lydian differ from major?',
      'Its fourth is raised.',
    ],
    [
      'The Mixolydian mode is a major scale with a lowered seventh.',
      'How does Mixolydian differ from major?',
      'Its seventh is lowered.',
    ],
    [
      'The Aeolian mode is the natural minor scale.',
      'Which mode is the natural minor scale?',
      'Aeolian.',
    ],
    [
      'The Locrian mode is a minor scale with a lowered second and fifth.',
      'Which two notes of natural minor does Locrian lower?',
      'The second and the fifth.',
    ],
    [
      'D Dorian uses the same notes as C major.',
      'Which major scale has the notes of D Dorian?',
      'C major.',
    ],
  ]
  const set = seedSet(
    'modes',
    topicId,
    {
      about: 'The modes of the major scale',
      stage: 'added',
      title: 'Modes of the major scale',
      why: 'One card for each mode, and one for how they share their notes.',
      parts: [{ name: 'The seven modes', lines: written.map(writtenLine) }],
    },
    20,
  )
  const cards = written.map(([statement, ask, answer], i) => {
    const item = seedCard(today, {
      id: `mode-${i}`,
      topic: 'music',
      statement,
      ask: [[ask, answer]],
      memory: i < 5 ? [4, 9, 5 + i] : undefined,
      origin: { type: 'prepared' },
      source: { label: 'Modes of the major scale', link: { type: 'item', id: set.id } },
    })
    Object.assign(cardBody(item), { asIs: true, batch: { id: set.id } })
    return item
  })
  return [set, ...cards]
}

/** How many of the Spanish cards learned so far come due on each of the next
 *  14 days, today first. */
const SPANISH_WEEK = [18, 12, 9, 15, 8, 11, 7, 6, 9, 5, 4, 6, 3, 5]
/** And how many are further off. */
const SPANISH_LATER = 22

/** Three hundred cards from a deck: the first 140 learned or being learned,
 *  the rest not started. */
function spanishCards(today: string): PracticeItem[] {
  const dueIn = [
    ...SPANISH_WEEK.flatMap((count, day) => Array<number>(count).fill(day)),
    ...Array.from({ length: SPANISH_LATER }, (_, i) => 14 + i * 2),
  ]
  const start = Date.parse(ago(30))
  return SPANISH_DECKS.flatMap(spanish).map((one, i) => {
    const body = deckCard(one, 'practice-batch-spanish', 'Spanish basics')
    if (i < dueIn.length) {
      // 37 shares nothing with 140, so this deals the days out evenly.
      let due = dueIn[(i * 37) % dueIn.length]!
      if (due === 0 && i % 4 === 0) due = -1
      const stability =
        i % 3 === 0 || due >= 20
          ? Math.max(due + 3, KNOWN_DAYS + (i % 60))
          : Math.min(KNOWN_DAYS - 1, Math.max(due, 0) + 1 + (i % 5))
      body.memory = {
        stability,
        difficulty: 5,
        due: addDays(today, due),
        last: addDays(today, due - stability),
      }
      body.batch!.asked = 3
    }
    return makeItem(
      'practice-topic-spanish',
      { type: 'imported', from: 'Spanish basics' },
      { type: 'card', ...body },
      `practice-spanish-${i}`,
      new Date(start + i * 1000).toISOString(),
    )
  })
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
    topic('spanish', 'Spanish', 'Get by in Spain without switching to English.', [], {
      pace: { newADay: 10, mostADay: 100 },
      flip: true,
    }),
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
    ...spanishCards(today),
    ...modesSet(today),
    pokerSet(),
    indexSet(),
    firstAidSet(),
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
  return { topics, items, counter: 100, jobs: new Map(), made: new Map() }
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
  'new_practice_set',
  'save_practice_plan',
  'replan_practice_set',
  'write_practice_set',
  'save_practice_set_card',
  'add_practice_set',
  'preview_practice_deck',
  'add_practice_deck',
  'practice_deck_progress',
  'remove_practice_batch',
  'undo_practice_answer',
  'recheck_practice_card',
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
  checkPace(input.pace)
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

    case 'new_practice_set':
      return newSet(args)

    case 'save_practice_plan':
      return savePlan(args)

    case 'replan_practice_set': {
      const wish = str(args.wish).trim()
      reach(wish)
      return moveSet(args.id, (set) => {
        set.wish = wish
        set.stage = 'plan'
      })
    }

    case 'write_practice_set':
      return moveSet(args.id, (set) => {
        if (linesOf(set).length === 0) throw invalid('there is nothing in the plan to write')
        set.stage = 'write'
      })

    case 'save_practice_set_card':
      return saveSetCard(args)

    case 'add_practice_set':
      return addSet(args)

    case 'preview_practice_deck':
      return previewDeck(args)

    case 'add_practice_deck':
      return addDeck(args)

    case 'practice_deck_progress': {
      const progress = db().jobs.get(str(args.job))
      if (!progress) throw new VaultError('not_found', 'That deck is no longer being added.')
      return wire(progress)
    }

    case 'remove_practice_batch':
      return removeBatch(str(args.batch), args.undo === true, str(args.topicId) || null)

    case 'undo_practice_answer':
      return change(args.id, (item) => {
        const card = cardBody(item)
        card.memory = wire(args.memory as PracticeCard['memory']) ?? undefined
        card.misses = Number(args.misses)
        card.state = args.state as PracticeCardState
        card.log = card.log.slice(0, -1)
      })

    case 'recheck_practice_card':
      return recheck(args.id)

    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}
