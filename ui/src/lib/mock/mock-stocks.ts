// Seed stocks for the mock backend: eight followed, five of them owned, with
// five years of closing prices made by a seeded generator, so the same symbol
// draws the same line every time and every figure -- a row, the totals, the
// history, the net worth -- is worked out from the same closes.
//
// Units are `money::stocks`': shares in millionths, prices in ten-thousandths
// of the main unit, values and costs in minor units.
//
// The companies are real, because a ticker means nothing otherwise; the
// prices are not. No request leaves the browser and the key is never kept.
//
// `mock-money.ts` hands the commands on to `mockStocks` and adds what is owned
// to its net worth, so this file imports nothing of its.

import { minorExponent } from '../money/money'
import { addDays, todayIso } from '../time'
import type {
  DayPrice,
  Portfolio,
  PortfolioPoint,
  PricesSetup,
  Stock,
  StockId,
  StockInput,
  StockRow,
  SymbolMatch,
} from '../types'
import { VaultError } from '../types'

const TODAY = todayIso()
/** The mock vault's main currency; its accounts are all in it. */
const MAIN = 'USD'
/** How many closes a stock is given: about five years, as a first fetch does. */
const DAYS = 1300
const SPARK_DAYS = 30
const MAX_STOCKS = 100
const LARGEST = 1e15

function copy<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T
}

// ── The companies a search can find ──────────────────────────────────────

const EXCHANGES: Record<string, [name: string, country: string]> = {
  XNGS: ['NASDAQ', 'United States'],
  XNYS: ['NYSE', 'United States'],
  ARCX: ['NYSE Arca', 'United States'],
  XLON: ['LSE', 'United Kingdom'],
}

/** symbol, name, exchange, and a price near which its line ends. */
const COMPANIES: [string, string, string, number][] = [
  ['AAPL', 'Apple Inc.', 'XNGS', 342],
  ['MSFT', 'Microsoft Corporation', 'XNGS', 515],
  ['NVDA', 'NVIDIA Corporation', 'XNGS', 188],
  ['GOOGL', 'Alphabet Inc. Class A', 'XNGS', 251],
  ['AMZN', 'Amazon.com, Inc.', 'XNGS', 232],
  ['META', 'Meta Platforms, Inc.', 'XNGS', 640],
  ['TSLA', 'Tesla, Inc.', 'XNGS', 398],
  ['NFLX', 'Netflix, Inc.', 'XNGS', 112],
  ['AMD', 'Advanced Micro Devices, Inc.', 'XNGS', 205],
  ['INTC', 'Intel Corporation', 'XNGS', 36],
  ['ADBE', 'Adobe Inc.', 'XNGS', 345],
  ['CSCO', 'Cisco Systems, Inc.', 'XNGS', 76],
  ['PEP', 'PepsiCo, Inc.', 'XNGS', 149],
  ['COST', 'Costco Wholesale Corporation', 'XNGS', 905],
  ['SBUX', 'Starbucks Corporation', 'XNGS', 84],
  ['BRK.B', 'Berkshire Hathaway Inc. Class B', 'XNYS', 497],
  ['JPM', 'JPMorgan Chase & Co.', 'XNYS', 312],
  ['V', 'Visa Inc.', 'XNYS', 348],
  ['MA', 'Mastercard Incorporated', 'XNYS', 562],
  ['WMT', 'Walmart Inc.', 'XNYS', 114],
  ['JNJ', 'Johnson & Johnson', 'XNYS', 208],
  ['PG', 'The Procter & Gamble Company', 'XNYS', 146],
  ['KO', 'The Coca-Cola Company', 'XNYS', 71],
  ['DIS', 'The Walt Disney Company', 'XNYS', 111],
  ['NKE', 'NIKE, Inc.', 'XNYS', 66],
  ['ORCL', 'Oracle Corporation', 'XNYS', 196],
  ['CRM', 'Salesforce, Inc.', 'XNYS', 262],
  ['XOM', 'Exxon Mobil Corporation', 'XNYS', 118],
  ['VTI', 'Vanguard Total Stock Market ETF', 'ARCX', 337],
  ['VOO', 'Vanguard S&P 500 ETF', 'ARCX', 628],
  ['SPY', 'SPDR S&P 500 ETF Trust', 'ARCX', 683],
  ['SHEL', 'Shell plc', 'XLON', 28],
]

const FUNDS = new Set(['VTI', 'VOO', 'SPY'])

function currencyOn(exchange: string): string {
  return exchange === 'XLON' ? 'GBP' : 'USD'
}

