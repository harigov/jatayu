// Behaviour checks for `practice.svelte.ts` itself -- the class, not the pure
// helpers `practice.test.mjs` covers.
//
// Driven through the real mock backend (`mock-practice.ts`), the way
// `money-store.test.mjs` is: what is worth checking here is the round trip --
// a session from its first card to its last, an answer that no model could
// check and can still be graded, something said that did not arrive and is
// still in the box, two pages opened faster than the first could be read, a
// card turned over and taken back, a set and a deck added, and the lock
// forgetting all of it.
//
// Written against the mock's seed: a Rust topic whose session is four cards,
// the first of them one miss from stuck, a Spanish topic with a daily pace, and
// sets of cards at each stage. The mock's background work takes
// about a second, so the waits below are for it.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({
  window: globalThis,
  localStorage: true,
  matchMedia: true,
  document: {
    querySelector: () => null,
    documentElement: {
      style: { setProperty: () => {} },
      classList: { toggle: () => {} },
      setAttribute: () => {},
      removeAttribute: () => {},
    },
    addEventListener: () => {},
  },
  location: new URL('http://localhost/?unlocked=1'),
  createObjectURL: () => 'blob:stub',
})
Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'node', language: 'en-US' },
  configurable: true,
})

const {
  modules: [
    practiceModule,
    stateModule,
    apiModule,
    helpers,
    jobsModule,
    notifyModule,
    timeModule,
    typesModule,
  ],
  close,
} = await load(
  [
    '/src/lib/practice/practice.svelte.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/api.ts',
    '/src/lib/practice/practice.ts',
    '/src/lib/mock/mock-jobs.ts',
    '/src/lib/ui/notify.svelte.ts',
    '/src/lib/time.ts',
    '/src/lib/types.ts',
  ],
  { svelte: true },
)
const { practice } = practiceModule
const { app } = stateModule
const { api } = apiModule
const { notify } = notifyModule
const { VaultError } = typesModule
const { todayIso } = timeModule
const { cardOf, caseOf, gapsOf, nextGap, setOf, toAdd } = helpers

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/** Wait for something that happens in the background, up to four seconds. */
async function until(what, condition) {
  for (let i = 0; i < 200; i++) {
    if (await condition()) return
    await sleep(20)
  }
  assert.fail(`never happened: ${what}`)
}

/** Read the page again until the mock has done its work. */
const settled = (what, condition) =>
  until(what, async () => {
    await practice.reload()
    return condition()
  })

const announced = []
jobsModule.mockOnChange((change) => announced.push(change))

const topicNamed = (name) => practice.home.topics.find((t) => t.topic.name === name)

await app.start()
assert.equal(app.screen, 'main', 'the mock vault should open unlocked')
assert.equal(app.supportsPractice, true, 'and carry Practice')

// ── start and reload ────────────────────────────────────────────────

await practice.start()
assert.equal(practice.loaded, true)
assert.equal(practice.accent, 'var(--app-practice)')
assert.equal(practice.depth, 0)
assert.equal(practice.home.session.cards, 20, 'twenty, with a topic that has a pace in it')
assert.ok(practice.home.session.left > 20)
assert.equal(practice.home.ahead.length, 14)
assert.deepEqual(
  practice.topics.map((t) => t.name),
  ['Decisions', 'Hard conversations', 'Rust async', 'Spanish', 'Vocabulary', 'Music theory'],
  'by name, the paused one last',
)
assert.equal(practice.home.unsorted.cards, 2)
assert.equal(topicNamed('Decisions').open, 1)
assert.equal(topicNamed('Hard conversations').open, 1, 'one ready to begin counts')
assert.ok(topicNamed('Rust async').counts.waiting >= 3)
assert.equal(topicNamed('Rust async').counts.stuck, 1)
assert.deepEqual(
  Object.fromEntries(practice.home.open.map((r) => [r.id, r.stage ?? r.phase])),
  {
    'practice-case-offer': 'open',
    'practice-case-deadline': 'ready',
    'practice-gaps-streams': 'preparing',
    'practice-set-poker': 'planned',
    'practice-set-indexes': 'write',
    'practice-set-first-aid': 'ready',
  },
  'what is under way, and no set that has been added',
)
assert.equal(topicNamed('Rust async').today.cards, 4)
assert.equal(topicNamed('Spanish').counts.cards, 300)
assert.equal(topicNamed('Spanish').counts.unasked, 160)

