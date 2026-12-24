// The stocks' rules that need no store: how shares and prices are read and
// written, what a day's change is called, how the list is sorted and which
// colour each stock wears. The store is `stocks.svelte.ts`.
//
// Shares are millionths, prices ten-thousandths of the main unit, values and
// costs minor units (`money::stocks`). Typed numbers are read as strings of
// digits and never multiplied as floats, as `money.ts` does for amounts.

import { dateFormat, plural } from '../format'
import { formatMoney, minorExponent } from './money'
import { daysApart, locale, todayIso } from '../time'
import type { DayPrice, Stock, StockInput, StockRow } from '../types'

export const SHARES_PLACES = 6
export const PRICE_PLACES = 4
const SHARES_SCALE = 1_000_000
const PRICE_SCALE = 10_000
/** The core's limit on shares, costs and alerts. */
export const MAX_NUMBER = 1_000_000_000_000_000

/** Where a free price key comes from. A constant: nothing here opens an address from data. */
export const PRICES_SIGNUP = 'https://twelvedata.com/pricing'

/** The windows a price or the portfolio is drawn over. */
export const WINDOWS: { days: number; label: string; words: string }[] = [
  { days: 30, label: '1M', words: 'the last month' },
  { days: 90, label: '3M', words: 'the last three months' },
  { days: 365, label: '1Y', words: 'the last year' },
  { days: 1825, label: '5Y', words: 'the last five years' },
]

// ── Numbers ──────────────────────────────────────────────────────────────

/**
 * Read a typed number as an integer of `10^-places`, exactly; `null` when it
 * is not one, has more places than that, or is past the core's limit. A comma
 * groups thousands where it can, and is a decimal point otherwise.
 */
