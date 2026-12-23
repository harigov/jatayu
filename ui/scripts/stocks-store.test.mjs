// Behaviour checks for `stocks.svelte.ts` and `moneyhome.svelte.ts`, driven
// through the real mock backend: nothing read until asked, one read shared,
// a lock dropping everything and the answers still on their way, and the
// mock's figures agreeing with each other -- every chart is worked out from
// the same transactions and the same closes.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({
  window: globalThis,
  localStorage: true,
  matchMedia: true,
  document: {
    querySelector: () => null,
    documentElement: {
      style: { setProperty: () => {} },
      classList: { toggle: () => {} },
      setAttribute: () => {},
      removeAttribute: () => {},
    },
    addEventListener: () => {},
  },
  location: new URL('http://localhost/?unlocked=1'),
  createObjectURL: () => 'blob:stub',
})
Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'node', language: 'en-US' },
  configurable: true,
})
globalThis.addEventListener ??= () => {}
globalThis.removeEventListener ??= () => {}

const {
  modules: [stocksModule, homeModule, moneyModule, stateModule, apiModule, timeModule],
  close,
} = await load(
  [
    '/src/lib/money/stocks.svelte.ts',
    '/src/lib/money/moneyhome.svelte.ts',
    '/src/lib/money/money.svelte.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/api.ts',
    '/src/lib/time.ts',
  ],
  { svelte: true },
)
const { stocks } = stocksModule
const { moneyHome } = homeModule
const { money } = moneyModule
const { app } = stateModule
const { api } = apiModule
const { todayIso } = timeModule

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const sum = (list, of) => list.reduce((n, x) => n + of(x), 0)

await app.start()
assert.equal(app.screen, 'main')

// ── nothing is read until asked ──────────────────────────────────────

let reads = 0
const real = { stocks: api.stocks, moneyMonth: api.moneyMonth }
api.stocks = (...a) => (reads++, real.stocks(...a))
api.moneyMonth = (...a) => (reads++, real.moneyMonth(...a))
stocks.refreshSoon(0)
moneyHome.refreshSoon(0)
await sleep(30)
assert.equal(reads, 0, 'a change with nothing read reads nothing')

await Promise.all([stocks.ensure(), stocks.ensure()])
assert.equal(reads, 1, 'two asks share one read')
await stocks.ensure()
assert.equal(reads, 1, 'and nothing within a minute')
stocks.refreshSoon(0)
await sleep(100)
assert.equal(reads, 2, 'a change reads it again')

// ── the portfolio is the sum of its rows ─────────────────────────────

{
  const p = stocks.portfolio
  assert.equal(p.stocks.length, 8)
  const held = p.stocks.filter((r) => r.value !== null)
  assert.equal(held.length, 5, 'five of them owned')
  const counted = held.filter((r) => r.stock.currency === p.currency)
  assert.equal(
    p.value,
    sum(counted, (r) => r.value),
  )
  assert.equal(
    p.cost,
    sum(counted, (r) => r.stock.cost),
  )
  assert.equal(
    p.gain,
    sum(counted, (r) => r.gain),
  )
  assert.equal(
    p.gainToday,
    sum(counted, (r) => r.gainToday),
  )
  assert.equal(stocks.setup.configured, true)
  await stocks.ensureHistory(30)
  assert.equal(stocks.history[30].at(-1).value, p.value, 'and the line ends at it')
}

// ── Money's figures agree ────────────────────────────────────────────