{
  let reads = 0
  const real = api.practiceHome
  api.practiceHome = (...args) => (reads++, real(...args))
  await practice.start()
  assert.equal(reads, 0, 'back within a minute: nothing read again')
  practice.markStale()
  await practice.start()
  assert.equal(reads, 1, 'marked stale: read again')
  await practice.reload()
  assert.equal(reads, 2)
  api.practiceHome = real
}

const rust = topicNamed('Rust async').topic.id
const decisions = topicNamed('Decisions').topic.id

practice.openTopic(rust)
assert.equal(practice.depth, 1)
assert.deepEqual(practice.showing, { view: "a topic's page" })
await until('the topic’s rows', () => practice.rows !== null)
assert.ok(practice.rows.some((r) => r.state === 'retired'))

// ── a session, with each grade ──────────────────────────────────────

await practice.startSession(rust)
assert.equal(practice.place.at, 'session')
assert.equal(practice.depth, 2)
assert.equal(practice.session.cards.length, 4, 'three due and the one never asked')
assert.equal(practice.sessionCard.item.id, 'practice-rust-lock', 'likeliest forgotten first')
assert.equal(practice.sessionCard.topic, 'Rust async')

// Resuming: leave in the middle and come back to the same words.
practice.session.answering.said = 'No idea, bananas.'
practice.goHome()
practice.openTopic(rust)
await practice.startSession(rust)
assert.equal(practice.place.at, 'session')
assert.equal(practice.session.answering.said, 'No idea, bananas.')

await practice.checkCard()
assert.equal(practice.session.answering.stage, 'told')
assert.equal(practice.session.answering.grade, 'missed')
assert.ok(practice.session.answering.check.missing, 'and says what would improve it')

// Asking about it; a question that does not arrive keeps nothing.
practice.session.answering.asked = 'Put it another way'
assert.equal(await practice.askAboutCard(), true)
assert.equal(practice.session.answering.turns.length, 2)
assert.equal(practice.session.answering.asked, '')
practice.session.answering.asked = 'this one will fail'
assert.equal(await practice.askAboutCard(), false)
assert.equal(practice.session.answering.turns.length, 2)
assert.equal(practice.session.answering.asked, 'this one will fail', 'still in the box')
assert.ok(practice.problem)
assert.equal(practice.session.answering.asking, false)

// The fourth miss in a row: stuck, and the same screen decides what to do.
await practice.settleCard()
assert.equal(cardOf(practice.session.stuck).state, 'stuck')
assert.equal(practice.session.at, 0)
assert.equal(
  await practice.splitCard(practice.session.stuck.id, [
    'A guard is released when it is dropped.',
    'A future that is not polled drops nothing.',
  ]),
  true,
)
assert.equal(practice.session.stuck, null, 'the card that was split is gone, so it is left')
assert.equal(practice.session.at, 1)

practice.session.answering.said = 'It is cancelled and its locals are dropped.'
await practice.checkCard()
assert.equal(practice.session.answering.grade, 'partly')
await practice.settleCard()
assert.equal(practice.session.at, 2)

practice.session.answering.said = practice.sessionCard.question.answer.text
await practice.checkCard()
assert.equal(practice.session.answering.grade, 'gotIt')
assert.equal(practice.session.answering.check.missing, '')
await practice.settleCard()

// A check that fails still lets the person grade.
practice.session.answering.said = 'The check will fail on this.'
await practice.checkCard()
assert.equal(practice.session.answering.stage, 'told')
assert.equal(practice.session.answering.check, null)
assert.equal(practice.session.answering.grade, null)
assert.ok(practice.session.answering.problem)
await practice.settleCard()
assert.equal(practice.session.at, 3, 'not without a grade')
practice.session.answering.grade = 'gotIt'
await practice.settleCard()
assert.equal(practice.sessionCard, null, 'the session is over')
assert.deepEqual(practice.session.grades, ['missed', 'partly', 'gotIt', 'gotIt'])
practice.endSession()
assert.equal(practice.session, null)
assert.deepEqual(practice.place, { at: 'topic', id: rust })

