// The rules that turn Money's reads into what its cards draw: the pace of a
// month against the last, the share of income kept, where a month's money
// went, how dark a day's square is, and which few categories a chart names.
//
// Apart from the panel for the reason `money.ts` is apart from its store:
// each of these fails quietly -- a day of the month compared against the
// wrong day, a flow whose two sides do not add up -- so they are tested on
// their own in `scripts/moneyhome.test.mjs`.
//
// Every amount is an integer of the currency's minor unit, as everywhere.

import { DEFAULT_COLORS } from '../colors'
import { monthRange, shiftMonth } from './money'
import { addDays, startOfWeek } from '../time'
import type {
  CashFlowMonth,
  CategoryMonth,
  DaySpend,
  MoneyCategory,
  MonthSummary,
  NetWorthPoint,
  Recurring,
  Subscription,
} from '../types'

export interface DayValue {
  day: string
  value: number
}

// ── Categories ───────────────────────────────────────────────────────────

/** The id a chart gives what has no category. */
export const NONE = 'none'
/** The id of everything folded together past the few that are named. */
export const OTHERS = '__others'

/**
 * A category's own colour. One with none yet takes a fixed one from its
 * place in the list, so it is the same colour on every card and does not
 * change when another category overtakes it.
 */
export function categoryColor(category: MoneyCategory | undefined): string {
  if (!category) return 'var(--fg-subtle)'
  if (category.color) return category.color
  const n = DEFAULT_COLORS.length
  return DEFAULT_COLORS[((category.sortOrder % n) + n) % n]!
}

export interface Folded<T> {
  head: T[]
  /** `null` when everything is named. */
  others: { count: number; value: number } | null
}

/**
 * The biggest first, and past `max` segments the tail as one. `others` takes
 * the last of the `max`, so there are never more than `max` marks. Nothing at
 * or below zero is a part of a whole.
 */
export function topAndOthers<T extends { value: number }>(rows: T[], max = 6): Folded<T> {
  const sorted = rows.filter((r) => r.value > 0).sort((a, b) => b.value - a.value)
  if (sorted.length <= max) return { head: sorted, others: null }
  const head = sorted.slice(0, max - 1)
  const tail = sorted.slice(max - 1)
  return { head, others: { count: tail.length, value: tail.reduce((n, r) => n + r.value, 0) } }
}

// ── Pace ─────────────────────────────────────────────────────────────────

export interface Pace {
  /** Spent so far this month, a point a day up to today. */
  current: DayValue[]
  /** Last month's running total, laid on this month's days. */
  previous: DayValue[]
  spent: number
  /** What had gone by this day of last month. */
  lastSoFar: number
  lastTotal: number
  hasLast: boolean
}

/**
 * This month's spending running up, against last month's. Laid on the same
 * day of the month; where last month was longer, its extra days fall on this
 * month's last, so both lines end at their month's whole figure.
 */
export function pace(daily: DaySpend[], today: string): Pace {
  const month = today.slice(0, 7)
  const last = shiftMonth(month, -1)
  const days = Number(monthRange(month).to.slice(8))
  const lastDays = Number(monthRange(last).to.slice(8))
  const spending = new Map(daily.map((d) => [d.day, d.spending]))
  const on = (m: string, d: number) => spending.get(`${m}-${String(d).padStart(2, '0')}`) ?? 0

  const current: DayValue[] = []
  const previous: DayValue[] = []
  const todayDay = Number(today.slice(8, 10))
  let now = 0
  let then = 0
  for (let d = 1; d <= days; d++) {
    const day = `${month}-${String(d).padStart(2, '0')}`
    if (d <= todayDay) {
      now += on(month, d)
      current.push({ day, value: now })
    }
    if (d <= lastDays) then += on(last, d)
    if (d === days) for (let extra = days + 1; extra <= lastDays; extra++) then += on(last, extra)
    previous.push({ day, value: then })
  }
  return {
    current,
    previous,
    spent: now,
    lastSoFar: previous[todayDay - 1]?.value ?? then,
    lastTotal: then,
    hasLast: daily.some((d) => d.day.startsWith(last) && d.spending !== 0),
  }
}

