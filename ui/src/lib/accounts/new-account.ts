// Adding a mailbox from its address: who runs it, what to do to get an app
// password from them, and the record that is saved.
//
// The first run and Settings → Accounts both ask for the address first and
// work the rest out, so both read this. Pure, and checked by
// `scripts/new-account.test.mjs`.

import type {
  Account,
  AccountId,
  Endpoint,
  MailAi,
  MailProvider,
  MailProviderInfo,
  Services,
} from '../types'
import { DEFAULT_AGENT_ACCESS, DEFAULT_MAIL_AI, NO_AGENT_ACCESS } from './accounts'

/** The addresses each provider gives out itself. A company's own domain may be
 *  run by any of them, which only its owner knows. */
const DOMAINS: Record<string, MailProvider> = {
  'gmail.com': 'google',
  'googlemail.com': 'google',
  'icloud.com': 'iCloud',
  'me.com': 'iCloud',
  'mac.com': 'iCloud',
  'fastmail.com': 'fastmail',
  'fastmail.fm': 'fastmail',
  'yahoo.com': 'yahoo',
  'ymail.com': 'yahoo',
  'rocketmail.com': 'yahoo',
  'outlook.com': 'microsoft',
  'hotmail.com': 'microsoft',
  'live.com': 'microsoft',
  'msn.com': 'microsoft',
}

export function domainOf(address: string): string {
  return address.trim().toLowerCase().split('@')[1] ?? ''
}

/** Whether this could be an address at all: something, an @, and a dot after it. */
export function isAddress(address: string): boolean {
  return /^[^\s@]+@[^\s@]+\.[^\s@.]+$/.test(address.trim())
}

/** Who runs `address`, or `null` when its domain does not say. */
export function providerOf(address: string): MailProvider | null {
  const domain = domainOf(address)
  if (DOMAINS[domain]) return DOMAINS[domain]
  // yahoo.co.uk, outlook.fr, hotmail.de: one provider, many countries.
  const name = domain.split('.')[0] ?? ''
  if (domain.split('.').length > 1 && ['yahoo', 'outlook', 'hotmail', 'live'].includes(name))
    return name === 'yahoo' ? 'yahoo' : 'microsoft'
  return null
}

/** How somebody gets an app password from a provider, in the order it is done. */
export interface AppPasswordGuide {
  /** Whose it is, in a sentence: "Google". */
  maker: string
  /** The page to open, and what the button that opens it says. */
  page: string
  open: string
  /** What to do there. */
  steps: string[]
  /** What it looks like, on the empty field. */
  looks: string
  /** What the account has to have first, said beside the button that needs it. */
  first: string
  firstPage: string | null
}

export const APP_PASSWORDS: Partial<Record<MailProvider, AppPasswordGuide>> = {
  google: {
    maker: 'Google',
    page: 'https://myaccount.google.com/apppasswords',
    open: 'Open Google’s app passwords',
    steps: ['Type “Jatayu” as the name, then press Create.', 'Copy the 16 letters it shows you.'],
    looks: 'abcd efgh ijkl mnop',
    first:
      'If Google says it isn’t available, turn on 2-Step Verification first. Some work and school accounts don’t allow it at all.',
    firstPage: 'https://support.google.com/accounts/answer/185839',
  },
  iCloud: {
    maker: 'Apple',
    page: 'https://account.apple.com',
    open: 'Open your Apple Account',
    steps: [
      'Under Sign-In and Security, choose App-Specific Passwords.',
      'Press +, name it “Jatayu”, and copy the password.',
    ],
    looks: 'abcd-efgh-ijkl-mnop',
    first: 'Your Apple Account needs two-factor authentication for this.',
    firstPage: 'https://support.apple.com/en-us/102654',
  },
  fastmail: {
    maker: 'Fastmail',
    page: 'https://www.fastmail.help/hc/en-us/articles/360058752854',
    open: 'Open Fastmail’s guide',
    steps: [
      'Follow it to make an app password named “Jatayu”, for mail and calendars.',
      'Copy it.',
    ],
    looks: 'App password',
    first: 'Some Fastmail plans don’t include access from other apps.',
    firstPage: null,
  },
  yahoo: {
    maker: 'Yahoo',
    page: 'https://help.yahoo.com/kb/SLN15241.html',
    open: 'Open Yahoo’s guide',
    steps: ['Follow it to make an app password named “Jatayu”.', 'Copy it.'],
    looks: 'App password',
    first: 'Yahoo may ask you to turn on 2-step verification first.',
    firstPage: null,
  },
}

