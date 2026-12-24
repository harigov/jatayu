// Mail and calendar accounts, and signing in to them. The records other
// parts of the mock read too are in `mock-db.ts`.

import type {
  Account,
  AccountView,
  AgentMailAccess,
  MailProviderInfo,
  MailSyncProgress,
} from '../types'
import { VaultError } from '../types'
import { str, strArray, accounts, sleep } from './mock-db'

/** Mirrors `Provider::preset` in `jatayu-core`; see that function for the
 *  rationale behind each host, port and scope. */
const MAIL_PROVIDER_PRESETS: MailProviderInfo[] = [
  {
    provider: 'google',
    label: 'Google',
    imap: { host: 'imap.gmail.com', port: 993, security: 'tls' },
    smtp: { host: 'smtp.gmail.com', port: 465, security: 'tls' },
    caldav: null,
    oauth: {
      authUrl: 'https://accounts.google.com/o/oauth2/v2/auth',
      tokenUrl: 'https://oauth2.googleapis.com/token',
      mailScopes: ['https://mail.google.com/'],
      calendarScopes: [
        'https://www.googleapis.com/auth/calendar.readonly',
        'https://www.googleapis.com/auth/calendar.events',
      ],
    },
    needsClientSecret: true,
    appPasswordHelpUrl: null,
  },
  {
    provider: 'microsoft',
    label: 'Microsoft 365 / Outlook',
    imap: { host: 'outlook.office365.com', port: 993, security: 'tls' },
    smtp: { host: 'smtp.office365.com', port: 587, security: 'startTls' },
    caldav: null,
    oauth: {
      authUrl: 'https://login.microsoftonline.com/common/oauth2/v2.0/authorize',
      tokenUrl: 'https://login.microsoftonline.com/common/oauth2/v2.0/token',
      mailScopes: [
        'https://outlook.office.com/IMAP.AccessAsUser.All',
        'https://outlook.office.com/SMTP.Send',
        'offline_access',
      ],
      calendarScopes: ['Calendars.ReadWrite'],
    },
    needsClientSecret: false,
    appPasswordHelpUrl: null,
  },
  {
    provider: 'iCloud',
    label: 'iCloud',
    imap: { host: 'imap.mail.me.com', port: 993, security: 'tls' },
    smtp: { host: 'smtp.mail.me.com', port: 587, security: 'startTls' },
    caldav: 'https://caldav.icloud.com',
    oauth: null,
    needsClientSecret: false,
    appPasswordHelpUrl: 'https://support.apple.com/en-us/102654',
  },
  {
    provider: 'fastmail',
    label: 'Fastmail',
    imap: { host: 'imap.fastmail.com', port: 993, security: 'tls' },
    smtp: { host: 'smtp.fastmail.com', port: 465, security: 'tls' },
    caldav: 'https://caldav.fastmail.com',
    oauth: null,
    needsClientSecret: false,
    appPasswordHelpUrl: 'https://www.fastmail.help/hc/en-us/articles/360058752854',
  },
  {
    provider: 'yahoo',
    label: 'Yahoo',
    imap: { host: 'imap.mail.yahoo.com', port: 993, security: 'tls' },
    smtp: { host: 'smtp.mail.yahoo.com', port: 465, security: 'tls' },
    caldav: null,
    oauth: null,
    needsClientSecret: false,
    appPasswordHelpUrl: 'https://help.yahoo.com/kb/SLN15241.html',
  },
  {
    provider: 'custom',
    label: 'Custom (IMAP)',
    imap: { host: '', port: 993, security: 'tls' },
    smtp: { host: '', port: 587, security: 'startTls' },
    caldav: null,
    oauth: null,
    needsClientSecret: false,
    appPasswordHelpUrl: null,
  },
]

/** Password secrets the mock has been given, keyed by account id -- what
 *  `has_password` and `signed_in` are computed from after `save_account_password`. */
const accountPasswords = new Map<string, string>([['acct-fastmail', 'hunter2-demo']])

/** Each seeded account's sync progress, as `sync_status` reads it back --
 *  both already settled at rest, the shape an account looks like once its
 *  first sync is long done, each with a pass that finished a minute or two
 *  ago, so Sync now's "last synced" has something to say from the start.
 *  `sync_account` nudges one back through a couple of phases before settling
 *  again, so a status screen built against this mock has something to
 *  watch move. A fixed instant computed once at load, not a timer: see
 *  `seedScheduledSend` in `mock-mail.ts` for why nothing here may start one. */
