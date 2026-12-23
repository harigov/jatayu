// The mail home's state: what `mail_home` last answered, the actions its
// suggestions and rows map to, and the reads that find the threads an action
// applies to. The view is `MailHome.svelte`; the wording is `mailhome.ts`.

import * as mailApi from './mail-api'
import { mail } from './mail.svelte'
import { sortFilterFor, type MailOnly } from './mail'
import { NOISY_SHOWN, noisyId } from './mailhome'
import { notify } from '../ui/notify.svelte'
import { screener } from './screener.svelte'
import { sorting } from './sorting.svelte'
import { app, errorMessage, handle, isLocked, quietly } from '../state.svelte'
import type {
  AccountId,
  MailHome,
  NoisySender,
  Thread,
  ThreadFilter,
  ThreadId,
  UnsubscribeOutcome,
} from '../types'

class MailHomeState {
  data = $state.raw<MailHome | null>(null)
  loading = $state(false)
  error = $state<string | null>(null)
  #generation = 0
  #askedFrom: ThreadId[] = []
  #soon: ReturnType<typeof setTimeout> | null = null

  constructor() {
    app.onLock(() => {
      this.data = null
      this.loading = false
      this.error = null
      this.#askedFrom = []
      this.#readAt = 0
      this.#dealtWith = new Map()
      this.#generation += 1
      if (this.#soon) clearTimeout(this.#soon)
      this.#soon = null
    })
  }

  /** A quiet reload once the mail underneath settles: a batch archived or
   *  unread counts landing one after another cost one `mail_home`, which
   *  reads a fortnight of mail. */
  refreshSoon(delay = 1500) {
    if (this.#soon) clearTimeout(this.#soon)
    this.#soon = setTimeout(() => {
      this.#soon = null
      void this.refresh({ quiet: true })
    }, delay)
  }

  /** The first quiet read in flight, which another quiet ask shares while
   *  nothing has been read yet: every card on a page asks as it mounts, and
   *  that is one read, not one a card. Once something is here, a read after
   *  a write is a read of its own, so it cannot hand back an answer from
   *  before the write. */
  #quietRead: Promise<void> | null = null

  refresh(opts: { quiet?: boolean } = {}): Promise<void> {
    if (!opts.quiet || this.data) return this.#read(opts)
    this.#quietRead ??= this.#read(opts).finally(() => (this.#quietRead = null))
    return this.#quietRead
  }

  /** When the last read succeeded, for `ensureFresh`. */
  #readAt = 0

  /** What a card asks for as it mounts: nothing within a minute of the last
   *  read, a quiet read otherwise. Every card on a page asks at once, and
   *  they share one read, data or no data, so an Overview that is left
   *  open and come back to does not show figures from hours ago. */
  #fresh: Promise<void> | null = null

