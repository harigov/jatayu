// Behaviour checks for the Screener's pure logic: the words on a waiting
// sender's card, the order the cards are drawn in, and the public-domain
// settings helpers.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module: screenerLib, close } = await load('/src/lib/mail/screener.ts')
const {
  isFadedReason,
  screenerSenderName,
  fadedReason,
  screenerReason,
  sortScreenerWaiting,
  cleanPublicDomain,
} = screenerLib

// ── Card text ────────────────────────────────────────────────────────

assert.equal(screenerReason('new'), 'New sender')
assert.equal(isFadedReason('new'), false)

const faded = (stats) => ({ faded: { days: 90, spike: false, unopenedIssues: 6, ...stats } })

assert.equal(isFadedReason(faded({ received: 34, opened: 1 })), true)
assert.equal(
  screenerReason(faded({ received: 34, opened: 1 })),
  'You opened 1 of 34 in the last 90 days',
)
assert.equal(
  fadedReason({ received: 34, opened: 1, days: 60, spike: false, unopenedIssues: 0 }),
  'You opened 1 of 34 in the last 60 days',
)
assert.equal(
  screenerReason(faded({ received: 9, opened: 1, spike: true, unopenedIssues: 0 })),
  'Sending much more than before: 9 in the last 90 days',
  'a spike says the mail picked up, with the count over the whole window',
)
assert.equal(
  screenerReason(faded({ received: 6, opened: 0, unopenedIssues: 6 })),
  'You haven’t opened their last 6',
  'a newsletter with too few messages for the quiet rule says the unopened streak',
)
assert.equal(
  screenerReason(faded({ received: 50, opened: 0, unopenedIssues: 6 })),
  'You opened 0 of 50 in the last 90 days',
  'the quiet rule wins when both would describe the sender',
)

assert.equal(
  screenerSenderName({ name: '  Petra Raman  ', email: 'petra@example.com' }),
  'Petra Raman',
)
assert.equal(screenerSenderName({ name: null, email: 'petra@example.com' }), 'petra@example.com')
assert.equal(screenerSenderName({ name: '   ', email: 'petra@example.com' }), 'petra@example.com')

// ── Card order (grouping) ────────────────────────────────────────────

const sender = (email, since, account = 'acct-g') => ({
  account,
  email,
  name: null,
  organisation: null,
  reason: 'new',
  since,
  letThrough: false,
  threads: [],
  count: 0,
})

const input = [
  sender('older@example.com', '2026-12-15T10:00:00Z'),
  sender('newest@example.com', '2026-12-18T10:00:00Z'),
  sender('middle@example.com', '2026-12-17T10:00:00Z'),
]
const ordered = sortScreenerWaiting(input)
assert.deepEqual(
  ordered.map((s) => s.email),
  ['newest@example.com', 'middle@example.com', 'older@example.com'],
  'newest waiting first',
)

const tied = sortScreenerWaiting([
  sender('b@example.com', '2026-12-18T10:00:00Z', 'acct-f'),
  sender('a@example.com', '2026-12-18T10:00:00Z', 'acct-g'),
  sender('a@example.com', '2026-12-18T10:00:00Z', 'acct-f'),
])
assert.deepEqual(
  tied.map((s) => `${s.account}/${s.email}`),
  ['acct-f/a@example.com', 'acct-g/a@example.com', 'acct-f/b@example.com'],
  'a tie is broken by address then account, never left to the input order',
)
assert.equal(input[0].email, 'older@example.com', 'the input array is not sorted in place')

// ── Public domains ───────────────────────────────────────────────────

assert.equal(cleanPublicDomain('  Example.COM.  '), 'example.com')
assert.equal(cleanPublicDomain('Petra <petra@Acme.example>'), 'acme.example')
assert.equal(cleanPublicDomain(''), null)
assert.equal(cleanPublicDomain('not a domain'), null)
assert.equal(cleanPublicDomain('localhost'), null)

await close()
console.log('screener: all checks passed')
