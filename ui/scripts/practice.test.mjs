// `lib/practice/practice.ts`: Practice's words and the little it works out for itself.
//
// The type checker covers the shape; what it cannot cover is a line that reads
// wrongly -- a row that says a case is finished when it is being marked, a
// session of one card called "1 cards", a round that asks again in a part it
// should have stopped, a long passage kept with its statement cut mid-word
// where a sentence ended just before. None of these throws.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

// `locale()` reads `navigator.language`, and the dates below are written for
// British English.
Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'node', language: 'en-GB' },
  configurable: true,
})

const { module: practice, close } = await load('/src/lib/practice/practice.ts')
const {
  GRADES,
  MODE_LABELS,
  RUNG_LABELS,
  SHOWN_LABELS,
  STARTER_TOPICS,
  caseOf,
  cardOf,
  gapsOf,
  gaveUp,
  gradeLabel,
  importOf,
  kept,
  nextGap,
  paceLine,
  parts,
  rowLine,
  sessionLine,
  setCards,
  setLine,
  setOf,
  setWaits,
  toAdd,
  todayLine,
  topicLine,
} = practice

// ── Labels and the topics to begin with ─────────────────────────────────

assert.deepEqual(
  GRADES.map((g) => g.grade),
  ['missed', 'partly', 'gotIt'],
)
assert.equal(gradeLabel('missed'), 'Missed')
assert.equal(gradeLabel('partly'), 'Partly')
assert.equal(gradeLabel('gotIt'), 'Got it')
assert.deepEqual(Object.keys(RUNG_LABELS), ['recall', 'explain', 'apply'])
assert.deepEqual(Object.keys(MODE_LABELS), ['decide', 'talk', 'teach'])
assert.deepEqual(Object.keys(SHOWN_LABELS), ['shown', 'notShown', 'notTested'])

assert.equal(new Set(STARTER_TOPICS.map((t) => t.name)).size, STARTER_TOPICS.length)
for (const topic of STARTER_TOPICS) {
  assert.ok(topic.name && topic.aim, `${topic.name} says what good looks like`)
  assert.ok(topic.skills.length <= 8, `${topic.name} is within the core's limit of skills`)
  assert.ok(topic.skills.every((s) => s.trim()))
}

// ── The session and the topic lines ─────────────────────────────────────

const plan = (cards, minutes) => ({ cards, minutes, due: cards, full: false })
assert.equal(sessionLine(plan(0, 0)), 'Nothing due today')
assert.equal(sessionLine(plan(1, 1)), '1 card · about 1 minute')
assert.equal(sessionLine(plan(5, 4)), '5 cards · about 4 minutes')
assert.equal(sessionLine(plan(1, 0)), '1 card · about 1 minute', 'never "about 0 minutes"')

const summary = (counts = {}, more = {}) => ({
  topic: { paused: false, ...more.topic },
  counts: { cards: 0, waiting: 0, stuck: 0, unasked: 0, known: 0, ...counts },
  open: more.open ?? 0,
  any: more.any ?? false,
})
assert.equal(topicLine(summary()), 'Nothing here yet')
assert.equal(topicLine(summary({ cards: 34, unasked: 20 })), '34 cards · 20 not started')
assert.equal(topicLine(summary({ cards: 34, waiting: 20 })), '34 cards', 'unasked is what counts')
assert.equal(topicLine(summary({ cards: 2000, unasked: 1500 })), '2,000 cards · 1,500 not started')
assert.equal(topicLine(summary({ cards: 1, stuck: 1 })), '1 card · 1 needs rewriting')
assert.equal(topicLine(summary({}, { open: 1 })), '1 in progress')
assert.equal(topicLine(summary({}, { any: true })), 'Nothing in progress', 'only finished cases')
assert.equal(topicLine(summary({ cards: 2 }, { topic: { paused: true } })), 'Paused · 2 cards')

// ── What a row says, in every state ─────────────────────────────────────

const now = new Date(2026, 11, 22, 12)
const at = (day) => new Date(2026, 11, day, 12).toISOString()
const row = (fields) => ({
  kind: 'card',
  state: null,
  due: null,
  phase: null,
  mode: null,
  said: 0,
  failure: null,
  createdAt: at(19),
  ...fields,
})
const line = (fields) => rowLine(row(fields), now)

