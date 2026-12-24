// The stocks: the list with its prices, one stock's history, the portfolio's,
// and adding and changing them. The pure half -- units, words, sorting -- is
// `stocks.ts`.
//
// Read as `moneyhome.svelte.ts` reads: when asked, shared, again only for
// what was asked, and forgotten at a lock. The price provider's key is sent
// once by `saveKey` and never held.

import { api } from '../api'
import { money } from './money.svelte'
import { moneyHome, SharedReads, type Read } from './moneyhome.svelte'
import { app, errorMessage, handle, isLocked, quietly } from '../state.svelte'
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

class StocksState {
  portfolio = $state.raw<Portfolio | null>(null)
  setup = $state.raw<PricesSetup | null>(null)
  /** By window in days. */
  history = $state.raw<Record<number, PortfolioPoint[]>>({})
  /** By `${id}:${days}`. */
  prices = $state.raw<Record<string, DayPrice[]>>({})
  error = $state<string | null>(null)
  refreshing = $state(false)

  #reads = new SharedReads((error) => (this.error = error))

  constructor() {
    app.onLock(() => {
      this.#reads.reset()
      this.portfolio = null
      this.setup = null
      this.history = {}
      this.prices = {}
      this.error = null
      this.refreshing = false
    })
  }

  /** The list and the key's state, sharing any read in flight. */
  async ensure(): Promise<void> {
    if (!app.supportsMoney) return
    await this.#reads.ensure('list', this.#list)
  }

  async ensureHistory(days: number): Promise<void> {
    if (!app.supportsMoney) return
    await this.#reads.ensure(`history:${days}`, async () => {
      const today = todayIso()
      const points = await api.portfolioHistory(addDays(today, -days), today)
      return () => (this.history = { ...this.history, [days]: points })
    })
  }

  async ensurePrices(id: StockId, days: number): Promise<void> {
    if (!app.supportsMoney) return
    await this.#reads.ensure(`prices:${id}:${days}`, async () => {
      const closes = await api.stockHistory(id, days)
      return () => (this.prices = { ...this.prices, [`${id}:${days}`]: closes })
    })
  }

  /** Read again whatever has been read, quietly: a price or a stock changed. */
  refreshSoon(delay = 600): void {
    this.#reads.soon(delay)
  }

  row(id: StockId | null | undefined): StockRow | undefined {
    return this.portfolio?.stocks.find((r) => r.stock.id === id)
  }

  async save(input: StockInput): Promise<Stock | null> {
    if (!app.supportsMoney) return null
    const generation = this.#reads.generation
    let saved: Stock
    this.error = null
    try {
      saved = await api.saveStock(input)
    } catch (e) {
      await this.#failed(e, generation)
      return null
    }
    if (generation === this.#reads.generation) await this.#changed()
    return saved
  }

  async remove(id: StockId): Promise<boolean> {
    if (!app.supportsMoney) return false
    const generation = this.#reads.generation
    this.error = null
    try {
      await api.deleteStock(id)
    } catch (e) {
      await this.#failed(e, generation)
      return false
    }
    if (generation !== this.#reads.generation) return true
    if (money.stockOpen === id) money.openStock(null)
    if (this.portfolio) {
      this.#forgetGone({
        ...this.portfolio,
        stocks: this.portfolio.stocks.filter((r) => r.stock.id !== id),
      })
    }
    await this.#changed()
    return true
  }

  /** Fetch new prices now. */
  async updatePrices(): Promise<void> {
    if (!app.supportsMoney || this.refreshing) return
    const generation = this.#reads.generation
    this.refreshing = true
    this.error = null
    try {
      await api.refreshStocks()
      if (generation === this.#reads.generation) await this.#changed()
    } catch (e) {
      await this.#failed(e, generation)
    } finally {
      if (generation === this.#reads.generation) this.refreshing = false
    }
  }

  /** What the words might mean. Nothing when the search fails: a symbol can
   *  still be typed. */
  async search(query: string): Promise<SymbolMatch[]> {
    const words = query.trim()
    if (!words || !app.supportsMoney) return []
    const generation = this.#reads.generation
    try {
      const found = await api.searchSymbols(words)
      return generation === this.#reads.generation ? found : []
    } catch (e) {
      if (isLocked(e)) await quietly(e)
      else console.warn('symbol search', errorMessage(e))
      return []
    }
  }

  async saveKey(key: string): Promise<boolean> {
    return this.#setKey(() => api.savePricesKey(key))
  }

  async clearKey(): Promise<boolean> {
    return this.#setKey(async () => {
      await api.clearPricesKey()
      return { configured: false, keyHint: '' }
    })
  }

  async #setKey(write: () => Promise<PricesSetup>): Promise<boolean> {
    if (!app.supportsMoney) return false
    const generation = this.#reads.generation
    this.error = null
    try {
      const setup = await write()
      if (generation !== this.#reads.generation) return true
      this.setup = setup
    } catch (e) {
      await this.#failed(e, generation)
      return false
    }
    // A read in flight may still say what the key was before.
    await this.#reads.again('list', this.#list)
    return true
  }

  /** A refused write is said in `error`, where the sheet or the pane that
   *  asked for it shows it. A locked vault locks the window. */
  async #failed(e: unknown, generation: number): Promise<void> {
    if (isLocked(e)) await handle(e)
    else if (generation === this.#reads.generation) this.error = errorMessage(e)
  }

  #list: Read = async () => {
    const [portfolio, setup] = await Promise.all([api.stocks(), api.pricesSetup()])
    return () => {
      this.portfolio = portfolio
      this.setup = setup
      this.#forgetGone(portfolio)
    }
  }

  /** The closes of a stock no longer listed, removed here or on another
   *  device, are not asked for again: there is no such stock to ask about. */
  #forgetGone(portfolio: Portfolio) {
    const listed = new Set<string>(portfolio.stocks.map((r) => r.stock.id))
    const gone = (key: string) => !listed.has(key.slice(0, key.lastIndexOf(':')))
    this.#reads.drop((key) => key.startsWith('prices:') && gone(key.slice('prices:'.length)))
    if (!Object.keys(this.prices).some(gone)) return
    this.prices = Object.fromEntries(Object.entries(this.prices).filter(([key]) => !gone(key)))
  }

  /** After a write of this window's own, which no change event brings back:
   *  the stocks, and everything that counts what is owned. */
  async #changed(): Promise<void> {
    moneyHome.refreshNetWorthSoon()
    money.markStale()
    // The list first even if nothing had asked for it yet.
    if (this.portfolio === null) await this.#reads.again('list', this.#list)
    else await this.#reads.all()
  }
}

export const stocks = new StocksState()