// ── Saving ───────────────────────────────────────────────────────────────

/** The share of what came in that was kept; `null` when nothing came in. */
export function savingsRate(income: number, spending: number): number | null {
  return income > 0 ? (income - spending) / income : null
}

export interface SavedMonth {
  month: string
  saved: number
  rate: number | null
}

/** Each month's saving, oldest first. */
export function savedMonths(cashFlow: CashFlowMonth[]): SavedMonth[] {
  return [...cashFlow]
    .sort((a, b) => a.month.localeCompare(b.month))
    .map((m) => ({
      month: m.month,
      saved: m.income - m.spending,
      rate: savingsRate(m.income, m.spending),
    }))
}

// ── Where the money went ─────────────────────────────────────────────────

export type FlowKind = 'income' | 'refunds' | 'savings' | 'category' | 'others' | 'saved'

export interface FlowNode {
  id: string
  kind: FlowKind
  value: number
  /** How many categories `others` stands for. */
  count?: number
}

export interface Flow {
  sources: FlowNode[]
  targets: FlowNode[]
  /** What each side adds up to. */
  total: number
}

/**
 * A month as money in on one side and where it went on the other. The two
 * sides add up to the same figure, and agree with the month's own: what was
 * kept is income less spending, and what was overspent comes "from savings".
 * A category refunded past what it spent is money coming back, so it stands
 * on the income side rather than as a negative band.
 */
export function flowOf(summary: MonthSummary, max = 6): Flow {
  const rows = summary.categories.map((c) => ({ id: c.categoryId ?? NONE, value: c.spent }))
  const refunds = rows.reduce((n, r) => (r.value < 0 ? n - r.value : n), 0)
  const { head, others } = topAndOthers(rows, max)
  const income = Math.max(0, summary.income)
  const net = income - summary.spending

  const sources: FlowNode[] = []
  if (income > 0) sources.push({ id: 'income', kind: 'income', value: income })
  if (refunds > 0) sources.push({ id: 'refunds', kind: 'refunds', value: refunds })
  if (net < 0) sources.push({ id: 'savings', kind: 'savings', value: -net })

  const targets: FlowNode[] = head.map((r) => ({ id: r.id, kind: 'category', value: r.value }))
  if (others) targets.push({ id: OTHERS, kind: 'others', ...others })
  if (net > 0) targets.push({ id: 'saved', kind: 'saved', value: net })

  return { sources, targets, total: targets.reduce((n, t) => n + t.value, 0) }
}

// ── Categories over time ─────────────────────────────────────────────────

export interface Trend {
  /** The categories named, biggest over the whole window first. */
  keys: string[]
  months: { month: string; total: number; segments: { id: string; value: number }[] }[]
}

/**
 * The same few categories in every month, in the same order, so a colour
 * means one thing across the chart. They are chosen over the whole window.
 */
export function trendOf(months: CategoryMonth[], max = 6): Trend {
  const totals = new Map<string, number>()
  for (const m of months) {
    for (const c of m.categories) {
      const id = c.categoryId ?? NONE
      totals.set(id, (totals.get(id) ?? 0) + Math.max(0, c.spent))
    }
  }
  const { head, others } = topAndOthers(
    [...totals].map(([id, value]) => ({ id, value })),
    max,
  )
  const named = head.map((r) => r.id)
  const keys = others ? [...named, OTHERS] : named
  return {
    keys,
    months: [...months]
      .sort((a, b) => a.month.localeCompare(b.month))
      .map((m) => {
        const by = new Map<string, number>()
        for (const c of m.categories) {
          const own = c.categoryId ?? NONE
          const id = named.includes(own) ? own : OTHERS
          by.set(id, (by.get(id) ?? 0) + Math.max(0, c.spent))
        }
        const segments = keys
          .map((id) => ({ id, value: by.get(id) ?? 0 }))
          .filter((s) => s.value > 0)
        return { month: m.month, total: segments.reduce((n, s) => n + s.value, 0), segments }
      }),
  }
}

// ── A square a day ───────────────────────────────────────────────────────

/**
 * Where the four shades change: the quarters of the days that had any
 * spending. Fitted to the days rather than to the largest, so one month's
 * rent does not leave every other day the palest shade.
 */
