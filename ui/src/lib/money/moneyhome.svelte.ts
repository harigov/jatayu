// What Money's cards draw: the month, the trends, who was paid and the
// subscriptions. The rules that turn those into charts are `moneyhome.ts`;
// the cards are `MoneyPanel.svelte`.
//
// Read straight from the service rather than through `money.svelte.ts`, so a
// card on the Overview has its figures with the Money app never opened.
//
// Nothing is read until somebody asks, and only what was asked for is read
// again when something changes. `SharedReads` is the bookkeeping for that,
// which `stocks.svelte.ts` uses too.

import { api } from '../api'
import { thisMonth } from './money'
import { app, errorMessage, handle, isLocked, quietly } from '../state.svelte'
import { addDays, todayIso } from '../time'
import type {
  BankAccount,
  CashFlowMonth,
  CategoryMonth,
  DaySpend,
  MerchantSpend,
  MoneyCategory,
  MonthSummary,
  NetWorthPoint,
  Recurring,
  SubscriptionReport,
  SubscriptionVerdict,
} from '../types'

/** How long a read is good enough that another card's ask costs nothing. */
const FRESH_MS = 60_000

/** Reads something, and answers how to put it away if it is still wanted. */
export type Read = () => Promise<() => void>

/**
 * Reads by name: shared while in flight, fresh for a minute, repeated on
 * `refreshSoon` for the ones asked for, and all forgotten at a lock. Only the
 * newest read of a name lands, and none that began before a lock.
 */
export class SharedReads {
  #generation = 0
  #asked = new Map<string, Read>()
  #flying = new Map<string, Promise<void>>()
  #latest = new Map<string, number>()
  #readAt = new Map<string, number>()
  #errors = new Map<string, string>()
  #pending = new Set<string>()
  #soon: ReturnType<typeof setTimeout> | null = null
  #count = 0
  /** Told the first failure still standing, or `null`. */
  #report: (error: string | null) => void

  constructor(report: (error: string | null) => void) {
    this.#report = report
  }

  /** Which vault session this is: a write answered after a lock is dropped. */
  get generation(): number {
    return this.#generation
  }

  /** Have `key` read, sharing a read in flight; nothing within a minute of the last. */
  ensure(key: string, read: Read): Promise<void> {
    if (app.screen !== 'main') return Promise.resolve()
    this.#asked.set(key, read)
    const at = this.#readAt.get(key)
    if (at !== undefined && Date.now() - at < FRESH_MS) return Promise.resolve()
    return this.#flying.get(key) ?? this.#start(key, read)
  }

  /** Read `key` now, not sharing a read that may have left before a write. */
  again(key: string, read: Read): Promise<void> {
    if (app.screen !== 'main') return Promise.resolve()
    this.#asked.set(key, read)
    return this.#start(key, read)
  }