export function parseScaled(text: string, places: number): number | null {
  const s = text
    .trim()
    .replace(/^[$€£¥₹]\s*/u, '')
    .replace(/[\s\u00a0\u202f']/gu, '')
  const grouped = /^([1-9]\d{0,2}(?:,\d{3})+|\d*)(?:\.(\d*))?$/.exec(s)
  const parts = grouped ?? /^(\d*),(\d*)$/.exec(s)
  if (!parts) return null
  const whole = (parts[1] ?? '').replaceAll(',', '')
  const frac = (parts[2] ?? '').replace(/0+$/, '')
  if (!/\d/.test(s) || frac.length > places) return null
  const n = Number(`${whole || '0'}${frac.padEnd(places, '0')}`)
  return Number.isSafeInteger(n) && n <= MAX_NUMBER ? n : null
}

/** The digits of a non-negative `n` of `10^-places`, split at the point. */
function split(n: number, places: number, atLeast: number): [string, string] {
  const digits = String(Math.abs(n)).padStart(places + 1, '0')
  const frac = digits.slice(-places).replace(/0+$/, '')
  return [digits.slice(0, -places), frac.padEnd(atLeast, '0')]
}

/** What a field starts with: no separators, and `parseScaled` reads it back exactly. */
export function plainScaled(n: number, places: number, atLeast = 0): string {
  const [whole, frac] = split(n, places, atLeast)
  return `${n < 0 ? '-' : ''}${whole}${frac ? `.${frac}` : ''}`
}

/** A share count as read: `1,250`, `0.5`. */
export function formatShares(shares: number): string {
  const [whole, frac] = split(shares, SHARES_PLACES, 0)
  const point =
    new Intl.NumberFormat(locale()).formatToParts(1.5).find((p) => p.type === 'decimal')?.value ??
    '.'
  return `${Number(whole).toLocaleString(locale())}${frac ? `${point}${frac}` : ''}`
}

export function sharesWords(shares: number): string {
  return shares === SHARES_SCALE ? '1 share' : `${formatShares(shares)} shares`
}

/**
 * A price as somebody reads it, with up to four places. A currency not yet
 * known (a stock added by ticker alone) is written as a plain number.
 */
export function formatPrice(price: number, currency: string, sign = false): string {
  const code = currency.trim().toUpperCase()
  const places = code && minorExponent(code) === 0 ? 0 : 2
  const shape: Intl.NumberFormatOptions = {
    minimumFractionDigits: places,
    maximumFractionDigits: PRICE_PLACES,
    signDisplay: sign ? 'exceptZero' : 'auto',
  }
  // The one place a price becomes a float, for the formatter only.
  const major = Math.round(price) / PRICE_SCALE
  if (/^[A-Z]{3}$/.test(code)) {
    try {
      return new Intl.NumberFormat(locale(), {
        ...shape,
        style: 'currency',
        currency: code,
      }).format(major)
    } catch {
      // Not a currency this runtime knows.
    }
  }
  const plain = new Intl.NumberFormat(locale(), shape).format(major)
  return code ? `${plain} ${code}` : plain
}

/** `a / b` for non-negative integers, rounded half away from zero. */
function divide(a: bigint, b: bigint): number {
  return Number((a * BigInt(2) + b) / (b * BigInt(2)))
}

/** What `shares` at `each` a share come to, in the currency's minor units. */
export function costFromEach(shares: number, each: number, currency: string): number {
  const minor = BigInt(10 ** minorExponent(currency))
  return divide(BigInt(shares) * BigInt(each) * minor, BigInt(SHARES_SCALE) * BigInt(PRICE_SCALE))
}

/** What one share cost, in ten-thousandths, from the cost of them all. */
export function eachFromCost(cost: number, shares: number, currency: string): number {
  if (shares <= 0) return 0
  const minor = BigInt(10 ** minorExponent(currency))
  return divide(BigInt(cost) * BigInt(SHARES_SCALE) * BigInt(PRICE_SCALE), BigInt(shares) * minor)
}

// ── Change ───────────────────────────────────────────────────────────────

export type Direction = 'up' | 'down' | 'flat'

export function direction(change: number | null | undefined): Direction {
  if (!change) return 'flat'
  return change > 0 ? 'up' : 'down'
}

/** The arrow that says which way beside the sign, so colour never has to. */
export const ARROWS: Record<Direction, string> = { up: '▲', down: '▼', flat: '–' }

export function formatPercent(percent: number): string {
  const rounded = Math.round(percent * 100) / 100
  const sign = rounded > 0 ? '+' : rounded < 0 ? '-' : ''
  return `${sign}${Math.abs(rounded).toFixed(2)}%`
}

/** A price's change: `+$1.20 (+0.35%)`; empty when there is no day before. */
export function changeWords(
  change: number | null,
  percent: number | null,
  currency: string,
): string {
  if (change === null) return ''
  const amount = formatPrice(change, currency, true)
  return percent === null ? amount : `${amount} (${formatPercent(percent)})`
}

/** A holding's gain, with its share of the cost when that is known. */
export function gainWords(gain: number, cost: number | null, currency: string): string {
  const amount = formatMoney(gain, currency, { sign: true })
  return cost && cost > 0 ? `${amount} (${formatPercent((gain / cost) * 100)})` : amount
}

/** How the closes drawn moved from first to last. */
export function windowChange(closes: DayPrice[]): { change: number; percent: number } | null {
  const first = closes[0]
  const last = closes[closes.length - 1]
  if (!first || !last || closes.length < 2 || first.close <= 0) return null
  const change = last.close - first.close
  return { change, percent: (change / first.close) * 100 }
}

// ── Days ─────────────────────────────────────────────────────────────────

/** `3 Dec`, with the year when it is not this one. */
export function shortDay(day: string, today: string = todayIso()): string {
  const [y = 1970, m = 1, d = 1] = day.split('-').map(Number)
  return dateFormat({
    day: 'numeric',
    month: 'short',
    year: day.slice(0, 4) === today.slice(0, 4) ? undefined : 'numeric',
  }).format(new Date(y, m - 1, d))
}

/** How old a price is, said only when it is not today's. */
export function priceAge(day: string | null, today: string = todayIso()): string {
  if (!day) return 'No price yet'
  const old = daysApart(day, today)
  if (old <= 0) return ''
  return old === 1 ? 'Price from yesterday' : `Price from ${shortDay(day, today)}`
}

// ── The list ─────────────────────────────────────────────────────────────

export function titleOf(stock: Stock): string {
  return stock.name || stock.symbol
}

export type SortBy = 'value' | 'change' | 'name'

export const SORT_LABELS: Record<SortBy, string> = {
  value: 'Value',
  change: 'Change',
  name: 'Name',
}

/** A new list, biggest first; what has no figure goes last, by name. */
export function sortRows(rows: StockRow[], by: SortBy): StockRow[] {
  const name = (a: StockRow, b: StockRow) => titleOf(a.stock).localeCompare(titleOf(b.stock))
  if (by === 'name') return [...rows].sort(name)
  const of = (r: StockRow) => (by === 'value' ? r.value : r.changePercent) ?? -Infinity
  return [...rows].sort((a, b) => (of(a) === of(b) ? name(a, b) : of(b) > of(a) ? 1 : -1))
}

/** The holdings the totals count: owned, valued, and in the main currency. */
export function heldRows(rows: StockRow[], currency: string): StockRow[] {
  return rows.filter((r) => r.value !== null && r.value > 0 && r.stock.currency === currency)
}

const HUES = ['mail', 'todo', 'feed', 'screentime', 'library', 'health', 'files', 'journal']

/**
 * A stock's own colour, by its place in the order they were added, so that
 * sorting the list never repaints one.
 */
export function colorFor(id: string, rows: StockRow[]): string {
  const at = Math.max(
    0,
    rows.findIndex((r) => r.stock.id === id),
  )
  return `var(--app-${HUES[at % HUES.length]})`
}

/** What a list of `limit` leaves out, in words. */
export function moreWords(total: number, limit: number): string {
  return total > limit ? `${plural(total - limit, 'more stock')}` : ''
}

/** A stored stock as `save_stock` takes it, so changing one thing keeps the rest. */
export function inputFrom(stock: Stock): StockInput {
  return {
    id: stock.id,
    symbol: stock.symbol,
    exchange: stock.exchange,
    name: stock.name,
    currency: stock.currency,
    shares: stock.shares ?? null,
    cost: stock.cost ?? null,
    heldSince: stock.heldSince ?? null,
    heldIn: stock.heldIn ?? null,
    alertAbove: stock.alertAbove ?? null,
    alertBelow: stock.alertBelow ?? null,
    followEarnings: stock.followEarnings,
  }
}

/** A typed ticker, tidied; `null` when it is not one the vault would take. */
export function tickerOf(text: string): string | null {
  const symbol = text.trim().toUpperCase()
  return /^[A-Z0-9.:/-]{1,20}$/.test(symbol) ? symbol : null
}