// Without a model: look, and grade yourself.
await practice.startSession()
assert.ok(practice.sessionCard)
practice.showCardAnswer()
assert.equal(practice.session.answering.stage, 'told')
practice.endSession()

// ── a card turned over, and taken back ──────────────────────────────

{
  const spanish = topicNamed('Spanish').topic.id
  await practice.startSession(spanish)
  assert.equal(practice.session.cards.length, 20)
  const first = practice.sessionCard
  assert.equal(first.flip, true)
  assert.equal(first.days.length, 3)
  const before = cardOf(first.item)

  await practice.gradeCard('gotIt')
  assert.equal(practice.session.at, 0, 'not before the answer has been looked at')
  practice.showCardAnswer()
  await practice.gradeCard('gotIt')
  assert.equal(practice.session.at, 1, 'graded, and on to the next')
  assert.deepEqual(practice.session.grades, ['gotIt'])

  await practice.undoAnswer()
  assert.equal(practice.session.at, 0)
  assert.equal(practice.sessionCard.item.id, first.item.id)
  assert.equal(practice.session.answering.stage, 'told', 'with the answer showing')
  assert.equal(practice.session.answering.grade, null)
  assert.deepEqual(practice.session.grades, [])
  const after = cardOf(await api.practiceItem(first.item.id))
  assert.deepEqual(after.memory ?? null, before.memory ?? null)
  assert.deepEqual([after.misses, after.log.length], [before.misses, before.log.length])

  await practice.gradeCard('partly')
  assert.equal(practice.session.at, 1)

  // Its words were put right since: they stay, and the answer still goes.
  const words = (item, restart) => ({
    id: item.id,
    statement: 'Other words',
    topicId: item.topicId,
    questions: null,
    restart,
  })
  assert.equal(await practice.saveCard(words(first.item, false)), true)
  await practice.undoAnswer()
  const undone = cardOf(await api.practiceItem(first.item.id))
  assert.equal(undone.statement, 'Other words')
  assert.deepEqual(undone.memory ?? null, before.memory ?? null)
  assert.deepEqual([undone.misses, undone.log.length], [before.misses, before.log.length])

  // Begun afresh, it has no answer to take back.
  await practice.gradeCard('gotIt')
  assert.ok(practice.session.last)
  assert.equal(await practice.saveCard(words(first.item, true)), true)
  assert.equal(practice.session.last, null)
  practice.endSession()
}

// ── keeping ─────────────────────────────────────────────────────────

{
  practice.goHome()
  await practice.reload()
  const before = practice.home.unsorted.cards
  assert.equal(await practice.keep('   ', null), false)
  assert.equal(await practice.keep('Measure twice, cut once.', null), true)
  await practice.reload()
  assert.equal(practice.home.unsorted.cards, before + 1, 'in no topic, with no question asked')

  const rows = await api.listPracticeItems(null)
  const id = rows.at(-1).id
  assert.equal(rows.at(-1).work, 'prepare')
  await until('its questions are written', async () => !(await api.practiceItem(id)).work)
  assert.equal(cardOf(await api.practiceItem(id)).questions.length, 3)
  assert.ok(announced.some((c) => c.kind === 'practiceItem' && c.id === id))

  await practice.editCard(id)
  assert.equal(practice.sheet.kind, 'card')
  assert.equal(practice.sheet.item.id, id)
  practice.closeSheet()
  assert.equal(await practice.deleteItems([id]), true)
}

// ── topics ──────────────────────────────────────────────────────────

