// Adding one mailbox, from its address to messages arriving. The first run
// and Settings → Accounts are the same few questions in two frames, so the
// questions and the work are here and each only draws them.
//
//   address    who it is
//   who        a company's own domain: who runs it
//   password   the app password, with how to get one
//   servers    a provider with no guide: its password and its servers
//   microsoft  can't be done with a password, and nobody has registered
//   calendar   only the calendar is wanted, and a password won't open it
//   signIn     the provider's own page, with the registration it needs
//   waiting    that page is open in the browser
//   connected  signed in; may Jatayu work with it
//
// A password is tried before anything says "connected": the account is saved,
// signed in to, and taken away again if whoever is adding it gives up.

import { api } from '../api'
import { errorMessage } from '../errors'
import { models } from '../models/models.svelte'
import type { Account, Endpoint, MailProvider, Services } from '../types'
import {
  accounts,
  beginAccountSignIn,
  mintAccountId,
  type OAuthSignInHandle,
} from './accounts.svelte'
import { signInArgs, validateCustomEndpoint } from './accounts'
import { householdProvider } from './oauth-catch'
import {
  APP_PASSWORDS,
  allowed,
  cleanPassword,
  guessServers,
  isAddress,
  oauthAccount,
  passwordAccount,
  passwordBringsCalendars,
  providerOf,
} from './new-account'

export type MailboxStage =
  | 'address'
  | 'who'
  | 'password'
  | 'servers'
  | 'microsoft'
  | 'calendar'
  | 'signIn'
  | 'waiting'
  | 'connected'

/** Who may run a company's own domain, for the ones that can't be told. */
export const WHO: { provider: MailProvider; name: string }[] = [
  { provider: 'google', name: 'Google Workspace' },
  { provider: 'microsoft', name: 'Microsoft 365' },
  { provider: 'iCloud', name: 'iCloud' },
  { provider: 'fastmail', name: 'Fastmail' },
  { provider: 'custom', name: 'Somebody else' },
]

/** Whether a failed sign-in was the password, not the network or the server. */
export function passwordRefused(message: string): boolean {
  return /sign-in failed|credential|authenticat|password|\b535\b/i.test(message)
}

export class Mailbox {
  stage = $state<MailboxStage>('address')
  address = $state('')
  /** The name on mail they send, as their profile has it until they say. */
  name = $state('')
  provider = $state<MailProvider>('google')
  password = $state('')
  servers = $state<{ imap: Endpoint; smtp: Endpoint }>(guessServers(''))
  /** What a provider's console gave them: only where nobody has registered. */
  clientId = $state('')
  clientSecret = $state('')
  /** The provider's page, while it is waited on. */
  signIn = $state.raw<OAuthSignInHandle | null>(null)
  /** Whether that page opened by itself. */
  opened = $state(true)
  /** Which registrations the server this vault is on holds. */
  #registered = $state({ google: false, microsoft: false })
  busy = $state(false)
  error = $state<string | null>(null)
  /** What it is added for. */
  services: Services

  /** The same record however often a sign-in is tried again. */
  readonly id = mintAccountId()
  #saved: Account | null = null

