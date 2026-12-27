// The rules behind Settings → Accounts, kept apart from the store and the
// components so they are checkable without a browser -- see
// `scripts/accounts.test.mjs`. What lives here: building the arguments an
// OAuth sign-in needs from a preset and the services somebody ticked,
// checking a Custom server's fields before they are sent anywhere, reading a
// status record as words, comparing two permission grids, and naming the
// assistant's model provider in the one sentence that has to say it.
//
// Everything that touches the network, the clock or `crypto` lives in
// `accounts.svelte.ts` instead.

import type {
  AccountStatus,
  AgentMailAccess,
  AuthMethod,
  DecisionConfig,
  Endpoint,
  ImageGeneratorConfig,
  LocalDecisionModel,
  MailAi,
  MailCategory,
  MailNotify,
  MailProvider,
  ModelSettings,
  OAuthPreset,
  Services,
  SynthesiserConfig,
  TranscriberConfig,
} from '../types'
import { GOOGLE_API_URL, OPENAI_BASE_URL, VENDORS, type VendorDecision } from '../models/vendors'

/**
 * What the picker calls each provider -- mirrors `Provider::label` in Rust.
 * Used before `account_presets` has answered, and as a fallback if a
 * provider this build does not recognise ever turns up on the wire.
 */
export const PROVIDER_LABELS: Record<MailProvider, string> = {
  google: 'Google',
  microsoft: 'Microsoft 365 / Outlook',
  iCloud: 'iCloud',
  fastmail: 'Fastmail',
  yahoo: 'Yahoo',
  custom: 'Custom (IMAP)',
}

/** Every field but `send`, on -- mirrors `AgentMailAccess::default` in Rust. */
export const DEFAULT_AGENT_ACCESS: AgentMailAccess = {
  read: true,
  draft: true,
  edit: true,
  remove: true,
  archive: true,
  send: false,
}

/** Every field off -- mirrors `AgentMailAccess::none` in Rust. */
export const NO_AGENT_ACCESS: AgentMailAccess = {
  read: false,
  draft: false,
  edit: false,
  remove: false,
  archive: false,
  send: false,
}

/**
 * (p) TODO: every switch off -- what an account with no `mailAi` of its own
 * (every account this build has not saved one for) reads as. See
 * `types.ts`'s own TODO(p) on `MailAi` for the contract this defaults for.
 */
export const DEFAULT_MAIL_AI: MailAi = {
  categorize: false,
  autoDraft: false,
  summaries: false,
  writing: false,
}

/** The four Superhuman-layer switches, in the order Settings → AI features
 *  draws them. */
export const MAIL_AI_SWITCHES: { key: keyof MailAi; label: string }[] = [
  { key: 'categorize', label: 'Sort mail' },
  { key: 'autoDraft', label: 'Draft replies ahead' },
  { key: 'summaries', label: 'Summaries' },
  { key: 'writing', label: 'Writing help' },
]

/**
 * "Check for new mail", as Settings → Accounts offers it: `Account.syncMinutes`
 * in the order the select lists them. Every minute is the default, and is
 * stored as `null` rather than `1` -- an account that never chose keeps
 * following the default if it ever changes.
 */
export const SYNC_INTERVALS: { minutes: number | null; label: string }[] = [
  { minutes: null, label: 'Every minute' },
  { minutes: 2, label: 'Every 2 minutes' },
  { minutes: 5, label: 'Every 5 minutes' },
  { minutes: 10, label: 'Every 10 minutes' },
  { minutes: 15, label: 'Every 15 minutes' },
  { minutes: 30, label: 'Every 30 minutes' },
  { minutes: 60, label: 'Every hour' },
]

/** "Notify me about", as Settings → Accounts offers it. */
export const MAIL_NOTIFY_CHOICES: { type: MailNotify['type']; label: string; hint: string }[] = [
  {
    type: 'important',
    label: 'Important mail',
    hint: 'People you know, and new senders waiting on your reply. No pitches or lists.',
  },
  { type: 'all', label: 'All new mail', hint: 'Every new message that reaches the Inbox.' },
  {
    type: 'categories',
    label: 'Categories I choose',
    hint: 'Only the categories you check here.',
  },
  {
    type: 'replies',
    label: 'Conversations I’ve replied to',
    hint: 'New messages in a conversation you’ve written in.',
  },
  { type: 'off', label: 'Nothing', hint: 'Mail arrives without notifying you.' },
]