assert.equal(
  line({ failure: 'The model could not be reached.' }),
  'The model could not be reached.',
)
assert.equal(gaveUp({ failure: 'It could not be written.', work: null }), true)
assert.equal(gaveUp({ failure: 'It could not be written.' }), true, 'as an item has it')
assert.equal(gaveUp({ failure: 'At its limit.', work: 'mark' }), false, 'only waiting')
assert.equal(gaveUp({ failure: null, work: null }), false)
assert.equal(line({ state: 'waiting' }), 'Not started')
assert.equal(line({ state: 'stuck' }), 'Missed too often')
assert.equal(line({ state: 'retired' }), 'Put away')
assert.equal(line({ state: 'learning' }), 'Not started', 'never asked')
assert.equal(line({ state: 'learning', due: '2026-12-22' }), 'Due')
assert.equal(line({ state: 'learning', due: '2026-12-01' }), 'Due')
assert.equal(line({ state: 'learning', due: '2026-12-23' }), 'Next asked tomorrow')
assert.equal(line({ state: 'learning', due: '2026-12-30' }), 'Next asked on 30 December')

assert.equal(line({ kind: 'import', phase: 'preparing' }), 'Being read')
const asCase = (phase, more = {}) => line({ kind: 'case', phase, mode: 'decide', ...more })
assert.equal(asCase('preparing'), 'Being written')
assert.equal(asCase('marking'), 'Being marked')
assert.equal(asCase('ready'), 'Ready to begin')
assert.equal(asCase('done'), 'See how it went')
assert.equal(asCase('open', { said: 4 }), 'You have asked 4 things · started on Saturday')
assert.equal(
  asCase('open', { said: 1, mode: 'talk', createdAt: at(22) }),
  'You have said 1 thing · started today',
)
assert.equal(
  asCase('open', { said: 2, mode: 'teach', createdAt: at(21) }),
  'You have said 2 things · started yesterday',
)
const asRound = (phase, more = {}) => line({ kind: 'gaps', phase, ...more })
assert.equal(asRound('preparing'), 'Being written')
assert.equal(asRound('ready'), 'Ready to answer')
assert.equal(asRound('open', { said: 1 }), '1 question answered · started on Saturday')
assert.equal(asRound('done'), 'See what you know')

// ── The body of an item ─────────────────────────────────────────────────

const item = (type) => ({ body: { type } })
for (const [of, type] of [
  [cardOf, 'card'],
  [caseOf, 'case'],
  [gapsOf, 'gaps'],
  [importOf, 'import'],
  [setOf, 'set'],
]) {
  assert.equal(of(item(type))?.type, type)
  assert.equal(of(item(type === 'card' ? 'case' : 'card')), null)
  assert.equal(of(null), null)
}

// ── Sets of cards ───────────────────────────────────────────────────────

const setRow = (stage, written = 0, planned = 96) => setLine({ stage, written, planned })
assert.equal(setRow('research'), 'Reading about it')
assert.equal(setRow('plan'), 'Being planned')
assert.equal(setRow('lines'), 'Being planned')
assert.equal(setRow('planned'), 'Plan ready to look at · 96 cards')
assert.equal(setRow('write', 40), 'Writing cards · 40 of 96')
assert.equal(setRow('last', 96), 'Being looked over')
assert.equal(setRow('ready', 94), '94 cards ready to look at')
assert.equal(setRow('ready', 1), '1 card ready to look at')
assert.equal(setRow('added', 94), '94 cards added')
assert.equal(
  line({ kind: 'set', stage: 'write', written: 3, planned: 9 }),
  'Writing cards · 3 of 9',
)

for (const [stage, waits] of [
  ['research', false],
  ['plan', false],
  ['lines', false],
  ['planned', true],
  ['write', false],
  ['last', false],
  ['ready', true],
  ['added', false],
]) {
  assert.equal(setWaits({ stage }), waits, stage)
}