const mailSyncProgress = new Map<string, MailSyncProgress>(
  accounts.map((a, i) => [
    a.id,
    {
      accountId: a.id,
      phase: 'idling',
      done: 0,
      total: 0,
      lastError: null,
      lastSyncedAt: new Date(Date.now() - (60 + i * 45) * 1000).toISOString(),
    },
  ]),
)

/**
 * OAuth sign-ins the mock is pretending to drive, keyed by the id
 * `begin_oauth_sign_in` minted -- the same shape `crate::signin::SignIns`
 * holds in the real backend, minus the loopback and the token endpoint.
 * `awaited` is what makes `await_oauth_sign_in` resolve only once: the real
 * command is idempotent (see its own doc), and a mock that answered
 * instantly on every call would never show the "waiting for the browser"
 * state the Accounts screen has to draw.
 */
const oauthSignIns = new Map<string, { cancelled: boolean; awaited: boolean }>()
let oauthSignInCounter = 0

/** A vault made just now has no accounts in it. */
export function noAccounts() {
  accounts.length = 0
  accountPasswords.clear()
}

export const MOCK_ACCOUNT_COMMANDS: ReadonlySet<string> = new Set([
  'list_accounts',
  'get_account',
  'check_sending',
  'check_receiving',
  'save_account',
  'delete_account',
  'account_presets',
  'save_account_password',
  'set_agent_access',
  'sync_account',
  'sync_status',
  'rebuild_mail_index',
  'begin_oauth_sign_in',
  'attach_oauth_sign_in',
])

export const MOCK_ACCOUNT_SHELL_COMMANDS: ReadonlySet<string> = new Set([
  'await_oauth_sign_in',
  'household_registrations',
  'deliver_oauth_code',
  'cancel_oauth_sign_in',
])