{
  const unnamed = await practice.newTopic()
  assert.equal(await practice.saveTopic(unnamed), null)
  assert.ok(practice.problem, 'a topic needs a name, and says so')

  const made = await practice.newTopic({ name: 'Poker', aim: 'Play position.', skills: [] })
  assert.equal((await practice.saveTopic(made)).name, 'Poker')
  assert.ok(topicNamed('Poker'))

  practice.deleteTopic(made)
  assert.match(practice.question.title, /Poker/)
  practice.question.cancel()
  assert.equal(practice.question, null)
  assert.ok(topicNamed('Poker'), 'asked, and told no')

  practice.deleteTopic(made)
  practice.question.options[0].run()
  await until('the topic goes', () => !topicNamed('Poker'))
}

// ── a round of questions ────────────────────────────────────────────

{
  practice.openTopic(rust)
  assert.equal(await practice.findGaps(rust, 'Pinning and cancellation'), true)
  assert.equal(practice.place.at, 'item')
  const id = practice.place.id
  await settled('the round is written', () => gapsOf(practice.item)?.phase === 'ready')

  // Another page and back: the words are still in the box.
  practice.gap.said = 'bananas'
  practice.goHome()
  assert.equal(practice.gap, null)
  await practice.reveal(id)
  assert.equal(practice.gap.said, 'bananas')
  assert.equal(practice.depth, 2, 'under its own topic')
  await practice.checkGap()
  assert.equal(practice.gap.grade, 'missed')
  await practice.settleGap()
  assert.equal(practice.gap.said, '', 'a fresh box for the next question')

  // Answered on another device: what was typed for it is not an answer to the
  // question that comes after it. Nor is it graded twice.
  practice.gap.said = 'for the second question'
  practice.showGapAnswer()
  practice.gap.grade = 'gotIt'
  await api.answerPracticeGap({ id, part: 0, question: 1, said: '', grade: 'missed' })
  await practice.reload()
  assert.deepEqual([practice.gap.said, practice.gap.stage], ['', 'asked'])
  await practice.settleGap()
  assert.equal(nextGap(gapsOf(practice.item)).part, 1, 'two misses stop a part')

  while (nextGap(gapsOf(practice.item))) {
    practice.gap.said = nextGap(gapsOf(practice.item)).asked.answer.text
    await practice.checkGap()
    assert.equal(practice.gap.grade, 'gotIt')
    await practice.settleGap()
  }
  assert.equal(gapsOf(practice.item).phase, 'done')
  assert.equal(practice.item.offers.length, 2, 'cards for the shaky part only')
  assert.equal(await practice.takeOffers(id, [0]), true)
  assert.equal(practice.item.offers[0].taken, true)
  await practice.reload()
  assert.match(topicNamed('Rust async').topic.notes, /shaky on Pinning/)

  // Stopped early.
  assert.equal(await practice.findGaps(rust, 'Executors'), true)
  await settled('the next round', () => gapsOf(practice.item)?.phase === 'ready')
  assert.equal(await practice.finishGaps(practice.place.id), true)
  assert.equal(gapsOf(practice.item).phase, 'done')
}

// ── a decision, from new to marked ──────────────────────────────────

