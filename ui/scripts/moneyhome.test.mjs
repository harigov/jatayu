// `lib/money/moneyhome.ts`: the rules under Money's cards.
//
// What goes quietly wrong here is a sum or a day: a flow whose two sides do
// not add up, a month compared against the wrong day of the last one, a
// seventh slice on a chart that promised six.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module: lib, close } = await load('/src/lib/money/moneyhome.ts')
const {
  budgetRows,
  categoryColor,
  flowOf,
  heatLevel,
  heatThresholds,
  netWorthSeries,
  pace,
  savedMonths,
  savingsRate,
  subscriptionFlag,
  subscriptionRows,
  topAndOthers,
  trendOf,
  upcoming,
  weekColumns,
} = lib

const sum = (list) => list.reduce((n, x) => n + x.value, 0)

// ── top and others ────────────────────────────────────────────────────

const many = [1, 8, 3, 0, -2, 7, 5, 2, 6].map((value, i) => ({ id: `c${i}`, value }))
const folded = topAndOthers(many)
assert.deepEqual(
  folded.head.map((r) => r.value),
  [8, 7, 6, 5, 3],
)
assert.deepEqual(folded.others, { count: 2, value: 3 }, 'nothing at or below zero')
assert.equal(topAndOthers(many.slice(0, 3)).others, null)

assert.equal(categoryColor({ color: '#123456', sortOrder: 0 }), '#123456')
assert.equal(
  categoryColor({ color: '', sortOrder: 2 }),
  categoryColor({ color: '', sortOrder: 10 }),
)

// ── pace ──────────────────────────────────────────────────────────────

const day = (d, spending) => ({ day: d, spending, income: 0 })
const p = pace(
  [day('2026-01-30', 500), day('2026-01-02', 100), day('2026-02-01', 40)],
  '2026-02-02',
)
assert.equal(p.current.length, 2)
assert.equal(p.spent, 40)
assert.equal(p.lastSoFar, 100)
assert.equal(p.previous.length, 28)
assert.equal(p.previous.at(-1).value, 600, 'a longer month ends at its whole figure')
assert.equal(p.lastTotal, 600)
assert.equal(p.hasLast, true)
const march = pace([day('2026-02-28', 9)], '2026-03-31')
assert.equal(march.previous.length, 31)
assert.equal(march.lastSoFar, 9)

// ── saving ────────────────────────────────────────────────────────────

assert.equal(savingsRate(1000, 750), 0.25)
assert.equal(savingsRate(1000, 1500), -0.5)
assert.equal(savingsRate(0, 10), null)
assert.deepEqual(
  savedMonths([
    { month: '2026-02', income: 0, spending: 5 },
    { month: '2026-01', income: 10, spending: 5 },
  ]),
  [
    { month: '2026-01', saved: 5, rate: 0.5 },
    { month: '2026-02', saved: -5, rate: null },
  ],
)

// ── flow ──────────────────────────────────────────────────────────────

const summary = (income, rows) => ({
  income,
  spending: rows.reduce((n, [, spent]) => n + spent, 0),
  categories: rows.map(([categoryId, spent]) => ({ categoryId, spent, budget: null, count: 1 })),
})

const kept = flowOf(
  summary(1000, [
    ['rent', 500],
    [null, 100],
    ['shop', -50],
  ]),
)
assert.deepEqual(
  kept.sources.map((n) => [n.id, n.value]),
  [
    ['income', 1000],
    ['refunds', 50],
  ],
)
assert.deepEqual(
  kept.targets.map((n) => [n.id, n.value]),
  [
    ['rent', 500],
    ['none', 100],
    ['saved', 450],
  ],
)
assert.equal(sum(kept.sources), sum(kept.targets))
assert.equal(kept.total, 1050)

const over = flowOf(summary(100, [['rent', 500]]))
assert.deepEqual(
  over.sources.map((n) => [n.id, n.value]),
  [
    ['income', 100],
    ['savings', 400],
  ],
)
assert.ok(!over.targets.some((n) => n.id === 'saved'))
assert.equal(sum(over.sources), sum(over.targets))