/** What an account's setting comes to, absent being the default. */
export function mailNotifyOf(account: { mailNotify?: MailNotify }): MailNotify {
  return account.mailNotify ?? { type: 'important' }
}

/** Every tab there is to tick, for an account that was asking for all of it. */
const ALL_TABS: MailCategory[] = [
  'priority',
  'important',
  'other',
  'newsletter',
  'promotion',
  'notification',
]

/** The rule for a choice from the select. Choosing categories starts from what
 *  was picked last, if there was a pick this visit, and otherwise from what was
 *  already wanted: so it neither forgets the ticks of a moment ago, nor starts
 *  telling somebody about mail they had just said nothing about. */
export function mailNotifyForChoice(
  type: MailNotify['type'],
  current: MailNotify,
  lastPick: Extract<MailNotify, { type: 'categories' }> | null = null,
): MailNotify {
  if (type !== 'categories') return { type }
  if (lastPick) return lastPick
  const tabs: MailCategory[] =
    current.type === 'important'
      ? ['priority', 'important']
      : current.type === 'all'
        ? [...ALL_TABS]
        : []
  return { type, tabs, sorted: [] }
}

/** `items` with `item` in it or out of it. */
export function withChosen<T>(items: readonly T[], item: T, chosen: boolean): T[] {
  const rest = items.filter((i) => i !== item)
  return chosen ? [...rest, item] : rest
}

/** One of the six switches of `AgentMailAccess`. */
export type AccessSwitch = Exclude<keyof AgentMailAccess, 'sendUnasked'>

/** The six things a caller can be let do, in the order the grid draws them. */
export const PERMISSIONS: { key: AccessSwitch; label: string }[] = [
  { key: 'read', label: 'Read' },
  { key: 'draft', label: 'Draft' },
  { key: 'edit', label: 'Edit' },
  { key: 'remove', label: 'Remove (to Trash)' },
  { key: 'archive', label: 'Archive' },
  { key: 'send', label: 'Send' },
]

/** What another tool may do about sending from an account. */
export type ToolSending = 'off' | 'ask' | 'unasked'

export const TOOL_SENDING: { value: ToolSending; label: string; note?: string }[] = [
  { value: 'off', label: 'Off' },
  { value: 'ask', label: 'Ask me first' },
  {
    value: 'unasked',
    label: 'Send without asking',
    note: 'Mail and invitations leave in your name without a question.',
  },
]

/** A box ticked with no choice made asks first. */
export function toolSending(access: AgentMailAccess): ToolSending {
  if (!access.send) return 'off'
  return access.sendUnasked ? 'unasked' : 'ask'
}

export function withToolSending(access: AgentMailAccess, sending: ToolSending): AgentMailAccess {
  return { ...access, send: sending !== 'off', sendUnasked: sending === 'unasked' }
}

/** What `begin_oauth_sign_in` takes. */
export interface SignInArgs {
  authUrl: string
  tokenUrl: string
  clientId: string
  clientSecret?: string
  scopes: string[]
  loginHint?: string
}

/**
 * The arguments a sign-in needs, from a provider's OAuth preset and which
 * services this account is being asked to provide.
 *
 * Calendar's scopes are added only when `services.calendar` is on -- "scopes
 * are asked for when a service is switched on, not all at once," per the
 * plan. Turning calendar on later re-runs the sign-in with the wider list;
 * nothing here remembers what a previous sign-in asked for.
 */
export function signInArgs(
  oauth: OAuthPreset,
  services: Services,
  clientId: string,
  loginHint: string,
  clientSecret?: string,
): SignInArgs {
  const scopes = services.calendar
    ? [...oauth.mailScopes, ...oauth.calendarScopes]
    : [...oauth.mailScopes]
  return {
    authUrl: oauth.authUrl,
    tokenUrl: oauth.tokenUrl,
    clientId,
    clientSecret,
    scopes,
    loginHint,
  }
}