/** Answers the commands above, as the service would. */
export async function mockAccounts(cmd: string, args: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    // ── Accounts ────────────────────────────────────────────────────

    case 'list_accounts': {
      return structuredClone(accounts)
    }

    case 'get_account': {
      const found = accounts.find((a) => a.id === str(args.id))
      if (!found) throw new VaultError('notFound', 'no such account')
      return structuredClone(found)
    }

    case 'check_receiving':
    case 'check_sending': {
      const account = accounts.find((a) => a.id === args.id)
      if (!account) throw new VaultError('notFound', 'no such account')
      // The two mistakes a hand-typed server most often has, standing in for
      // a server that answers neither.
      const incoming = cmd === 'check_receiving'
      const { host, port, security } = incoming ? account.imap : account.smtp
      if (!host.trim())
        throw new VaultError(
          'invalid',
          `Can’t reach the mail server. No ${incoming ? 'incoming' : 'outgoing'} server is set.`,
        )
      if (port === (incoming ? 143 : 587) && security === 'tls') {
        throw new VaultError('invalid', 'received corrupt message of type InvalidContentType')
      }
      return undefined
    }

    case 'save_account': {
      const account = args.account as Account
      const at = accounts.findIndex((a) => a.id === account.id)
      const existing = at >= 0 ? accounts[at] : undefined
      const password = accountPasswords.get(account.id)
      const view: AccountView = {
        ...account,
        // Clamped to 1..1440 the way the real backend reads it; absent and
        // `null` both mean the default, one minute.
        syncMinutes:
          account.syncMinutes == null
            ? null
            : Math.min(1440, Math.max(1, Math.round(account.syncMinutes))),
        hasPassword: password !== undefined,
        signedIn:
          account.auth.type === 'password' ? password !== undefined : (existing?.signedIn ?? false),
      }
      if (existing) accounts[at] = view
      else accounts.push(view)
      return undefined
    }

    case 'delete_account': {
      const id = str(args.id)
      const at = accounts.findIndex((a) => a.id === id)
      if (at >= 0) accounts.splice(at, 1)
      accountPasswords.delete(id)
      return undefined
    }

    case 'account_presets':
      return structuredClone(MAIL_PROVIDER_PRESETS)

    case 'save_account_password': {
      const id = str(args.id)
      const account = accounts.find((a) => a.id === id)
      if (!account) throw new VaultError('notFound', 'no such account')
      accountPasswords.set(id, str(args.password))
      account.hasPassword = true
      account.signedIn = true
      account.status = { type: 'ok' }
      return undefined
    }

    case 'set_agent_access': {
      const id = str(args.id)
      const account = accounts.find((a) => a.id === id)
      if (!account) throw new VaultError('notFound', 'no such account')
      const access = args.access as AgentMailAccess
      if (args.caller === 'assistant') account.assistantAccess = access
      else if (args.caller === 'mcp') account.mcpAccess = access
      return undefined
    }

    // ── Mail sync ─────────────────────────────────────────────────────

    case 'sync_account': {
      const id = str(args.id)
      const account = accounts.find((a) => a.id === id)
      if (!account) throw new VaultError('notFound', 'no such account')
      // A plausible "just started a pass": headers first, the phase a
      // caller who force-syncs right after adding an account most wants to
      // see move -- then settled back to idling, with `lastSyncedAt`
      // bumped, once this resolves. The progress row keeps the previous
      // pass's `lastSyncedAt` while this one runs: it names the last pass
      // that *finished*.
      const before = mailSyncProgress.get(id)
      mailSyncProgress.set(id, {
        accountId: id,
        phase: 'headers',
        done: 0,
        total: 12,
        lastError: null,
        lastSyncedAt: before?.lastSyncedAt,
      })
      await sleep(400)
      const finished = new Date().toISOString()
      mailSyncProgress.set(id, {
        accountId: id,
        phase: 'idling',
        done: 0,
        total: 0,
        lastError: null,
        lastSyncedAt: finished,
      })
      account.lastSyncedAt = finished
      return undefined
    }

    case 'sync_status': {
      return Array.from(mailSyncProgress.values()).map((p) => structuredClone(p))
    }

    case 'rebuild_mail_index': {
      const id = args.id as string | undefined
      const ids = id ? [id] : accounts.map((a) => a.id)
      for (const accountId of ids) {
        mailSyncProgress.set(accountId, {
          accountId,
          phase: 'bodies',
          done: 0,
          total: 0,
          lastError: null,
          lastSyncedAt: mailSyncProgress.get(accountId)?.lastSyncedAt,
        })
      }
      await sleep(400)
      for (const accountId of ids) {
        mailSyncProgress.set(accountId, {
          accountId,
          phase: 'idling',
          done: 0,
          total: 0,
          lastError: null,
          lastSyncedAt: mailSyncProgress.get(accountId)?.lastSyncedAt,
        })
      }
      return undefined
    }

    case 'begin_oauth_sign_in': {
      const signInId = `mock-sign-in-${++oauthSignInCounter}`
      oauthSignIns.set(signInId, { cancelled: false, awaited: false })
      const clientId = (args.clientId as string | undefined) ?? ''
      return {
        signInId,
        // A page that does not exist -- there is no mock provider to send a
        // browser to -- but shaped like a real authorization URL, so the
        // Accounts screen's "open this link" and "or copy it" both have
        // something real to draw.
        url: `https://mock-provider.example.test/authorize?client_id=${encodeURIComponent(clientId)}&state=${signInId}`,
      }
    }

    case 'await_oauth_sign_in': {
      const signInId = args.signInId as string
      const flow = oauthSignIns.get(signInId)
      if (!flow) throw new VaultError('not_found', 'no sign-in is waiting under that id')
      if (!flow.awaited) {
        // The one-time delay standing in for "switch to a browser, sign in,
        // come back" -- see the map's own doc for why this only happens once
        // per flow.
        flow.awaited = true
        await sleep(1200)
      }
      if (flow.cancelled) throw new VaultError('cancelled', 'the sign-in was canceled')
      return { tokensSavedUnder: signInId }
    }

    // The mock has no household and no device to catch anything: both answer
    // what a personal installation does.
    case 'household_registrations':
      return { google: false, microsoft: false }

    case 'deliver_oauth_code':
      return { delivered: false }

    case 'cancel_oauth_sign_in': {
      const signInId = args.signInId as string
      const flow = oauthSignIns.get(signInId)
      if (flow) flow.cancelled = true
      return undefined
    }

    case 'attach_oauth_sign_in': {
      const id = str(args.id)
      const account = accounts.find((a) => a.id === id)
      if (!account) throw new VaultError('notFound', 'no such account')
      // The real command claims tokens `await_oauth_sign_in` produced; the
      // mock has none to hold, since its "browser" never really visits a
      // token endpoint. What matters for the interface is the same
      // afterwards either way: a sign-in is done, and the account is Ok.
      oauthSignIns.delete(str(args.signInId))
      account.signedIn = true
      account.status = { type: 'ok' }
      // What the sign-in asked for joins what the account had -- never
      // narrowed, as in the real command. A sign-in that asked for calendar
      // writing is what turns its calendars from "sign in again" to writable.
      if (account.auth.type === 'oAuth') {
        for (const scope of strArray(args.scopes)) {
          if (!account.auth.scopes.includes(scope)) account.auth.scopes.push(scope)
        }
      }
      return undefined
    }
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}
