// State for the Screener: its settings, the senders waiting for a decision,
// and whether its view is the one filling the Mail list column. Kept apart
// from `mail.svelte.ts` because the Screener is vault-wide rather than one
// mailbox's, and because the list view behind it stays selected for when the
// person leaves -- the same reason `sendsView` is its own state.

import { registerApply } from '../live-apply'
import * as mailApi from './mail-api'
import { mail } from './mail.svelte'
import { notify } from '../ui/notify.svelte'
import { sortScreenerWaiting } from './screener'
import { app, errorMessage, handle, isLocked, quietly } from '../state.svelte'
import type {
  BlockedSender,
  ScreenerView,
  ScreenerWaiting,
  ScreenSenderVerdict,
  SetScreenerArgs,
} from '../types'

/** The options `screen_sender` takes beside the verdict. */
interface ScreenOptions {
  category?: string | null
  removeAll?: boolean | null
  unsubscribe?: boolean | null
}

function senderKey(sender: Pick<ScreenerWaiting, 'account' | 'email'>): string {
  return `${sender.account}\n${sender.email.toLowerCase()}`
}

class ScreenerState {
  view = $state<ScreenerView | null>(null)
  /** The sidebar badge's count, from `screener_count`; it may differ from
   *  `view.waiting.length` only while one of the two reads is on its way. */
  count = $state(0)
  /** Is the Screener view open in the list column? */
  open = $state(false)
  loading = $state(false)
  error = $state<string | null>(null)
  /** Senders a decision is on its way to the server for, keyed by account
   *  and address, so their card's buttons cannot be pressed twice. */
  busy = $state.raw<ReadonlySet<string>>(new Set())

  #generation = 0
  #countGeneration = 0
  #started = false

