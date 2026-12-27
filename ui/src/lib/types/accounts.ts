import type { AccountId } from './ids'
import type { MailCategory } from './mail'

// ── Accounts ──────────────────────────────────────────────────────────────
//
// A mailbox provider signed in to. Not owned by the mail app -- mail and the
// calendar's "other people's calendars" both borrow the same credential --
// which is why this sits beside Purpose and the calendar rather than inside
// either. Mirrors `jatayu_core::account`; see that module for why almost
// nothing here is sensitive and the one thing that is (the credential
// itself) never crosses the wire at all.

// Named `Mail*` rather than plain `Provider`/`ProviderInfo` -- both names are
// already taken, by the LLM provider a model is spoken to over and by the
// calendar's own picker -- and disambiguating here is cheaper than renaming
// either of those two much older types for a newcomer.
export const MAIL_PROVIDERS = [
  'google',
  'microsoft',
  'iCloud',
  'fastmail',
  'yahoo',
  'custom',
] as const
export type MailProvider = (typeof MAIL_PROVIDERS)[number]

export type EndpointSecurity = 'tls' | 'startTls'

export interface Endpoint {
  host: string
  port: number
  security: EndpointSecurity
}

export interface Identity {
  name: string
  address: string
  signatureHtml: string
}

export type AuthMethod =
  | { type: 'oAuth'; clientId: string; authUrl: string; tokenUrl: string; scopes: string[] }
  | { type: 'password'; username: string }

export interface Services {
  mail: boolean
  calendar: boolean
}

/**
 * What the chat assistant, or an MCP client, may do to one account's mail.
 * Every field but `send` defaults to on -- see `AgentMailAccess::default`
 * in Rust for why sending is the one action that starts off.
 */
export interface AgentMailAccess {
  read: boolean
  draft: boolean
  edit: boolean
  remove: boolean
  archive: boolean
  send: boolean
  /** With `send` on, other tools send without the person approving it. Read
   *  for `mcpAccess` only. Optional because an account saved before the
   *  choice existed answers without it, and asks first. */
  sendUnasked?: boolean
}

export type AgentCallerKind = 'assistant' | 'mcp'

/**
 * The service-side, model-assisted mail features from phase 7 of
 * `docs/plans/mail.md`: categorisation, auto-drafts, summaries. All three
 * start `false`, and each also needs `Account.assistantProviderAcknowledged`
 * to name the configured provider before it runs at all.
 */
export interface MailAi {
  categorize: boolean
  autoDraft: boolean
  summaries: boolean
  /** Suggested replies under an open thread, a draft from a few words, and
   *  improving what was written -- `jatayu_service::mailwrite`. Optional
   *  because an account saved before it existed answers without it. */
  writing?: boolean
}

export type AccountStatus =
  { type: 'ok' } | { type: 'needsSignIn'; reason: string } | { type: 'error'; message: string }

export interface Account {
  id: AccountId
  provider: MailProvider
  address: string
  displayName: string
  identities: Identity[]
  /** What a new draft from this address ends with -- absent until written. */
  signatureHtml?: string
  imap: Endpoint
  smtp: Endpoint
  caldav?: string | null
  auth: AuthMethod
  services: Services
  assistantAccess: AgentMailAccess
  mcpAccess: AgentMailAccess
  assistantProviderAcknowledged?: string | null
  /** Optional here, not because the wire ever omits it -- a saved account's
   *  answer always carries it, `#[serde(default)]` on the Rust side -- but
   *  because a freshly-built `Account` literal (`AddAccount.svelte`, before
   *  the first save) is exactly the "default" case `#[serde(default)]`
   *  exists for, and an optional field lets that literal skip it rather
   *  than spell out all three `false`s by hand. */
  mailAi?: MailAi
  attachmentCapBytes?: number | null
  /** Minutes between full re-syncs of every folder -- new Inbox mail
   *  normally arrives straight away over IDLE, so this is how often the
   *  rest is re-checked. Absent or `null` is the default, one minute; the
   *  backend clamps anything else to 1..1440. */
  syncMinutes?: number | null
  /** Which of this account's new mail raises a notification. Absent is the
   *  default, `{ type: 'important' }`. */
  mailNotify?: MailNotify
  status: AccountStatus
  lastSyncedAt?: string | null
  createdAt: string
  updatedAt: string
}

/**
 * Which of an account's new mail is worth interrupting somebody for -- mirrors
 * `MailNotify` in `jatayu-core`. `sorted` names categories of somebody's own
 * by `SortCategory.id`, which only a decision model files anything under.
 */
export type MailNotify =
  | { type: 'off' }
  | { type: 'important' }
  | { type: 'all' }
  | { type: 'categories'; tabs: MailCategory[]; sorted: string[] }
  | { type: 'replies' }

/**
 * An account, plus what the interface is allowed to know about its secret --
 * never the secret itself. What `list_accounts` and `get_account` answer
 * with.
 */
export interface AccountView extends Account {
  hasPassword: boolean
  signedIn: boolean
}

export interface OAuthPreset {
  authUrl: string
  tokenUrl: string
  mailScopes: string[]
  calendarScopes: string[]
}

/** Host, port, security and OAuth endpoints a well-known provider publishes. */
export interface Preset {
  imap: Endpoint
  smtp: Endpoint
  caldav?: string | null
  oauth?: OAuthPreset | null
  needsClientSecret: boolean
  appPasswordHelpUrl?: string | null
}

/** One provider's label and preset, for the add-account picker. */
export interface MailProviderInfo extends Preset {
  provider: MailProvider
  label: string
}

/**
 * What `beginOAuthSignIn` answers with: open `url` in the system browser (or
 * show it to copy, in remote/server mode -- see `openExternal` in
 * `ui/src/lib/shell/open-external.ts`), and remember `signInId` for the two calls
 * that follow it.
 */
export interface BegunSignIn {
  signInId: string
  url: string
}

/**
 * What `awaitOAuthSignIn` answers with on success: `tokensSavedUnder` is the
 * same `signInId` again, renamed to say what it now means -- the account
 * form's `save_account` call is what claims the tokens waiting under it.
 * Nothing here ever carries a token itself; see
 * `crates/jatayu-service/src/signin.rs`'s module doc.
 */
export interface AwaitedSignIn {
  tokensSavedUnder: string
}

/** `deliver_oauth_code`: whether a sign-in was waiting for that code. */
export interface DeliveredCode {
  delivered: boolean
}

/** Which providers the household server holds a sign-in registration for. */
export interface HouseholdRegistrations {
  google: boolean
  microsoft: boolean
  googleClientId?: string
  microsoftClientId?: string
}
