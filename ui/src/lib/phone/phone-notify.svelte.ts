// This phone's notifications, in the phone app: the shell's own state (the
// person's switch, the system's permission, whether the computer knows this
// phone), the one question that offers them, and the notification a tap
// opened. The web app's counterpart is `push.svelte.ts`; the shell half is
// `crates/jatayu-app/src/phone/notify.rs`, the design
// `docs/plans/phone-notifications.md`.
//
// Three things happen once the page can open things -- signed in, and past
// the app lock:
//
//   1. the computer is told this phone's address again (`sync_phone_notify`),
//      which asks the person nothing;
//   2. the notification that opened the app, if one did, is opened
//      (`take_opened_notification`, then the same opener the web app's
//      notifications use);
//   3. if the system has never been asked, a small card in the app offers to
//      -- once. "Not now" is remembered here and never asked again; Settings
//      can always turn them on.
//
// A notification tapped while the app runs is told by an event. The shell
// keeps the address either way until the page takes it, so the event only
// says to look: the page takes it at once when it can open things, and the
// next time it can when it cannot.

import { untrack } from 'svelte'
import { api, mobileShell, onNotificationOpened } from '../api'
import { appLock } from './applock.svelte'
import { calls } from './calls.svelte'
import { usePhoneGate } from '../ui/notify.svelte'
import { mayOffer } from './phone-notify-text'
import { push } from './push.svelte'
import { app, errorMessage, quietly } from '../state.svelte'
import type { PhoneNotify, PushPreview } from '../types'

/** Remembered on this phone, not in the vault: it is about this phone. */
const DECLINED_KEY = 'jatayu.phoneNotifyDeclined'

function declinedBefore(): boolean {
  try {
    return localStorage.getItem(DECLINED_KEY) === '1'
  } catch {
    return false
  }
}

class PhoneNotifyStore {
  /** The shell's answer; null until it has been asked. */
  status = $state<PhoneNotify | null>(null)
  /** A command is under way. */
  busy = $state(false)
  /** What went wrong with the last one, in a sentence. */
  error = $state<string | null>(null)
  /** The card offering notifications is up. */
  offering = $state(false)

  #started = false
  #declined = declinedBefore()
  /** The page could open things at least once, so the offer was considered. */
  #considered = false

  /** The page is the phone app, and so has all this. */
  get here(): boolean {
    return mobileShell
  }

  /** Worth trying a system notification now: unknown counts, switched off or refused does not. */
  get usable(): boolean {
    const s = this.status
    return s === null || (s.supported && s.on && s.permission === 'granted')
  }

  /** The system will show a notification: asks the shell if it has not been asked. */
  async ready(): Promise<boolean> {
    if (this.status === null) await this.load()
    return this.usable && this.status !== null
  }

  /** Begin, once, from the app's start. Nothing outside the phone app. */
  start() {
    if (this.#started || !mobileShell) return
    this.#started = true
    usePhoneGate({ usable: () => this.usable, ready: () => this.ready() })
    onNotificationOpened(() => {
      if (app.screen === 'main' && !appLock.covered) void this.#openTapped()
    })
    app.onLock(() => {
      this.offering = false
      this.#considered = false
    })
    $effect.root(() => {
      $effect(() => {
        if (app.screen === 'main' && !appLock.covered) untrack(() => void this.#settled())
      })
    })
  }

  /** The state, from the shell. */
  async load() {
    if (!mobileShell) return
    try {
      this.status = await api.phoneNotify()
    } catch (e) {
      this.error = errorMessage(e)
      await quietly(e)
    }
  }

  /** The switch in Settings, or Turn on on the card. */
  async set(on: boolean) {
    if (!mobileShell || this.busy) return
    this.busy = true
    this.error = null
    try {
      this.status = await api.setPhoneNotify(on)
      this.offering = false
      await push.load()
    } catch (e) {
      this.error = errorMessage(e)
      await quietly(e)
    } finally {
      this.busy = false
    }
  }

  /** Choose how much of a notification this phone shows. */
  async setPreview(preview: PushPreview) {
    await this.#choose(() => api.setPhonePreview(preview))
  }

  /** Choose whether the phone shows reminders and events by itself. */
  async setReminders(on: boolean) {
    await this.#choose(() => api.setPhoneReminders(on))
  }

  async #choose(change: () => Promise<PhoneNotify>) {
    if (!mobileShell || this.busy) return
    this.busy = true
    this.error = null
    try {
      this.status = await change()
    } catch (e) {
      this.error = errorMessage(e)
      await quietly(e)
    } finally {
      this.busy = false
    }
  }

  /** Tell the computer this phone's address again, asking nothing. */
  async sync() {
    if (!mobileShell) return
    try {
      this.status = await api.syncPhoneNotify()
      this.error = null
    } catch (e) {
      this.error = errorMessage(e)
      await quietly(e)
    }
  }

  /** "Not now": remembered, and not asked again. */
  decline() {
    this.offering = false
    this.#declined = true
    try {
      localStorage.setItem(DECLINED_KEY, '1')
    } catch {
      // Not remembered: the card comes back next time, which is all.
    }
  }

  /** Turn on from the card. */
  async accept() {
    await this.set(true)
  }

  /** The page can open things: sync, open what opened the app, offer. */
  async #settled() {
    // What was tapped comes first: telling the computer about this phone can
    // take a while on a slow line.
    await this.#openTapped()
    await this.sync()
    if (this.#considered) return
    this.#considered = true
    const s = this.status
    if (s && s.on && !this.#declined && mayOffer(s.permission, s.supported)) {
      // The card says what is missing, which the computer knows.
      await push.load()
      this.offering = app.screen === 'main'
    }
  }

  /** Open what was tapped last, if it has not been. */
  async #openTapped() {
    try {
      const address = await api.takeOpenedNotification()
      if (address) calls.openAddress(address)
    } catch (e) {
      await quietly(e)
    }
  }
}

export const phoneNotify = new PhoneNotifyStore()
