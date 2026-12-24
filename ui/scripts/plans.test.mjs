// Behaviour checks for `plans.ts`: the dates and period choices a plan's page
// offers. They fail quietly -- a week that starts on Sunday, a quarter that
// ends a day late, "next month" in December landing in the same year -- and
// are only seen when a plan is filed under the wrong period.
//
// Run by `npm test`; see `harness.mjs`.

import { load, makeCheck } from './harness.mjs'

// The words are the reader's locale's; pinned so they can be compared.
Object.defineProperty(globalThis, 'navigator', {
  value: { language: 'en-US' },
  configurable: true,
})

const { module: plans, close } = await load('/src/lib/goals/plans.ts')
const { periodChoices, periodEnd, periodStart, periodText, planStatus, readyToReview, shortDay } =
  plans

const { check, ok, finish } = makeCheck()

// A range is written with thin spaces around its dash.
const spaced = (text) => text.replace(/\s+/g, ' ')

// ── where a period starts and ends ──────────────────────────────────────

check('a Monday starts its own week', periodStart('week', '2026-12-21'), '2026-12-21')
check('a Sunday ends the week before it', periodStart('week', '2026-12-27'), '2026-12-21')
check('a week across New Year', periodStart('week', '2027-01-01'), '2026-12-28')
check('and it ends in the new year', periodEnd('week', '2026-12-28'), '2027-01-03')
check('a month', periodStart('month', '2026-12-21'), '2026-12-01')
check('December ends on the 31st', periodEnd('month', '2026-12-01'), '2026-12-31')
check('February', periodEnd('month', '2027-02-01'), '2027-02-28')
check('the last day of a quarter', periodStart('quarter', '2027-03-31'), '2027-01-01')
check('the first day of the next', periodStart('quarter', '2027-04-01'), '2027-04-01')
check('a quarter ends', periodEnd('quarter', '2027-01-01'), '2027-03-31')
check('the fourth quarter', periodEnd('quarter', '2026-10-01'), '2026-12-31')
check('a year', periodStart('year', '2026-12-31'), '2026-01-01')
check('and its end', periodEnd('year', '2026-01-01'), '2026-12-31')
check('a day is itself', periodEnd('day', '2026-12-21'), '2026-12-21')

// ── the words ───────────────────────────────────────────────────────────

const text = (period, starts) => spaced(periodText({ period, starts }))

check('a week', text('week', '2026-12-21'), 'Dec 21 – 27, 2026')
ok('a week across years names both', /2026.*2027/.test(text('week', '2026-12-28')))
check('a month in words', text('month', '2026-12-01'), 'December 2026')
check('a quarter in words', text('quarter', '2027-01-01'), 'Q1 2027')
check('the fourth, in words', text('quarter', '2026-10-01'), 'Q4 2026')
check('a year in words', text('year', '2027-01-01'), '2027')
check('a short day', shortDay('2026-12-21'), 'Dec 21')

// ── how far it got ──────────────────────────────────────────────────────

const week = { period: 'week', starts: '2026-12-21' }
check('a draft', planStatus(week), 'draft')
check('agreed', planStatus({ ...week, agreed: '2026-12-21' }), 'agreed')
check(
  'reviewed is the furthest',
  planStatus({ ...week, agreed: '2026-12-21', reviewed: '2026-12-28' }),
  'reviewed',
)
check('too soon to look back', readyToReview(week, '2026-12-26'), false)
check('on the last day', readyToReview(week, '2026-12-27'), true)
check('and after it', readyToReview(week, '2027-01-05'), true)

// ── the choices ─────────────────────────────────────────────────────────

const choices = (today) => periodChoices(today).map((c) => [c.label, c.period, c.day])

check('from the end of a year, next is in the next one', choices('2026-12-31'), [
  ['This week', 'week', '2026-12-28'],
  ['Next week', 'week', '2027-01-04'],
  ['This month', 'month', '2026-12-01'],
  ['Next month', 'month', '2027-01-01'],
  ['This quarter', 'quarter', '2026-10-01'],
  ['Next quarter', 'quarter', '2027-01-01'],
  ['This year', 'year', '2026-01-01'],
  ['Next year', 'year', '2027-01-01'],
])
check('at the start of a quarter', choices('2027-04-01').slice(4, 6), [
  ['This quarter', 'quarter', '2027-04-01'],
  ['Next quarter', 'quarter', '2027-07-01'],
])

await close()
finish('plans')