await moneyHome.ensure('basics', 'daily', 'categoryMonths', 'cashFlow', 'subscriptions')
{
  const { summary } = moneyHome
  const month = summary.month
  const days = moneyHome.daily.filter((d) => d.day.startsWith(month))
  assert.equal(
    sum(days, (d) => d.spending),
    summary.spending,
  )
  assert.equal(
    sum(days, (d) => d.income),
    summary.income,
  )
  assert.equal(
    sum(moneyHome.categoryMonths.at(-1).categories, (c) => c.spent),
    summary.spending,
  )
  assert.equal(moneyHome.cashFlow.at(-1).spending, summary.spending)

  const report = moneyHome.subscriptions
  const going = report.subscriptions.filter(
    (s) => s.next !== null && (s.state === 'found' || s.state === 'confirmed'),
  )
  assert.equal(
    report.monthly,
    sum(going, (s) => s.monthly),
  )
  const by = (payee) => report.subscriptions.find((s) => s.payee === payee)
  assert.equal(by('Netflix').previousAmount, 1549, 'one has gone up')
  assert.equal(by('DISNEY PLUS').isNew, true, 'one is new')
  assert.ok(by('AUDIBLE').chargedAfterCancel, 'one charged after it was cancelled')
  assert.equal(by('HULU').next, null, 'one has stopped')
  assert.equal(by('Haircut').state, 'dismissed')

  assert.equal(await moneyHome.mark(by('DISNEY PLUS').key, 'dismissed'), true)
  assert.equal(
    moneyHome.subscriptions.subscriptions.find((s) => s.payee === 'DISNEY PLUS').state,
    'dismissed',
  )

  // An undo puts the day back with the answer.
  const { key, markedOn } = by('AUDIBLE')
  const audible = () => moneyHome.subscriptions.subscriptions.find((s) => s.key === key)
  await moneyHome.mark(key, null)
  assert.deepEqual(
    [audible()?.markedOn ?? null, audible()?.chargedAfterCancel ?? null],
    [null, null],
  )
  await moneyHome.mark(key, 'cancelled', markedOn)
  assert.equal(audible().markedOn, markedOn)
  assert.ok(audible().chargedAfterCancel)
}

// ── writing ──────────────────────────────────────────────────────────

{
  const saved = await stocks.save({ symbol: ' ko ', shares: 2_000_000 })
  assert.equal(saved.symbol, 'KO')
  assert.equal(stocks.portfolio.stocks.length, 9, 'the list has it at once')
  assert.ok(stocks.row(saved.id).value > 0)
  assert.equal(await stocks.save({ symbol: 'KO', exchange: 'XNYS' }), null, 'not twice')
  assert.match(stocks.error, /already follow/)
  money.openStock(saved.id)
  assert.equal(money.view, 'stocks')
  assert.equal(await stocks.remove(saved.id), true)
  assert.equal(money.stockOpen, null)
  assert.equal(stocks.row(saved.id), undefined)

  // One removed on another device is not asked about again.
  const gone = await stocks.save({ symbol: 'KO' })
  await stocks.ensurePrices(gone.id, 30)
  assert.ok(stocks.prices[`${gone.id}:30`])
  await api.deleteStock(gone.id)
  stocks.refreshSoon(0)
  await sleep(100)
  assert.equal(stocks.prices[`${gone.id}:30`], undefined)
  stocks.refreshSoon(0)
  await sleep(100)
  assert.equal(stocks.error, null)
}

// ── from a figure to its transactions ────────────────────────────────

await money.showTransactions({ category: 'cat-coffee' })
assert.equal(money.view, 'transactions')
assert.equal(money.categoryFilter, 'cat-coffee')
assert.equal(money.accountFilter, null)
assert.equal(money.month, todayIso().slice(0, 7))

// ── a lock ───────────────────────────────────────────────────────────

{
  // A read and a write of the list still in flight must not land.
  stocks.refreshSoon(0)
  moneyHome.refreshSoon(0)
  const pending = moneyHome.ensureMerchants(30)
  await app.lock()
  await pending
  await sleep(100)
  assert.equal(stocks.portfolio, null)
  assert.equal(stocks.setup, null)
  assert.deepEqual(stocks.history, {})
  assert.equal(stocks.error, null)
  assert.equal(moneyHome.summary, null)
  assert.equal(moneyHome.subscriptions, null)
  assert.deepEqual(moneyHome.merchants, {})
  assert.equal(moneyHome.error, null)
}

await close()
console.log('stocks-store: all checks passed')
process.exit(0)