  /** Read again, now, everything asked for. */
  all(): Promise<unknown> {
    return Promise.all([...this.#asked].map(([key, read]) => this.again(key, read)))
  }

  /** Read again, once changes settle, what has been asked for and `matches`. */
  soon(delay: number, matches: (key: string) => boolean = () => true): void {
    for (const key of this.#asked.keys()) {
      if (!matches(key)) continue
      this.#pending.add(key)
      this.#readAt.delete(key)
    }
    if (this.#pending.size === 0) return
    if (this.#soon) clearTimeout(this.#soon)
    this.#soon = setTimeout(() => {
      this.#soon = null
      const keys = [...this.#pending]
      this.#pending.clear()
      for (const key of keys) {
        const read = this.#asked.get(key)
        if (read) void this.again(key, read)
      }
    }, delay)
  }

  /** Stop wanting the keys that `matches`: what they named is gone. */
  drop(matches: (key: string) => boolean): void {
    for (const key of [...this.#asked.keys()]) {
      if (!matches(key)) continue
      this.#asked.delete(key)
      this.#flying.delete(key)
      this.#latest.delete(key)
      this.#readAt.delete(key)
      this.#pending.delete(key)
      this.#errors.delete(key)
    }
    this.#tell()
  }

  reset(): void {
    this.#generation += 1
    if (this.#soon) clearTimeout(this.#soon)
    this.#soon = null
    this.drop(() => true)
  }

  #tell() {
    this.#report(this.#errors.values().next().value ?? null)
  }

  #start(key: string, read: Read): Promise<void> {
    const generation = this.#generation
    const token = ++this.#count
    this.#latest.set(key, token)
    const current = () => generation === this.#generation && this.#latest.get(key) === token
    const flight = (async () => {
      try {
        const commit = await read()
        if (!current()) return
        commit()
        this.#readAt.set(key, Date.now())
        this.#errors.delete(key)
        this.#tell()
      } catch (e) {
        if (!current()) return
        if (isLocked(e)) {
          await quietly(e)
        } else {
          this.#errors.set(key, errorMessage(e))
          this.#tell()
        }
      } finally {
        if (current()) this.#flying.delete(key)
      }
    })()
    this.#flying.set(key, flight)
    return flight
  }
}

/** The parts a card can ask for. Each is read once however many cards ask. */
export type MoneyPart =
  | 'basics' // accounts, categories, this month's summary
  | 'cashFlow' // twelve months
  | 'daily' // a year of days
  | 'categoryMonths' // six months
  | 'recurring'
  | 'subscriptions'

const CASH_FLOW_MONTHS = 12
const CATEGORY_MONTHS = 6
const DAILY_DAYS = 365
/** How many payees a window's list holds: more than any card draws. */
const MERCHANTS = 20

class MoneyHomeState {
  accounts = $state.raw<BankAccount[] | null>(null)
  categories = $state.raw<MoneyCategory[] | null>(null)
  /** This month, whatever month the Money app is showing. */
  summary = $state.raw<MonthSummary | null>(null)
  cashFlow = $state.raw<CashFlowMonth[] | null>(null)
  daily = $state.raw<DaySpend[] | null>(null)
  categoryMonths = $state.raw<CategoryMonth[] | null>(null)
  recurring = $state.raw<Recurring[] | null>(null)
  subscriptions = $state.raw<SubscriptionReport | null>(null)
  /** By window in days. */
  netWorth = $state.raw<Record<number, NetWorthPoint[]>>({})
  merchants = $state.raw<Record<number, MerchantSpend[]>>({})
  error = $state<string | null>(null)

  #reads = new SharedReads((error) => (this.error = error))

  constructor() {
    app.onLock(() => {
      this.#reads.reset()
      this.accounts = null
      this.categories = null
      this.summary = null
      this.cashFlow = null
      this.daily = null
      this.categoryMonths = null
      this.recurring = null
      this.subscriptions = null
      this.netWorth = {}
      this.merchants = {}
      this.error = null
    })
  }

  /** Have these read, sharing any read in flight; nothing within a minute of the last. */
  async ensure(...parts: MoneyPart[]): Promise<void> {
    if (!app.supportsMoney) return
    await Promise.all(parts.map((part) => this.#reads.ensure(part, this.#part(part))))
  }

  async ensureNetWorth(days: number): Promise<void> {
    if (!app.supportsMoney) return
    await this.#reads.ensure(`netWorth:${days}`, async () => {
      const today = todayIso()
      const points = await api.moneyNetWorth(addDays(today, -days), today)
      return () => (this.netWorth = { ...this.netWorth, [days]: points })
    })
  }

  async ensureMerchants(days: number): Promise<void> {
    if (!app.supportsMoney) return
    await this.#reads.ensure(`merchants:${days}`, async () => {
      const today = todayIso()
      const found = await api.moneyMerchants(addDays(today, 1 - days), today, MERCHANTS)
      return () => (this.merchants = { ...this.merchants, [days]: found })
    })
  }

  /** Read again whatever has been read, quietly: something changed. */
  refreshSoon(delay = 600): void {
    this.#reads.soon(delay)
  }

  /** Only net worth: a price or a holding moved, and no transaction did. */
  refreshNetWorthSoon(delay = 600): void {
    this.#reads.soon(delay, (key) => key.startsWith('netWorth:'))
  }

  /** Says what a subscription is, and reads the list again. Answers whether it
   *  was kept. `on` is for an undo: the day it was first said. */
  async mark(
    key: string,
    verdict: SubscriptionVerdict | null,
    on: string | null = null,
  ): Promise<boolean> {
    if (!app.supportsMoney) return false
    const generation = this.#reads.generation
    try {
      await api.markSubscription(key, verdict, on)
    } catch (e) {
      await handle(e)
      return false
    }
    if (generation === this.#reads.generation) {
      await this.#reads.again('subscriptions', this.#part('subscriptions'))
    }
    return true
  }

  /** How one part is read. The day is taken at each read, not once. */
  #part(part: MoneyPart): Read {
    switch (part) {
      case 'basics':
        return async () => {
          const [accounts, categories, summary] = await Promise.all([
            api.listBankAccounts(),
            api.listMoneyCategories(),
            api.moneyMonth(thisMonth()),
          ])
          return () => {
            this.accounts = accounts
            this.categories = categories
            this.summary = summary
          }
        }
      case 'cashFlow':
        return async () => {
          const months = await api.moneyCashFlow(thisMonth(), CASH_FLOW_MONTHS)
          return () => (this.cashFlow = months)
        }
      case 'daily':
        return async () => {
          const today = todayIso()
          const days = await api.moneyDaily(addDays(today, 1 - DAILY_DAYS), today)
          return () => (this.daily = days)
        }
      case 'categoryMonths':
        return async () => {
          const months = await api.moneyCategoryMonths(thisMonth(), CATEGORY_MONTHS)
          return () => (this.categoryMonths = months)
        }
      case 'recurring':
        return async () => {
          const found = await api.moneyRecurring()
          return () => (this.recurring = found)
        }
      case 'subscriptions':
        return async () => {
          const report = await api.moneySubscriptions()
          return () => (this.subscriptions = report)
        }
    }
  }
}

export const moneyHome = new MoneyHomeState()
