import type { BankAccountId, BankLinkId, MoneyCategoryId, MoneyRuleId, StockId, TxnId } from './ids'

// ── Money ────────────────────────────────────────────────────────────────
//
// `jatayu_core::money`. Every amount is an integer of the currency's minor
// unit (cents for USD, yen for JPY) -- never a float -- and a transaction's
// sign is the budgeting one: negative is money out, positive is money in. A
// liability account's balance is what is owed, positive. See
// `lib/money/money.ts` for formatting.

/** Which Plaid the keys and a link belong to. */
export type PlaidEnvironment = 'sandbox' | 'production'

/** Who a link goes through. Only Plaid, for now. */
export type LinkProvider = {
  type: 'plaid'
  itemId: string
  institutionId: string
  environment: PlaidEnvironment
}

/** One sign-in at one bank (Plaid calls it an Item). */
export interface BankLink {
  id: BankLinkId
  provider: LinkProvider
  /** The institution's name when linked; the person's from then on. */
  name: string
  paused: boolean
  sortOrder: number
  createdAt: string
  updatedAt: string
}

/** A link with what the sidebar says about it. */
export interface LinkSummary {
  link: BankLink
  lastOk: string | null
  lastError: string | null
  /** The bank wants the person to sign in again. */
  needsLogin: boolean
  nextAt: string | null
  accounts: number
  /** What the last sync left out, in words to show. */
  leftOut?: string
}

export type AccountKind = 'cash' | 'credit' | 'loan' | 'investment' | 'other'

/** One account at a bank, or one kept by hand (`linkId` absent). */
export interface BankAccount {
  id: BankAccountId
  linkId?: BankLinkId | null
  providerAccountId: string
  name: string
  officialName: string
  /** The last two to four digits. Never the full number. */
  mask: string
  kind: AccountKind
  subtype: string
  /** ISO 4217, upper case. */
  currency: string
  /** Minor units. For credit/loan, what is owed, positive. */
  balance?: number | null
  available?: number | null
  limit?: number | null
  balanceAt?: string | null
  hidden: boolean
  sortOrder: number
  createdAt: string
  updatedAt: string
}

export type TxnOrigin = 'bank' | 'import' | 'manual'

/** Who decided a transaction's category. A person's choice is final. */
export type CategorizedBy =
  { by: 'nobody' } | { by: 'bank' } | { by: 'rule'; ruleId: MoneyRuleId } | { by: 'person' }

/** One thing that happened in an account. */
export interface Txn {
  id: TxnId
  accountId: BankAccountId
  key: string
  providerId: string
  /** `YYYY-MM-DD`. */
  date: string
  /** Minor units; negative is money out. */
  amount: number
  currency: string
  /** As the bank names them. */
  payee: string
  /** The bank's raw line -- may be the sender's own words. */
  description: string
  pending: boolean
  bankCategory: string
  origin: TxnOrigin
  category?: MoneyCategoryId | null
  categorizedBy: CategorizedBy
  /** The person's name for the payee; empty means the bank's. */
  payeeOverride: string
  note: string
  /** Left out of reports and budgets. */
  excluded: boolean
  createdAt: string
  updatedAt: string
}

/** Which transactions to list; all filters ANDed. */
export interface TxnQuery {
  /** Empty: every account that is not hidden. */
  accounts?: BankAccountId[]
  /** `YYYY-MM-DD`, inclusive. */
  from?: string | null
  to?: string | null
  categories?: MoneyCategoryId[]
  /** Only uncategorised (ORed with `categories`). */
  uncategorized?: boolean
  text?: string
  minAmount?: number | null
  maxAmount?: number | null
  /** `true` only excluded, `false` only counted, absent both. */
  excluded?: boolean | null
  offset?: number
  /** 0/absent: 200; at most 1000. */
  limit?: number
}

export interface CurrencySum {
  currency: string
  amount: number
}

/** One page of transactions, newest first. */
export interface TxnPage {
  txns: Txn[]
  total: number
  /** Matching transactions' sum per currency, excluded ones left out. */
  sums: CurrencySum[]
  nextOffset?: number | null
}