/**
 * Is this endpoint pair fit to save? `null` means yes.
 *
 * Only Custom asks a person to type a host and a port by hand -- every other
 * provider's preset already has working ones -- so this is the one place a
 * typo ("993" left in the host field, a port outside the range a socket can
 * open) is caught before `save_account` sends it to the vault.
 */
export function validateCustomEndpoint(imap: Endpoint, smtp: Endpoint): string | null {
  if (!imap.host.trim()) return 'Enter the incoming mail server (IMAP).'
  if (!smtp.host.trim()) return 'Enter the outgoing mail server (SMTP).'
  if (!validPort(imap.port)) return 'The incoming (IMAP) port must be between 1 and 65535.'
  if (!validPort(smtp.port)) return 'The outgoing (SMTP) port must be between 1 and 65535.'
  return null
}

function validPort(port: number): boolean {
  return Number.isInteger(port) && port >= 1 && port <= 65535
}

/** How Settings → Accounts draws one account's status. */
export interface StatusLabel {
  label: string
  /** The reason or the server's message, verbatim -- `null` for `Ok`. */
  detail: string | null
  tone: 'ok' | 'warn' | 'error'
}

/**
 * `AccountStatus` as a word, a detail and a tone to colour it with.
 *
 * The detail is shown exactly as the record carries it -- the reason
 * `NeedsSignIn` gives, or the server's own message on `Error` -- rather than
 * summarised, per the plan: "Error with the server's message verbatim."
 */
export function statusLabel(status: AccountStatus): StatusLabel {
  switch (status.type) {
    case 'ok':
      return { label: 'Connected', detail: null, tone: 'ok' }
    case 'needsSignIn':
      return { label: 'Needs sign-in', detail: status.reason, tone: 'warn' }
    case 'error':
      return { label: 'Error', detail: status.message, tone: 'error' }
  }
}

/** Which permissions differ between two grids, in the order the grid draws them. */
export function diffAccess(before: AgentMailAccess, after: AgentMailAccess): AccessSwitch[] {
  return PERMISSIONS.map((p) => p.key).filter((key) => before[key] !== after[key])
}

/** Do two grids permit exactly the same things? */
export function accessEqual(a: AgentMailAccess, b: AgentMailAccess): boolean {
  return diffAccess(a, b).length === 0
}

/** Common LLM endpoints -- the presets `ModelsPanel` offers, and what the
 *  provider sentence above the assistant column calls each. One list, so
 *  the two never disagree about what a base URL is called. */
export const KNOWN_LLM_ENDPOINTS: { label: string; url: string }[] = [
  VENDORS.openai,
  VENDORS.google,
  VENDORS.anthropic,
  VENDORS.local,
  VENDORS.lmStudio,
  VENDORS.openrouter,
].map((v) => ({ label: v.name, url: v.chatUrl ?? '' }))

/**
 * What to call the assistant's model provider in a sentence, from its
 * configured base URL.
 *
 * A known endpoint gets its usual name; an unrecognised one is named by its
 * host, which is still more honest than "your model provider" for somebody
 * who pointed the assistant at a company's own gateway. Empty or unreadable
 * falls back to "OpenAI", which is what an empty base URL means to the
 * assistant itself.
 */
export function providerLabel(baseUrl: string | null | undefined): string {
  const known = KNOWN_LLM_ENDPOINTS.find((p) => (p.url || null) === (baseUrl || null))
  if (known) return known.label
  if (!baseUrl) return 'OpenAI'
  try {
    return new URL(baseUrl).hostname
  } catch {
    return baseUrl
  }
}

/**
 * The decision models the pane offers in one click at a provider: which
 * request shape, at which address, and the model to ask there --
 * `DecisionApi` in `crates/jatayu-core/src/llm.rs`. `provider` is what a
 * sentence calls it. A model on this computer is not one of these; see
 * `LOCAL_DECISION_MODEL`.
 */
export const KNOWN_DECISION_ENDPOINTS: (VendorDecision & { provider: string })[] = [
  VENDORS.typesafe,
  VENDORS.openrouter,
  VENDORS.openai,
  VENDORS.google,
].map((v) => ({ ...v.decision, provider: v.name }))