function listed(symbol: string, exchange = ''): [string, string, string, number] | undefined {
  return COMPANIES.find((c) => c[0] === symbol && (!exchange || c[2] === exchange))
}

function search(query: string): SymbolMatch[] {
  const q = query.trim().toLowerCase()
  if (!q) return []
  const rank = (c: (typeof COMPANIES)[number]) =>
    c[0].toLowerCase() === q ? 0 : c[0].toLowerCase().startsWith(q) ? 1 : 2
  return COMPANIES.filter((c) => c[0].toLowerCase().startsWith(q) || c[1].toLowerCase().includes(q))
    .sort((a, b) => rank(a) - rank(b))
    .slice(0, 10)
    .map(([symbol, name, exchange]) => ({
      symbol,
      name,
      exchange,
      exchangeName: EXCHANGES[exchange]![0],
      country: EXCHANGES[exchange]![1],
      currency: currencyOn(exchange),
      kind: FUNDS.has(symbol) ? 'ETF' : 'Common Stock',
    }))
}

// ── Prices ───────────────────────────────────────────────────────────────

/** A small seeded generator (mulberry32) over a hash of `seed`. */
function seeded(seed: string): () => number {
  let a = 2166136261
  for (let i = 0; i < seed.length; i++) a = Math.imul(a ^ seed.charCodeAt(i), 16777619)
  return () => {
    a = (a + 0x6d2b79f5) | 0
    let t = Math.imul(a ^ (a >>> 15), a | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

function isWeekend(iso: string): boolean {
  const [y, m, d] = iso.split('-').map(Number)
  const dow = new Date(y ?? 1970, (m ?? 1) - 1, d ?? 1).getDay()
  return dow === 0 || dow === 6
}

const tradingDays: string[] = []
for (let day = TODAY; tradingDays.length < DAYS; day = addDays(day, -1)) {
  if (!isWeekend(day)) tradingDays.push(day)
}
tradingDays.reverse()

/** Walked backwards from the last price, so the line ends where the list says. */
function series(symbol: string, price: number): DayPrice[] {
  const random = seeded(symbol)
  const closes: DayPrice[] = new Array<DayPrice>(tradingDays.length)
  let at = price * 10_000
  for (let i = tradingDays.length - 1; i >= 0; i--) {
    closes[i] = { day: tradingDays[i]!, close: Math.round(at / 100) * 100 }
    at /= 1 + 0.0005 + (random() - 0.5) * 0.034
  }
  return closes
}

/** The last close on or before `day`, if the line has begun. */
function closeOn(closes: DayPrice[], day: string): number | null {
  let lo = 0
  let hi = closes.length
  while (lo < hi) {
    const mid = (lo + hi) >> 1
    if (closes[mid]!.day <= day) lo = mid + 1
    else hi = mid
  }
  return lo > 0 ? closes[lo - 1]!.close : null
}

/** `value_of`: minor units, half away from zero, without losing a digit. */
function valueOf(shares: number, price: number, currency: string): number {
  const top = BigInt(shares) * BigInt(price) * 10n ** BigInt(minorExponent(currency))
  const bottom = 10_000_000_000n
  const half = top < 0n ? -bottom / 2n : bottom / 2n
  return Number((top + half) / bottom)
}

// ── The book ─────────────────────────────────────────────────────────────

interface Held {
  stock: Stock
  closes: DayPrice[]
  fetchedAt: string | null
}

let key: { hint: string } | null = { hint: '7c1a' }
let count = 0
const book: Held[] = []
const CREATED = new Date(Date.now() - 400 * 24 * 3_600_000).toISOString()

/** `owned`: shares, how many days ago they were bought, and the price paid
 *  as a multiple of that day's close (above one, so one of them is down). */
function seed(
  symbol: string,
  owned: [shares: number, daysAgo: number, paid: number] | null,
  extra: Partial<Stock> = {},
): void {
  const [, name, exchange, price] = listed(symbol)!
  const currency = currencyOn(exchange)
  const closes = series(symbol, price)
  count += 1
  const stock: Stock = {
    id: `stock-${count}`,
    symbol,
    exchange,
    name,
    currency,
    followEarnings: false,
    createdAt: CREATED,
    updatedAt: CREATED,
    ...extra,
  }
  if (owned) {
    const [shares, daysAgo, paid] = owned
    const since = addDays(TODAY, -daysAgo)
    stock.shares = shares
    stock.heldSince = since
    const bought = closeOn(closes, since) ?? closes[0]!.close
    stock.cost = valueOf(shares, Math.round(bought * paid), currency)
  }
  book.push({ stock, closes, fetchedAt: new Date(Date.now() - 2 * 3_600_000).toISOString() })
}

seed('AAPL', [12_500_000, 900, 1], { followEarnings: true, alertAbove: 3_600_000 })
seed('MSFT', [6_000_000, 620, 1], { followEarnings: true })
seed('NVDA', [20_000_000, 400, 1])
seed('VTI', [15_250_000, 1100, 1])
seed('BRK.B', [4_000_000, 120, 1.18])
seed('GOOGL', null, { followEarnings: true, alertBelow: 2_200_000 })
seed('COST', null)
seed('SHEL', null)

// ── Derived ──────────────────────────────────────────────────────────────

function row({ stock, closes, fetchedAt }: Held): StockRow {
  const last = closes.at(-1)
  const before = closes.at(-2)
  const shares = stock.shares ?? 0
  const price = last?.close ?? null
  const change = last && before ? last.close - before.close : null
  const value = shares > 0 && price !== null ? valueOf(shares, price, stock.currency) : null
  const yearAgo = addDays(TODAY, -365)
  const year = closes.filter((c) => c.day >= yearAgo).map((c) => c.close)
  return {
    stock,
    price,
    day: last?.day ?? null,
    change,
    changePercent: change !== null && before ? (change / before.close) * 100 : null,
    value,
    gain: value !== null && stock.cost != null ? value - stock.cost : null,
    gainToday:
      value !== null && before ? value - valueOf(shares, before.close, stock.currency) : null,
    spark: closes.slice(-SPARK_DAYS).map((c) => c.close),
    yearHigh: year.length ? Math.max(...year) : null,
    yearLow: year.length ? Math.min(...year) : null,
    fetchedAt,
    error: null,
  }
}

function portfolio(): Portfolio {
  const out: Portfolio = {
    currency: MAIN,
    value: 0,
    cost: 0,
    gain: null,
    gainToday: 0,
    stocks: book.map(row),
    otherCurrencies: [],
  }
  const others = new Set<string>()
  for (const r of out.stocks) {
    if (r.value === null) continue
    if (r.stock.currency !== MAIN) {
      others.add(r.stock.currency)
      continue
    }
    out.value += r.value
    out.gainToday += r.gainToday ?? 0
    if (r.stock.cost != null) {
      out.cost += r.stock.cost
      out.gain = (out.gain ?? 0) + (r.gain ?? 0)
    }
  }
  out.otherCurrencies = [...others].sort()
  return out
}

/** What the holdings in `currency` came to on `day`; `null` when none counted yet. */
function heldOn(day: string, currency: string, count: (s: Stock) => boolean): number | null {
  let total: number | null = null
  for (const { stock, closes } of book) {
    if (!stock.shares || stock.currency !== currency || !count(stock)) continue
    if (day < (stock.heldSince ?? stock.createdAt.slice(0, 10))) continue
    const close = closeOn(closes, day)
    if (close !== null) total = (total ?? 0) + valueOf(stock.shares, close, currency)
  }
  return total
}

/** What net worth adds on a day: what is owned and not already in an account. */
export function mockStockWorth(day: string, currency: string): number {
  return heldOn(day, currency, (s) => !s.heldIn) ?? 0
}

function history(from: string, to: string): PortfolioPoint[] {
  const out: PortfolioPoint[] = []
  const end = to < TODAY ? to : TODAY
  for (let day = from; day <= end; day = addDays(day, 1)) {
    const value = heldOn(day, MAIN, () => true)
    if (value !== null) out.push({ day, value })
  }
  return out
}

// ── Writing ──────────────────────────────────────────────────────────────

function find(id: unknown): Held {
  const held = book.find((h) => h.stock.id === id)
  if (!held) throw new VaultError('notFound', 'no such stock')
  return held
}

function bounded(n: number | null | undefined, lowest: number, what: string): number | null {
  if (n === null || n === undefined) return null
  if (!Number.isInteger(n) || n < lowest || n > LARGEST) {
    throw new VaultError('invalid', `That is not ${what}.`)
  }
  return n
}

function save(input: StockInput): Stock {
  const stored = input.id ? find(input.id) : null
  const symbol = String(input.symbol ?? '')
    .trim()
    .toUpperCase()
  if (!/^[A-Z0-9.\-:/]{1,20}$/.test(symbol)) {
    throw new VaultError('invalid', 'A symbol is up to twenty letters and numbers, like AAPL.')
  }
  // Another symbol or exchange is another company: nothing known carries over.
  const same =
    stored !== null &&
    stored.stock.symbol === symbol &&
    (!input.exchange || input.exchange === stored.stock.exchange)
  const company = listed(symbol, input.exchange || (same ? stored.stock.exchange : ''))
  const exchange = input.exchange || (same ? stored.stock.exchange : (company?.[2] ?? ''))
  if (
    book.some((h) => h !== stored && h.stock.symbol === symbol && h.stock.exchange === exchange)
  ) {
    throw new VaultError('invalid', `You already follow ${symbol}.`)
  }
  if (!stored && book.length >= MAX_STOCKS) {
    throw new VaultError('invalid', `At most ${MAX_STOCKS} stocks.`)
  }
  const shares = bounded(input.shares, 0, 'a number of shares')
  const above = bounded(input.alertAbove, 1, 'a price')
  const below = bounded(input.alertBelow, 1, 'a price')
  if (above !== null && below !== null && above <= below) {
    throw new VaultError('invalid', 'The higher alert has to be above the lower one.')
  }
  const now = new Date().toISOString()
  if (!stored) count += 1
  const stock: Stock = {
    id: stored?.stock.id ?? `stock-${count}`,
    symbol,
    exchange,
    name: input.name || (same ? stored.stock.name : (company?.[1] ?? '')),
    currency:
      input.currency ||
      (same ? stored.stock.currency : currencyOn(exchange || (company?.[2] ?? ''))),
    shares: shares || null,
    cost: bounded(input.cost, 1, 'a cost'),
    heldSince: input.heldSince ?? null,
    heldIn: input.heldIn ?? null,
    alertAbove: above,
    alertBelow: below,
    followEarnings: input.followEarnings === true,
    cik: same ? stored.stock.cik : null,
    createdAt: stored?.stock.createdAt ?? now,
    updatedAt: now,
  }
  // The real service prices a new one within minutes; here it is at once,
  // and not at all without a key or for a symbol nobody lists.
  const closes = same ? stored.closes : key && company ? series(symbol, company[3]) : []
  const held: Held = {
    stock,
    closes,
    fetchedAt: same ? stored.fetchedAt : closes.length ? now : null,
  }
  if (stored) book[book.indexOf(stored)] = held
  else book.push(held)
  return stock
}

/** Unfollowing "Company results" in the Feed turns it off on every stock. */
export function mockUnfollowResults(): void {
  for (const h of book) h.stock.followEarnings = false
}

/** The contact the SEC would be told of. */
let resultsContact = ''

function setup(): PricesSetup {
  return key ? { configured: true, keyHint: key.hint } : { configured: false, keyHint: '' }
}

export const MOCK_STOCK_COMMANDS: ReadonlySet<string> = new Set([
  'stocks',
  'save_stock',
  'delete_stock',
  'stock_history',
  'portfolio_history',
  'refresh_stocks',
  'search_symbols',
  'prices_setup',
  'save_prices_key',
  'clear_prices_key',
  'results_contact',
  'save_results_contact',
])

export function mockStocks(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'stocks':
      return copy(portfolio())
    case 'save_stock':
      return copy(save(copy(args.stock as StockInput)))
    case 'delete_stock': {
      const at = book.findIndex((h) => h.stock.id === (args.id as StockId))
      if (at >= 0) book.splice(at, 1)
      return undefined
    }
    case 'stock_history': {
      const days = Math.min(3660, Math.max(1, Number(args.days) || 1))
      const from = addDays(TODAY, -days)
      return copy(find(args.id).closes.filter((c) => c.day >= from))
    }
    case 'portfolio_history':
      return history(String(args.from), String(args.to))
    case 'refresh_stocks': {
      if (!key) throw new VaultError('invalid', 'Add a key for prices first.')
      const now = new Date().toISOString()
      for (const h of book) if (h.closes.length) h.fetchedAt = now
      return undefined
    }
    case 'search_symbols':
      return search(typeof args.query === 'string' ? args.query : '')
    case 'prices_setup':
      return setup()
    case 'save_prices_key': {
      // Read to be checked; only its last four characters are kept.
      const typed = (typeof args.key === 'string' ? args.key : '').trim()
      if (typed.length < 8 || typed.length > 200) {
        throw new VaultError('invalid', 'That does not look like a key.')
      }
      key = { hint: typed.slice(-4) }
      return setup()
    }
    case 'clear_prices_key':
      key = null
      return undefined
    case 'results_contact':
      return resultsContact
    case 'save_results_contact': {
      const typed = (typeof args.contact === 'string' ? args.contact : '').trim()
      const one = typed.length <= 120 && /^[!-?A-~]+@[!-?A-~]+$/.test(typed)
      if (typed && !one) {
        throw new VaultError('invalid', 'Give one email address, with no spaces.')
      }
      resultsContact = typed
      return resultsContact
    }
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}