/**
 * A person's change to many transactions. Absent leaves a field alone;
 * `category: null` clears the category.
 */
export interface TxnPatch {
  category?: MoneyCategoryId | null
  payeeOverride?: string
  note?: string
  excluded?: boolean
}

/** A transaction typed into a manual account. */
export interface NewTxn {
  accountId: BankAccountId
  date: string
  amount: number
  payee: string
  note?: string
  category?: MoneyCategoryId | null
}

/** One line read out of an imported file. */
export interface ImportedTxn {
  date: string
  amount: number
  payee: string
  description: string
  providerId: string
}

/** What an import did. Not the transfer's `ImportReport`. */
export interface MoneyImportReport {
  added: number
  skipped: number
  problems: string[]
}

export type ImportFormat = 'ofx' | 'csv'
export type DateOrder = 'auto' | 'monthFirst' | 'dayFirst'

/** Which CSV column is which, 0-based. */
export interface CsvMapping {
  date: number
  amount?: number | null
  debit?: number | null
  credit?: number | null
  payee: number
  description?: number | null
  /** The amount column counts money out as positive: turn it round. */
  negate: boolean
  hasHeader: boolean
  dateOrder: DateOrder
}

/** What `preview_import` answers. */
export interface ImportPreview {
  format: ImportFormat
  columns: string[]
  rows: string[][]
  mapping?: CsvMapping | null
  sample: ImportedTxn[]
  lines: number
  currency?: string | null
  problems: string[]
}

export type CategoryKind = 'expense' | 'income' | 'transfer'

/** A spending or income category, with its monthly budget. */
export interface MoneyCategory {
  id: MoneyCategoryId
  name: string
  /** The heading it is listed under. Empty for none. */
  group: string
  kind: CategoryKind
  /** Monthly budget, minor units of the main currency, positive. */
  budget?: number | null
  color: string
  archived: boolean
  sortOrder: number
  createdAt: string
  updatedAt: string
}

/** "Anything from this payee is that." First match wins by order. */
export interface MoneyRule {
  id: MoneyRuleId
  /** Matched case-insensitively against payee and description. */
  text: string
  /** Match the whole payee only. */
  exact: boolean
  accountId?: BankAccountId | null
  minAmount?: number | null
  maxAmount?: number | null
  category?: MoneyCategoryId | null
  /** Rename the payee. Empty leaves it. */
  rename: string
  exclude: boolean
  sortOrder: number
  createdAt: string
  updatedAt: string
}

/** What the interface may know about the Plaid keys. Never the secret. */
export interface PlaidSetup {
  configured: boolean
  environment?: PlaidEnvironment | null
  /** The client id's last four characters. */
  clientIdHint: string
}

/** What `start_bank_link` answers: open `url` in the browser, then poll. */
export interface LinkStart {
  session: string
  url: string
}

/** What `check_bank_link` answers. */
export type LinkCheck =
  | { state: 'waiting' }
  | { state: 'done'; linkId: BankLinkId }
  | { state: 'failed'; message: string }
  | { state: 'expired' }

/** What one link's sync did. Not the calendar's `SyncReport`. */
export interface MoneySyncReport {
  linkId: BankLinkId
  added: number
  updated: number
  removed: number
  needsLogin: boolean
  error: string | null
}

/** One category's month. `categoryId` null is "no category". */
export interface CategorySpend {
  categoryId: MoneyCategoryId | null
  /** Positive; refunds already taken off. */
  spent: number
  budget: number | null
  count: number
}

/** One month in one currency. */
export interface MonthSummary {
  /** `YYYY-MM`. */
  month: string
  currency: string
  income: number
  spending: number
  net: number
  categories: CategorySpend[]
  budgeted: number
  uncategorized: number
  otherCurrencies: string[]
}

export interface CashFlowMonth {
  month: string
  income: number
  spending: number
}

