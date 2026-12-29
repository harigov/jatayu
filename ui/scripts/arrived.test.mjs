// `lib/notices/arrived.ts`: what is said after a tapped notification has
// opened something, and when nothing is.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({ window: globalThis, location: new URL('http://localhost/'), navigator: true })

const { module, close } = await load('/src/lib/notices/arrived.ts')
const { explanationFor, wantsAnswer } = module

const told = (extra = {}) => ({
  source: 'schedule',
  title: 'Rescheduled for you',
  text: 'Moved “Draft the Q1 plan” to Thursday.',
  asks: false,
  ...extra,
})

assert.deepEqual(explanationFor({ app: 'todo', item: 't1' }, told()), {
  title: 'Rescheduled for you',
  body: 'Moved “Draft the Q1 plan” to Thursday. Nothing for you to do.',
  sticky: false,
  failed: false,
})
assert.deepEqual(explanationFor({ conversation: 'c1' }, told({ text: 'Send it?', asks: true })), {
  title: 'Rescheduled for you',
  body: 'Send it? Needs your answer.',
  sticky: true,
  failed: false,
})
// A sentence is closed before the next, and a title is not said twice.
assert.equal(
  explanationFor({ app: 'todo' }, told({ text: 'Due today at 5 PM' })).body,
  'Due today at 5 PM. Nothing for you to do.',
)
assert.equal(
  explanationFor({ app: 'todo' }, told({ text: 'Rescheduled for you.' })).body,
  'Nothing for you to do.',
)
// Something that failed is not said to want nothing.
assert.equal(
  explanationFor({ app: 'health' }, told({ text: 'Sign in again.', failed: true })).body,
  'Sign in again.',
)
assert.equal(explanationFor({ app: 'health' }, told({ failed: true })).failed, true)
// Nor is something urgent: a reminder or a dose is there to be done.
assert.equal(
  explanationFor({ app: 'todo', item: 't1' }, told({ text: 'Reminder.', urgent: true })).body,
  'Reminder.',
)

// Activity has the words already.
for (const opened of [
  { notice: 'n1' },
  { settings: { tab: 'activity', part: 'recent' } },
  { settings: { tab: 'activity', part: 'changes' } },
]) {
  assert.equal(explanationFor(opened, told()), null, JSON.stringify(opened))
}
assert.ok(explanationFor({ settings: { tab: 'backup', part: null } }, told()))

// A message or an event explains itself; its app alone does not.
for (const [source, app] of [
  ['mail', 'mail'],
  ['mail-waiting', 'mail'],
  ['calendar', 'calendar'],
]) {
  assert.equal(explanationFor({ app, item: 'x:1' }, told({ source })), null, source)
  assert.ok(explanationFor({ app }, told({ source })), `${source} with no item`)
}
// A deadline found in mail opens a task, which does not say where it came from.
assert.ok(explanationFor({ app: 'todo', item: 't1' }, told({ source: 'mail' })))

const notice = (extra = {}) => ({ state: 'open', urgency: 'normal', ...extra })
assert.ok(wantsAnswer(notice({ answers: [{ label: 'Send', value: 'send' }] })))
assert.ok(wantsAnswer(notice({ reply: { type: 'ask', id: 'q', words: true } })))
assert.ok(wantsAnswer(notice({ reply: { type: 'question', id: 'q' } })))
assert.ok(wantsAnswer(notice({ urgency: 'high', reply: { type: 'conversation' } })))
assert.ok(!wantsAnswer(notice({ reply: { type: 'conversation' } })))
assert.ok(!wantsAnswer(notice({ urgency: 'high' })), 'urgent, with nothing to say back')
assert.ok(!wantsAnswer(notice({ state: 'answered', reply: { type: 'ask', id: 'q' } })))

await close()
console.log('arrived: all checks passed')