/** What a decision model on this computer starts as: `LocalDecisionModel::default`. */
export const LOCAL_DECISION_MODEL: LocalDecisionModel = 'd3Nano'

/**
 * Where a decision model's requests go, spelt as `DecisionConfig::endpoint`
 * spells it -- its trailing slashes off, or its API's own maker's address --
 * which is what its key is stored under. `null` for a model on this
 * computer, which is sent nothing.
 */
export function decisionEndpointOf(d: Pick<DecisionConfig, 'api' | 'url'>): string | null {
  if (d.api === 'local') return null
  const typed = (d.url ?? '').replace(/\/+$/, '')
  if (typed) return typed
  // A language model answering instead: OpenAI's base when no address is set,
  // as `DecisionApi::Llm.default_url()` says.
  if (d.api === 'llm') return OPENAI_BASE_URL
  return KNOWN_DECISION_ENDPOINTS.find((k) => k.api === d.api)?.url ?? null
}

/** What to call a decision model's provider in a sentence. `here` is what to
 *  call the machine holding the vault, in this and the three below. */
export function decisionProviderLabel(
  d: Pick<DecisionConfig, 'api' | 'url'>,
  here = 'this computer',
): string {
  const endpoint = decisionEndpointOf(d)
  if (endpoint == null) return here
  const known = KNOWN_DECISION_ENDPOINTS.find((k) => k.url === endpoint)
  if (known) return known.provider
  // A provider's usual address, given a decision model's path.
  const maker = KNOWN_LLM_ENDPOINTS.find((p) => p.url && endpoint.startsWith(p.url))
  if (maker) return maker.label
  if (endpoint.startsWith('https://api.openai.com/')) return 'OpenAI'
  try {
    return new URL(endpoint).hostname
  } catch {
    return endpoint
  }
}

/**
 * Where a speech model's audio goes, spelt as `TranscriberConfig::endpoint`
 * spells it, which is what its key is stored under. OpenAI's is the very
 * address an OpenAI language model has, so the two share one key; a compatible
 * server is its base URL, trimmed as `endpointOf` trims one. `null` on this
 * computer, which is sent nothing, and for a server with no address yet.
 */
export function speechEndpointOf(t: TranscriberConfig): string | null {
  switch (t.type) {
    case 'local':
    case 'builtin':
      return null
    case 'openAi':
      return OPENAI_BASE_URL
    case 'google':
      return GOOGLE_API_URL
    case 'compatible':
      return t.baseUrl.trim().replace(/\/+$/, '') || null
  }
}

/**
 * Where a prompt goes to be turned into a picture, spelt as
 * `ImageGeneratorConfig::endpoint` spells it. OpenAI's is the same address
 * as its language models', so they share one key. `null` on this computer.
 */
export function imageEndpointOf(g: ImageGeneratorConfig): string | null {
  switch (g.type) {
    case 'local':
      return null
    case 'openAi':
      return OPENAI_BASE_URL
    case 'google':
      return GOOGLE_API_URL
    case 'compatible':
      return g.baseUrl.trim().replace(/\/+$/, '') || null
  }
}

/**
 * Where the assistant's words go to be turned into speech, spelt as
 * `SynthesiserConfig::endpoint` spells it, which is what the voice's key is
 * stored under. OpenAI's is the same address as its language models' and its
 * speech model's, so all three share one key; a compatible server is its base
 * URL, trimmed as `endpointOf` trims one. `null` on this computer, which is
 * sent nothing, and for a server with no address yet.
 */
export function voiceEndpointOf(s: SynthesiserConfig): string | null {
  switch (s.type) {
    case 'local':
    case 'builtin':
      return null
    case 'openAi':
      return OPENAI_BASE_URL
    case 'google':
      return GOOGLE_API_URL
    case 'compatible':
      return s.baseUrl.trim().replace(/\/+$/, '') || null
  }
}

/** What to call where a speech model's audio goes, in a sentence. */
export function speechProviderLabel(t: TranscriberConfig, here = 'this computer'): string {
  switch (t.type) {
    case 'local':
      return here
    case 'builtin':
      return 'this device'
    case 'openAi':
      return 'OpenAI'
    case 'google':
      return 'Google'
    case 'compatible': {
      const endpoint = speechEndpointOf(t)
      return endpoint ? providerLabel(endpoint) : 'a compatible server'
    }
  }
}