  constructor(services: Services) {
    this.services = { ...services }
    void accounts.loadPresets()
    void accounts.load()
    void models.load()
    void api
      .profile()
      .then((p) => (this.name ||= [p.firstName, p.lastName].filter(Boolean).join(' ')))
      .catch(() => {})
    void api
      .householdRegistrations()
      .then((r) => (this.#registered = { google: !!r.google, microsoft: !!r.microsoft }))
      .catch(() => {})
  }

  readonly preset = $derived(accounts.preset(this.provider))
  readonly guide = $derived(APP_PASSWORDS[this.provider] ?? null)
  /** Who the mail would be sent to: nobody, until a provider is connected. */
  readonly canAllow = $derived(models.acknowledgement != null && models.usable('medium'))
  /** The provider's own sign-in works here with nothing to set up first. */
  readonly oneTap = $derived.by(() => {
    const which = householdProvider(this.preset?.oauth?.authUrl)
    return which !== null && this.#registered[which]
  })
  /** Google's calendar has a way in of its own: an app password opens only mail. */
  get calendarLeft(): boolean {
    const saved = this.record
    if (saved?.auth.type === 'oAuth') return false
    return this.services.calendar && !!this.preset && !passwordBringsCalendars(this.preset)
  }

  /** From the address to whatever it needs. */
  next() {
    this.error = null
    const address = this.address.trim()
    if (!isAddress(address)) {
      this.error = 'That doesn’t look like an email address.'
      return
    }
    const same = accounts.list.find((a) => a.address.toLowerCase() === address.toLowerCase())
    if (same && same.id !== this.id) {
      this.error = 'You’ve already added this address.'
      return
    }
    const provider = providerOf(address)
    if (provider) this.choose(provider)
    else this.stage = 'who'
  }

  choose(provider: MailProvider) {
    this.error = null
    this.password = ''
    this.provider = provider
    if (this.oneTap) this.stage = 'signIn'
    else if (!this.services.mail && !(this.preset && passwordBringsCalendars(this.preset)))
      this.stage = 'calendar'
    else if (provider === 'microsoft') this.stage = 'microsoft'
    else if (APP_PASSWORDS[provider]) this.stage = 'password'
    else {
      this.servers = guessServers(this.address)
      this.stage = 'servers'
    }
  }

  back() {
    this.error = null
    if (this.stage === 'waiting') return this.stopWaiting()
    if (this.stage === 'signIn' && !this.oneTap) {
      this.stage = this.provider === 'microsoft' ? 'microsoft' : 'password'
      return
    }
    if (this.stage === 'who') this.stage = 'address'
    else this.stage = providerOf(this.address) ? 'address' : 'who'
    void this.giveUp()
  }

  /** Save it, sign in, and say in words what went wrong if that fails. */
  async connect() {
    const preset = this.preset
    if (this.busy || !preset) return
    const custom = this.provider === 'custom'
    this.error = !this.password.trim()
      ? 'Enter the password.'
      : custom
        ? validateCustomEndpoint(this.servers.imap, this.servers.smtp)
        : null
    if (this.error) return
    this.busy = true
    const account = passwordAccount({
      id: this.id,
      address: this.address,
      name: this.name,
      preset,
      servers: custom ? $state.snapshot(this.servers) : undefined,
      services: this.services,
      now: new Date().toISOString(),
    })
    try {
      await api.saveAccount(account)
      this.#saved = account
      await api.saveAccountPassword(this.id, cleanPassword(this.provider, this.password))
      await api.checkSending(this.id)
      this.password = ''
      this.stage = 'connected'
      await accounts.refresh()
    } catch (e) {
      this.error = this.whyNot(errorMessage(e))
      await accounts.refresh()
    } finally {
      this.busy = false
    }
  }

  /** The provider's own page, in the browser: the way in that brings Google's
   *  and Microsoft's calendars too. */
  async signInThere() {
    const preset = this.preset
    if (this.busy || !preset?.oauth) return
    const clientId = this.clientId.trim()
    this.error = clientId || this.oneTap ? null : 'Paste the client ID first.'
    if (this.error) return
    this.busy = true
    const { scopes } = signInArgs(preset.oauth, this.services, clientId, this.address.trim())
    const account = oauthAccount({
      id: this.id,
      address: this.address,
      name: this.name,
      preset,
      clientId,
      scopes,
      services: this.services,
      now: new Date().toISOString(),
    })
    try {
      await api.saveAccount(account)
      this.#saved = account
      await accounts.refresh()
      this.signIn = await beginAccountSignIn(this.id, {
        authUrl: preset.oauth.authUrl,
        tokenUrl: preset.oauth.tokenUrl,
        clientId,
        clientSecret: this.clientSecret.trim() || undefined,
        scopes: [...scopes],
        loginHint: account.address,
      })
      this.stage = 'waiting'
      this.opened = await this.signIn.open()
      this.busy = false
      await this.signIn.finished
      await accounts.refresh()
      this.stage = 'connected'
    } catch (e) {
      // Stopped from here: nothing went wrong.
      if (this.signIn || this.stage !== 'signIn') this.error = errorMessage(e)
      this.stage = 'signIn'
    } finally {
      this.signIn = null
      this.busy = false
    }
  }

  /** Stop waiting for the provider's page. */
  stopWaiting() {
    const waited = this.signIn
    this.signIn = null
    this.stage = 'signIn'
    waited?.cancel()
  }

  private whyNot(message: string): string {
    if (!passwordRefused(message)) {
      return this.provider === 'custom'
        ? `Couldn’t sign in to ${this.servers.smtp.host}. ${message}`
        : `Couldn’t reach ${this.guide?.maker ?? 'the mail server'}. Check your connection and try again.`
    }
    return this.guide
      ? `${this.guide.maker} didn’t accept that password. Check that it’s the app password, not your usual one, and that you copied all of it.`
      : 'The server didn’t accept that password.'
  }

  /** The account as it is kept now: signing in changed it. */
  private get record(): Account | null {
    const kept = this.#saved && accounts.account(this.id)
    return kept ? $state.snapshot(kept) : this.#saved
  }

  /** Let Jatayu read, sort and draft in it: everything the one question says. */
  async allow(): Promise<boolean> {
    const ack = models.acknowledgement
    const account = this.record
    if (!ack || !account) return false
    this.busy = true
    this.error = null
    try {
      await api.saveAccount(allowed(account, ack))
      await accounts.refresh()
      return true
    } catch (e) {
      this.error = errorMessage(e)
      return false
    } finally {
      this.busy = false
    }
  }

  /** Show every calendar the account brought. One that can't be added is left
   *  for Settings → Calendars, where it can be tried again. */
  async bringCalendars() {
    if (!this.services.calendar || this.calendarLeft) return
    try {
      for (const c of await api.listAccountCalendars(this.id))
        if (!c.subscribed) await api.subscribeAccountCalendar(this.id, c.remoteId).catch(() => {})
    } catch {
      // The account itself says when its calendars can't be read.
    }
  }

  /** Somebody who stops halfway leaves nothing behind. */
  async giveUp() {
    if (this.stage === 'waiting') this.stopWaiting()
    if (!this.#saved || this.stage === 'connected') return
    this.#saved = null
    await accounts.remove(this.id)
  }
}