export function heatThresholds(values: number[]): number[] {
  const spent = values.filter((v) => v > 0).sort((a, b) => a - b)
  if (spent.length === 0) return []
  return [0.25, 0.5, 0.75].map((q) => spent[Math.floor(q * (spent.length - 1))]!)
}

/** 0 for a day with nothing spent (or more refunded), else 1 to 4. */
export function heatLevel(value: number, thresholds: number[]): number {
  if (value <= 0) return 0
  return 1 + thresholds.filter((t) => value > t).length
}

/** Columns of seven days, oldest first, each starting on the week's first day. */
export function weekColumns(from: string, to: string, weekStart: number): string[][] {
  const out: string[][] = []
  for (let at = startOfWeek(from, weekStart); at <= to; at = addDays(at, 7)) {
    out.push(Array.from({ length: 7 }, (_, i) => addDays(at, i)))
  }
  return out
}

// ── Net worth ────────────────────────────────────────────────────────────

/** Assets less what is owed, a point a day. */
export function netWorthSeries(points: NetWorthPoint[]): DayValue[] {
  return points.map((p) => ({ day: p.day, value: p.assets - Math.abs(p.liabilities) }))
}

// ── Budgets ──────────────────────────────────────────────────────────────

export interface BudgetRow {
  id: string
  spent: number
  budget: number
  /** Negative once over. */
  left: number
}

/** Each category with a budget, the fullest first. */
export function budgetRows(summary: MonthSummary, categories: MoneyCategory[]): BudgetRow[] {
  const share = (r: BudgetRow) => r.spent / Math.max(1, r.budget)
  return summary.categories
    .flatMap((c) => {
      const budget = c.budget ?? categories.find((k) => k.id === c.categoryId)?.budget ?? null
      if (c.categoryId === null || budget === null) return []
      return [{ id: c.categoryId, spent: c.spent, budget, left: budget - c.spent }]
    })
    .sort((a, b) => share(b) - share(a))
}

// ── Coming up ────────────────────────────────────────────────────────────

/**
 * What is expected from `today` for `days` days, money in and out, soonest
 * first. Moving money between one's own accounts is neither.
 */
export function upcoming(
  recurring: Recurring[],
  categories: MoneyCategory[],
  today: string,
  days = 30,
): Recurring[] {
  const last = addDays(today, days)
  const transfers = new Set(categories.filter((c) => c.kind === 'transfer').map((c) => c.id))
  return recurring
    .filter((r) => r.next >= today && r.next <= last)
    .filter((r) => !r.category || !transfers.has(r.category))
    .sort((a, b) => a.next.localeCompare(b.next))
}

// ── Subscriptions ────────────────────────────────────────────────────────

export type SubscriptionFlag = 'after' | 'up' | 'new'

export interface FlaggedSubscription {
  sub: Subscription
  flag: SubscriptionFlag | null
}

/** How long a rise in price is worth pointing out, as the notices judge it. */
const RECENT_DAYS = 45

export function subscriptionFlag(sub: Subscription, today: string): SubscriptionFlag | null {
  if (sub.chargedAfterCancel) return 'after'
  if (sub.state === 'cancelled' || sub.state === 'dismissed') return null
  if (
    sub.previousAmount !== null &&
    sub.amount > sub.previousAmount &&
    sub.changedOn !== null &&
    sub.changedOn >= addDays(today, -RECENT_DAYS)
  ) {
    return 'up'
  }
  return sub.isNew && sub.state === 'found' ? 'new' : null
}

/**
 * The ones still being paid, and any charged after being cancelled: those
 * worth a look first, then the dearest a month.
 */
export function subscriptionRows(subs: Subscription[], today: string): FlaggedSubscription[] {
  return subs
    .map((sub) => ({ sub, flag: subscriptionFlag(sub, today) }))
    .filter(
      ({ sub, flag }) =>
        flag === 'after' ||
        ((sub.state === 'found' || sub.state === 'confirmed') && sub.next !== null),
    )
    .sort((a, b) => Number(!!b.flag) - Number(!!a.flag) || b.sub.monthly - a.sub.monthly)
}
