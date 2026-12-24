// `lib/money/stocks.ts`: shares and prices read and written without a float, the
// words for a change, and the order of the list. A share count a millionth
// out, or a price read a hundred times too big, throws nothing.

import { load, makeCheck } from './harness.mjs'

Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'node', language: 'en-US' },
  configurable: true,
})

const { module: s, close } = await load('/src/lib/money/stocks.ts')
const { check, ok, finish } = makeCheck()

check('whole shares', s.parseScaled('3', 6), 3_000_000)
check('a fraction', s.parseScaled('0.000001', 6), 1)
check('thousands', s.parseScaled('1,234.5', 6), 1_234_500_000)
check('a decimal comma', s.parseScaled('0,125', 6), 125_000)
check('a price with a symbol', s.parseScaled('$123.45', 4), 1_234_500)
check('no float drift', s.parseScaled('0.29', 4), 2_900)
check('trailing zeros are not places', s.parseScaled('1.50000', 4), 15_000)
for (const bad of ['', '.', '-1', 'abc', '1.2.3', '1.00001', '1e3', '9999999999999']) {
  check(`refuses ${JSON.stringify(bad)}`, s.parseScaled(bad, 4), null)
}

check('a field reads back', s.plainScaled(1_234_500, 4, 2), '123.45')
check('a field keeps small places', s.plainScaled(1, 6), '0.000001')
check('round trip', s.parseScaled(s.plainScaled(987_654_321, 6), 6), 987_654_321)
check('shares as read', s.formatShares(1_250_500_000), '1,250.5')
check('one share', s.sharesWords(1_000_000), '1 share')
check('price', s.formatPrice(1_234_500, 'USD'), '$123.45')
check('price with four places', s.formatPrice(12_345, 'USD'), '$1.2345')
check('price with no currency', s.formatPrice(1_234_500, ''), '123.45')

check('cost from each', s.costFromEach(1_500_000, 1_000_100, 'USD'), 15_002)
check('cost in yen', s.costFromEach(10_000_000, 25_000_000, 'JPY'), 25_000)
check('each from cost', s.eachFromCost(15_000, 1_500_000, 'USD'), 1_000_000)
check('no shares, no price each', s.eachFromCost(100, 0, 'USD'), 0)

check(
  'direction',
  [s.direction(1), s.direction(-1), s.direction(0), s.direction(null)],
  ['up', 'down', 'flat', 'flat'],
)
check('change words', s.changeWords(12_000, 0.35, 'USD'), '+$1.20 (+0.35%)')
check('a fall', s.changeWords(-12_000, -1, 'USD'), '-$1.20 (-1.00%)')
check('no day before', s.changeWords(null, null, 'USD'), '')
check('gain with cost', s.gainWords(500, 10_000, 'USD'), '+$5.00 (+5.00%)')

check('today needs no age', s.priceAge('2026-12-21', '2026-12-21'), '')
check('yesterday', s.priceAge('2026-12-20', '2026-12-21'), 'Price from yesterday')
check('none yet', s.priceAge(null, '2026-12-21'), 'No price yet')
ok('older says the day', s.priceAge('2026-12-04', '2026-12-21').includes('Dec'))

const row = (id, name, value, changePercent, currency = 'USD') => ({
  stock: { id, symbol: id, name, currency },
  value,
  changePercent,
})
const rows = [row('a', 'Beta', 100, -1), row('b', 'Alpha', null, 2), row('c', 'Gamma', 300, null)]
const ids = (list) => list.map((r) => r.stock.id)
check('by value', ids(s.sortRows(rows, 'value')), ['c', 'a', 'b'])
check('by change', ids(s.sortRows(rows, 'change')), ['b', 'a', 'c'])
check('by name', ids(s.sortRows(rows, 'name')), ['b', 'a', 'c'])
check('sorting leaves the list alone', ids(rows), ['a', 'b', 'c'])
check('held rows', ids(s.heldRows([...rows, row('d', 'Delta', 5, 0, 'EUR')], 'USD')), ['a', 'c'])
ok('colour follows the stock', s.colorFor('c', rows) !== s.colorFor('a', rows))

check('ticker', s.tickerOf(' brk.b '), 'BRK.B')
check('not a ticker', s.tickerOf('apple inc'), null)

await close()
finish('stocks')
