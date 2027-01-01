import { call } from './transport'
import type { Account, AccountId, AgentCallerKind, AgentMailAccess } from '../types'

export const accountsApi = {
  // ── Accounts ───────────────────────────────────────────────────────
  //
  // A mailbox provider signed in to -- not owned by the mail app, see
  // `jatayu_core::account`'s module doc. `AccountView` never carries a
  // secret; `hasPassword` and `signedIn` are the only things this interface
  // is ever told about one.

  /** Every account this vault knows about, whole -- but never a secret. */
  accounts: () => call('listAccounts', {}),
  account: (id: AccountId) => call('getAccount', { id }),
  /** Create or update an account record. Never the credential -- see below. */
  saveAccount: (account: Account) => call('saveAccount', { account }),
  /** Host, port, security and OAuth endpoints each well-known provider
   *  publishes, for the add-account sheet to draw before anybody has typed
   *  an address. */
  accountPresets: () => call('accountPresets', {}),
  /** Connect to the account's outgoing server and sign in, sending nothing.
   *  Throws with the server's own words when it refuses. */
  checkSending: (id: AccountId) => call('checkSending', { id }),
  /** The same for its incoming server, reading nothing. */
  checkReceiving: (id: AccountId) => call('checkReceiving', { id }),
  /** Store or replace a password-authenticated account's credential. */
  saveAccountPassword: (id: AccountId, password: string) =>
    call('saveAccountPassword', { id, password }),
  /** Flip one caller's -- the assistant's, or MCP's -- switches on one account. */
  setAgentAccess: (id: AccountId, caller: AgentCallerKind, access: AgentMailAccess) =>
    call('setAgentAccess', { id, caller, access }),

  /**
   * Start an OAuth sign-in: open the answered `url` yourself, with
   * `openExternal` (see `ui/src/lib/shell/open-external.ts`) on the desktop, or by
   * showing it to copy when there is no browser this process can open --
   * remote and server mode. Remember `signInId` for the two calls below.
   */
  // Named `Oauth`, not `OAuth`: `gen-api.mjs`'s `snake_case` -> `camelCase`
  // conversion only capitalises the letter after each underscore, the same
  // way `mcp_status` became `mcpStatus` rather than `mcpStatus`'s all-caps
  // cousin. Matching it here is what keeps `call('beginOauthSignIn', ...)`
  // a compile-time-checked key into `Commands` rather than a string that
  // merely looks right.
  beginOauthSignIn: (opts: {
    authUrl: string
    tokenUrl: string
    clientId: string
    clientSecret?: string
    scopes: string[]
    loginHint?: string
    /** A return address on this device's own loopback, when the app catches
     *  the answer itself (`oauth-catch.ts`). */
    redirect?: string
  }) => call('beginOauthSignIn', opts),
  /** Hand the server the code this device caught (or the person pasted).
   *  `delivered` is false when no sign-in is waiting under that `state`. */
  deliverOauthCode: (state: string, code: string, iss?: string) =>
    call('deliverOauthCode', { state, code, iss }),
  /** Which providers the household server holds a client registration for. */
  householdRegistrations: () => call('householdRegistrations', {}),
  /**
   * Wait for that sign-in to land. Resolves once the browser has come back
   * and the code has been exchanged, or rejects with a `CommandError` whose
   * `code` is one of `invalidGrant`, `invalidClient`, `provider`,
   * `timedOut` or `cancelled` -- see `crates/jatayu-service/src/signin.rs`.
   * Safe to call again after a dropped connection; it does not consume
   * anything.
   */
  awaitOauthSignIn: (signInId: string) => call('awaitOauthSignIn', { signInId }),
  /** Withdraw a sign-in nobody is going to finish. */
  cancelOauthSignIn: (signInId: string) => call('cancelOauthSignIn', { signInId }),
  /**
   * Move a finished sign-in's tokens onto an account, sealed. The last step
   * of the flow above -- see `crates/jatayu-service/src/domains/
   * accounts.rs`'s module doc for the hand-off this closes.
   */
  /**
   * `scopes` are the ones the sign-in asked for, recorded on the account --
   * what tells "signed in to read calendars" apart from "signed in to write
   * them" afterwards, and so whether its calendars can take a new event.
   */
  attachOauthSignIn: (id: AccountId, signInId: string, clientSecret?: string, scopes?: string[]) =>
    call('attachOauthSignIn', { id, signInId, clientSecret, scopes }),
}