{
  practice.openTopic(decisions)
  assert.equal(await practice.newCase('decide', decisions, 'pricing'), true)
  const id = practice.place.id
  await until('its page', () => practice.item?.id === id)
  assert.equal(caseOf(practice.item).phase, 'preparing')
  await settled('the case is written', () => caseOf(practice.item)?.phase === 'ready')
  await until('it has been looked at', async () => !(await api.practiceItem(id)).unseen)

  let body = caseOf(practice.item)
  assert.equal(body.guide.text, '', 'the guide is held back')
  assert.ok(body.facts.every((f) => !f.label && !f.body.text))

  assert.equal(await practice.say(id, 'What is our runway?'), true)
  assert.equal(await practice.say(id, 'What colour is the sky?'), true)
  body = caseOf(practice.item)
  assert.equal(body.phase, 'open')
  assert.deepEqual(body.turns[1].facts, [2])
  assert.ok(body.facts[2].revealed && body.facts[2].body.text)
  assert.equal(body.turns[3].text, 'The case does not say.')

  // What does not arrive keeps nothing and loses nothing.
  practice.drafts[id] = 'Will this fail?'
  assert.equal(await practice.say(id, practice.drafts[id]), false)
  assert.equal(caseOf(practice.item).turns.length, 4)
  assert.equal(caseOf(await api.practiceItem(id)).turns.length, 4)
  assert.equal(practice.drafts[id], 'Will this fail?')
  assert.equal(practice.sending, null)
  assert.ok(practice.problem)

  assert.equal(await practice.finishCase(id, '  '), false, 'a decision needs an answer')
  assert.equal(await practice.finishCase(id, 'I would raise prices for new customers only.'), true)
  assert.equal(caseOf(practice.item).phase, 'marking')
  await settled('the marks', () => caseOf(practice.item)?.phase === 'done')

  body = caseOf(practice.item)
  assert.ok(body.guide.text, 'the guide opens with the marks')
  assert.ok(body.result.counter)
  assert.ok(body.result.marks.some((m) => m.shown === 'shown'))
  const said = [...body.turns.map((t) => t.text), body.answer].join('\n')
  for (const mark of body.result.marks) {
    if (mark.quote) assert.ok(said.includes(mark.quote), 'a quote is something that was said')
  }
  assert.ok(practice.item.offers.length > 0)

  assert.equal(await practice.setMark(id, 0, { struck: true }), true)
  assert.equal(caseOf(practice.item).result.marks[0].struck, true)
  assert.equal(await practice.askAboutCase(id, 'Why that mark?'), true)
  assert.equal(caseOf(practice.item).result.after.length, 2)

  assert.equal(await practice.tryAgain(id), true)
  assert.notEqual(practice.place.id, id)
  await until('the second go', () => practice.item?.id === practice.place.id)
  assert.equal(caseOf(practice.item).turns.length, 0)

  // Marked by the person, without waiting for a model.
  const again = practice.place.id
  await practice.finishCase(again, 'Wait a quarter.')
  assert.equal(await practice.markYourself(again), true)
  assert.equal(caseOf(practice.item).result.bySelf, true)
  practice.back()
  assert.deepEqual(practice.place, { at: 'topic', id: decisions })
}

// ── bringing things in ──────────────────────────────────────────────

{
  practice.openTopic(rust)
  await practice.reload()
  const before = practice.rows.length
  const two = JSON.stringify([{ statement: 'One.' }, { ask: 'What is two?', answer: 'Two.' }])
  assert.equal(await practice.importText(two, rust), true)
  assert.equal(practice.rows.length, before + 2)
  for (const bad of ['not json', '["One."]', '{"cases":[{"title":"The offer"}]}']) {
    assert.equal(await practice.importText(bad, rust), false)
    assert.ok(practice.problem)
  }
  assert.equal(practice.rows.length, before + 2)

  const chapter = { fileId: 'file-1', section: 1, label: 'Chapter 4', make: 'cards' }
  assert.equal(await practice.importChapter({ ...chapter, topicId: rust }), true)
  assert.ok(practice.rows.some((r) => r.kind === 'import'))
  await settled('the chapter is read', () => !practice.rows.some((r) => r.kind === 'import'))
  assert.equal(practice.rows.length, before + 5)
}

// ── two pages opened quickly, and one that is not there ─────────────

{
  const real = api.practiceItem
  api.practiceItem = async (id) => {
    if (id === 'practice-case-offer') await sleep(100)
    return real(id)
  }
  practice.openItem('practice-case-offer')
  practice.openItem('practice-case-contract')
  await sleep(200)
  assert.equal(practice.item.id, 'practice-case-contract', 'the last one asked for')
  api.practiceItem = real

  practice.openItem('practice-nothing')
  await until('it is found to be gone', () => practice.gone)
  assert.equal(practice.item, null)

  // Not being able to read one says so, and says nothing about its being
  // deleted.
  api.practiceItem = async () => {
    throw new Error('no answer')
  }
  practice.openItem('practice-case-offer')
  await until('it says why', () => practice.problem)
  assert.equal(practice.gone, false)
  api.practiceItem = real
  await practice.reload()
  assert.equal(practice.item.id, 'practice-case-offer')

  // Back from something a notice led to is its own topic, and not the one
  // that happened to be open.
  practice.openTopic(rust)
  await practice.reveal('practice-case-offer')
  practice.back()
  assert.equal(practice.place.id, decisions)
}

