// `lib/mail/senders.ts`: which senders Quick cleanup's filters let through, how
// many each would leave, the order they come in, what a row says of them,
// and the menu they share with the panel's noisy senders.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module: m, close } = await load('/src/lib/mail/senders.ts')
const {
  filterCounts,
  nameSenders,
  passes,
  SENDER_FILTERS,
  SENDER_SORTS,
  senderFacts,
  senderMenu,
  sortSenders,
} = m

const now = Date.parse('2026-12-20T12:00:00Z')
const daysAgo = (days) => new Date(now - days * 86_400_000).toISOString()

/** Somebody ordinary: read, answered, at a common domain. */
const sender = (over = {}) => ({
  email: 'petra@example.com',
  name: 'Petra Raman',
  messages: 4,
  unread: 1,
  threads: ['t1'],
  accounts: ['a1'],
  latest: daysAgo(2),
  oldest: daysAgo(40),
  bytes: 1000,
  newest: 'm1',
  unusualDomain: false,
  answered: true,
  ignoredUnsubscribe: false,
  blocked: false,
  history: { received: 9, read: 8 },
  spamSigns: [],
  likelySpam: false,
  ...over,
})
const on = (...ids) => new Set(ids)

// ── each filter, and both ways ───────────────────────────────────────

const cases = {
  likelySpam: { likelySpam: true },
  neverRead: { history: { received: 9, read: 0 } },
  neverAnswered: { answered: false },
  unusualDomain: { unusualDomain: true },
  ignoredUnsubscribe: { ignoredUnsubscribe: true },
  mailingList: { unsubscribe: 'oneClick' },
  wroteOnce: { history: { received: 1, read: 1 } },
  goneQuiet: { latest: daysAgo(120) },
}
assert.deepEqual(
  SENDER_FILTERS.map((f) => f.id).sort(),
  Object.keys(cases).sort(),
  'every filter is checked here',
)
for (const [id, over] of Object.entries(cases)) {
  assert.equal(passes(sender(over), on(id), now), true, `${id} lets one through`)
  assert.equal(passes(sender(), on(id), now), false, `${id} leaves the ordinary one out`)
}
assert.equal(passes(sender(), on(), now), true, 'no filter, no question')
assert.equal(
  passes(sender({ likelySpam: true, blocked: true }), on('likelySpam'), now),
  false,
  'somebody blocked is dealt with',
)
assert.equal(
  passes(sender({ unsubscribedAt: daysAgo(3) }), on('mailingList'), now),
  true,
  'a list that was asked to stop is still a list',
)

// What needs the count says nothing before it has landed.
const uncounted = sender({ history: null, answered: false })
for (const id of SENDER_FILTERS.filter((f) => f.history).map((f) => f.id)) {
  assert.equal(passes(uncounted, on(id), now), false, `${id} waits for the count`)
}

// All of them at once, not any.
const spam = sender({ ...cases.neverRead, ...cases.neverAnswered, ...cases.unusualDomain })
assert.equal(passes(spam, on('neverRead', 'neverAnswered', 'unusualDomain'), now), true)
assert.equal(passes(spam, on('neverRead', 'goneQuiet'), now), false)

// ── how many each would leave ────────────────────────────────────────

{
  const list = [sender(), spam, sender(cases.unusualDomain), sender(cases.goneQuiet)]
  const all = filterCounts(list, on(), now)
  assert.equal(all.unusualDomain, 2)
  assert.equal(all.neverRead, 1)
  assert.equal(all.goneQuiet, 1)
  const narrowed = filterCounts(list, on('unusualDomain'), now)
  assert.equal(narrowed.unusualDomain, 2, 'one that is on says how many there are')
  assert.equal(narrowed.neverRead, 1, 'the others, how many would be left')
  assert.equal(narrowed.goneQuiet, 0)
}

// ── order ────────────────────────────────────────────────────────────

{
  const a = sender({ email: 'a', unread: 1, bytes: 10, latest: daysAgo(1) })
  const b = sender({ email: 'b', unread: 5, bytes: 90, latest: daysAgo(9) })
  const c = sender({ email: 'c', unread: 5, bytes: 50, latest: daysAgo(4) })
  const list = [a, b, c]
  const order = (by) => sortSenders(list, by).map((s) => s.email)
  assert.deepEqual(order('emails'), ['a', 'b', 'c'], 'as they came')
  assert.deepEqual(order('unread'), ['b', 'c', 'a'], 'a tie keeps the order they came in')
  assert.deepEqual(order('quiet'), ['b', 'c', 'a'])
  assert.deepEqual(order('space'), ['b', 'c', 'a'])
  assert.deepEqual(
    list.map((s) => s.email),
    ['a', 'b', 'c'],
    'and the list itself is left alone',
  )
  assert.equal(SENDER_SORTS[0].id, 'emails')
}

// ── what a row says ──────────────────────────────────────────────────

assert.deepEqual(senderFacts(sender()), ['Read 8 of 9', 'You have written to them'])
assert.deepEqual(
  senderFacts(
    sender({
      email: 'win@prizes-now.top',
      answered: false,
      unusualDomain: true,
      ignoredUnsubscribe: true,
      history: { received: 3, read: 0 },
      spamSigns: ['borrowedName'],
    }),
  ),
  [
    'Still writing after you unsubscribed',
    'Named after another address',
    '.top address',
    'Never read',
    'Never answered',
  ],
)
assert.deepEqual(
  senderFacts(sender({ history: null, answered: false })),
  [],
  'never "never read" before it is known',
)

assert.equal(nameSenders([]), '')
assert.equal(nameSenders(['Ann']), 'Ann')
assert.equal(nameSenders(['Ann', 'Bo']), 'Ann and Bo')
assert.equal(nameSenders(['Ann', 'Bo', 'Cy']), 'Ann, Bo and Cy')
assert.equal(nameSenders(['Ann', 'Bo', 'Cy', 'Di', 'Ed']), 'Ann, Bo and 3 others')

// ── the menu ─────────────────────────────────────────────────────────

{
  const run = () => {}
  const labels = (deeds) =>
    senderMenu(deeds)
      .filter((i) => i.kind !== 'separator')
      .map((i) => i.label)
  const all = {
    who: 'Acme',
    show: run,
    markRead: run,
    categories: [{ label: 'Newsletters', run }],
    putAway: run,
    unsubscribe: run,
    archive: run,
    spam: run,
    block: run,
    blockDomain: { domain: 'acme.top', run },
    removeAll: run,
    trash: run,
  }
  assert.deepEqual(labels(all), [
    'Show their mail',
    'Mark read',
    'Move to category',
    'Leave off this list',
    'Unsubscribe…',
    'Archive',
    'Mark as spam',
    'Block Acme',
    'Block everyone at acme.top',
    'Remove all from Acme…',
    'Trash',
  ])
  assert.deepEqual(
    labels({ who: 3, archive: run, block: run, trash: run, unsubscribe: null, categories: [] }),
    ['Archive', 'Block 3 senders', 'Trash'],
    'what a list cannot do is not offered',
  )
  const few = senderMenu({ who: 3, markRead: run, trash: run })
  assert.notEqual(few[0].kind, 'separator')
  assert.notEqual(few.at(-1).kind, 'separator')
  assert.equal(few.filter((i) => i.kind === 'separator').length, 1, 'no rule beside a rule')
}

await close()
console.log('senders: all checks passed')
