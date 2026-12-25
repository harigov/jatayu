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
// A password is tried on both servers before anything says "connected". The
// account is saved to be tried, and taken away again when it fails or whoever
// is adding it gives up: a record left behind would show as an account, and a
// phone may not change the servers of one that exists.

import { api } from '../api'
import { errorMessage } from '../errors'
import { models } from '../models/models.svelte'
import type { Account, CalendarInfo, Endpoint, MailProvider, Services } from '../types'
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

  /** A new one for each attempt, since a failed one is taken away whole. */
  #id = $state(mintAccountId())
  #saved: Account | null = null
  /** The last failed attempt being taken away, which the next waits for. */
  #leaving: Promise<unknown> = Promise.resolve()
  /** Told to stop waiting for the provider's page. */
  #stopped = false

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

  get id() {
    return this.#id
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
    if (this.stage === 'waiting') return this.stopWaiting()
    // Signing in would go on, and then say so on whatever screen came next.
    if (this.busy) return
    this.error = null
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
    await this.#leaving
    const account = passwordAccount({
      id: this.#id,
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
      await api.saveAccountPassword(account.id, cleanPassword(this.provider, this.password))
      const refused = await this.#refusedBy(account)
      if (refused) {
        this.error = this.whyNot(refused.message, refused.host)
        await this.#takeAway()
      } else {
        this.password = ''
        this.stage = 'connected'
        await accounts.refresh()
      }
    } catch (e) {
      this.error = errorMessage(e)
      await this.#takeAway()
    } finally {
      this.busy = false
    }
  }

  /** Sign in to both servers, and answer with the first that says no. Mail
   *  that goes and never comes is not a connected account. */
  async #refusedBy(account: Account): Promise<{ host: string; message: string } | null> {
    const [receiving, sending] = await Promise.allSettled([
      account.services.mail ? api.checkReceiving(account.id) : Promise.resolve(),
      api.checkSending(account.id),
    ])
    if (receiving.status === 'rejected')
      return { host: account.imap.host, message: errorMessage(receiving.reason) }
    if (sending.status === 'rejected')
      return { host: account.smtp.host, message: errorMessage(sending.reason) }
    return null
  }

  /** Take the record of an attempt that came to nothing off the vault. */
  #takeAway(): Promise<unknown> {
    if (!this.#saved) return this.#leaving
    this.#saved = null
    const id = this.#id
    this.#leaving = accounts.remove(id).then(() => (this.#id = mintAccountId()))
    return this.#leaving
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
    this.#stopped = false
    await this.#leaving
    const { scopes } = signInArgs(preset.oauth, this.services, clientId, this.address.trim())
    const account = oauthAccount({
      id: this.#id,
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
      const signIn = await beginAccountSignIn(account.id, {
        authUrl: preset.oauth.authUrl,
        tokenUrl: preset.oauth.tokenUrl,
        clientId,
        clientSecret: this.clientSecret.trim() || undefined,
        scopes: [...scopes],
        loginHint: account.address,
      })
      this.signIn = signIn
      this.stage = 'waiting'
      this.opened = await signIn.open()
      this.busy = false
      await signIn.finished
      await accounts.refresh()
      this.stage = 'connected'
    } catch (e) {
      // Stopped from here, nothing went wrong, and `stopWaiting` has moved on.
      if (!this.#stopped) {
        this.error = errorMessage(e)
        this.stage = 'signIn'
      }
      await this.#takeAway()
    } finally {
      this.signIn = null
      this.busy = false
    }
  }

  /** Stop waiting for the provider's page. */
  stopWaiting() {
    const waited = this.signIn
    this.#stopped = true
    this.signIn = null
    this.stage = 'signIn'
    waited?.cancel()
  }

  private whyNot(message: string, host: string): string {
    if (!passwordRefused(message)) {
      return this.provider === 'custom'
        ? `Couldn’t sign in to ${host}. ${message}`
        : `Couldn’t reach ${this.guide?.maker ?? 'the mail server'}. Check your connection and try again.`
    }
    return this.guide
      ? `${this.guide.maker} didn’t accept that password. Check that it’s the app password, not your usual one, and that you copied all of it.`
      : 'The server didn’t accept that password.'
  }

  /** The account as it is kept now: signing in changed it. */
  private get record(): Account | null {
    const kept = this.#saved && accounts.account(this.#id)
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
   *  for Settings → Calendars, where it can be tried again. The iPhone's copy
   *  of the same calendar goes: this one can be changed from here, and both
   *  would show every event twice. */
  async bringCalendars() {
    if (!this.services.calendar || this.calendarLeft) return
    try {
      const copies = (await api.calendars()).filter((c) => this.#isCopy(c))
      for (const c of await api.listAccountCalendars(this.id)) {
        if (c.subscribed) continue
        try {
          await api.subscribeAccountCalendar(this.id, c.remoteId)
        } catch {
          continue
        }
        // Two of one name could be anybody's: twice is better than gone.
        const same = copies.filter((p) => p.name === c.name)
        if (same.length === 1) await api.deleteCalendar(same[0]!.id).catch(() => {})
      }
    } catch {
      // The account itself says when its calendars can't be read.
    }
  }

  /** A calendar a phone sent from the same account as this one: by the
   *  address, where the phone has one for it. Without one, a phone has one
   *  iCloud and most often one Google account, whose calendars have names of
   *  their own. Every Exchange account's is called "Calendar", so there the
   *  provider alone says nothing. */
  #isCopy(c: CalendarInfo): boolean {
    if (c.origin.type !== 'device') return false
    const account = c.origin.account.trim().toLowerCase()
    if (account.includes('@')) return account === this.address.trim().toLowerCase()
    if (this.provider === 'google') return c.provider === 'google'
    // Not "On My iPhone", which is Apple's as well and in no account.
    return this.provider === 'iCloud' && account.includes('icloud')
  }

  /** Somebody who stops halfway leaves nothing behind. */
  async giveUp() {
    if (this.stage === 'waiting') this.stopWaiting()
    if (this.stage !== 'connected') await this.#takeAway()
  }
}