// ── a card not to be asked any more ─────────────────────────────────

{
  practice.session = null
  const card = async (statement) => {
    const { id } = await api.keepPracticeCard({ statement, topicId: null, question: null })
    return { item: await api.practiceItem(id), question: null }
  }
  const [one, two, three] = [await card('One.'), await card('Two.'), await card('Three.')]
  const ids = [one, two, three].map((c) => c.item.id)
  await practice.startSession(null)
  practice.session.cards = [one, two, three]
  await practice.deleteItems([ids[1]])
  assert.deepEqual([practice.session.at, practice.session.cards.length], [0, 2])
  await practice.setCardState([ids[0]], 'retired')
  assert.equal(practice.sessionCard.item.id, ids[2])
  await practice.setCardState([ids[2]], 'learning')
  assert.equal(practice.sessionCard.item.id, ids[2], 'one that is still to be asked stays')
  await practice.splitCard(ids[2], ['Three, a.', 'Three, b.'])
  assert.equal(practice.sessionCard, null)

  // What it says is left of the day is counted as the session itself was:
  // over a topic, only that topic's.
  await practice.startSession(rust)
  const { length } = practice.session.cards
  for (let i = 0; i < length; i++) practice.nextCard()
  await until('the rest is counted', () => practice.session.left > 0)
  const { topics, session } = await api.practiceHome(todayIso())
  const { left } = topics.find((t) => t.topic.id === rust).today
  assert.equal(practice.session.left, left)
  assert.ok(left < session.left)
  practice.endSession()
}

// ── saving a card nobody reworded ───────────────────────────────────

{
  const question = { rung: 'recall', ask: { text: 'Why?' }, answer: { text: 'So.' }, mistakes: [] }
  const { id } = await api.keepPracticeCard({ statement: 'So it is.', topicId: null, question })
  const saved = { id, statement: 'So it was.', topicId: null, questions: null }
  assert.equal(await practice.saveCard(saved), true)
  const body = cardOf(await api.practiceItem(id))
  assert.equal(body.statement, 'So it was.')
  assert.equal(body.questions[0].ask.text, 'Why?')

  // In a session, what stood in for a card's questions stays on the screen
  // when they are written meanwhile, and one of its own is redrawn as edited.
  const explain = { ...question, rung: 'explain' }
  const plain = await api.keepPracticeCard({
    statement: 'It is so.',
    topicId: null,
    question: null,
  })
  const standIn = { ...explain, ask: { text: 'In your own words?' } }
  await practice.startSession(null)
  practice.session.cards = [
    { item: plain, question: standIn },
    { item: await api.practiceItem(id), question: body.questions[0] },
  ]
  const change = (card, ask) =>
    practice.saveCard({
      id: card,
      statement: 'It is so, or was.',
      topicId: null,
      questions: [{ ...(card === id ? question : explain), ask: { text: ask } }],
    })
  await change(plain.id, 'Why is it so?')
  await change(id, 'Why, though?')
  const shown = practice.session.cards.map((c) => c.question.ask.text)
  assert.deepEqual(shown, ['In your own words?', 'Why, though?'])
  practice.endSession()
}

// ── kept from somewhere else ────────────────────────────────────────

{
  app.section = 'notes'
  await practice.keep('Worth keeping.', null)
  assert.equal(practice.stale, true, 'read again on the way back in')
  app.section = 'practice'
  practice.openTopic(null)
  await practice.keep('Worth keeping too.', null)
  await until('it is listed', () => practice.rows?.some((r) => r.title === 'Worth keeping too.'))
}

// ── a set, added and taken out again ────────────────────────────────

