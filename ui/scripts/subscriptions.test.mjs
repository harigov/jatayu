// `lib/money/subscriptions.ts`: which part of the pane each subscription is in,
// what is worth a look, and the sentences about it.

import { load, makeCheck } from './harness.mjs'

Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'node', language: 'en-US' },
  configurable: true,
})

const { module: subs, close } = await load('/src/lib/money/subscriptions.ts')
const { check, ok, finish } = makeCheck()

const sub = (key, over = {}) => ({
  key,
  payee: key,
  amount: 1549,
  currency: 'USD',
  cadence: 'monthly',
  first: '2026-01-03',
  last: '2026-12-03',
  next: '2027-01-03',
  state: 'found',
  isNew: false,
  previousAmount: null,
  changedOn: null,
  chargedAfterCancel: null,
  markedOn: null,
  ...over,
})
const today = '2026-12-21'

const list = [
  sub('a'),
  sub('b', { state: 'confirmed', next: null }),
  sub('c', { state: 'cancelled', next: null, chargedAfterCancel: '2026-12-03' }),
  sub('d', { state: 'dismissed' }),
]
const keys = (part) => part.map((s) => s.key)
const parts = subs.sections(list)
check(
  'sections',
  [keys(parts.going), keys(parts.stopped), keys(parts.cancelled), keys(parts.dismissed)],
  [['a'], ['b'], ['c'], ['d']],
)
check('a row just answered stays', keys(subs.sections(list, { d: 'going' }).going), ['a', 'd'])

const look = subs.worthALook(
  [
    sub('new', { isNew: true }),
    sub('kept', { isNew: true, state: 'confirmed' }),
    sub('up', { previousAmount: 1399, changedOn: '2026-12-03' }),
    sub('down', { previousAmount: 1799, changedOn: '2026-12-03' }),
    sub('long ago', { previousAmount: 1399, changedOn: '2026-09-03' }),
    list[2],
  ],
  today,
)
check(
  'worth a look, in order',
  look.map((w) => w.id),
  ['after:c', 'up:up', 'new:new'],
)
const words = subs.worthSentence(look[1], today)
ok('old and new price', words.includes('$13.99') && words.includes('$15.49'))
ok('after cancelling', subs.worthSentence(look[0], today).includes('after you cancelled it'))

check('price words', subs.priceWords(sub('a', { cadence: 'yearly' })), '$15.49 a year')
ok('next', subs.whenWords(sub('a'), today).startsWith('Next '))
ok('stopped says last', subs.whenWords(list[1], today).startsWith('Last charged '))
check('undo of a found one clears', subs.verdictOf(sub('a')), null)
check('undo of a confirmed one', subs.verdictOf(list[1]), 'confirmed')

await close()
finish('subscriptions')