// ── trend ─────────────────────────────────────────────────────────────

const months = [
  {
    month: '2026-02',
    categories: ['a', 'b', 'c', 'd'].map((categoryId, i) => ({ categoryId, spent: 10 - i })),
  },
  { month: '2026-01', categories: [{ categoryId: 'c', spent: 100 }] },
]
const trend = trendOf(months, 3)
assert.deepEqual(trend.keys, ['c', 'a', '__others'])
assert.equal(trend.months[0].month, '2026-01')
assert.deepEqual(trend.months[1].segments, [
  { id: 'c', value: 8 },
  { id: 'a', value: 10 },
  { id: '__others', value: 16 },
])
assert.equal(trend.months[1].total, 34)

// ── heat ──────────────────────────────────────────────────────────────

const t = heatThresholds([0, -5, 1, 2, 3, 4, 5])
assert.deepEqual(t, [2, 3, 4])
assert.equal(heatLevel(0, t), 0)
assert.equal(heatLevel(-5, t), 0)
assert.equal(heatLevel(1, t), 1)
assert.equal(heatLevel(5, t), 4)
assert.deepEqual(heatThresholds([0]), [])

const weeks = weekColumns('2026-12-16', '2026-12-21', 1)
assert.equal(weeks.length, 2)
assert.equal(weeks[0][0], '2026-12-14')
assert.equal(weeks[1][0], '2026-12-21')

// ── net worth, budgets, coming up ─────────────────────────────────────

assert.deepEqual(netWorthSeries([{ day: 'd', assets: 10, liabilities: 25 }]), [
  { day: 'd', value: -15 },
])

assert.deepEqual(
  budgetRows(
    summary(0, [
      ['a', 50],
      ['b', 90],
      ['c', 1],
    ]),
    [
      { id: 'a', budget: 40 },
      { id: 'b', budget: 100 },
      { id: 'c', budget: null },
    ],
  ).map((r) => [r.id, r.left]),
  [
    ['a', -10],
    ['b', 10],
  ],
)

const rec = (payee, next, category = null) => ({ payee, next, category, amount: -1 })
assert.deepEqual(
  upcoming(
    [
      rec('late', '2027-02-01'),
      rec('soon', '2026-12-25'),
      rec('card', '2026-12-22', 'x'),
      rec('gone', '2026-12-01'),
      rec('today', '2026-12-21'),
    ],
    [{ id: 'x', kind: 'transfer' }],
    '2026-12-21',
  ).map((r) => r.payee),
  ['today', 'soon'],
)

// ── subscriptions ─────────────────────────────────────────────────────

const sub = (over) => ({
  state: 'found',
  next: '2027-01-01',
  monthly: 1,
  amount: 100,
  previousAmount: null,
  changedOn: null,
  isNew: false,
  chargedAfterCancel: null,
  markedOn: null,
  ...over,
})
const today = '2026-12-21'
assert.equal(subscriptionFlag(sub({ isNew: true }), today), 'new')
assert.equal(subscriptionFlag(sub({ previousAmount: 90, changedOn: '2026-12-01' }), today), 'up')
assert.equal(subscriptionFlag(sub({ previousAmount: 110, changedOn: '2026-12-01' }), today), null)
assert.equal(subscriptionFlag(sub({ previousAmount: 90, changedOn: '2026-09-01' }), today), null)
assert.deepEqual(
  subscriptionRows(
    [
      sub({ monthly: 5 }),
      sub({ monthly: 2, isNew: true }),
      sub({ monthly: 9, state: 'dismissed' }),
      sub({ monthly: 8, next: null }),
      sub({ monthly: 3, state: 'cancelled', next: null, chargedAfterCancel: today }),
    ],
    today,
  ).map((r) => r.sub.monthly),
  [3, 2, 5],
)

await close()
console.log('moneyhome: all checks passed')