{
  app.section = 'practice'
  practice.goHome()
  practice.openItem('practice-set-first-aid')
  await until('the set', () => setOf(practice.item)?.stage === 'ready')
  const cards = toAdd(setOf(practice.item))
  const pace = { newADay: 5, mostADay: 50 }
  assert.equal(await practice.addSet('practice-set-first-aid', null, pace), true)
  assert.equal(practice.place.at, 'topic')
  const { id } = practice.place
  await settled('its topic', () => practice.rows?.length === cards + 1)
  assert.equal(topicNamed('First aid at home').topic.id, id)
  assert.equal(topicNamed('First aid at home').counts.unasked, cards)

  const toast = notify.toasts.at(-1)
  assert.equal(toast.action.label, 'Undo')
  notify.act(toast)
  await until('the topic goes', () => !topicNamed('First aid at home'))
  await until(
    'the set is as it was',
    async () => setOf(await api.practiceItem('practice-set-first-aid')).stage === 'ready',
  )
}

// ── a deck goes in when its sheet has been closed ───────────────────

function deck(name) {
  return {
    source: { text: 'uno\tone\ndos\ttwo\ntres\tthree' },
    choice: { decks: [], columns: null },
    name,
    topicId: null,
    pace: null,
    flip: true,
  }
}

{
  app.section = 'practice'
  practice.goHome()
  practice.sheet = { kind: 'import', topicId: null, fileId: null }
  const adding = practice.addDeck(deck('Numbers'))
  practice.closeSheet()
  assert.equal(practice.adding.name, 'Numbers')
  assert.equal(await practice.addDeck(deck('Another')), false, 'one at a time')
  assert.equal(await adding, true)
  assert.equal(practice.adding, null)
  assert.deepEqual(practice.place, { at: 'home' }, 'they had gone on to something else')
  assert.equal(notify.toasts.at(-1).title, 'Added 3 cards')
  await until('it is listed', () => topicNamed('Numbers'))
  practice.openTopic(topicNamed('Numbers').topic.id)
  await settled('its topic', () => practice.rows?.length === 3)
  assert.equal(topicNamed('Numbers').topic.flip, true)
}

// The computer that has the vault not answering says nothing about the deck.
{
  const { practiceDeckProgress } = api
  let asked = 0
  api.practiceDeckProgress = async (job) => {
    if (++asked === 1) throw new VaultError('network', 'No answer.')
    return practiceDeckProgress(job)
  }
  assert.equal(await practice.addDeck(deck('Slow line')), true)
  assert.ok(asked > 1)
  assert.equal(practice.problem, null)
  api.practiceDeckProgress = practiceDeckProgress
}

// ── the lock ────────────────────────────────────────────────────────

{
  practice.openTopic(rust)
  await practice.startSession()
  assert.equal(await practice.findGaps(rust, 'Wakers'), true)
  await settled('one more round', () => gapsOf(practice.item)?.phase === 'ready')
  const round = practice.item
  practice.drafts['practice-case-offer'] = 'half a question'
  practice.gap.said = 'half an answer'
  practice.create()
  practice.deleteTopic(practice.topics[0])
  const adding = practice.addDeck(deck('Cut short'))
  assert.ok(practice.adding)
  const reading = practice.reload()
  practice.reset()
  await reading
  assert.equal(practice.adding, null, 'a deck on its way in is not spoken of after the lock')
  assert.equal(await adding, false)
  assert.equal(practice.adding, null)
  assert.equal(practice.question, null)
  assert.equal(practice.sheet, null)
  assert.deepEqual(practice.place, { at: 'home' })
  assert.equal(practice.depth, 0)
  assert.equal(practice.home, null, 'and nothing read before it lands after')
  assert.equal(practice.rows, null)
  assert.equal(practice.item, null)
  assert.equal(practice.session, null)
  assert.equal(practice.gap, null)
  assert.deepEqual(practice.drafts, {})
  assert.equal(practice.problem, null)
  assert.equal(practice.loaded, false)
  await practice.reveal(round.id)
  assert.equal(practice.gap.said, '', 'nor what was typed in a round')
  await practice.flush()
}

await close()
console.log('practice-store: all checks passed')

// `app.start()` arms the idle-vault poll, which would otherwise hold this
// process open for ever.
process.exit(0)