  ensureFresh(): Promise<void> {
    if (Date.now() - this.#readAt < 60_000) return Promise.resolve()
    this.#fresh ??= this.#read({ quiet: true }).finally(() => (this.#fresh = null))
    return this.#fresh
  }

  async #read(opts: { quiet?: boolean }) {
    if (!app.supportsMail) return
    const generation = ++this.#generation
    // Whatever one was waiting to pick up, this one does.
    if (this.#soon) clearTimeout(this.#soon)
    this.#soon = null
    if (!opts.quiet && !this.data) this.loading = true
    try {
      const next = await mailApi.mailHome(null)
      if (generation !== this.#generation) return
      this.data = next
      this.#readAt = Date.now()
      this.error = null
      // This reading knows of everything done before it was asked for.
      const under = [...this.#dealtWith].filter(([, done]) => !done)
      if (under.length < this.#dealtWith.size) this.#dealtWith = new Map(under)
    } catch (e) {
      if (generation !== this.#generation) return
      if (!isLocked(e)) {
        this.error = errorMessage(e)
        if (!opts.quiet) await handle(e)
      } else {
        await quietly(e)
      }
    } finally {
      if (generation === this.#generation) this.loading = false
    }
  }

  // ── The noisy senders ──────────────────────────────────────────────

  /** The senders acted on that the last reading may still name, by
   *  `noisyId`, and whether that is done: they are left out at once rather
   *  than when a fortnight of mail has been read again. */
  #dealtWith = $state.raw<ReadonlyMap<string, boolean>>(new Map())

  /** The noisiest who still want something done about them. */
  get noisy(): NoisySender[] {
    const rows = this.data?.noisy ?? []
    return rows.filter((s) => !this.#dealtWith.has(noisyId(s))).slice(0, NOISY_SHOWN)
  }

  /**
   * Do something about a noisy sender, whose row makes way for the next at
   * once, and comes back if `act` answers that it did not go. `act` is handed
   * their conversations in the Inbox, of any age. With `putAway` they are off
   * the list until they write again; without, what `act` did is what takes
   * them off, so an Undo brings them back.
   */
  async dealWith(
    sender: NoisySender,
    act: (inbox: ThreadId[]) => Promise<boolean>,
    { putAway = false }: { putAway?: boolean } = {},
  ): Promise<void> {
    const id = noisyId(sender)
    const mark = (done: boolean | null) => {
      const next = new Map(this.#dealtWith)
      if (done === null) next.delete(id)
      else next.set(id, done)
      this.#dealtWith = next
    }
    mark(false)
    try {
      const ref = { account: sender.account, email: sender.email }
      const [theirs] = await mailApi.senderMail([ref])
      const inbox = [...new Set([...(theirs?.inbox ?? []), ...sender.threads])]
      if (!(await act(inbox))) return mark(null)
      if (putAway) await mailApi.dismissMailRecommendation(id)
    } catch (e) {
      mark(null)
      await handle(e)
      return
    }
    mark(true)
    await this.refresh({ quiet: true })
  }

  async dismiss(id: string) {
    const before = this.data
    if (before) {
      this.data = {
        ...before,
        recommendations: before.recommendations.filter((r) => r.id !== id),
      }
    }
    try {
      await mailApi.dismissMailRecommendation(id)
    } catch (e) {
      if (before) this.data = before
      await handle(e)
      return
    }
    await this.refresh({ quiet: true })
  }

  /** Open the Inbox (the unified row when there is one), optionally narrowed
   *  to unread mail. */
  async openInbox(onlyUnread: boolean) {
    if (!(await app.goTo('mail'))) return
    // A fresh session has no mailboxes until Mail has started.
    await mail.start()
    const inbox =
      mail.unifiedMailboxes.find((b) => b.role === 'inbox') ??
      mail.mailboxes.find((b) => b.role === 'inbox') ??
      null
    if (!inbox) return
    screener.close()
    // A search left in the field would stand in front of the Inbox asked for.
    mail.setSearchQuery('')
    await mail.selectMailbox(inbox.id)
    mail.setCategory(null)
    mail.setOnly(onlyUnread ? new Set<MailOnly>(['unread']) : new Set<MailOnly>())
  }

  /** Show the Screener's waiting senders in the list column. */
  async openScreener() {
    if (!(await app.goTo('mail'))) return
    screener.show()
  }

  /** Show the threads a search finds, in Mail's list, so they can be acted
   *  on one by one or all at once. A search reads every account whichever
   *  mailbox is selected, so this only makes sure Mail is on screen, with a
   *  mailbox to sit behind the results and no Screener or list of sends over
   *  them, and then puts the query in the field the top bar draws. */
  async showMail(query: string) {
    if (!(await app.goTo('mail'))) return
    await mail.start()
    screener.close()
    if (!mail.selectedMailbox || mail.sendsView) {
      const inbox =
        mail.unifiedMailboxes.find((b) => b.role === 'inbox') ??
        mail.mailboxes.find((b) => b.role === 'inbox') ??
        null
      if (inbox) await mail.selectMailbox(inbox.id)
    }
    mail.setSearchQuery(query)
  }

  /** Set one category's archive or Trash day count through the sorting store,
   *  reading the saved list afresh first. */
  async setCategorySetting(categoryId: string, kind: 'archive' | 'trash', days: number) {
    if (!sorting.sorting) await sorting.refresh()
    const current = sorting.sorting
    if (!current) throw new Error('Mail sorting could not be read yet.')
    const next = structuredClone($state.snapshot(current))
    const category = next.categories.find((c) => c.id === categoryId)
    if (!category) throw new Error('That category is no longer in your list.')
    category.settings = {
      ...(category.settings ?? {}),
      ...(kind === 'archive' ? { archiveAfterDays: days } : { trashAfterDays: days }),
    }
    await sorting.save(next)
  }

  /** The Inbox threads that match `filter`, across every mail account. */
  async inboxThreads(filter: Omit<ThreadFilter, 'snoozed'> = {}): Promise<Thread[]> {
    let boxes = mail.mailboxes.filter((m) => m.role === 'inbox')
    if (boxes.length === 0) {
      await mail.refreshMailboxes()
      boxes = mail.mailboxes.filter((m) => m.role === 'inbox')
    }
    const out: Thread[] = []
    const seen = new Set<ThreadId>()
    for (const box of boxes) {
      let cursor: string | null = null
      for (let page = 0; page < 100; page++) {
        const result = await mailApi.listThreads(box.id, { snoozed: false, ...filter }, cursor, 200)
        for (const thread of result.threads) {
          if (!seen.has(thread.id)) {
            seen.add(thread.id)
            out.push(thread)
          }
        }
        if (!result.nextCursor) break
        cursor = result.nextCursor
      }
    }
    return out
  }

  async categoryInboxIds(categoryId: string, days: number): Promise<ThreadId[]> {
    const list = sorting.sorting
    const category = list?.categories.find((c) => c.id === categoryId)
    if (!list || !category) return []
    const before = new Date(Date.now() - days * 86_400_000).toISOString()
    const threads = await this.inboxThreads({
      sort: sortFilterFor(list.categories, category),
      lastBefore: before,
    })
    return threads.map((t) => t.id)
  }

  async archiveOld(categoryId: string, days: number): Promise<number> {
    const ids = await this.categoryInboxIds(categoryId, days)
    if (ids.length === 0) return 0
    await mail.archiveMany(ids)
    await this.refresh({ quiet: true })
    return ids.length
  }

  async clearCodes(categoryId: string): Promise<number> {
    const ids = await this.categoryInboxIds(categoryId, 1)
    if (ids.length === 0) return 0
    await mail.trashMany(ids)
    await this.refresh({ quiet: true })
    return ids.length
  }

  async archiveInvites(): Promise<number> {
    const archiveAnswered = sorting.sorting?.invites?.archiveAnswered ?? true
    const now = Date.now()
    const threads = await this.inboxThreads()
    const ids = threads
      .filter((thread) => {
        const invite = thread.invite
        if (!invite) return false
        if (invite.method === 'cancel') return true
        const end = invite.allDay
          ? Math.max(Date.parse(invite.end), Date.parse(invite.start) + 86_400_000)
          : Date.parse(invite.end)
        if (now > end + 86_400_000) return true
        const answered =
          invite.myResponse === 'accepted' ||
          invite.myResponse === 'tentative' ||
          invite.myResponse === 'declined'
        return !archiveAnswered && answered
      })
      .map((t) => t.id)
    if (ids.length === 0) return 0
    await mail.archiveMany(ids)
    await this.refresh({ quiet: true })
    return ids.length
  }

  async turnOnScreener() {
    await mailApi.setScreener({ on: true })
    await sorting.refresh()
    await this.refresh({ quiet: true })
  }

  /** Ask a sender to take the person off their list, using a few of their
   *  newest conversations to find the way out. */
  async unsubscribeSender(
    account: AccountId,
    email: string,
    name: string,
  ): Promise<UnsubscribeOutcome[]> {
    const rows = await mailApi.senderMail([{ account, email }])
    const ids = [...new Set(rows.flatMap((row) => row.threads))].slice(0, 20)
    if (ids.length === 0) {
      notify.info('There are no conversations from them to unsubscribe from.')
      return []
    }
    this.#askedFrom = ids
    const pending = notify.info(`Unsubscribing from ${name || email}…`, {
      key: 'mail-unsubscribe',
      timeout: null,
    })
    const outcomes = await mail.unsubscribeThreads(ids, { senders: [email] })
    notify.dismiss(pending)
    await this.refresh({ quiet: true })
    return outcomes
  }

  /** One sender's unsubscribe email, pressed for on its own. */
  async sendUnsubscribeEmail(o: UnsubscribeOutcome): Promise<UnsubscribeOutcome | null> {
    const [result] = await mail.unsubscribeThreads(this.#askedFrom, { senders: [o.email] })
    return result ?? null
  }
}

export const mailHome = new MailHomeState()
