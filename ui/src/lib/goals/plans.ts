// Plans for a week, a month, a quarter or a year: the words and dates the
// interface says about them. Pure, so it can be tested with fixed days; what
// a plan is lives in the vault (`jatayu_core::period_plan`).

import { dateFormat } from '../format'
import { addDays, addMonths, startOfDay, startOfWeek } from '../time'
import type { EntryPlan, Period } from '../types'

/** Weeks start on Monday, as everywhere in the core, whatever the locale. */
const MONDAY = 1

export type PlanStatus = 'draft' | 'agreed' | 'reviewed'

export const PLAN_STATUS_LABELS: Record<PlanStatus, string> = {
  draft: 'Draft',
  agreed: 'Agreed',
  reviewed: 'Reviewed',
}

/** How far a plan has got: the furthest mark on it. */
export function planStatus(plan: EntryPlan): PlanStatus {
  if (plan.reviewed) return 'reviewed'
  return plan.agreed ? 'agreed' : 'draft'
}

/** The first day of the period `day` falls in. */
export function periodStart(period: Period, day: string): string {
  const [year = '', month = '01'] = day.split('-')
  switch (period) {
    case 'day':
      return day
    case 'week':
      return startOfWeek(day, MONDAY)
    case 'month':
      return `${year}-${month}-01`
    case 'quarter': {
      const first = Math.floor((Number(month) - 1) / 3) * 3 + 1
      return `${year}-${String(first).padStart(2, '0')}-01`
    }
    case 'year':
      return `${year}-01-01`
  }
}

const MONTHS_IN: Record<'month' | 'quarter' | 'year', number> = { month: 1, quarter: 3, year: 12 }

/** The last day, inclusive, of the period that begins on `starts`. */
export function periodEnd(period: Period, starts: string): string {
  if (period === 'day') return starts
  if (period === 'week') return addDays(starts, 6)
  return addDays(addMonths(starts, MONTHS_IN[period]), -1)
}

/** The period in words: "Dec 21 – 27, 2026", "December 2026", "Q1 2027". */
export function periodText(plan: Pick<EntryPlan, 'period' | 'starts'>): string {
  const from = startOfDay(plan.starts)
  switch (plan.period) {
    case 'day':
      return dateFormat({ month: 'short', day: 'numeric', year: 'numeric' }).format(from)
    case 'week':
      return dateFormat({ month: 'short', day: 'numeric', year: 'numeric' }).formatRange(
        from,
        startOfDay(periodEnd('week', plan.starts)),
      )
    case 'month':
      return dateFormat({ month: 'long', year: 'numeric' }).format(from)
    case 'quarter':
      return `Q${Math.floor(from.getMonth() / 3) + 1} ${from.getFullYear()}`
    case 'year':
      return String(from.getFullYear())
  }
}

/** A day without its year, for "Agreed on Dec 21". */
export function shortDay(day: string): string {
  return dateFormat({ month: 'short', day: 'numeric' }).format(startOfDay(day))
}

/** Whether the period is over, or on its last day: time to look back. */
export function readyToReview(plan: EntryPlan, today: string): boolean {
  return today >= periodEnd(plan.period, plan.starts)
}

/** A period somebody can say a page is the plan for. */
export interface PeriodChoice {
  label: string
  period: Period
  /** The period's first day. */
  day: string
}

/** This and next week, month, quarter and year, as seen from `today`. */
export function periodChoices(today: string): PeriodChoice[] {
  const of = (period: 'week' | 'month' | 'quarter' | 'year'): PeriodChoice[] => {
    const now = periodStart(period, today)
    const next = addDays(periodEnd(period, now), 1)
    return [
      { label: `This ${period}`, period, day: now },
      { label: `Next ${period}`, period, day: next },
    ]
  }
  return [...of('week'), ...of('month'), ...of('quarter'), ...of('year')]
}

/** What is said to the assistant from a plan, or from the list of them. */
export const PLAN_MESSAGES = {
  agree: 'I agree to this plan. Mark it agreed and make the changes it calls for.',
  critique: 'Critique this plan: is it realistic, and what would sink it?',
  review: "Let's look back on this plan together.",
  week: 'Plan my week with me',
  month: 'Plan the month with me',
  quarter: 'Plan the quarter with me',
} as const