/** What to call where the voice is made, in a sentence. */
export function voiceProviderLabel(t: SynthesiserConfig, here = 'this computer'): string {
  if (t.type === 'local') return here
  if (t.type === 'builtin') return 'this device'
  if (t.type === 'openAi') return 'OpenAI'
  if (t.type === 'google') return 'Google'
  const endpoint = voiceEndpointOf(t)
  return endpoint ? providerLabel(endpoint) : 'a compatible server'
}

/** What to call where the pictures are made, in a sentence. */
export function imageProviderLabel(g: ImageGeneratorConfig, here = 'this computer'): string {
  if (g.type === 'local') return here
  if (g.type === 'openAi') return 'OpenAI'
  if (g.type === 'google') return 'Google'
  const endpoint = imageEndpointOf(g)
  return endpoint ? providerLabel(endpoint) : 'a compatible server'
}

/**
 * The endpoint a base URL reaches, spelt exactly as `LLMProviderConfig::endpoint`
 * spells it in Rust (`crates/jatayu-core/src/llm.rs`): trimmed, its trailing
 * slashes taken off, or OpenAI's own when there is none.
 *
 * A model key is stored under this, so it is what says whether a card in the
 * models pane has one -- `ModelSettingsView.keyed` lists endpoints, not tiers.
 * Both sides pin the same examples in a test -- `accounts.test.mjs` here,
 * `the_endpoint_is_spelt_as_the_interface_spells_it` there -- so changing one
 * without the other fails.
 *
 * Not what a mail acknowledgement stores: that is every configured tier's
 * endpoint, and the server sends it whole as `ModelSettingsView.acknowledgement`
 * so the string a tick stores and the string the gate compares are made in one
 * place. It used to be worked out here, and storing the provider's *label*
 * instead once meant no acknowledgement given in this interface ever matched.
 */
export function endpointOf(baseUrl: string | null | undefined): string {
  return (baseUrl ?? '').trim().replace(/\/+$/, '') || OPENAI_BASE_URL
}

/**
 * What to call where the models are, in a sentence: each configured tier's
 * provider, and the decision model's, once -- "OpenAI", "OpenAI and Ollama".
 * Every one of them can carry mail
 * (see `ModelSettings::acknowledgement_name`), so the sentence a person agrees
 * to names all of them -- but not a decision model on this computer, which
 * sends mail nowhere.
 */
export function providersLabel(settings: ModelSettings | null | undefined): string {
  if (!settings) return 'OpenAI'
  const tiers = [settings.large, settings.medium, settings.small].filter(
    (t): t is NonNullable<typeof t> => t != null,
  )
  const labels = [
    ...new Set([
      ...tiers.map((t) => providerLabel(t.baseUrl)),
      ...(settings.decision && settings.decision.api !== 'local'
        ? [decisionProviderLabel(settings.decision)]
        : []),
    ]),
  ]
  if (labels.length <= 1) return labels[0] ?? 'OpenAI'
  return `${labels.slice(0, -1).join(', ')} and ${labels[labels.length - 1]}`
}

/** Whether every model that can carry mail runs on the machine that holds it,
 *  so that no mail leaves it: each address is a loopback one. */
export function staysHere(settings: ModelSettings | null | undefined): boolean {
  if (!settings) return false
  const urls = [settings.large, settings.medium, settings.small].flatMap((t) =>
    t ? [t.baseUrl ?? ''] : [],
  )
  const { decision } = settings
  // An address left blank is its maker's own, which is somewhere else.
  if (decision && decision.api !== 'local') urls.push(decision.url ?? '')
  return (
    urls.length > 0 &&
    urls.every((u) => /^https?:\/\/(localhost|127\.0\.0\.1|\[::1\])[:/]/i.test(u))
  )
}

/** Does this auth method need a password, rather than an OAuth token? */
export function isPasswordAuth(auth: AuthMethod): auth is { type: 'password'; username: string } {
  return auth.type === 'password'
}
