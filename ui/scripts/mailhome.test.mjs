// Behaviour checks for the mail home's pure wording -- see `lib/mail/mailhome.ts`.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({ window: globalThis, location: new URL('http://localhost/'), navigator: true })

const { module: lib, close } = await load('/src/lib/mail/mailhome.ts')
const {
  bulkSentence,
  recommendationText,
  recommendationActions,
  noisyId,
  noisyLine,
  tidiedLine,
  searchValue,
  noisyQuery,
  recommendationTarget,
  mailPanelHasContent,
} = lib

const day = (personal, bulk) => ({ date: '2026-12-18', personal, bulk })

assert.equal(bulkSentence([]), '')
assert.equal(bulkSentence([day(0, 0), day(0, 0)]), '', 'nothing arrived, nothing to say')
assert.equal(
  bulkSentence([
    day(50, 0),
    day(10, 0),
    day(9, 0),
    day(0, 0),
    day(0, 0),
    day(0, 0),
    day(0, 0),
    day(0, 81),
  ]),
  'This week, 81% of your mail was bulk.',
  'the last seven days only',
)
assert.equal(bulkSentence([day(10, 0), day(9, 1)]), 'This week, 95% of your mail was personal.')
assert.equal(bulkSentence([day(2, 2)]), 'This week, half your mail was bulk.')

assert.equal(
  recommendationText({
    type: 'archiveOld',
    category: 'promotions',
    name: 'Promotions',
    count: 38,
    days: 7,
  }),
  '38 conversations in Promotions older than a week',
)
assert.equal(
  recommendationText({
    type: 'archiveAutomatically',
    category: 'promotions',
    name: 'Promotions',
    byHand: 6,
    days: 3,
  }),
  'You archived Promotions by hand 6 times this week',
)
assert.equal(
  recommendationText({
    type: 'unsubscribe',
    account: 'a',
    email: 'hello@morning.example',
    name: 'Morning Brew',
    unopened: 6,
  }),
  'You haven’t opened Morning Brew’s last 6',
)
assert.equal(
  recommendationText({
    type: 'unsubscribe',
    account: 'a',
    email: 'hello@morning.example',
    name: null,
    unopened: 6,
  }),
  'You haven’t opened hello@morning.example’s last 6',
)
assert.equal(
  recommendationText({ type: 'clearCodes', category: 'codes', count: 12 }),
  '12 old sign-in codes',
)
assert.equal(
  recommendationText({ type: 'archiveInvites', count: 3 }),
  '3 invitations still in your Inbox',
)
assert.equal(
  recommendationText({ type: 'turnOnScreener' }),
  'Hold mail from new senders until you say yes',
)

assert.deepEqual(
  recommendationActions({
    type: 'archiveOld',
    category: 'promotions',
    name: 'Promotions',
    count: 38,
    days: 7,
  }).map((a) => a.label),
  ['Archive them', 'Do this automatically'],
)
assert.deepEqual(
  recommendationActions({
    type: 'archiveAutomatically',
    category: 'promotions',
    name: 'Promotions',
    byHand: 6,
    days: 3,
  }).map((a) => a.label),
  ['Archive them after 3 days'],
)
assert.deepEqual(
  recommendationActions({
    type: 'clearCodes',
    category: 'codes',
    count: 12,
  }).map((a) => a.label),
  ['Move to Trash', 'Trash them after a day'],
)
assert.deepEqual(
  recommendationActions({ type: 'unsubscribe', account: 'a', email: 'x@y.z', unopened: 6 }).map(
    (a) => a.label,
  ),
  ['Unsubscribe'],
)
assert.deepEqual(
  recommendationActions({ type: 'archiveInvites', count: 2 }).map((a) => a.label),
  ['Archive them'],
)
assert.deepEqual(
  recommendationActions({ type: 'turnOnScreener' }).map((a) => a.label),
  ['Turn on the Screener'],
)

assert.equal(noisyLine({ count: 42, opened: 3 }), '42 this week · opened 3')
assert.equal(
  noisyLine({ count: 42, opened: 3, ignoredUnsubscribe: true }),
  '42 this week · opened 3 · still writing after you unsubscribed',
)
assert.equal(
  noisyId({ account: 'a1', email: 'news@morning.example' }),
  'noisy:a1:news@morning.example',
  'as the server names it, or a row put away would not stay away',
)
assert.equal(tidiedLine({ today: 0 }), '')
assert.equal(tidiedLine({ today: 214 }), 'Tidied 214 conversations today')

// Clicking a row searches for its mail.
assert.equal(noisyQuery({ email: 'news@morning.example' }), 'from:news@morning.example')
assert.equal(
  noisyQuery({ email: 'me+deals@shop.example' }),
  'from:me+deals@shop.example',
  'a plus is left alone',
)
assert.equal(searchValue('Sign-in codes'), '"Sign-in codes"')
assert.equal(searchValue('Receipts'), 'Receipts')
assert.equal(searchValue('Say "hi" now'), '"Say hi now"', 'a quote inside would end the quoting')
assert.equal(searchValue('  Two   spaces '), '"Two spaces"')

const search = (kind, name) => recommendationTarget(kind, name)
assert.deepEqual(
  search({ type: 'archiveOld', category: 'promotions', name: 'Promotions', count: 38, days: 7 }),
  { type: 'search', query: 'category:Promotions in:inbox older_than:7d' },
)
assert.deepEqual(
  search({ type: 'archiveOld', category: 'news', name: 'Daily news', count: 4, days: 3 }),
  { type: 'search', query: 'category:"Daily news" in:inbox older_than:3d' },
)
assert.deepEqual(
  search({ type: 'archiveAutomatically', category: 'promotions', name: '', byHand: 6, days: 3 }),
  { type: 'search', query: 'category:promotions in:inbox' },
  'the id stands in for a missing name',
)
assert.deepEqual(
  search({ type: 'unsubscribe', account: 'a', email: 'a+b@x.example', unopened: 6 }),
  { type: 'search', query: 'from:a+b@x.example' },
)
assert.deepEqual(search({ type: 'clearCodes', category: 'codes', count: 12 }, 'Sign-in codes'), {
  type: 'search',
  query: 'category:"Sign-in codes" older_than:1d',
})
assert.deepEqual(search({ type: 'clearCodes', category: 'codes', count: 12 }), {
  type: 'search',
  query: 'category:codes older_than:1d',
})
assert.deepEqual(search({ type: 'archiveInvites', count: 2 }), {
  type: 'search',
  query: 'has:invite in:inbox',
})
assert.deepEqual(search({ type: 'turnOnScreener' }), { type: 'screener' })

const home = { noisy: [], recommendations: [], worthALook: undefined }
assert.equal(mailPanelHasContent('mailNoisy', null), true, 'before it loads, cards show')
assert.equal(mailPanelHasContent('mailNoisy', home), false)
assert.equal(mailPanelHasContent('mailSuggestions', home), false)
assert.equal(mailPanelHasContent('mailWorthALook', home), false)
assert.equal(mailPanelHasContent('mailCounts', home), true)
assert.equal(mailPanelHasContent('mailNoisy', { ...home, noisy: [{}] }), true)

close()
process.exit(0)