  constructor() {
    app.onLock(() => this.reset())
    registerApply(
      'mail',
      (changes) => {
        if (!this.#started) return true
        if (changes.some((c) => c.kind === 'thread')) {
          void this.refreshCount()
          if (this.open) void this.refresh()
        }
        return true
      },
      'screener',
    )
  }

  reset() {
    this.#generation += 1
    this.#countGeneration += 1
    this.#started = false
    this.view = null
    this.count = 0
    this.open = false
    this.loading = false
    this.error = null
    this.busy = new Set()
  }

  /** Called by Mail when it opens. Idempotent, like every other app's start. */
  async start() {
    if (this.#started || !app.supportsMail) return
    this.#started = true
    await Promise.all([this.refresh(), this.refreshCount()])
  }

  /** The waiting senders in card order: newest waiting first. */
  get waiting(): ScreenerWaiting[] {
    return sortScreenerWaiting(this.view?.waiting ?? [])
  }

  /** Read the Screener's settings and waiting senders again. */
  async refresh() {
    const generation = ++this.#generation
    if (!this.view) this.loading = true
    try {
      const view = await mailApi.screener()
      if (generation !== this.#generation) return
      this.view = view
      this.error = null
      if (this.open && !view.on && view.waiting.length === 0) this.open = false
    } catch (e) {
      if (generation !== this.#generation) return
      if (!isLocked(e)) this.error = errorMessage(e)
      await quietly(e)
    } finally {
      if (generation === this.#generation) this.loading = false
    }
  }

  /** Read the sidebar badge's count again. Quiet on failure: a badge that
   *  does not update is not worth a toast. */
  async refreshCount() {
    const generation = ++this.#countGeneration
    try {
      const count = await mailApi.screenerCount()
      if (generation !== this.#countGeneration) return
      if (count !== this.count) this.count = count
    } catch (e) {
      await quietly(e)
    }
  }

  /** Show the Screener in the list column and read what is waiting now. */
  show() {
    this.open = true
    void this.refresh()
  }

  close() {
    this.open = false
  }

  isBusy(sender: Pick<ScreenerWaiting, 'account' | 'email'>): boolean {
    return this.busy.has(senderKey(sender))
  }

  #setBusy(sender: Pick<ScreenerWaiting, 'account' | 'email'>, on: boolean) {
    const key = senderKey(sender)
    if (this.busy.has(key) === on) return
    const next = new Set(this.busy)
    if (on) next.add(key)
    else next.delete(key)
    this.busy = next
  }

  /** The view with `sender` off the waiting list, for an optimistic answer. */
  #without(sender: ScreenerWaiting, verdict: ScreenSenderVerdict): ScreenerView | null {
    const before = this.view
    if (!before) return null
    const org = sender.organisation
    const matches = (w: ScreenerWaiting) =>
      w.account === sender.account &&
      (verdict === 'allowOrganisation'
        ? !!org && w.organisation === org
        : w.email.toLowerCase() === sender.email.toLowerCase())
    return { ...before, waiting: before.waiting.filter((w) => !matches(w)) }
  }

  /** Decide about one waiting sender, as `screen_sender` takes it. */
  async decide(
    sender: ScreenerWaiting,
    verdict: ScreenSenderVerdict,
    opts: ScreenOptions = {},
  ): Promise<boolean> {
    if (this.isBusy(sender)) return false
    this.#setBusy(sender, true)
    const beforeView = this.view
    const beforeCount = this.count
    const optimistic = this.#without(sender, verdict)
    if (optimistic && beforeView) {
      const removed = beforeView.waiting.length - optimistic.waiting.length
      this.view = optimistic
      if (removed > 0) this.count = Math.max(0, this.count - removed)
    }
    try {
      await mailApi.screenSender({
        account: sender.account,
        email: sender.email,
        verdict,
        category: opts.category ?? null,
        removeAll: opts.removeAll ?? null,
        unsubscribe: opts.unsubscribe ?? null,
      })
      await Promise.all([this.refresh(), this.refreshCount()])
      // The list underneath (the Inbox that was open before the Screener
      // view, and its badges) may have gained or lost the sender's threads.
      void mail.refresh({ followUps: false })
      void mail.refreshMailboxes()
      return true
    } catch (e) {
      this.view = beforeView
      this.count = beforeCount
      await handle(e)
      return false
    } finally {
      this.#setBusy(sender, false)
    }
  }

  allow(sender: ScreenerWaiting, category: string | null = null): Promise<boolean> {
    return this.decide(sender, 'allow', { category })
  }

  allowOrganisation(sender: ScreenerWaiting): Promise<boolean> {
    return this.decide(sender, 'allowOrganisation')
  }

  keep(sender: ScreenerWaiting): Promise<boolean> {
    return this.decide(sender, 'keep')
  }

  block(sender: ScreenerWaiting): Promise<boolean> {
    return this.decide(sender, 'block')
  }

  blockAndTrash(sender: ScreenerWaiting): Promise<boolean> {
    return this.decide(sender, 'block', { removeAll: true })
  }

  blockAndUnsubscribe(sender: ScreenerWaiting): Promise<boolean> {
    return this.decide(sender, 'block', { unsubscribe: true })
  }

  moveTheirsToTrash(sender: ScreenerWaiting): Promise<boolean> {
    return this.decide(sender, 'block', { removeAll: true })
  }

  unsubscribeAndTrash(sender: ScreenerWaiting): Promise<boolean> {
    return this.decide(sender, 'block', { removeAll: true, unsubscribe: true })
  }

  /** Stop blocking somebody: their next mail comes to the Inbox, or to the
   *  Screener. What is in Trash or Spam already stays there. */
  async unblock({ kind, value, spam }: BlockedSender): Promise<boolean> {
    const before = this.view
    if (before) {
      const left = before.blocked.filter((b) => b.kind !== kind || b.value !== value)
      this.view = { ...before, blocked: left }
    }
    const who =
      kind === 'domain' ? { addresses: [], domains: [value] } : { addresses: [value], domains: [] }
    try {
      await mailApi.unblockSenders(who)
    } catch (e) {
      this.view = before
      await handle(e)
      return false
    }
    notify.success(`Unblocked ${value}`, {
      key: 'mail-unblock',
      action: {
        label: 'Undo',
        run: () =>
          void mailApi
            .blockSenders({ ...who, spam })
            .then(() => this.refresh())
            .catch(handle),
      },
    })
    await this.refresh()
    return true
  }

  /** Change the Screener's settings, only the fields given. */
  async setSettings(args: SetScreenerArgs): Promise<boolean> {
    const before = this.view
    if (before) {
      const next: ScreenerView = {
        ...before,
        ...(args.on != null ? { on: args.on } : {}),
        ...(args.letUrgentThrough != null ? { letUrgentThrough: args.letUrgentThrough } : {}),
      }
      if (args.publicDomainsAdded != null || args.publicDomainsRemoved != null) {
        next.publicDomains = {
          builtIn: before.publicDomains.builtIn,
          added:
            args.publicDomainsAdded != null
              ? [...args.publicDomainsAdded]
              : before.publicDomains.added,
          removed:
            args.publicDomainsRemoved != null
              ? [...args.publicDomainsRemoved]
              : before.publicDomains.removed,
        }
      }
      this.view = next
    }
    try {
      await mailApi.setScreener(args)
      await Promise.all([this.refresh(), this.refreshCount()])
      return true
    } catch (e) {
      this.view = before
      await handle(e)
      return false
    }
  }
}

export const screener = new ScreenerState()