/** An app password as its provider means it: the spaces Google and Yahoo show
 *  it with are for reading. Anybody else's password is left exactly as typed. */
export function cleanPassword(provider: MailProvider, typed: string): string {
  return provider === 'google' || provider === 'yahoo' ? typed.replace(/\s+/g, '') : typed.trim()
}

/** Whether a password at `provider` opens its calendars too: `has_calendars`
 *  in `account.rs`, for one that has them at all. */
export function passwordBringsCalendars(preset: Pick<MailProviderInfo, 'provider' | 'caldav'>) {
  return preset.provider !== 'google' && preset.provider !== 'microsoft' && !!preset.caldav
}

/** Where a domain's own mail servers usually are: a start for the fields, to be
 *  put right by hand. */
export function guessServers(address: string): { imap: Endpoint; smtp: Endpoint } {
  const domain = domainOf(address)
  return {
    imap: { host: domain ? `imap.${domain}` : '', port: 993, security: 'tls' },
    smtp: { host: domain ? `smtp.${domain}` : '', port: 587, security: 'startTls' },
  }
}

/** What "Let Jatayu work with this mail" turns on, besides reading: sorting,
 *  summaries and help with replies. Drafting ahead of time stays a choice of
 *  its own, since it writes to a model for mail nobody has opened. */
const MAIL_AI_ON: MailAi = { ...DEFAULT_MAIL_AI, categorize: true, summaries: true, writing: true }

/** What both ways of signing in save the same. Neither grants anything: that is
 *  one question, asked once the mailbox is connected (`allowed`). */
function newAccount(o: {
  id: AccountId
  address: string
  /** Who their mail says it is from. */
  name: string
  preset: MailProviderInfo
  now: string
}): Omit<Account, 'auth' | 'services' | 'imap' | 'smtp'> {
  const address = o.address.trim()
  return {
    id: o.id,
    provider: o.preset.provider,
    address,
    displayName: address,
    identities: o.name.trim() ? [{ name: o.name.trim(), address, signatureHtml: '' }] : [],
    caldav: o.preset.caldav ?? null,
    assistantAccess: { ...NO_AGENT_ACCESS },
    // Other AI apps get nothing, and nothing on these screens says they
    // would: Settings → Accounts is where that is turned on.
    mcpAccess: { ...NO_AGENT_ACCESS },
    assistantProviderAcknowledged: null,
    mailAi: { ...DEFAULT_MAIL_AI },
    attachmentCapBytes: null,
    status: { type: 'needsSignIn', reason: 'not yet signed in' },
    lastSyncedAt: null,
    createdAt: o.now,
    updatedAt: o.now,
  }
}

/** The record for a mailbox signed in to with a password. */
export function passwordAccount(o: {
  id: AccountId
  address: string
  name: string
  preset: MailProviderInfo
  servers?: { imap: Endpoint; smtp: Endpoint }
  services: Services
  now: string
}): Account {
  const { imap, smtp } = o.servers ?? o.preset
  return {
    ...newAccount(o),
    imap: { ...imap, host: imap.host.trim() },
    smtp: { ...smtp, host: smtp.host.trim() },
    auth: { type: 'password', username: o.address.trim() },
    services: {
      mail: o.services.mail,
      calendar: o.services.calendar && passwordBringsCalendars(o.preset),
    },
  }
}

/** The record for one signed in to on its provider's own page. */
export function oauthAccount(o: {
  id: AccountId
  address: string
  name: string
  preset: MailProviderInfo
  clientId: string
  scopes: string[]
  services: Services
  now: string
}): Account {
  const { authUrl, tokenUrl } = o.preset.oauth!
  return {
    ...newAccount(o),
    imap: { ...o.preset.imap },
    smtp: { ...o.preset.smtp },
    auth: { type: 'oAuth', clientId: o.clientId, authUrl, tokenUrl, scopes: [...o.scopes] },
    services: { ...o.services },
  }
}

const anyOn = (switches: object | null | undefined) =>
  Object.values(switches ?? {}).some((on) => on === true)

/** `account` once "Let Jatayu work with this mail?" is answered yes, for the
 *  models `ack` names (the server's own string). An account that already has
 *  switches of its own keeps them: setup can be gone through again, and what
 *  somebody turned off stays off. */
export function allowed(account: Account, ack: string): Account {
  return {
    ...account,
    assistantAccess: anyOn(account.assistantAccess)
      ? account.assistantAccess
      : { ...DEFAULT_AGENT_ACCESS },
    assistantProviderAcknowledged: ack,
    mailAi: anyOn(account.mailAi) ? account.mailAi : { ...MAIL_AI_ON },
  }
}