const card = (statement, more) => ({ statement, questions: [], ...more })
const set = {
  parts: [
    { name: 'A', lines: [{ text: 'one', card: card('one') }, { text: 'not written' }] },
    { name: 'B', lines: [{ text: 'two', card: card('two', { leftOut: true }) }] },
    { name: 'C', lines: [{ text: 'three', card: card('three') }] },
  ],
}
assert.deepEqual(
  setCards(set).map((c) => [c.part, c.line, c.of.text, c.card.statement]),
  [
    [0, 0, 'one', 'one'],
    [1, 0, 'two', 'two'],
    [2, 0, 'three', 'three'],
  ],
  'each card with where it is, the lines not written passed over',
)
assert.equal(toAdd(set), 2, 'not the one left out')
assert.deepEqual(setCards({}), [], 'nothing planned yet')
assert.equal(toAdd({}), 0)

// ── A pace, and today ───────────────────────────────────────────────────

assert.equal(paceLine(0, 10), '')
assert.equal(paceLine(100, 0), '', 'nothing new is begun')
assert.equal(paceLine(5, 10), '5 cards at 10 a day take 1 day.')
assert.equal(paceLine(140, 10), '140 cards at 10 a day take 14 days.', 'two weeks, in days')
assert.equal(paceLine(150, 10), '150 cards at 10 a day take about 2 weeks.')
assert.equal(paceLine(600, 10), '600 cards at 10 a day take about 9 weeks.')
assert.equal(paceLine(2000, 10), '2,000 cards at 10 a day take about 7 months.')
assert.equal(paceLine(4000, 5), '4,000 cards at 5 a day take about 2.2 years.')

assert.equal(todayLine({ minutesLeft: 12 }), 'about 12 minutes')
assert.equal(todayLine({ minutesLeft: 1 }), 'about 1 minute')
assert.equal(todayLine({ minutesLeft: 0 }), 'about 1 minute')

// ── The next question of a round ────────────────────────────────────────

const asked = (grade) => ({ question: { ask: { text: 'q' } }, statement: 's', grade })
const round = (...grades) => ({ parts: grades.map((g) => ({ questions: g.map(asked) })) })
const where = (gaps) => {
  const next = nextGap(gaps)
  return next && [next.part, next.question]
}
assert.deepEqual(where(round([undefined, undefined])), [0, 0])
assert.deepEqual(where(round(['missed', undefined, undefined])), [0, 1], 'one miss goes on')
assert.deepEqual(where(round(['missed', 'missed', undefined], [undefined])), [1, 0], 'two stop')
assert.deepEqual(where(round(['gotIt'], ['partly', undefined])), [1, 1])
assert.equal(where(round(['gotIt'], ['missed', 'missed', undefined])), null)
assert.equal(where(round()), null)
assert.equal(nextGap(round([undefined])).asked.ask.text, 'q')

// ── Keeping a passage ───────────────────────────────────────────────────

assert.deepEqual(kept('  A short thought.\n'), { statement: 'A short thought.', passage: '' })

const sentence = 'The borrow checker rejects a program it cannot prove sound. '
const long = sentence.repeat(12).trim()
const cut = kept(long)
assert.equal(cut.passage, long, 'the whole passage is kept beside it')
assert.ok(cut.statement.length <= 320 && cut.statement.endsWith('sound.'), 'cut at a sentence')

const oneSentence = `${'and then another clause '.repeat(30)}to the end.`
const endless = kept(oneSentence)
assert.ok(endless.statement.endsWith('…') && endless.statement.length <= 321)
assert.equal(endless.passage, oneSentence)

const cjk = '未来被丢弃时就被取消了。'.repeat(60)
const han = kept(cjk)
assert.ok(han.statement.endsWith('…') && han.statement.length <= 321)
assert.equal(han.passage, cjk)

assert.equal(kept('x'.repeat(20_000)).passage.length, 5_000, 'under the core’s own limit')

// ── What a card could be split into ─────────────────────────────────────

assert.deepEqual(parts('First idea.\n\nSecond idea.'), ['First idea.', 'Second idea.'])
assert.deepEqual(parts('Two things:\n- one\n- two'), ['Two things:', '- one', '- two'])
assert.deepEqual(parts('One. Two? Three!'), ['One.', 'Two?', 'Three!'])
assert.deepEqual(parts('Only one idea'), ['Only one idea'])
assert.equal(parts('a. b. c. d. e. f. g. h.').length, 6, 'no more than a card can be split into')

await close()
console.log('practice: all checks passed')
