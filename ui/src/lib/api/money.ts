import { call } from './transport'
import type {
  BankAccountId,
  BankLink,
  BankLinkId,
  CsvMapping,
  ImportFormat,
  MoneyRuleId,
  SubscriptionVerdict,
  TxnId,
  TxnPatch,
} from '../types'

export const moneyApi = {
  // ── Money ──────────────────────────────────────────────────────────
  //
  // Linked banks, accounts kept by hand, their transactions, categories,
  // budgets and rules -- see `docs/plans/money.md`. Available only when
  // `status.capabilities.money` is true. Named as the commands are, since
  // nothing here needs a friendlier word than the wire's own. Amounts are
  // integers of minor units throughout.
  //
  // The Plaid secret crosses once, in `savePlaidCredentials`, and nothing
  // answers it back: `plaidSetup` says whether keys are set, which
  // environment, and the client id's last four characters. A bank sign-in
  // is an opaque `session` and Plaid's page address; no token of any kind
  // reaches this side.

  /** Begin a Hosted Link sign-in -- or, with `linkId`, sign in to that bank again. */
  startBankLink: (linkId: BankLinkId | null = null) => call('startBankLink', { linkId }),
  /** Ask how a sign-in is going; `waiting` until the person finishes in the browser. */
  checkBankLink: (session: string) => call('checkBankLink', { session }),
  /** Name, paused and order only; the provider half is kept as stored. */
  saveBankLink: (link: BankLink) => call('saveBankLink', { link }),
  /** Disconnect. `keepHistory` keeps the accounts and their transactions, as manual ones. */
  deleteBankLink: (id: BankLinkId, keepHistory: boolean) =>
    call('deleteBankLink', { id, keepHistory }),
  /** Sync one bank, or every bank when `null`. */
  syncBankLinks: (linkId: BankLinkId | null = null) => call('syncBankLinks', { linkId }),

  /** An account kept by hand only; a bank's is refused. */
  deleteBankAccount: (id: BankAccountId) => call('deleteBankAccount', { id }),

  /** A person's change to many at once; answers the ids that changed. */
  updateTransactions: (ids: TxnId[], patch: TxnPatch) => call('updateTransactions', { ids, patch }),
  /** Imported or typed-in only; a bank's is refused. */
  deleteTransactions: (ids: TxnId[]) => call('deleteTransactions', { ids }),
  previewImport: (
    content: string,
    format: ImportFormat | null = null,
    currency: string | null = null,
  ) => call('previewImport', { content, format, currency }),
  importTransactions: (
    accountId: BankAccountId,
    content: string,
    format: ImportFormat | null = null,
    mapping: CsvMapping | null = null,
  ) => call('importTransactions', { accountId, content, format, mapping }),

  /** Run the rules -- or one -- over everything still open; answers how many changed. */
  applyMoneyRules: (ruleId: MoneyRuleId | null = null) => call('applyMoneyRules', { ruleId }),

  /** The currency kept for the vault; `null` while the accounts decide it. */
  moneyCurrency: () => call('moneyCurrency', {}),
  /** Count in this from now on. Budgets already set are not converted. */
  setMoneyCurrency: (currency: string) => call('setMoneyCurrency', { currency }),
  /** One month (`YYYY-MM`) against its budgets, in the main currency. */
  moneyMonth: (month: string) => call('moneyMonth', { month }),
  /** Income and spending for `months` months ending with `end`'s, oldest first. */
  moneyCashFlow: (end: string, months: number) => call('moneyCashFlow', { end, months }),
  /** Every day of the range, `YYYY-MM-DD` both. */
  moneyDaily: (from: string, to: string) => call('moneyDaily', { from, to }),
  /** `end` is `YYYY-MM`; oldest month first. */
  moneyCategoryMonths: (end: string, months: number) =>
    call('moneyCategoryMonths', { end, months }),
  /** `null` takes back what was said. `on` is the day it was said, today
   *  when `null`: an undo puts the first day back. */
  markSubscription: (key: string, verdict: SubscriptionVerdict | null, on: string | null = null) =>
    call('markSubscription', { key, verdict, on }),

  // Stocks: see `docs/plans/money-dashboard.md`.
  stocks: () => call('stocks', {}),
  /** The email address the SEC is told is asking for results; empty when none. */
  resultsContact: () => call('resultsContact', {}),
  /** An empty one forgets it. Answers what is stored. */
  saveResultsContact: (contact: string) => call('saveResultsContact', { contact }),
}