export interface NetWorthPoint {
  day: string
  assets: number
  /** Positive. */
  liabilities: number
}

export type Cadence = 'weekly' | 'biweekly' | 'monthly' | 'quarterly' | 'yearly'

/** Something that repeats: a subscription, rent, a paycheck. */
export interface Recurring {
  payee: string
  accountId: BankAccountId
  /** The median, signed as transactions are. */
  amount: number
  currency: string
  cadence: Cadence
  count: number
  last: string
  next: string
  category: MoneyCategoryId | null
}

/** Spending and income on one day. */
export interface DaySpend {
  day: string
  /** Positive; below zero on a day of refunds. */
  spending: number
  income: number
}

/** What was spent with one payee. */
export interface MerchantSpend {
  payee: string
  spent: number
  count: number
  categoryId: MoneyCategoryId | null
}

/** One month's spending by category, most first. */
export interface CategoryMonth {
  /** `YYYY-MM`. */
  month: string
  categories: CategoryTotal[]
}

export interface CategoryTotal {
  categoryId: MoneyCategoryId | null
  spent: number
}

/** What somebody said about a subscription. */
export type SubscriptionVerdict = 'confirmed' | 'dismissed' | 'cancelled'
export type SubscriptionState = 'found' | SubscriptionVerdict

/** One recurring charge a person can cancel. Mirrors `money::subscriptions`. */
export interface Subscription {
  key: string
  payee: string
  accountId: BankAccountId
  /** The newest charge, positive minor units. */
  amount: number
  currency: string
  cadence: Cadence
  monthly: number
  yearly: number
  count: number
  first: string
  last: string
  /** `null` once it has stopped arriving. */
  next: string | null
  category: MoneyCategoryId | null
  state: SubscriptionState
  /** The day the person said so. */
  markedOn: string | null
  isNew: boolean
  previousAmount: number | null
  changedOn: string | null
  chargedAfterCancel: string | null
  latestTxn: TxnId
}

export interface SubscriptionReport {
  currency: string
  /** What the ones found or confirmed and still arriving come to. */
  monthly: number
  yearly: number
  subscriptions: Subscription[]
}

/**
 * A stock or fund somebody watches or owns. Mirrors `money::stocks`: shares
 * are millionths, prices ten-thousandths of the main unit, and a cost or a
 * value minor units.
 */
export interface Stock {
  id: StockId
  symbol: string
  exchange: string
  name: string
  currency: string
  shares?: number | null
  cost?: number | null
  heldSince?: string | null
  heldIn?: BankAccountId | null
  alertAbove?: number | null
  alertBelow?: number | null
  followEarnings: boolean
  cik?: number | null
  createdAt: string
  updatedAt: string
}

/** What `save_stock` takes: a `Stock` without what the service fills in. */
export interface StockInput {
  id?: StockId | null
  symbol: string
  exchange?: string
  name?: string
  currency?: string
  shares?: number | null
  cost?: number | null
  heldSince?: string | null
  heldIn?: BankAccountId | null
  alertAbove?: number | null
  alertBelow?: number | null
  followEarnings?: boolean
}

export interface DayPrice {
  day: string
  close: number
}

export interface StockRow {
  stock: Stock
  price: number | null
  day: string | null
  change: number | null
  changePercent: number | null
  /** `null` when watched, not owned. */
  value: number | null
  gain: number | null
  gainToday: number | null
  /** The last thirty closes, oldest first. */
  spark: number[]
  yearHigh: number | null
  yearLow: number | null
  fetchedAt: string | null
  error: string | null
}

export interface Portfolio {
  currency: string
  value: number
  cost: number
  gain: number | null
  gainToday: number
  stocks: StockRow[]
  otherCurrencies: string[]
}

export interface PortfolioPoint {
  day: string
  value: number
}

export interface PricesSetup {
  configured: boolean
  keyHint: string
}

/** A symbol the price provider's search found. */
export interface SymbolMatch {
  symbol: string
  name: string
  exchange: string
  exchangeName: string
  country: string
  currency: string
  kind: string
}
