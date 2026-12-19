<script lang="ts">
  // The Mail app's main pane: the thread list, `VirtualList`-backed so a
  // hundred-thousand-message mailbox costs the same DOM as a hundred, and
  // the reading pane beside it -- the journal's `EntryList` + `Editor` shape,
  // folded into one component the way the library and the todo app do.

  import { onMount, untrack } from 'svelte'
  import { userAgentMac } from '../lib/platform'
  import { keysLabel } from '../lib/keys'
  import { accounts } from '../lib/accounts.svelte'
  import { accountColor } from '../lib/avatar'
  import {
    MAIL_ONLY,
    categoryTabCount,
    followUpPill,
    followUpScope,
    followUpStall,
    isBulkCategory,
    inviteRowWhen,
    isSnoozedMailbox,
    isUnifiedMailbox,
    mailboxDisplayName,
    moreCategories,
    newestSyncedAt,
    mailboxEmptyCopy,
    onlyEmptyLead,
    recentActionLine,
    snippetText,
    snoozedUntilLabel,
    tabCategories,
    threadCategoryId,
    threadListDate,
    threadPeople,
    threadRowDate,
    unifiedMailboxId,
    waitingOnYou,
    weekdayAndTime,
    draftsShownInThread,
    messagesShownInThread,
    searchPlace,
    withDateSections,
    withFollowUpSections,
    type ListRow,
    type MailOnly,
  } from '../lib/mail'
  import { listening } from '../lib/listen.svelte'
  import { mail } from '../lib/mail.svelte'
  import { screener } from '../lib/screener.svelte'
  import * as mailApi from '../lib/mail-api'
  import { notify } from '../lib/notify.svelte'
  import { openExternal } from '../lib/open-external'
  import { panels } from '../lib/panels.svelte'
  import { closesOnBack, details, phone } from '../lib/phone.svelte'
  import { inTopBar } from '../lib/topbar.svelte'
  import type { TopBarAction } from '../lib/topbar'
  import { toTopBar, type ListBarSpec } from '../lib/list-bar'
  import { pullToRefresh } from '../lib/pull-refresh'
  import type { SwipeAction } from '../lib/swipe'
  import { sorting } from '../lib/sorting.svelte'
  import { app, handle } from '../lib/state.svelte'
  import {
    askedLine,
    manyDetail,
    needsAttention,
    offerDetail,
    summarize,
    unsubscribeLabel,
  } from '../lib/unsubscribe'
  import { todo } from '../lib/todo.svelte'
  import { calendar } from '../lib/calendar.svelte'
  import { notes } from '../lib/notes.svelte'
  import { menu } from '../lib/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../lib/menu'
  import type { ActionPaneSpec } from '../lib/action-pane'
  import ActionPane from './ActionPane.svelte'
  import { compactCount, plural, relativeTime } from '../lib/format'
  import { todayIso } from '../lib/time'
  import type { IconName } from '../lib/icons'
  import type {
    AccountId,
    FollowUpKind,
    Mailbox,
    MailboxId,
    MailAddress,
    MailCategory,
    MailMessageDetail,
    SenderRef,
    SortCategory,
    Thread,
    ThreadDetail,
    ThreadId,
    UnsubscribeOffer,
    UnsubscribeOutcome,
  } from '../lib/types'
  import ChoiceDialog from './ChoiceDialog.svelte'
  import ConfirmDialog from './ConfirmDialog.svelte'
  import EmptyState from './EmptyState.svelte'
  import Loading from './Loading.svelte'
  import Icon from './Icon.svelte'
  import ListBar from './ListBar.svelte'
  import MailCleanup from './MailCleanup.svelte'
  import MailCompose from './MailCompose.svelte'
  import MailFollowUpBanner from './MailFollowUpBanner.svelte'
  import MailHome from './MailHome.svelte'
  import MailLabelPicker from './MailLabelPicker.svelte'
  import MailScheduled from './MailScheduled.svelte'
  import MailOutbox from './MailOutbox.svelte'
  import MailRemoveAll from './MailRemoveAll.svelte'
  import MailReplyBar from './MailReplyBar.svelte'
  import MailScreener from './MailScreener.svelte'
  import MailSnoozePicker from './MailSnoozePicker.svelte'
  import MailThread from './MailThread.svelte'
  import MailThreadDrafts from './MailThreadDrafts.svelte'
  import PaneResizer from './PaneResizer.svelte'
  import SwipeRow from './SwipeRow.svelte'
  import UnsubscribeResults from './UnsubscribeResults.svelte'
  import VirtualList from './VirtualList.svelte'

  void mail.start()
  // What arrived in the open thread while nobody could see it is read once
  // somebody can: see `mail.seeOpenThread`.
  onMount(() => {
    mail.setOnScreen(true)
    return () => mail.setOnScreen(false)
  })
  // The names of the categories a decision model sorted threads into, for
  // the label a sorted row carries.
  void sorting.load()
  void screener.start()

  // Selecting another mailbox leaves the Screener view, whichever way the
  // mailbox was picked -- a row in the nav, or a keyboard shortcut.
  let screenerMailbox = $state<MailboxId | null | undefined>(undefined)
  $effect(() => {
    const id = mail.selectedMailbox
    if (screener.open) {
      if (screenerMailbox === undefined) screenerMailbox = id
      else if (id !== screenerMailbox) {
        screener.close()
        screenerMailbox = undefined
      }
    } else if (screenerMailbox !== undefined) {
      screenerMailbox = undefined
    }
  })

  /** Is the list column one of the "All accounts" rows -- every account's
   *  threads in one list, so each row says whose it is. */
  const unifiedView = $derived(isUnifiedMailbox(mail.mailbox))

  const heading = $derived(
    screener.open
      ? 'Screener'
      : mail.sendsView
        ? mail.sendsView.list === 'scheduled'
          ? 'Scheduled'
          : mail.sendsView.account === null
            ? 'Outbox, all accounts'
            : 'Outbox'
        : mail.mailbox
          ? unifiedView && mail.mailbox.id !== unifiedMailboxId('inbox')
            ? // "All inboxes" already says it; "Sent" alone would read as one
              // account's Sent.
              `${mailboxDisplayName(mail.mailbox)}, all accounts`
            : mailboxDisplayName(mail.mailbox)
          : 'Mail',
  )

  const mailAccounts = $derived(accounts.list.filter((a) => a.services.mail))

  /** Every mail account, in the order their dots take `accountColor`'s
   *  palette -- the order Settings and the sidebar list them in. */
  const accountIds = $derived(mailAccounts.map((a) => a.id))

  /** The line under the heading: how much of what is listed is unread, from
   *  the same count the sidebar row shows -- nothing until that has loaded,
   *  rather than a "0 unread" that is not yet true. */
  const unreadLine = $derived.by(() => {
    if (screener.open) {
      return screener.count > 0 ? `${screener.count.toLocaleString()} waiting` : ''
    }
    const sends = mail.sendsView
    if (sends?.list === 'scheduled') {
      const waiting = mail.scheduled.filter((s) => s.draft.accountId === sends.account).length
      return waiting > 0 ? `${waiting.toLocaleString()} waiting to send` : ''
    }
    if (sends?.list === 'outbox') {
      const stuck = mail.outbox.filter(
        (i) => sends.account === null || i.draft.accountId === sends.account,
      ).length
      return stuck > 0 ? `${stuck.toLocaleString()} not sent` : ''
    }
    const box = mail.mailbox
    const unread = box ? mail.unreadCounts.get(box.id) : undefined
    if (unread === undefined) return ''
    return unread > 0 ? `${unread.toLocaleString()} unread` : 'Nothing unread'
  })

  /** Each category chip's mark. `user` for Important, which is mail a
   *  person wrote to you; `more` for whatever the rules could not place. */
  const TAB_ICONS: Record<MailCategory | 'all', IconName> = {
    all: 'inbox',
    priority: 'flag',
    important: 'user',
    other: 'more',
    newsletter: 'newspaper',
    promotion: 'tag',
    notification: 'bell',
  }

  const ONLY_ICONS: Record<MailOnly, IconName> = {
    unread: 'mail',
    starred: 'star',
    attachments: 'paperclip',
  }

  /** What a follow-up row's pill means, for its title. */
  const WAITING: Record<FollowUpKind, string> = {
    reply: 'Waiting on your reply',
    nudge: 'Nobody has answered your last message',
  }

  /**
   * The number on a tab: its conversations, or with Unread on, the unread
   * ones. `null` with another toggle on, since `category_counts` does not
   * know how many of a tab's threads are starred, and a total beside a
   * narrowed list reads as how many it holds.
   */
  function tabNumber(count: { threads: number; unread: number }): number | null {
    if (mail.only.size === 0) return count.threads
    return mail.only.size === 1 && mail.only.has('unread') ? count.unread : null
  }

  /** One category's badge out of `sort_counts`' rows. */
  function categoryCountOf(id: string): { threads: number; unread: number } {
    return categoryTabCount(mail.categoryCounts, id)
  }

  /** The categories the phone's title menu offers: All, then every one in
   *  list order (the tabs and those behind More). */
  function phoneCategoryViews() {
    const choices: { id: string; label: string; icon: IconName; key: string | null }[] = [
      { id: 'all', label: 'All', icon: TAB_ICONS.all, key: null },
      ...categories.map((c) => ({
        id: c.id,
        label: c.name || 'Unnamed category',
        icon: TAB_ICONS[c.treatAs],
        key: c.id,
      })),
    ]
    return choices.map((tab) => {
      const count = categoryTabCount(mail.categoryCounts, tab.key)
      const number = tabNumber(count)
      return {
        id: tab.id,
        label: tab.label,
        icon: tab.icon,
        count: number ? compactCount(number) : undefined,
        fresh: count.unread > 0,
        on: mail.category === tab.key,
        run: () => mail.setCategory(tab.key),
      }
    })
  }

  /** The "More" menu at the end of the tab strip: every category that is
   *  not shown as a tab, with its count. */
  function moreCategoryMenu(): MenuItem[] {
    return hiddenCategories.map((category) => {
      const count = categoryCountOf(category.id)
      const number = tabNumber(count)
      return {
        label: category.name || 'Unnamed category',
        icon: TAB_ICONS[category.treatAs],
        checked: mail.category === category.id,
        hint: number ? compactCount(number) : undefined,
        run: () => mail.setCategory(category.id),
      }
    })
  }

  /** The account a list row belongs to, as compactly as it can be named. */
  function accountLabel(id: AccountId): string {
    const account = accounts.account(id)
    return account ? account.displayName || account.address : ''
  }

  /**
   * The one account the list column is about, or `null` for every one --
   * an "All accounts" row, or nothing open yet. What Sync now syncs and
   * what Quick cleanup looks through. The Scheduled list is one account's,
   * and is checked first: `selectedMailbox` stays set underneath it.
   */
  const scopeAccount = $derived<AccountId | null>(
    mail.sendsView
      ? mail.sendsView.account
      : mail.mailbox && !unifiedView
        ? mail.mailbox.accountId
        : null,
  )
  const syncScope = $derived<AccountId[]>(
    scopeAccount ? [scopeAccount] : mailAccounts.map((a) => a.id),
  )

  /** A "Sync now" under way for the accounts this list is about -- only one
   *  somebody asked for: the routine pass every minute or so goes on out of
   *  sight, and a button turning by itself reads as something wrong. */
  const syncing = $derived(mail.syncRequested || syncScope.some((id) => mail.userSyncing.has(id)))
  /** What the Sync row of the ⋯ menu says beside its name. */
  const syncHint = $derived.by(() => {
    if (syncing) return undefined
    const at = newestSyncedAt(syncScope, mail.syncStatus, accounts.list)
    return at ? `last synced ${relativeTime(at)}` : undefined
  })

  // A slow status read for as long as Mail is on screen, so the "last
  // synced" in Sync now's title stays true while nothing is syncing --
  // `MailNav`'s own two-second poll only runs while something is. Not while
  // the window is hidden, where nobody reads the title.
  $effect(() => {
    const timer = setInterval(() => {
      if (document.visibilityState !== 'hidden') void mail.refreshSyncStatus()
    }, 30_000)
    return () => clearInterval(timer)
  })

  let cleaning = $state(false)
  /** What kind of mail Quick cleanup opens on: everything, or -- from a
   *  Newsletters category's bar -- that category's (`'own:<id>'`). */
  let cleaningKind = $state<string | undefined>(undefined)

  /** Open Quick cleanup, on one kind of mail or on all of it. */
  function openCleanup(kind?: string) {
    cleaningKind = kind
    cleaning = true
  }

  /** Where the Newsletters tab's bar remembers being put away, per device. */
  const NEWSLETTER_BAR_KEY = 'jatayu.mail.newsletterBarHidden'
  function readBarHidden(): boolean {
    try {
      return localStorage.getItem(NEWSLETTER_BAR_KEY) === '1'
    } catch {
      return false
    }
  }
  let newsletterBarHidden = $state(readBarHidden())
  const NEWSLETTER_TIP =
    "Too many newsletters? Unsubscribe from their senders all at once. Some aren't newsletters? Select them and choose Not newsletters."
  function hideNewsletterBar() {
    newsletterBarHidden = true
    try {
      localStorage.setItem(NEWSLETTER_BAR_KEY, '1')
    } catch {
      // Storage refused (a private window): put away for this visit only.
    }
  }

  /** What the platform calls the key Ctrl+click is held with. */
  const modKey = userAgentMac ? '⌘' : 'Ctrl'

  /** Is the list column currently the Snoozed view -- the one place a row's
   *  own date column means "comes back" rather than "last arrived", and the
   *  one place "Unsnooze" belongs in a row's own menu (an ordinary mailbox
   *  never lists a currently-snoozed thread at all, per `mail.refresh`'s own
   *  `snoozed` filter). */
  const inSnoozedView = $derived(isSnoozedMailbox(mail.mailbox))

  /** The follow-ups drawn over an Inbox's own rows, for the tab and toggles
   *  on -- nothing for any other list, search included: see
   *  `mail.followUpRows`. */
  const followUpRows = $derived(mail.followUpRows)
  const waitingRows = $derived(waitingOnYou(followUpRows))
  const topCount = $derived(waitingRows.length + followUpRows.nudge.length)

  /** The list column's own rows, headings interleaved, an Inbox's follow-ups
   *  in sections of their own above the dates -- never grouped in the
   *  Snoozed view, whose rows already read "comes back", not "arrived",
   *  which `dateSection`'s own headings have nothing to say about. */
  const listRows = $derived<ListRow[]>(
    inSnoozedView
      ? mail.threads.map((thread) => ({ type: 'thread', thread }))
      : withFollowUpSections(followUpRows, mail.threads, (t) => t.lastDate),
  )
  /** Nothing to draw at all: no rows of the mailbox's own, and nothing
   *  waiting at the top -- which a tab with no mail of its own can still
   *  have, in a nudge. */
  const listEmpty = $derived(mail.threads.length === 0 && topCount === 0)
  const searchRows = $derived<ListRow[]>(withDateSections(mail.searchResults, (t) => t.lastDate))

  /**
   * Why follow-ups cannot run for the list on screen, or `null`: an Inbox
   * (the one `followUpScope` is asked for, so not a search, not Snoozed, not
   * a list of sends) with follow-ups switched on that nothing is looking
   * for -- no model to ask, or this account (every account, under All
   * inboxes) not set up for it. Running and finding nothing is not this: the
   * empty top of the list is then the answer. `sorting.view` is read with
   * `load`, so there is nothing until it has been.
   */
  const followUpsStalled = $derived.by(() => {
    if (mail.sendsView || mail.searchQuery.trim()) return null
    // Follow-ups on the list say for themselves that something is running;
    // a notice above them saying nothing is would only argue with them.
    if (topCount > 0) return null
    const scope = followUpScope(mail.mailbox)
    if (!scope) return null
    const on = sorting.sorting?.followUp?.on !== false
    return followUpStall(sorting.followUps, on, scope.account)
  })
  /** The same, unless the person hid the notice for this very reason -- a
   *  different one shows it again. */
  const followUpsNotice = $derived(
    followUpsStalled !== null && !sorting.stallDismissed(followUpsStalled)
      ? followUpsStalled
      : null,
  )

  // The notice is as true as the last read of the status, which nothing else
  // here repeats: so look again every minute while there is one to be wrong,
  // and as Settings closes, which is where it is put right.
  $effect(() => {
    if (followUpsStalled === null) return
    const timer = setInterval(() => void sorting.refresh(), 60_000)
    return () => clearInterval(timer)
  })
  let settingsWasOpen = false
  $effect(() => {
    const open = panels.settings !== null
    if (settingsWasOpen && !open) {
      void sorting.refresh().then(() => mail.refresh({ followUps: false }))
    }
    settingsWasOpen = open
  })

  function rowKey(row: ListRow): string {
    return row.type === 'header' ? `header:${row.key}` : row.thread.id
  }

  /** A thread row's thread. Spelled out rather than read as `row.thread`
   *  under the template's `{:else}`: the type-aware lint cannot carry the
   *  `row.type === 'header'` narrowing into an `{:else}` branch, and reads
   *  every field of an un-narrowed `row.thread` as an unsafe `any`. */
  function threadOf(row: Extract<ListRow, { type: 'thread' }>): Thread {
    return row.thread
  }

  /** Which follow-up section a thread row is drawn in, if it is in one --
   *  spelled out for the same reason `threadOf` is. */
  function followUpOf(row: Extract<ListRow, { type: 'thread' }>): FollowUpKind | null {
    return row.followUp ?? null
  }

  /** Whether a thread row is an invitation row. */
  function inviteOf(row: Extract<ListRow, { type: 'thread' }>): boolean {
    return row.invite === true
  }

  /** Which tinted band a row belongs to: the one "Waiting on you" band
   *  holding replies and invitations, or none. */
  function bandOf(row: ListRow): 'waiting' | null {
    if (row.type === 'header') return row.key === 'followups:waiting' ? 'waiting' : null
    if (row.invite || row.followUp === 'reply') return 'waiting'
    return null
  }

  /** Whether the band ends at this row, so it can round off its bottom. */
  function bandEndsAt(index: number, band: 'waiting' | null): boolean {
    if (!band) return false
    const next = listRows[index + 1]
    return !next || bandOf(next) !== band
  }

  function answerInvite(t: Thread, response: 'accepted' | 'tentative' | 'declined') {
    const invite = t.invite
    if (!invite) return
    void mail.respondToInvite(invite.message, response)
  }

  /** (p) TODO: only the inbox has a split to tab through -- see
   *  `docs/plans/mail.md`'s "Split inbox". Every other mailbox (Sent,
   *  Archive, a label) shows everything in it, uncategorised or not. */
  const showTabs = $derived(mail.mailbox?.role === 'inbox' && !screener.open)
  const categories = $derived(sorting.sorting?.categories ?? [])
  const activeCategory = $derived(
    mail.category ? (categories.find((c) => c.id === mail.category) ?? null) : null,
  )
  const visibleTabs = $derived(tabCategories(categories))
  const hiddenCategories = $derived(moreCategories(categories))

  /** The newsletters category's tip: over a category that works like
   *  newsletters, not over a search, and not once it has been put away on
   *  this device. */
  const newsletterTipShown = $derived(
    showTabs &&
      activeCategory?.treatAs === 'newsletter' &&
      !mail.searchQuery.trim() &&
      !newsletterBarHidden,
  )

  const openAccount = $derived(
    mail.openThread ? accounts.account(mail.openThread.thread.accountId) : undefined,
  )

  /** The lines worth showing under the open thread's subject -- non-person
   *  origins and failures, per `recentActionLine`'s own rule; oldest of the
   *  handful the backend sends last, so the most recent reads first. */
  const recentActionLines = $derived(
    (mail.openThread?.recentActions ?? [])
      .map(recentActionLine)
      .filter((l): l is string => l !== null),
  )
  /** (p) TODO: `summarize_thread` stays out of reach until the account's
   *  own `mailAi.summaries` switch is on -- see `mail-api.ts`'s TODO(p). */
  const canSummarize = $derived(openAccount?.mailAi?.summaries === true)
  /** Listening is gated as summaries are -- the same mail goes to the same
   *  model -- and needs a speaker on this computer. */
  const canListen = $derived(canSummarize && listening.available)
  /** Whether the open thread is the one being read aloud now. */
  const listeningToOpen = $derived(
    mail.openThread
      ? listening.isReading({ type: 'mailThread', threadId: mail.openThread.thread.id })
      : false,
  )

  /** Start reading the open thread, or stop doing so when it already is. */
  function toggleListen() {
    const thread = mail.openThread?.thread
    if (!thread) return
    if (listeningToOpen) listening.stop()
    else
      void listening.start(
        { type: 'mailThread', threadId: thread.id },
        thread.subject || '(no subject)',
      )
  }
  /** The open thread's drafts, but the one being written below, which is the
   *  composer itself rather than a card -- including an autosaved copy that
   *  came back as a card, or as a message, of its own. */
  const draftCards = $derived(
    draftsShownInThread(mail.openThread?.drafts ?? [], mail.composing?.id),
  )
  const threadMessages = $derived(
    messagesShownInThread(mail.openThread?.messages ?? [], mail.composing?.id),
  )

  function categoryMoveItems(ids: ThreadId[], current: string | null): MenuItem[] {
    return categories.map((category) => ({
      label: category.name || 'Unnamed category',
      icon: TAB_ICONS[category.treatAs],
      checked: current === category.id,
      run: () => void refile(ids, category),
    }))
  }

  /** The categories a "Not a newsletter" offers: those that do not work like
   *  Newsletter, Promotions first -- a shop's marketing is what is most
   *  often taken for one -- then the rest in list order. */
  function notNewsletterItems(ids: ThreadId[], prefix = ''): MenuItem[] {
    const allowed = categories.filter((c) => c.treatAs !== 'newsletter')
    const ordered = [
      ...allowed.filter((c) => c.treatAs === 'promotion'),
      ...allowed.filter((c) => c.treatAs !== 'promotion'),
    ]
    return ordered.map((category) => ({
      label: `${prefix}${category.name || 'Unnamed category'}`,
      icon: TAB_ICONS[category.treatAs],
      run: () => void refile(ids, category),
    }))
  }

  /** The one sender all `ids` share, when they do and it is not the person's
   *  own -- what "Always for {sender}" in the toast names. */
  function senderForIds(ids: readonly ThreadId[]): MailAddress | null {
    const byId = new Map<string, Thread>()
    for (const t of mail.threads) byId.set(t.id, t)
    for (const t of [
      ...mail.followUpRows.reply,
      ...(mail.followUpRows.invite ?? []),
      ...mail.followUpRows.nudge,
    ]) {
      byId.set(t.id, t)
    }
    if (mail.openThread) byId.set(mail.openThread.thread.id, mail.openThread.thread)
    let who: MailAddress | null = null
    for (const id of new Set(ids)) {
      const t = byId.get(id)
      if (!t) return null
      const sender = removeSenderFor(t)
      if (!sender) return null
      const email = sender.email.toLowerCase()
      if (who && who.email.toLowerCase() !== email) return null
      who = sender
    }
    return who
  }

  async function alwaysFor(ids: readonly ThreadId[], category: SortCategory, sender: MailAddress) {
    if (!(await mail.fileThreads(ids, category.id, 'sender'))) return
    notify.success(
      `New mail from ${sender.name || sender.email} goes to ${category.name || 'that category'}`,
      { key: 'mail-refile' },
    )
  }

  /**
   * File threads under one of the person's own categories, and say so. The
   * toast offers to make it a standing rule for that sender too
   * (`file_threads` scope `sender`).
   */
  async function refile(ids: ThreadId[], category: SortCategory) {
    const count = new Set(ids).size
    const sender = senderForIds(ids)
    if (!(await mail.moveToCategory(ids, category.id))) return
    const name = category.name || 'that category'
    notify.success(
      count === 1 ? `Moved to ${name}` : `Moved ${plural(count, 'conversation')} to ${name}`,
      {
        key: 'mail-refile',
        ...(sender
          ? {
              action: {
                label: `Always for ${sender.name || sender.email}`,
                run: () => void alwaysFor(ids, category, sender),
              },
            }
          : {}),
      },
    )
  }

  function moveMailboxItems(ids: ThreadId[], accountId: string): MenuItem[] {
    return mail.mailboxes
      .filter((m) => m.accountId === accountId && m.role !== 'other')
      .map((box: Mailbox) => ({
        label: mailboxDisplayName(box),
        run: () => void mail.moveManyTo(ids, box.id),
      }))
  }

  /**
   * Who "Always priority from …" would mean, for this row's own menu: the
   * last participant who is not one of the account's own addresses --
   * `Thread.participants` carries no per-message order the way
   * `set_thread_category`'s own "the thread's last message's sender" reads,
   * but a thread grows this array in the order a new voice first joins it,
   * so the last one standing once this account's own addresses are read out
   * is, in the ordinary two-person case, exactly that sender. `null` when
   * every participant is this account's own -- a thread with nobody else in
   * it, which the VIP rule has nothing to point at.
   */
  function vipSenderFor(t: Thread): MailAddress | null {
    const mine = accounts.ownAddresses(t.accountId)
    const other = [...t.participants].reverse().find((p) => !mine.has(p.email.toLowerCase()))
    return other ?? t.participants.at(-1) ?? null
  }

  /** The sender a row's "Remove all" names: who `vipSenderFor` finds, unless
   *  that is one of the account's own addresses (there is nobody else to
   *  remove). */
  function removeSenderFor(t: Thread): MailAddress | null {
    const who = vipSenderFor(t)
    if (!who) return null
    if (accounts.ownAddresses(t.accountId).has(who.email.toLowerCase())) return null
    return who
  }

  let removeAllAsk = $state<{ senders: SenderRef[]; withUnsubscribe: boolean } | null>(null)

  function openRemoveAll(senders: SenderRef[], withUnsubscribe: boolean) {
    if (senders.length === 0) return
    removeAllAsk = { senders, withUnsubscribe }
  }

  /** The two "Remove all" rows for a menu: the plain move to Trash, and --
   *  where Unsubscribe… is offered for this list -- the same with asking the
   *  sender to stop. A sender named on two accounts is still one name. */
  function removeAllItems(senders: { ref: SenderRef; name: string }[]): (MenuItem | false)[] {
    if (senders.length === 0) return []
    const names = new Set(senders.map((s) => s.ref.email.toLowerCase()))
    const [only] = senders
    const who =
      names.size === 1 && only ? only.name || only.ref.email : plural(names.size, 'sender')
    const refs = senders.map((s) => s.ref)
    return [
      {
        label: `Remove all from ${who}…`,
        icon: 'trash',
        danger: true,
        run: () => openRemoveAll(refs, false),
      },
      unsubscribable && {
        label: `Remove all from ${who} and unsubscribe…`,
        icon: 'mail-x',
        danger: true,
        run: () => openRemoveAll(refs, true),
      },
    ]
  }

  /** The "Remove all" rows for one message's sender, for the open thread's
   *  sender menu. Empty when it is one of the account's own addresses. */
  function senderRemoveItems(message: MailMessageDetail): MenuItem[] {
    if (accounts.ownAddresses(message.accountId).has(message.from.email.toLowerCase())) return []
    return removeAllItems([
      {
        ref: { account: message.accountId, email: message.from.email },
        name: message.from.name || message.from.email,
      },
    ]).filter((item): item is MenuItem => !!item)
  }

  /** A row's date column. Snoozed rows have no heading to name the day, and say
   *  when they come back. */
  function rowDate(t: Thread): string {
    if (!inSnoozedView) return threadRowDate(t.lastDate)
    return t.snoozedUntil ? snoozedUntilLabel(t.snoozedUntil) : threadListDate(t.lastDate)
  }

  function rowMenu(t: Thread): MenuItem[] {
    const vip = vipSenderFor(t)
    const removeWho = removeSenderFor(t)
    return tidyMenu([
      { label: 'Open', icon: 'inbox', run: () => void mail.openThreadById(t.id) },
      // No Ctrl-click on a phone: a long press picks the first, and a tap
      // picks each one after it -- see `clickRow`.
      phone.on && { label: 'Select', icon: 'check', run: () => mail.toggleChecked(t.id) },
      // First after Open on a follow-up: being done with what it is waiting
      // on is the one thing its place at the top asks of somebody.
      t.followUp && {
        label: 'Not needed',
        icon: 'tick',
        run: () => void mail.dismissFollowUp(t.id),
      },
      {
        label: t.unreadCount > 0 ? 'Mark read' : 'Mark unread',
        icon: 'check',
        run: () => void (t.unreadCount > 0 ? mail.markRead(t.id) : mail.markUnread(t.id)),
      },
      { label: t.starred ? 'Unstar' : 'Star', icon: 'star', run: () => void mail.toggleStar(t.id) },
      {
        label: t.category === 'priority' ? 'Remove from priority' : 'Mark as priority',
        icon: 'flag',
        run: () => void mail.setPriority(t.id, t.category !== 'priority'),
      },
      vip && {
        label: `Always priority from ${vip.name || vip.email}`,
        icon: 'flag',
        run: () => void mail.setCategoryFor(t.id, 'priority'),
      },
      inSnoozedView
        ? { label: 'Unsnooze', icon: 'clock', run: () => void mail.unsnooze(t.id) }
        : { label: 'Snooze…', icon: 'clock', run: () => (mail.wantsSnooze = [t.id]) },
      { label: 'Label…', icon: 'tag', run: () => (mail.wantsLabel = [t.id]) },
      { label: 'Move to…', icon: 'layers', items: moveMailboxItems([t.id], t.accountId) },
      {
        label: 'Move to category',
        icon: 'inbox',
        items: categoryMoveItems([t.id], threadCategoryId(t, categories)),
      },
      t.category === 'newsletter' && {
        label: 'Not a newsletter',
        icon: 'newspaper',
        items: notNewsletterItems([t.id]),
      },
      SEP,
      unsubscribable && {
        label: 'Unsubscribe…',
        icon: 'mail-x',
        run: () => (mail.wantsUnsubscribe = [t.id]),
      },
      ...removeAllItems(
        removeWho
          ? [
              {
                ref: { account: t.accountId, email: removeWho.email },
                name: removeWho.name || removeWho.email,
              },
            ]
          : [],
      ),
      { label: 'Archive', icon: 'layers', run: () => void mail.archive(t.id) },
      ...deleteItems([t.id]),
    ])
  }

  // ── Swipes and pulling to refresh, on a phone ────────────────────────

  const later = (ms: number) => new Promise((done) => setTimeout(done, ms))

  /**
   * What pulling the list down does: what "Sync now" does for the accounts in
   * view, and the promise ends when their passes have. A search is run again,
   * and Scheduled and the Outbox are read again, since neither has a server to
   * ask. `syncAll` answers before the pass is over, so this waits on status.
   */
  async function pullList() {
    if (mail.searchQuery.trim()) {
      mail.setSearchQuery(mail.searchQuery)
      while (mail.searching) await later(200)
      return
    }
    const sends = mail.sendsView
    if (sends) {
      await (sends.list === 'scheduled' ? mail.refreshScheduled() : mail.refreshOutbox())
      return
    }
    await mail.syncAll(syncScope.length > 0 ? syncScope : undefined)
    // The first read is the one `syncAll` has made already.
    for (let i = 0; i < 40 && syncScope.some((id) => mail.userSyncing.has(id)); i++) {
      await later(1500)
      await mail.refreshSyncStatus()
    }
  }

  /** Only the unread are listed: marking one read takes it out. */
  const listsOnlyUnread = $derived(mail.only.size === 1 && mail.only.has('unread'))

  /**
   * What swiping a row to the right does: read or unread, then snooze.
   * Nothing for Sent and Drafts, which hold what the person wrote. The same
   * are in the row's menu.
   */
  function swipeRight(t: Thread): SwipeAction[] {
    const role = mail.searchQuery.trim() ? null : mail.mailbox?.role
    if (role === 'sent' || role === 'drafts') return []
    const unread = t.unreadCount > 0
    const first: SwipeAction = unread
      ? {
          label: 'Read',
          icon: 'check',
          color: 'var(--info)',
          goes: listsOnlyUnread,
          run: () => mail.markRead(t.id),
        }
      : {
          label: 'Unread',
          icon: 'mail',
          color: 'var(--info)',
          run: () => mail.markUnread(t.id),
        }
    const second: SwipeAction = inSnoozedView
      ? {
          label: 'Unsnooze',
          icon: 'clock',
          color: 'var(--warning)',
          goes: true,
          run: () => mail.unsnooze(t.id),
        }
      : {
          label: 'Snooze',
          icon: 'clock',
          color: 'var(--warning)',
          run: () => (mail.wantsSnooze = [t.id]),
        }
    return [first, second]
  }

  /**
   * What swiping to the left does: archive, then trash. Where the list is
   * already the archive there is no archive; in Trash and Junk only the
   * archive is left, since "Delete forever" asks first and so is not a
   * swipe. A draft can only be trashed.
   */
  function swipeLeft(t: Thread): SwipeAction[] {
    const role = mail.searchQuery.trim() ? null : mail.mailbox?.role
    const archive: SwipeAction = {
      label: 'Archive',
      icon: 'archive',
      color: 'var(--success)',
      goes: true,
      run: () => mail.archive(t.id),
    }
    const trash: SwipeAction = {
      label: 'Trash',
      icon: 'trash',
      color: 'var(--danger)',
      goes: true,
      run: () => mail.trash(t.id),
    }
    if (mail.emptiableRole) return [archive]
    if (role === 'drafts' || role === 'archive') return [trash]
    return [archive, trash]
  }

  /** Is there anybody else's mail to unsubscribe from in this list? Not in
   *  Sent or Drafts, whose threads are the person's own words. */
  const unsubscribable = $derived(mail.mailbox?.role !== 'sent' && mail.mailbox?.role !== 'drafts')

  /**
   * The end of a row's menu and the bulk one: to Trash, and -- in Trash or
   * Spam -- for good. Trash itself offers only the second, since trashing
   * what is already there changes nothing.
   */
  function deleteItems(ids: ThreadId[]): (MenuItem | false)[] {
    const role = mail.emptiableRole
    const box = mail.mailbox
    return [
      role !== 'trash' && {
        label: 'Trash',
        icon: 'trash',
        danger: true,
        run: () => void mail.trashMany(ids),
      },
      role !== null &&
        !!box && {
          label: 'Delete forever…',
          icon: 'trash',
          danger: true,
          run: () => (mail.wantsForever = { ids, mailbox: box }),
        },
    ]
  }

  function confirmForever() {
    // Copied out before clearing: the dialog's own reading of it is reactive.
    const ask = mail.wantsForever
    mail.wantsForever = null
    if (ask) void mail.deleteForeverMany(ask.ids, ask.mailbox)
  }

  /** "every account's Trash", or the one account's address it is in. */
  function emptyScope(box: Mailbox): string {
    if (isUnifiedMailbox(box)) return `every account's ${mailboxDisplayName(box)}`
    const address = accounts.account(box.accountId)?.address
    return address ? `${mailboxDisplayName(box)} for ${address}` : mailboxDisplayName(box)
  }

  async function confirmEmpty() {
    const box = mail.wantsEmpty
    mail.wantsEmpty = null
    if (!box) return
    const count = await mail.emptyMailbox(box)
    if (count === null) return
    const name = mailboxDisplayName(box)
    if (count === 0) notify.success(`${name} was already empty`)
    else notify.success(`Deleted ${plural(count, 'conversation')} for good`, { body: name })
  }

  /** The picked threads, in list order -- see `mail.checked`. The follow-ups
   *  at the top count: a nudge is in no other list to be found in. */
  const pickedThreads = $derived(mail.shownThreads.filter((t) => mail.checked.has(t.id)))

  /** The senders of the picked rows that "Remove all" can act on, each once. */
  const pickedRemoveSenders = $derived.by(() => {
    const byKey = new Map<string, { ref: SenderRef; name: string }>()
    for (const t of pickedThreads) {
      const who = removeSenderFor(t)
      if (!who) continue
      const key = `${t.accountId}\n${who.email.toLowerCase()}`
      if (byKey.has(key)) continue
      byKey.set(key, {
        ref: { account: t.accountId, email: who.email },
        name: who.name || who.email,
      })
    }
    return [...byKey.values()]
  })

  /** Everything the bulk pane and a picked row's own menu offer, for every
   *  picked thread at once. Move to… only lists one account's folders, so
   *  it is left out when the picked threads span two accounts. */
  function bulkMenu(): MenuItem[] {
    const ids = mail.targets
    const accounts = new Set(pickedThreads.map((t) => t.accountId))
    const anyUnread = pickedThreads.some((t) => t.unreadCount > 0)
    const allStarred = pickedThreads.every((t) => t.starred)
    const allPriority = pickedThreads.every((t) => t.category === 'priority')
    return tidyMenu([
      {
        label: anyUnread ? 'Mark read' : 'Mark unread',
        icon: 'check',
        run: () => void (anyUnread ? mail.markReadMany(ids) : mail.markUnreadMany(ids)),
      },
      {
        label: allStarred ? 'Unstar' : 'Star',
        icon: 'star',
        run: () => void mail.toggleStarMany(ids),
      },
      {
        label: allPriority ? 'Remove from priority' : 'Mark as priority',
        icon: 'flag',
        run: () => void mail.setPriorityMany(ids, !allPriority),
      },
      inSnoozedView
        ? { label: 'Unsnooze', icon: 'clock', run: () => void mail.unsnoozeMany(ids) }
        : { label: 'Snooze…', icon: 'clock', run: () => (mail.wantsSnooze = ids) },
      { label: 'Label…', icon: 'tag', run: () => (mail.wantsLabel = ids) },
      accounts.size === 1 && {
        label: 'Move to…',
        icon: 'layers',
        items: moveMailboxItems(ids, [...accounts][0]!),
      },
      { label: 'Move to category', icon: 'inbox', items: categoryMoveItems(ids, null) },
      pickedNewsletters && {
        label: 'Not newsletters',
        icon: 'newspaper',
        items: notNewsletterItems(ids),
      },
      SEP,
      unsubscribable && {
        label: 'Unsubscribe…',
        icon: 'mail-x',
        run: () => (mail.wantsUnsubscribe = ids),
      },
      ...removeAllItems(pickedRemoveSenders),
      { label: 'Archive', icon: 'layers', run: () => void mail.archiveMany(ids) },
      ...deleteItems(ids),
    ])
  }

  /** Are the picked threads newsletters -- the Newsletters tab's, or every
   *  one of them anywhere else? What offers "Not newsletters" for them. */
  const pickedNewsletters = $derived(
    (showTabs && activeCategory?.treatAs === 'newsletter' && !mail.searchQuery.trim()) ||
      (pickedThreads.length > 0 && pickedThreads.every((t) => t.category === 'newsletter')),
  )
  /** Is any picked thread the kind of mail one unsubscribes from? Then the
   *  bulk bar offers it as a button, not only under More. */
  const pickedBulkMail = $derived(pickedThreads.some((t) => isBulkCategory(t.category)))

  /** A row's own menu -- the bulk one when it is one of several picked. */
  function menuFor(t: Thread): MenuItem[] {
    return mail.checked.has(t.id) && mail.checked.size > 1 ? bulkMenu() : rowMenu(t)
  }

  /** A row clicked: Shift and Ctrl/Cmd pick, a plain click opens -- see
   *  `mail.clickThread`. */
  function clickRow(e: MouseEvent, id: ThreadId) {
    if (phone.on) {
      // With some picked, a tap picks or puts back; with none, it opens --
      // and the open thread is on screen at once, before it has loaded.
      if (mail.checked.size > 0) {
        mail.toggleChecked(id)
        return
      }
      opening = id
    }
    mail.clickThread(id, { shift: e.shiftKey, toggle: e.ctrlKey || e.metaKey })
  }

  /** Shift+click would otherwise also select the text of every row between
   *  the two -- the browser's own range selection, not ours. */
  function noTextRange(e: MouseEvent) {
    if (e.shiftKey) e.preventDefault()
  }

  /** Scrolls an inline reply into view the moment it mounts -- it draws
   *  itself right after the thread's own messages, which may already be
   *  scrolled well past the fold by the time a reply opens under them.
   *  Paired with `{#key mail.composeKey}` in the template, so opening a
   *  *second* reply into the same thread (send, then reply again) remounts
   *  the element and this runs again, rather than firing only once per
   *  thread. */
  function scrollIntoViewOnMount(el: HTMLElement) {
    // A phone's reply is a screen of its own, not something under the thread.
    if (phone.on) return
    el.scrollIntoView({ behavior: 'smooth', block: 'nearest' })
  }

  function snooze(at: Date) {
    const ids = mail.wantsSnooze
    mail.wantsSnooze = null
    if (ids) void mail.snoozeMany(ids, at)
  }

  function applyLabel(labelName: string) {
    const ids = mail.wantsLabel
    mail.wantsLabel = null
    if (ids) void mail.labelMany(ids, labelName)
  }

  // ── Unsubscribing ────────────────────────────────────────────────────
  //
  // Always asked first, since it writes to somebody in the person's name and
  // cannot be taken back: one conversation's sender, with what their mail
  // offers said in words (`offerDetail`), or the senders of several. The
  // question is raised from the toolbar here, or through
  // `mail.wantsUnsubscribe` by a row's menu, the bulk bar and Mod+U.

  /** The question on screen: one sender, from what their mail offers, or the
   *  senders of several conversations -- counted, and named when they turn
   *  out to be one. */
  type UnsubscribeAsk =
    | { kind: 'one'; ids: ThreadId[]; offer: UnsubscribeOffer }
    | { kind: 'many'; ids: ThreadId[]; senders: number; name: string | null }
  let unsubscribeAsk = $state.raw<UnsubscribeAsk | null>(null)
  /** What is left once it is done -- pages to open, senders it could not
   *  reach -- for `UnsubscribeResults`. */
  let unsubscribeLeft = $state.raw<readonly UnsubscribeOutcome[] | null>(null)

  // Taken off the store at once, so the same request is never asked twice,
  // and turned into the question here.
  $effect(() => {
    const ids = mail.wantsUnsubscribe
    if (ids === null) return
    untrack(() => {
      mail.wantsUnsubscribe = null
      void askToUnsubscribe(ids)
    })
  })

  /**
   * Who sent these conversations, as far as their rows tell: each thread's
   * sender is the last voice in it that is not the account's own, as for
   * "Always priority from…". A thread with no row on screen counts as a
   * sender of its own -- more said than fewer.
   */
  function sendersOf(ids: readonly ThreadId[]): { senders: number; name: string | null } {
    const rows = new Map(mail.shownThreads.map((t): [ThreadId, Thread] => [t.id, t]))
    const named = new Map<string, MailAddress>()
    let unknown = 0
    for (const id of ids) {
      const row = rows.get(id)
      const who = row ? vipSenderFor(row) : null
      if (!row || !who) unknown += 1
      else named.set(`${row.accountId}\n${who.email.toLowerCase()}`, who)
    }
    const [only] = named.values()
    const senders = named.size + unknown
    return { senders, name: senders === 1 && only ? only.name || only.email : null }
  }

  /** Raise the question for `ids`: what one conversation's sender offers,
   *  read from their mail first, or the many-senders one. */
  async function askToUnsubscribe(ids: readonly ThreadId[]) {
    const unique = [...new Set(ids)]
    const [only] = unique
    if (only === undefined) return
    if (unique.length > 1) {
      unsubscribeAsk = { kind: 'many', ids: unique, ...sendersOf(unique) }
      return
    }
    let offer = mail.openThread?.thread.id === only ? mail.openOffer : null
    if (!offer) {
      try {
        offer = await mailApi.unsubscribeOffer(only)
      } catch (e) {
        await handle(e)
        return
      }
    }
    if (!offer) {
      notify.info('This conversation names no way to unsubscribe.', { key: 'mail-unsubscribe' })
      return
    }
    unsubscribeAsk = { kind: 'one', ids: [only], offer }
  }

  /** The toolbar's Unsubscribe: the open thread's own offer, already read. */
  function unsubscribeOpen(id: ThreadId, offer: UnsubscribeOffer) {
    unsubscribeAsk = { kind: 'one', ids: [id], offer }
  }

  /** The question's words and answers, for `ChoiceDialog`. The narrower
   *  answer first, the one that also archives after it, as that dialog
   *  stacks them. */
  const unsubscribeDialog = $derived.by(() => {
    const ask = unsubscribeAsk
    if (!ask) return null
    if (ask.kind === 'one') {
      const { ids, offer } = ask
      const who = offer.name || offer.email
      const web = offer.via === 'web'
      return {
        title: offer.askedAt ? `Unsubscribe from ${who} again?` : `Unsubscribe from ${who}?`,
        detail: [askedLine(offer.askedAt), offerDetail(offer)].filter(Boolean).join('. '),
        options: [
          {
            label: web ? 'Open their page' : unsubscribeLabel(offer.via),
            run: () => void unsubscribeOne(ids, offer, false),
          },
          {
            label: web ? 'Open their page and archive' : 'Unsubscribe and archive',
            run: () => void unsubscribeOne(ids, offer, true),
          },
        ],
      }
    }
    const { ids, senders, name } = ask
    return {
      title: name
        ? `Unsubscribe from ${name}?`
        : `Unsubscribe from the senders of ${plural(ids.length, 'conversation')}?`,
      detail: manyDetail(senders),
      options: [
        { label: 'Unsubscribe only', run: () => void unsubscribeMany(ids, false) },
        { label: 'Unsubscribe and archive', run: () => void unsubscribeMany(ids, true) },
      ],
    }
  })

  /**
   * One sender, as their offer said. A page is opened in the browser as the
   * answer promised -- shown to copy when the browser will not take it --
   * and anything else is said in a toast, with what is left to do after.
   */
  async function unsubscribeOne(ids: ThreadId[], offer: UnsubscribeOffer, archive: boolean) {
    unsubscribeAsk = null
    const who = offer.name || offer.email
    const pending =
      offer.via === 'web'
        ? null
        : notify.info(`Unsubscribing from ${who}…`, { key: 'mail-unsubscribe', timeout: null })
    const outcomes = await mail.unsubscribeThreads(ids, { archive, senders: [offer.email] })
    if (pending !== null) notify.dismiss(pending)
    const [page] = outcomes
    // Opened straight away only when a page was the way out the question
    // named. After a refused one-click request it is listed instead: the
    // question said nothing would open.
    const promised = offer.via === 'web'
    if (promised && outcomes.length === 1 && page && !page.done && page.url) {
      if (await openExternal(page.url)) {
        notify.info('Their page is open in your browser', {
          key: 'mail-unsubscribe',
          body: 'Finish unsubscribing there.',
        })
      } else {
        unsubscribeLeft = [page]
      }
      return
    }
    report(outcomes)
  }

  /** The senders of several conversations at once, then what came of it. */
  /** The conversations the last press over several senders asked from, so a
   *  sender whose email waited can be sent theirs from the results. */
  let unsubscribeAskedFrom: ThreadId[] = []

  /** One sender's unsubscribe email, pressed for on its own. */
  async function sendUnsubscribe(o: UnsubscribeOutcome): Promise<UnsubscribeOutcome | null> {
    const [result] = await mail.unsubscribeThreads(unsubscribeAskedFrom, { senders: [o.email] })
    return result ?? null
  }

  async function unsubscribeMany(ids: ThreadId[], archive: boolean) {
    unsubscribeAskedFrom = ids
    unsubscribeAsk = null
    const pending = notify.info('Unsubscribing…', { key: 'mail-unsubscribe', timeout: null })
    const outcomes = await mail.unsubscribeThreads(ids, { archive })
    notify.dismiss(pending)
    // Done with, so let go -- unless the ask failed, when the same pick is
    // there to try again.
    if (outcomes.length > 0) mail.clearChecked()
    report(outcomes)
  }

  /** How it went, in a toast, and what is left in a sheet. Nothing when the
   *  ask itself failed: that has been said already. */
  function report(outcomes: readonly UnsubscribeOutcome[]) {
    if (outcomes.length === 0) return
    const { title, body, ok } = summarize(outcomes)
    const opts = { key: 'mail-unsubscribe', body }
    if (ok) notify.success(title, opts)
    else notify.warn(title, opts)
    if (needsAttention(outcomes)) unsubscribeLeft = outcomes
  }

  /** On a phone: is the mail home the detail screen in front of the list? */
  let phoneHome = $state(false)
  // Picking another mailbox puts the list back first.
  let lastMailbox = untrack(() => mail.selectedMailbox)
  $effect(() => {
    const box = mail.selectedMailbox
    if (box !== lastMailbox) {
      lastMailbox = box
      phoneHome = false
    }
  })

  /** Beside the list, the mail home shows when nothing is open or picked --
   *  the list keeps its usual width and the pane is never left empty. */
  const homeShown = $derived(
    !phone.on &&
      mail.composing === null &&
      mail.checked.size === 0 &&
      mail.selectedThread === null &&
      mail.openThread === null,
  )
  const phoneHomeShown = $derived(
    phone.on &&
      phoneHome &&
      mail.composing === null &&
      mail.checked.size === 0 &&
      mail.selectedThread === null &&
      mail.openThread === null,
  )

  /** Is the reading pane there at all? A thread, a message being written, or
   *  the mail home with nothing open. With threads picked -- whose actions
   *  are a bar over the list instead -- the list takes the whole width. */
  const paneOpen = $derived(
    (mail.composing !== null && !mail.composeInline) ||
      (mail.checked.size === 0 && mail.openThread !== null) ||
      homeShown,
  )

  // ── On a phone ───────────────────────────────────────────────────────
  //
  // There is room for the list or for what was opened from it, never both:
  // see `details` in `lib/phone.svelte.ts`. The reading pane -- a thread, or
  // a new message -- is then drawn over the whole list (which stays where it
  // is, scrolled as it was, only hidden), and back puts it away.

  /** The row tapped and not yet loaded: the thread's screen opens at once,
   *  with its way back, rather than the tap doing nothing for as long as
   *  the thread takes to arrive. */
  let opening = $state<ThreadId | null>(null)
  /** The box whose rules read `--mail-list-w`: the pane-edge drag sets it
   *  here, not on the document root, so a drag restyles Mail alone. */
  let mailBox = $state<HTMLElement | null>(null)
  $effect(() => {
    if (opening !== null && (mail.openThread !== null || mail.selectedThread !== opening)) {
      opening = null
    }
  })

  /** Is the reading pane over the list? Always `false` beside it. */
  const phoneDetail = $derived(
    phone.on &&
      (paneOpen ||
        phoneHomeShown ||
        (phoneHome &&
          mail.checked.size === 0 &&
          mail.selectedThread !== null &&
          mail.openThread === null) ||
        (opening !== null &&
          mail.checked.size === 0 &&
          mail.selectedThread === opening &&
          mail.openThread === null)),
  )

  // `details` is what `App.svelte`'s back reads, so it says so when the
  // pane opens and when it goes. Back (Android's, or the browser's) closes
  // it from there: a flag that went false with the pane still up is a back.
  $effect(() => {
    if (!phone.on) return
    if (phoneDetail) details.open('mail')
    else details.close('mail')
  })
  let detailWasOpen = false
  $effect(() => {
    const open = details.isOpen('mail')
    if (detailWasOpen && !open && untrack(() => phoneDetail)) closeDetail()
    detailWasOpen = open
  })

  /** The writing screen, to close it as its own close button does -- the
   *  draft kept, a blank one thrown away. */
  let composeSheet: { close(): void } | undefined = $state()

  /** Put the pane away: the message being written, kept as a draft, or the
   *  thread. */
  function closeDetail() {
    if (mail.composing && !mail.composeInline) {
      if (composeSheet) composeSheet.close()
      else mail.closeCompose()
    } else if (phoneHome && mail.openThread === null && mail.selectedThread === null) {
      phoneHome = false
    } else mail.closeThread()
  }

  // A reply or a forward is a screen of its own over the thread; back puts
  // it away -- kept in the thread as a draft -- and shows the thread again.
  closesOnBack(
    () => phone.on && mail.composing !== null && mail.composeInline,
    () => (composeSheet ? composeSheet.close() : mail.closeCompose()),
    { step: true },
  )

  /**
   * Mail into the other apps, through each one's own public door: a task
   * in the inbox, an event as the calendar's own new-event
   * draft, a note as a note. Only offered where the vault carries the app.
   */
  function bridgeItems(
    open: ThreadDetail,
    newest: MailMessageDetail | undefined,
  ): (MenuItem | false)[] {
    const subject = open.thread.subject.trim() || '(no subject)'
    const own = accounts.ownAddresses(open.thread.accountId)
    // Who it is from, for a note made of it: the newest message not sent by
    // the person themself.
    const from = [...open.messages]
      .reverse()
      .find((m) => !own.has(m.from.email) && !own.has(m.from.email.toLowerCase()))?.from
    return [
      app.canShow('todo') && {
        label: 'Make a task',
        icon: 'check',
        run: async () => {
          // The subject as written, into the inbox with no date: see
          // `todo.addFrom`. Not "raise with" the sender -- that makes it a
          // talking point for the next meeting with them, which a task from
          // a newsletter or an invoice is not.
          const task = await todo.addFrom(subject)
          if (!task) return
          notify.info('Task added', {
            key: 'mail-task',
            action: {
              label: 'Open',
              run: () => {
                void app.goTo('todo').then((went) => {
                  if (went) void todo.open(task.id)
                })
              },
            },
          })
        },
      },
      app.canShow('calendar') && {
        label: 'Add to calendar',
        icon: 'calendar',
        run: async () => {
          if (!(await app.goTo('calendar'))) return
          await calendar.newEvent({
            day: todayIso(),
            // The next whole hour, kept inside today.
            startMinutes: Math.min((new Date().getHours() + 1) * 60, 23 * 60),
            minutes: 60,
            title: subject,
          })
        },
      },
      app.canShow('notes') && {
        label: 'Save to a note',
        icon: 'pencil',
        run: async () => {
          const lines = [
            from ? `From ${from.name ? `${from.name} <${from.email}>` : from.email}` : '',
            newest ? snippetText(newest.snippet) : '',
          ].filter(Boolean)
          // Made before the Notes app is on screen, so its editor opens
          // already holding the text rather than being told afterwards.
          await notes.create(subject)
          if (notes.open && lines.length > 0) {
            notes.open.body = {
              type: 'doc',
              content: lines.map((text) => ({
                type: 'paragraph',
                content: [{ type: 'text', text }],
              })),
            }
            notes.edited()
          }
          await app.goTo('notes')
        },
      },
    ]
  }

  /** What a thread's toolbar has no room for on a phone. */
  function threadMenu(open: ThreadDetail, newest: MailMessageDetail | undefined): MenuItem[] {
    const priority = open.thread.category === 'priority'
    const offer = mail.openOffer
    return tidyMenu([
      newest && {
        label: 'Reply all',
        icon: 'reply-all',
        run: () => void mail.reply(newest.id, true),
      },
      newest && { label: 'Forward', icon: 'forward', run: () => void mail.forward(newest.id) },
      SEP,
      {
        label: priority ? 'Remove from priority' : 'Mark as priority',
        icon: 'flag',
        run: () => void mail.setPriority(open.thread.id, !priority),
      },
      {
        label: 'Mark unread',
        icon: 'mail',
        run: () => void mail.markUnread(open.thread.id),
      },
      { label: 'Label…', icon: 'tag', run: () => (mail.wantsLabel = [open.thread.id]) },
      !!offer && {
        label: offer.askedAt ? 'Unsubscribed' : 'Unsubscribe',
        icon: 'mail-x',
        run: () => unsubscribeOpen(open.thread.id, offer),
      },
      SEP,
      ...bridgeItems(open, newest),
      SEP,
      canListen && {
        label: listeningToOpen ? 'Stop reading aloud' : 'Listen to a summary of this thread',
        icon: listeningToOpen ? 'stop' : 'play',
        run: toggleListen,
      },
      canSummarize && {
        label: 'Summarise',
        icon: 'sparkle',
        disabled: mail.summarizing,
        run: () => void mail.summarizeOpenThread(),
      },
    ])
  }

  /** A button's name with its key beside a pointer, where there is a keyboard;
   *  a phone has none. */
  function tip(label: string, key: string): string {
    return phone.on ? label : `${label} (${key})`
  }

  /** The rows of the ⋯ menu that no button of the pane already is. A button's
   *  label carries its key, which the same row in the menu does not. */
  function without(rows: MenuItem[], buttons: (TopBarAction | false | null)[]): MenuItem[] {
    const named = new Set(buttons.map((a) => (a ? a.label.replace(/ \([^)]*\)$/, '') : '')))
    return rows.filter((r) => r.kind === 'separator' || r.kind === 'heading' || !named.has(r.label))
  }

  /** What the action pane offers for a thread, the most wanted first. */
  function threadActions(open: ThreadDetail): (TopBarAction | false)[] {
    const priority = open.thread.category === 'priority'
    const box = mail.mailbox
    return [
      {
        id: 'archive',
        label: tip('Archive', 'E'),
        icon: 'archive',
        run: () => void mail.archive(open.thread.id),
      },
      {
        id: 'snooze',
        label: tip('Snooze…', 'H'),
        icon: 'clock',
        run: () => (mail.wantsSnooze = [open.thread.id]),
      },
      mail.emptiableRole === 'trash' && box
        ? {
            id: 'delete-forever',
            label: tip('Delete forever…', '#'),
            icon: 'trash',
            danger: true,
            run: () => (mail.wantsForever = { ids: [open.thread.id], mailbox: box }),
          }
        : {
            id: 'trash',
            label: tip('Trash', '#'),
            icon: 'trash',
            run: () => void mail.trash(open.thread.id),
          },
      {
        id: 'priority',
        label: tip(priority ? 'Remove from priority' : 'Mark as priority', '!'),
        icon: 'flag',
        on: priority,
        run: () => void mail.setPriority(open.thread.id, !priority),
      },
      {
        id: 'unread',
        label: tip('Mark unread', 'U'),
        icon: 'mail',
        run: () => void mail.markUnread(open.thread.id),
      },
      {
        id: 'label',
        label: tip('Label…', 'L'),
        icon: 'tag',
        run: () => (mail.wantsLabel = [open.thread.id]),
      },
      canSummarize && {
        id: 'summarise',
        label: tip('Summarise', 'Z'),
        icon: 'sparkle',
        busy: mail.summarizing,
        disabled: mail.summarizing,
        run: () => void mail.summarizeOpenThread(),
      },
    ]
  }

  // ── A phone's top bar ────────────────────────────────────────────────
  //
  // The list's bar (`listSpec`), the picked threads' bar and the
  // open thread's toolbar are the top bar's on a phone. A message being
  // written has its own: `MailCompose`.

  const filterable = $derived(!!mail.selectedMailbox && !mail.searchQuery.trim() && !screener.open)

  /** The rows of the Filter menu: the three "show only" toggles. */
  const filterMenu = (): MenuItem[] =>
    MAIL_ONLY.map(({ key, label }) => ({
      label,
      icon: ONLY_ICONS[key],
      hint: key === 'unread' ? keysLabel('g r', userAgentMac) : undefined,
      checked: mail.only.has(key),
      run: () => mail.toggleOnly(key),
    }))

  /** The list's one bar: beside a pointer it is drawn over the list, on a
   *  phone it is the top bar. */
  const listSpec = $derived.by((): ListBarSpec => {
    const box = mail.mailbox
    const tabs = showTabs && !mail.searchQuery.trim()
    return {
      title: heading,
      detail: unreadLine || undefined,
      // On a phone the title's menu lists every category; beside a pointer
      // the strip below the bar is drawn by this component, with More last.
      views: tabs && phone.on ? phoneCategoryViews() : undefined,
      viewsLabel: 'Mail categories',
      compact: true,
      filter: filterable && !mail.sendsView ? filterMenu : undefined,
      active: (filterable && !mail.sendsView ? MAIL_ONLY : [])
        .filter((o) => mail.only.has(o.key))
        .map((o) => ({
          id: o.key,
          label: o.label,
          clear: () => mail.toggleOnly(o.key),
        })),
      clear: () => mail.setOnly(new Set()),
      main: {
        id: 'compose',
        label: tip('Compose', 'C'),
        icon: 'pencil',
        run: () => void mail.compose(),
      },
      actions: [
        {
          id: 'sync',
          label: syncing ? 'Syncing…' : syncHint ? `Sync now — ${syncHint}` : 'Sync now',
          icon: 'refresh',
          busy: syncing,
          disabled: syncing,
          run: () => void mail.syncAll(syncScope.length > 0 ? syncScope : undefined),
        },
      ],
      more: () =>
        tidyMenu([
          { label: 'Quick cleanup', icon: 'broom', run: () => openCleanup() },
          !mail.sendsView &&
            !!mail.emptiableRole &&
            !!box &&
            (mail.threads.length > 0 || mail.only.size > 0) && {
              label: `Empty ${mailboxDisplayName(box)}`,
              icon: 'trash',
              danger: true,
              run: () => (mail.wantsEmpty = box),
            },
        ]),
    }
  })

  /** The picked threads' actions, the most wanted first. */
  const bulkActions = $derived.by((): (TopBarAction | false)[] => {
    const ids = mail.targets
    const box = mail.mailbox
    const unread = pickedThreads.some((t) => t.unreadCount > 0)
    return [
      {
        id: 'archive',
        label: tip('Archive', 'E'),
        icon: 'archive',
        run: () => void mail.archiveMany(ids),
      },
      mail.emptiableRole !== 'trash' && {
        id: 'trash',
        label: tip('Trash', '#'),
        icon: 'trash',
        run: () => void mail.trashMany(ids),
      },
      !!mail.emptiableRole &&
        !!box && {
          id: 'delete-forever',
          label: mail.emptiableRole === 'trash' ? tip('Delete forever…', '#') : 'Delete forever…',
          icon: 'trash',
          danger: true,
          run: () => (mail.wantsForever = { ids, mailbox: box }),
        },
      unread
        ? {
            id: 'mark-read',
            label: tip('Mark read', 'I'),
            icon: 'check',
            run: () => void mail.markReadMany(ids),
          }
        : {
            id: 'mark-unread',
            label: tip('Mark unread', 'U'),
            icon: 'mail',
            run: () => void mail.markUnreadMany(ids),
          },
      !inSnoozedView && {
        id: 'snooze',
        label: tip('Snooze…', 'H'),
        icon: 'clock',
        run: () => (mail.wantsSnooze = ids),
      },
      pickedNewsletters && {
        id: 'not-newsletters',
        label: 'Not newsletters',
        icon: 'newspaper',
        menu: () => notNewsletterItems(ids, 'Move to '),
      },
      unsubscribable &&
        pickedBulkMail && {
          id: 'unsubscribe',
          label: tip('Unsubscribe…', keysLabel('mod+u', userAgentMac)),
          icon: 'mail-x',
          run: () => (mail.wantsUnsubscribe = ids),
        },
    ]
  })

  /** What the picked threads' action pane offers: archive first, the rest in
   *  order, and what the row menu has beyond them under ⋯. */
  const bulkSpec = $derived<ActionPaneSpec>({
    selected: mail.checked.size,
    back: phone.on
      ? undefined
      : { label: tip('Clear selection', 'Esc'), run: () => mail.clearChecked() },
    main: bulkActions[0] || null,
    actions: bulkActions.slice(1),
    more: () => without(bulkMenu(), bulkActions),
  })

  inTopBar(() => {
    // A message being written has the bar: see `MailCompose`.
    if (mail.composing) return null

    if (mail.checked.size > 0) {
      return {
        title: `${mail.checked.size.toLocaleString()} selected`,
        back: { label: 'the list', run: () => mail.clearChecked() },
        // What can be done to them is in the action pane.
      }
    }

    if (phoneDetail) {
      return {
        back: { label: heading, run: () => closeDetail() },
        // Everything to do with it is in the action pane (`MailReplyBar`).
      }
    }

    return toTopBar(listSpec)
  })

  /** The mailbox's own list, to bring the open thread's row back into view
   *  once the list has narrowed under it -- see `showSelected`. */
  let threadList: { scrollToIndex(index: number): void } | undefined = $state()

  /** Scroll the selected row into view. Opening a thread from the full-width
   *  list narrows it, its one-line rows go to two, and a row clicked near
   *  the bottom would end up below the fold; `VirtualList` only scrolls to
   *  its selection when the selection changes, which was before that. */
  function showSelected() {
    const at = listRows.findIndex((row) => rowKey(row) === mail.selectedThread)
    if (at >= 0) threadList?.scrollToIndex(at)
  }

  const still = window.matchMedia('(prefers-reduced-motion: reduce)')
  // With no motion the pane is there at once: bring the row back as soon as
  // the narrowed list has measured its rows.
  $effect(() => {
    if (paneOpen && still.matches) requestAnimationFrame(() => requestAnimationFrame(showSelected))
  })

  /**
   * The reading pane coming and going, one bidirectional transition with `t`
   * as how open it is, so a close begun mid-open turns back from where it
   * is rather than starting over.
   *
   * The pane is pinned at its full size the whole time and only uncovered,
   * from its left edge, while the list beside it narrows by exactly as much
   * -- so the list's edge is the pane's, frame for frame, and the thread
   * inside never lays itself out at an in-between width (each mail body is
   * a frame that measures its own height whenever its width moves). Both
   * are driven from this one `tick` rather than a CSS transition on each,
   * which could drift a frame apart. The list's in-between width is a
   * `flex-grow` between 0 (its own width) and 1 (all of it): a lone item
   * growing by less than 1 takes that share of the free space, so the width
   * moves in step with `t`. A dragged width is never animated, since only
   * this moves it.
   *
   * The list's contents are laid out once, at the width the list is going
   * to, and the list's own box clips them while it moves (`.sliding`):
   * otherwise every frame would lay out every rendered row again, and the
   * rows crossing the one-line/two-line width halfway would all be
   * measured again by the virtual list.
   */
  function slide(node: HTMLElement) {
    // A phone's pane is over the list rather than beside it: nothing for
    // the list to give way to, so it is simply there.
    if (phone.on) return { duration: 0 }
    const list = node.parentElement?.querySelector<HTMLElement>(':scope > .list')
    const box = node.parentElement
    /** Which way the list's contents were last laid out for. */
    let laidFor: boolean | null = null
    return {
      duration: still.matches ? 0 : 260,
      easing: (t: number) => 1 - Math.pow(1 - t, 4),
      tick: (t: number) => {
        if (!list || !box) return
        // Fully open, or gone: CSS has it from here.
        if (t === 1 || (t === 0 && !paneOpen)) {
          node.style.clipPath = ''
          list.style.flexGrow = ''
          list.style.removeProperty('--slide-w')
          list.classList.remove('sliding')
          laidFor = null
          if (t === 1) showSelected()
          return
        }
        if (laidFor !== paneOpen) {
          laidFor = paneOpen
          const to = paneOpen ? box.clientWidth - node.offsetWidth : box.clientWidth
          list.style.setProperty('--slide-w', `${to}px`)
          list.classList.add('sliding')
        }
        node.style.clipPath = `inset(0 0 0 ${(1 - t) * 100}%)`
        list.style.flexGrow = String(1 - t)
      },
    }
  }
</script>

<svelte:window onfocus={() => mail.windowShown()} />
<svelte:document onvisibilitychange={() => mail.windowShown()} />

<!-- The list and the reading pane, as one positioned box: the pane stands
     in it at a fixed place, out of the flow, so the list can widen under it
     while it goes -- see `slide`. -->
<div class="mail" bind:this={mailBox}>
  <section
    class="list"
    class:wide={!paneOpen}
    class:behind={phoneDetail}
    inert={phoneDetail}
    data-thread-list
    data-mail-pane
  >
    <ListBar spec={listSpec} />

    {#if phone.on}
      <div class="phone-home-row">
        <button class="btn btn-sm btn-outline" onclick={() => (phoneHome = true)}>
          <Icon name="grid" size={14} /> Home
        </button>
      </div>
    {/if}

    {#if showTabs && !mail.searchQuery.trim()}
      {@const allCount = categoryTabCount(mail.categoryCounts, null)}
      {@const allNumber = tabNumber(allCount)}
      <div class="mail-cats-wrap">
        <div class="filters mail-cats" role="tablist" aria-label="Mail categories">
          <button
            class="filter"
            class:on={mail.category === null}
            class:icon-only={mail.category !== null}
            role="tab"
            aria-selected={mail.category === null}
            aria-label={allNumber ? `All, ${allNumber}` : 'All'}
            title="All"
            data-view="all"
            onclick={() => mail.setCategory(null)}
          >
            <Icon name={TAB_ICONS.all} size={14} />
            {#if mail.category === null}<span>All</span>{/if}
            {#if allNumber}
              <span class="n" class:fresh={allCount.unread > 0}>{compactCount(allNumber)}</span>
            {/if}
          </button>
          {#each visibleTabs as category (category.id)}
            {@const count = categoryCountOf(category.id)}
            {@const number = tabNumber(count)}
            {@const on = mail.category === category.id}
            <button
              class="filter"
              class:on
              class:icon-only={!on}
              role="tab"
              aria-selected={on}
              aria-label={number
                ? `${category.name || 'Unnamed category'}, ${number}`
                : category.name || 'Unnamed category'}
              title={category.name || 'Unnamed category'}
              data-view={category.id}
              onclick={() => mail.setCategory(category.id)}
            >
              <Icon name={TAB_ICONS[category.treatAs]} size={14} />
              {#if on}<span>{category.name || 'Unnamed category'}</span>{/if}
              {#if number}
                <span class="n" class:fresh={count.unread > 0}>{compactCount(number)}</span>
              {/if}
            </button>
          {/each}
          {#if hiddenCategories.length > 0}
            {@const hiddenOn =
              mail.category !== null &&
              activeCategory !== null &&
              !visibleTabs.some((c) => c.id === activeCategory.id)}
            {@const activeCount =
              hiddenOn && activeCategory ? categoryCountOf(activeCategory.id) : null}
            {@const activeNumber = activeCount ? tabNumber(activeCount) : null}
            <button
              class="filter more-cats"
              class:on={hiddenOn}
              role="tab"
              aria-selected={hiddenOn}
              aria-haspopup="menu"
              aria-label={hiddenOn && activeCategory ? activeCategory.name : 'More categories'}
              title={hiddenOn && activeCategory ? activeCategory.name : 'More categories'}
              data-view="more"
              onclick={(e) => menu.show(e, moreCategoryMenu())}
            >
              <Icon name="more" size={14} />
              <span>{hiddenOn && activeCategory ? activeCategory.name : 'More'}</span>
              {#if activeNumber}
                <span class="n" class:fresh={activeCount!.unread > 0}
                  >{compactCount(activeNumber)}</span
                >
              {/if}
            </button>
          {/if}
        </div>
      </div>
    {/if}

    {#if screener.open}
      <MailScreener />
    {:else if mail.sendsView?.list === 'scheduled' && mail.sendsView.account}
      <MailScheduled accountId={mail.sendsView.account} />
    {:else if mail.sendsView?.list === 'outbox'}
      <MailOutbox accountId={mail.sendsView.account} />
    {:else}
      {#if mail.checked.size > 0 && !phone.on}
        <!-- What can be done to every picked thread at once, over the list
           they were picked from rather than in a reading pane of its own:
           the list keeps the whole width while they are. A phone's is the
           last thing in the list's section. -->
        <ActionPane spec={bulkSpec} label="Actions for the picked conversations" />
        <p class="bulk-hint">
          Shift-click or <kbd>Shift</kbd>+<kbd>↓</kbd> picks a run of threads, {modKey}-click adds
          or removes one, and <kbd>X</kbd> picks the one under the cursor.
        </p>
      {/if}
      {#if newsletterTipShown}
        <!-- The two things worth doing with a tab full of newsletters, said
           once where they are wanted, in the follow-up notice's quiet shape:
           stop the ones nobody reads, and take out the ones that are not
           newsletters at all. Put away for good with its cross. -->
        <div class="follow-note">
          <Icon name="newspaper" size={13} />
          <span class="follow-note-text" title={NEWSLETTER_TIP}>{NEWSLETTER_TIP}</span>
          <!-- "Clean up", not the list's own "Quick cleanup" again: one name
               for one button, to a screen reader and to the phone checks. -->
          <button
            class="follow-note-link"
            aria-haspopup="dialog"
            title="Open Quick cleanup on your newsletters"
            onclick={() => openCleanup(activeCategory ? `own:${activeCategory.id}` : undefined)}
          >
            Clean up
          </button>
          <button
            class="follow-note-dismiss"
            aria-label="Hide this tip"
            title="Hide this tip"
            onclick={hideNewsletterBar}
          >
            <Icon name="close" size={12} />
          </button>
        </div>
      {/if}

      {#if followUpsNotice !== null}
        <!-- Where the follow-up sections would be, one quiet line saying why
           there are none: an Inbox with nothing at the top looked the same
           whether nothing was waiting or nothing was being asked. Outside the
           virtual list, so its keyed rows stay as they are. -->
        <div class="follow-note" role="status">
          <Icon name="info" size={13} />
          <span class="follow-note-text" title={followUpsNotice}>
            Follow-ups aren't running. {followUpsNotice}
          </span>
          <button class="follow-note-link" onclick={() => panels.openSettings('sorting')}>
            Open settings
          </button>
          <button
            class="follow-note-dismiss"
            aria-label="Dismiss"
            title="Hide this until the reason changes"
            onclick={() => sorting.dismissStall(followUpsNotice)}
          >
            <Icon name="close" size={12} />
          </button>
        </div>
      {/if}

      {#if mail.searchQuery.trim()}
        <p class="hint operator-hint">
          Try <code>from:</code>, <code>to:</code>, <code>subject:</code>,
          <code>has:attachment</code>, <code>before:</code>, <code>after:</code>, <code>in:</code>
          or <code>is:unread</code>.
        </p>
        {#if mail.searching && mail.searchResults.length === 0}
          <Loading label="Searching…" centred />
        {:else if mail.searchResults.length === 0}
          <EmptyState lead="Nothing matched “{mail.searchQuery}”">
            {#snippet note()}Try fewer words, or a different spelling.{/snippet}
          </EmptyState>
        {:else}
          <!-- `SearchMailResult.threads` is the same `Thread` shape every other
             row already draws from -- see `types.ts`'s own doc on why a
             search hit is not a narrower type of its own. -->
          <div class="scroll thread-rows" use:pullToRefresh={{ refresh: pullList }}>
            {#each searchRows as row (rowKey(row))}
              {#if row.type === 'header'}
                <div class="date-section" aria-hidden="true">{row.label}</div>
              {:else}
                {@render threadRow(threadOf(row), null)}
              {/if}
            {/each}
            {#if mail.searchCursor}
              <button
                class="load-more"
                disabled={mail.searching}
                onclick={() => void mail.loadMoreSearchResults()}
              >
                {mail.searching ? 'Loading…' : 'Load more'}
              </button>
            {/if}
          </div>
        {/if}
      {:else if mail.loading && listEmpty}
        <Loading centred />
      {:else if listEmpty && mail.only.size > 0}
        <EmptyState lead={onlyEmptyLead(mail.only)}>
          {#snippet action()}
            <button class="btn btn-outline" onclick={() => mail.setOnly(new Set())}>
              Show all mail
            </button>
          {/snippet}
        </EmptyState>
      {:else if listEmpty}
        {@const copy = mailboxEmptyCopy(mail.mailbox, inSnoozedView)}
        <EmptyState lead={copy.lead}>
          {#snippet note()}{copy.note}{/snippet}
        </EmptyState>
      {:else}
        <!-- The scrolling parent `VirtualList` needs: `virtua` watches its
           container's parent for scroll, and `section.list` itself never
           scrolls, so without this the rows past the first screen were
           unreachable and `onEndReached` never fired. -->
        <div
          class="scroll thread-rows"
          use:pullToRefresh={{ refresh: pullList, disabled: mail.checked.size > 0 }}
        >
          <VirtualList
            bind:this={threadList}
            items={listRows}
            getKey={rowKey}
            selectedId={mail.selectedThread}
            onEndReached={() => void mail.loadMore()}
          >
            {#snippet children(row: ListRow, index: number)}
              {@const band = bandOf(row)}
              {@const bandEnd = bandEndsAt(index, band)}
              {#if row.type === 'header'}
                <div
                  class="date-section"
                  class:band={band !== null}
                  class:band-start={band !== null}
                  class:band-end={band !== null && bandEnd}
                  aria-hidden="true"
                >
                  {row.label}
                </div>
              {:else}
                {@const kind = followUpOf(row)}
                {#if inviteOf(row)}
                  {@render inviteRow(threadOf(row), bandEnd)}
                {:else if kind}
                  {@render followUpRow(threadOf(row), kind, bandEnd)}
                {:else}
                  {@render threadRow(threadOf(row), null)}
                {/if}
              {/if}
            {/snippet}
          </VirtualList>
        </div>
      {/if}
    {/if}
    {#if paneOpen && !phone.on}
      <PaneResizer
        cssVar="--mail-list-w"
        scope={() => mailBox}
        storageKey="pane-w:mail-list"
        defaultWidth={380}
        min={280}
        max={640}
      />
    {/if}
    {#if phone.on && mail.checked.size > 0 && !mail.sendsView}
      <ActionPane spec={bulkSpec} label="Actions for the picked conversations" />
    {/if}
  </section>

  <!-- One thread in a list -- the mailbox's own and a search's draw the same
     row. Whether it is unread is said once, down the left edge, and by how
     bright its words are, and everything else on the row keeps quiet: most of
     an inbox can be unread at once, so anything louder repeats on every line.
     The tick takes the dot's place once the row is picked. `followUp` is the
     section at the top it is drawn in, if any, which a pill names. -->
  {#snippet threadRow(t: Thread, followUp: FollowUpKind | null)}
    <SwipeRow
      toRight={() => swipeRight(t)}
      toLeft={() => swipeLeft(t)}
      disabled={mail.checked.size > 0}
    >
      {@render threadButton(t, followUp)}
    </SwipeRow>
  {/snippet}

  {#snippet threadButton(t: Thread, followUp: FollowUpKind | null, invite = false, bandEnd = false)}
    {@const picked = mail.checked.has(t.id)}
    {@const preview = snippetText(t.snippet)}
    {@const sorted = sorting.categoryOf(t)}
    <button
      class="row list-row"
      data-thread={t.id}
      class:sel={mail.selectedThread === t.id}
      class:checked={picked}
      class:unread={t.unreadCount > 0}
      class:follow={followUp !== null}
      class:invite
      class:band={followUp === 'reply' || invite}
      class:band-end={bandEnd}
      aria-current={mail.selectedThread === t.id ? 'true' : undefined}
      aria-pressed={picked ? true : undefined}
      onmousedown={noTextRange}
      onclick={(e) => clickRow(e, t.id)}
      oncontextmenu={(e) => menu.show(e, menuFor(t))}
    >
      {#if picked}
        <span class="tick" aria-hidden="true"><Icon name="tick" size={13} weight={2.5} /></span>
      {:else}
        <span class="dot" class:on={t.unreadCount > 0} aria-hidden="true"></span>
      {/if}
      <span class="who">
        {#if t.unreadCount > 0}<span class="sr-only">Unread, </span>{/if}
        <span class="from">{threadPeople(t.participants, accounts.ownAddresses(t.accountId))}</span>
        {#if t.messageCount > 1}<span class="count">{t.messageCount}</span>{/if}
      </span>
      <span class="gist">
        <span class="words">
          <span class="subject">{t.subject || '(no subject)'}</span>
          {#if preview}<span class="snippet">{preview}</span>{/if}
        </span>
        {#if followUp && t.followUp}
          <span class="sorted waiting" title={WAITING[followUp]}>{followUpPill(t.followUp)}</span>
        {/if}
        {#if sorted}
          <span class="sorted" title="Sorted as {sorted.name}">{sorted.name}</span>
        {/if}
        {#if mail.searchQuery.trim()}
          {@const place = searchPlace(mail.searchPlaces[t.id])}
          {#if place}<span class="sorted place" title="Where this conversation is">{place}</span
            >{/if}
        {/if}
      </span>
      <span class="side">
        {#if t.category === 'priority'}
          <span class="mark priority" title="Priority"
            ><Icon name="flag" size={12} /><span class="sr-only">Priority</span></span
          >
        {/if}
        {#if t.starred}
          <span class="mark starred" title="Starred"
            ><Icon name="star" size={12} filled /><span class="sr-only">Starred</span></span
          >
        {/if}
        {#if t.hasAttachments}
          <span class="mark" title="Has an attachment"
            ><Icon name="paperclip" size={12} /><span class="sr-only">Has an attachment</span></span
          >
        {/if}
        <span class="date">
          {#if invite && t.invite}{inviteRowWhen(t.invite)}{:else}{rowDate(t)}{/if}
        </span>
        {#if unifiedView}
          <span
            class="acct"
            style:background={accountColor(t.accountId, accountIds)}
            title={accountLabel(t.accountId)}
            ><span class="sr-only">{accountLabel(t.accountId)}</span></span
          >
        {/if}
      </span>
    </button>
  {/snippet}

  <!-- A row in a follow-up section at the top of the Inbox: the ordinary row,
     and beside it -- not inside it, a button cannot hold another -- the tick
     that says it is not needed, in a gutter the row leaves for it. -->
  {#snippet followUpRow(t: Thread, kind: FollowUpKind, bandEnd = false)}
    <SwipeRow
      toRight={() => swipeRight(t)}
      toLeft={() => swipeLeft(t)}
      disabled={mail.checked.size > 0}
    >
      <div class="follow-row">
        {@render threadButton(t, kind, false, bandEnd)}
        <button
          class="follow-done"
          title="Not needed — take it off the top"
          aria-label="Not needed — take it off the top"
          onclick={() => void mail.dismissFollowUp(t.id)}
        >
          <Icon name="close" size={13} />
        </button>
      </div>
    </SwipeRow>
  {/snippet}

  <!-- An invitation waiting for an answer: the ordinary row with its event's
     day and time in the date column, and the three answers in a strip under
     it -- siblings of the row, not children, so a click answers without
     opening the conversation. -->
  {#snippet inviteRow(t: Thread, bandEnd = false)}
    <SwipeRow
      toRight={() => swipeRight(t)}
      toLeft={() => swipeLeft(t)}
      disabled={mail.checked.size > 0}
    >
      <div class="invite-row">
        {@render threadButton(t, null, true, bandEnd)}
        <div class="invite-actions">
          <button
            class="invite-act"
            onclick={(e) => {
              e.stopPropagation()
              answerInvite(t, 'accepted')
            }}>Accept</button
          >
          <button
            class="invite-act"
            onclick={(e) => {
              e.stopPropagation()
              answerInvite(t, 'tentative')
            }}>Maybe</button
          >
          <button
            class="invite-act"
            onclick={(e) => {
              e.stopPropagation()
              answerInvite(t, 'declined')
            }}>Decline</button
          >
        </div>
      </div>
    </SwipeRow>
  {/snippet}

  <!-- The open thread's subject and what is said about it: who, how many,
     whether it is snoozed or waiting on somebody. -->
  {#snippet subjectBlock(open: ThreadDetail)}
    <div class="subject-block">
      <h1>{open.thread.subject || '(no subject)'}</h1>
      <p class="meta">
        <span>{plural(open.messages.length, 'message')}</span>
        {#if openAccount && mailAccounts.length > 1}
          <span class="sep">·</span>
          <span class="meta-acct">
            <span
              class="acct"
              style:background={accountColor(openAccount.id, accountIds)}
              aria-hidden="true"
            ></span>
            {openAccount.displayName || openAccount.address}
          </span>
        {/if}
        {#if open.thread.category === 'priority'}
          <span class="sep">·</span>
          <span class="priority-mark"><Icon name="flag" size={12} /> Priority</span>
        {/if}
        {#if sorting.categoryOf(open.thread)}
          <span class="sep">·</span>
          <span class="sorted-mark" title="Sorted by the decision model">
            <Icon name="tag" size={12} />
            {sorting.categoryOf(open.thread)?.name}
          </span>
        {/if}
        {#if mail.openOffer}
          <!-- Only when the sender's mail names a way out, and in the line
               rather than the toolbar, where one more pill pushed Summarise
               onto a second row at an ordinary window width. Once asked it
               says so, and pressing it offers to ask again. -->
          {@const offer = mail.openOffer}
          <span class="sep">·</span>
          <button
            class="meta-link unsub"
            aria-haspopup="dialog"
            title={askedLine(offer.askedAt) ??
              `${unsubscribeLabel(offer.via)} (${keysLabel('mod+u', userAgentMac)})`}
            onclick={() => unsubscribeOpen(open.thread.id, offer)}
          >
            <Icon name="mail-x" size={12} />
            {offer.askedAt ? 'Unsubscribed' : 'Unsubscribe'}
          </button>
        {/if}
        {#if open.thread.category === 'newsletter'}
          <!-- Filed as a newsletter, which plenty of mail is by mistake: the
               way out is a word away rather than under Move to category. -->
          <span class="sep">·</span>
          <button
            class="meta-link"
            aria-haspopup="menu"
            title="File this sender's mail somewhere else"
            onclick={(e) => menu.show(e, notNewsletterItems([open.thread.id], 'Move to '))}
          >
            Not a newsletter?
          </button>
        {/if}
      </p>
      {#if open.thread.snoozedUntil && new Date(open.thread.snoozedUntil) > new Date()}
        <p class="snoozed-banner">
          <Icon name="clock" size={13} />
          <span>Snoozed until {weekdayAndTime(open.thread.snoozedUntil)}</span>
          <button class="link" onclick={() => void mail.unsnooze(open.thread.id)}>Unsnooze</button>
        </p>
      {/if}
      <MailFollowUpBanner detail={open} />
      {#if recentActionLines.length > 0}
        <p class="recent-actions">
          {#each recentActionLines as line, i (i)}
            {#if i > 0}<span class="sep">·</span>{/if}<span>{line}</span>
          {/each}
        </p>
      {/if}
    </div>
  {/snippet}

  {#if paneOpen || phoneDetail}
    <main
      class="main"
      class:replying={phone.on && mail.composing !== null && mail.composeInline}
      data-mail-pane
      transition:slide
    >
      {#if mail.composing && !mail.composeInline}
        <!-- A new message, or a draft reopened, where a thread is read rather
         than in a dialog over everything: the list stays in reach beside
         it. Keyed, so a second draft opened over the first is a fresh sheet
         rather than the first one's working copy under another name. -->
        {#key mail.composeKey}
          <MailCompose
            bind:this={composeSheet}
            draft={mail.composing}
            onclose={() => mail.closeCompose()}
          />
        {/key}
      {:else if mail.openThread}
        <!-- Captured once, rather than re-read as `mail.openThread.thread.id`
         inside every button below: a closure does not inherit the
         narrowing this `{#if}` gives the expression directly above it, so
         without this each one would have to re-assert past `| null` by
         hand. `open` is itself never reassigned for the life of the block,
         so every closure below closes over the same non-null value. -->
        {@const open = mail.openThread}
        {@const newest = open.messages.at(-1)}
        <!-- A phone has the toolbar in its top bar: `inTopBar`, above. -->
        {#if !phone.on}
          <div class="thread-head">
            {#key open.thread.id}
              <MailReplyBar
                {open}
                {newest}
                {canListen}
                listeningThread={listeningToOpen}
                onlisten={toggleListen}
                actions={threadActions(open)}
                more={() => without(threadMenu(open, newest), threadActions(open))}
              />
            {/key}
            <!-- Beside a pointer the subject is pinned with the toolbar; on a phone
               it scrolls away with the thread -- see the same block in
               `.scroll` below -- so the messages have the screen. -->
            {@render subjectBlock(open)}
          </div>
        {/if}
        {#if mail.summary && mail.summary.threadId === open.thread.id}
          <div class="summary-panel">
            <Icon name="sparkle" size={14} />
            <p>{mail.summary.text}</p>
            <button
              class="close"
              aria-label="Dismiss the summary"
              title="Dismiss the summary"
              onclick={() => mail.dismissSummary()}><Icon name="close" size={13} /></button
            >
          </div>
        {/if}
        {#if listeningToOpen && listening.sentences.length > 0}
          <!-- What the voice has said so far, in the summary's place and style.
               The sentence being said is not marked yet. -->
          <div class="summary-panel">
            <Icon name="play" size={14} />
            <p>{listening.sentences.join(' ')}</p>
            <button
              class="close"
              aria-label="Stop reading aloud"
              title="Stop reading aloud"
              onclick={() => listening.stop()}><Icon name="close" size={13} /></button
            >
          </div>
        {/if}
        <div class="scroll">
          {#if phone.on}
            {@render subjectBlock(open)}
          {/if}
          <MailThread
            messages={threadMessages}
            expanded={mail.expanded}
            sending={open.sending}
            senderMenu={senderRemoveItems}
          />
          {#if draftCards.length > 0}
            <MailThreadDrafts drafts={draftCards} />
          {/if}
          {#if mail.composing && mail.composeInline}
            {#key mail.composeKey}
              <div class="inline-reply" use:scrollIntoViewOnMount>
                <MailCompose
                  bind:this={composeSheet}
                  draft={mail.composing}
                  placement="thread"
                  onclose={() => mail.closeCompose()}
                />
              </div>
            {/key}
          {/if}
        </div>
        {#if phone.on && !mail.composing}
          <!-- Outside the scroll, so it is there however long the thread is.
               Keyed on the thread, so words being dictated for one thread are
               gone with it. -->
          {#key open.thread.id}
            <MailReplyBar
              {open}
              {newest}
              {canListen}
              listeningThread={listeningToOpen}
              onlisten={toggleListen}
              actions={threadActions(open)}
              more={() => without(threadMenu(open, newest), threadActions(open))}
            />
          {/key}
        {/if}
      {:else if homeShown || phoneHomeShown}
        <MailHome />
      {:else}
        <!-- A phone's tap on a row, before the thread has come: the screen
             it will be on, its way back in the top bar. -->
        <Loading label="Opening…" centred />
      {/if}
    </main>
  {/if}
</div>

{#if mail.wantsSnooze}
  <MailSnoozePicker onchoose={snooze} oncancel={() => (mail.wantsSnooze = null)} />
{/if}

{#if mail.wantsLabel}
  <MailLabelPicker onchoose={applyLabel} oncancel={() => (mail.wantsLabel = null)} />
{/if}

{#if mail.wantsForever}
  {@const count = mail.wantsForever.ids.length}
  {@const where = mailboxDisplayName(mail.wantsForever.mailbox)}
  <ConfirmDialog
    title={count === 1
      ? 'Delete this conversation forever?'
      : `Delete ${plural(count, 'conversation')} forever?`}
    detail={`${count === 1 ? 'Its' : 'Their'} messages in ${where} are deleted for good, on the server too. This can't be undone.`}
    confirmLabel="Delete forever"
    onconfirm={confirmForever}
    oncancel={() => (mail.wantsForever = null)}
  />
{/if}

{#if mail.wantsEmpty}
  <ConfirmDialog
    title={`Empty ${mailboxDisplayName(mail.wantsEmpty)}?`}
    detail={`Everything in ${emptyScope(mail.wantsEmpty)} is deleted for good, on the server too. This can't be undone.`}
    confirmLabel={`Empty ${mailboxDisplayName(mail.wantsEmpty)}`}
    onconfirm={() => void confirmEmpty()}
    oncancel={() => (mail.wantsEmpty = null)}
  />
{/if}

{#if removeAllAsk}
  <MailRemoveAll
    senders={removeAllAsk.senders}
    withUnsubscribe={removeAllAsk.withUnsubscribe}
    onclose={() => (removeAllAsk = null)}
  />
{/if}

{#if unsubscribeDialog}
  <ChoiceDialog
    title={unsubscribeDialog.title}
    detail={unsubscribeDialog.detail}
    options={unsubscribeDialog.options}
    oncancel={() => (unsubscribeAsk = null)}
  />
{/if}

{#if unsubscribeLeft}
  <UnsubscribeResults
    outcomes={unsubscribeLeft}
    send={sendUnsubscribe}
    onclose={() => (unsubscribeLeft = null)}
  />
{/if}

{#if cleaning}
  <MailCleanup accountId={scopeAccount} kind={cleaningKind} onclose={() => (cleaning = false)} />
{/if}

<style>
  /* The list and the reading pane. Stated heights, not stretched, here and
     in both: see `.shell-stage` in app.css. */
  .mail {
    position: relative;
    display: flex;
    flex: 1;
    min-width: 0;
    height: 100%;
    /* The list's width beside the pane: the dragged one, short of leaving
       the pane less than 360px. The two always tile, never overlap -- the
       pane has no background of its own to hide the list with. Percentages
       here resolve where it is used, against this box, for both. */
    --list-at: max(220px, min(var(--mail-list-w), 100% - 360px));
  }
  .list {
    height: 100%;
    position: relative;
    /* Mail's own variable -- `--list-w` is shared with the journal's and
       the calendar's lists, which a drag here must leave alone. */
    width: var(--list-at);
    flex: 0 0 auto;
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--border);
  }
  /* Nothing open beside it: all of the width. `slide` moves it between. */
  .list.wide {
    flex-grow: 1;
    border-right-color: transparent;
  }
  /* Moving: its contents stay at the width it is going to -- see `slide`,
     which sets the class (so global, or it would be pruned as unused). */
  .list:global(.sliding) {
    overflow: hidden;
  }
  .list:global(.sliding) > * {
    width: var(--slide-w);
    flex-shrink: 0;
  }
  .phone-home-row {
    flex: none;
    padding: var(--sp-2) var(--sp-4) 0;
  }
  .phone-home-row .btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .hint {
    padding: var(--sp-4) var(--sp-5);
    color: var(--fg-faint);
    font-size: var(--text-sm);
  }
  .operator-hint {
    padding: var(--sp-2) var(--sp-5);
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
  }
  .operator-hint code {
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--bg-hover);
    font-size: inherit;
  }
  .load-more {
    width: 100%;
    padding: var(--sp-3);
    text-align: center;
    color: var(--journal-accent, var(--accent));
    font-size: var(--text-sm);
  }
  .load-more:hover {
    background: var(--bg-hover);
  }

  /* Why there are no follow-ups at the top: the follow-up banner's quiet
     accent tint, one line (two at most, the whole of it in the title), the
     way to mend it as words, and a cross. */
  .follow-note {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin: 0 var(--sp-4) var(--sp-2);
    padding: var(--sp-1) var(--sp-1) var(--sp-1) var(--sp-3);
    border-radius: var(--radius-lg);
    background: color-mix(in oklab, var(--accent) 10%, transparent);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
  }
  .follow-note > :global(svg) {
    flex: none;
    color: var(--journal-accent, var(--accent));
  }
  .follow-note-text {
    flex: 1;
    min-width: 0;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .follow-note-link {
    flex: none;
    color: var(--journal-accent, var(--accent));
    font-weight: 600;
    white-space: nowrap;
  }
  .follow-note-link:hover {
    text-decoration: underline;
  }
  .follow-note-dismiss {
    flex: none;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    color: var(--fg-subtle);
  }
  .follow-note-dismiss:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }

  /* ── Rows ───────────────────────────────────────────────────────── */

  /* The category strip under the list bar: the visible tabs, with More at
     the end for the categories not shown as tabs. It scrolls sideways on a
     phone rather than wrapping into a second line per tab. */
  .mail-cats-wrap {
    flex: none;
    padding: 0 var(--sp-4) var(--sp-2);
    overflow-x: auto;
  }
  .mail-cats {
    flex-wrap: nowrap;
    justify-content: flex-start;
    width: max-content;
    min-width: 100%;
  }
  .mail-cats .filter {
    flex: none;
  }
  .mail-cats .filter.icon-only {
    padding: 0 var(--sp-2);
  }
  .mail-cats .filter .n.fresh {
    color: var(--accent);
    font-weight: 650;
  }
  .mail-cats .filter.on .n.fresh {
    color: inherit;
  }

  /* What each row's width query below measures. */
  .thread-rows {
    flex: 1;
    min-height: 0;
    padding-bottom: var(--sp-2);
    container-type: inline-size;
  }

  /* A grouping heading over a run of rows -- a date, or a follow-up section
     -- never a button, never focusable: `j`/`k` and a row's own context menu
     read `mail.shownThreads`, which never contains one of these, so there is
     nothing here for either to skip over by accident. Lined up with the
     row's text. */
  .date-section {
    padding: var(--sp-4) var(--sp-5) var(--sp-1) calc(var(--sp-2) + var(--sp-5));
    font-size: var(--text-xs);
    font-weight: 500;
    color: var(--fg-subtle);
  }
  /* "Needs your reply" and "Invites", and the rows under them, sit on one
     tinted band each, inset to the list's own row margins. */
  .date-section.band {
    margin-inline: var(--sp-2);
    padding: var(--sp-3) var(--sp-3) var(--sp-1) var(--sp-5);
    border-radius: var(--radius-lg) var(--radius-lg) 0 0;
    background: var(--section-tint);
  }
  .date-section.band.band-end {
    border-radius: var(--radius-lg);
  }

  /* Each row is the shared `.list-row` card (app.css's "Lists"); what is
     here is the thread row's own layout inside it. Two lines in the column's
     usual width, who and when over what it is about; one line once the column
     is dragged wide enough to hold all three side by side. */
  .row {
    display: grid;
    grid-template:
      'who side' auto
      'gist gist' auto
      / minmax(0, 1fr) auto;
    gap: 1px var(--sp-3);
    align-items: baseline;
    padding: var(--sp-2) var(--sp-3) var(--sp-2) var(--sp-5);
  }
  @container (min-width: 560px) {
    .row {
      /* All of the list's width: the gist runs on to the date at the far
         edge, so a list with nothing open beside it shows as much of each
         message as it has room for, rather than stopping half way across a
         wide window. The names' column grows a little with the list. */
      grid-template: 'who gist side' auto / clamp(168px, 18cqi, 240px) minmax(0, 1fr) auto;
      column-gap: var(--sp-4);
    }
  }
  /* Picked, one of several: the same tint as the open row, a shade deeper. */
  .row.checked {
    background: color-mix(in oklab, var(--accent) 18%, transparent);
  }
  /* A row in one of the tinted bands: square between neighbours, rounded at
     the bottom of the band, with hover, selection and picking still on top. */
  .row.band {
    border-radius: 0;
    background: var(--section-tint);
  }
  .row.band.band-end {
    border-radius: 0 0 var(--radius-lg) var(--radius-lg);
  }
  .row.band:hover {
    background: var(--bg-hover);
  }
  .row.band.sel {
    background: var(--bg-selected);
  }
  .row.band.checked {
    background: color-mix(in oklab, var(--accent) 18%, transparent);
  }
  .dot,
  .tick {
    position: absolute;
    color: var(--accent);
  }
  .dot {
    left: 7px;
    top: calc(var(--sp-2) + 7px);
    width: 6px;
    height: 6px;
    border-radius: 50%;
  }
  .dot.on {
    background: var(--accent);
  }
  .tick {
    left: 4px;
    top: calc(var(--sp-2) + 4px);
    display: grid;
  }
  .who {
    grid-area: who;
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
  }
  .from {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-base);
    color: var(--fg-muted);
  }
  /* How many messages: a bare number beside the names, which it counts. */
  .count {
    flex: none;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .gist {
    grid-area: gist;
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    min-width: 0;
  }
  /* The subject with the start of the message running on after it, on the one
     line, so a short subject shows more and a long one simply hides the rest. */
  .words {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
  }
  .subject {
    color: var(--fg-muted);
  }
  .snippet {
    margin-left: var(--sp-2);
    color: var(--fg-subtle);
  }
  /* Unread is the words at full brightness and a little heavier; read mail
     stays a step back, so the two can be told apart from across the list. */
  .row.unread .from {
    font-weight: 600;
    color: var(--fg);
  }
  .row.unread .subject {
    font-weight: 500;
    color: var(--fg);
  }
  .side {
    grid-area: side;
    display: flex;
    align-items: center;
    gap: 6px;
    align-self: center;
  }
  .mark {
    flex: none;
    display: grid;
    place-items: center;
    color: var(--fg-subtle);
  }
  .mark.priority,
  .mark.starred {
    color: var(--journal-accent, var(--accent));
  }
  .date {
    flex: none;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .row.unread .date {
    color: var(--fg-muted);
  }
  /* Which account, in the unified Inbox: a short bar at the far edge. A dot
     beside the name read as a second way of saying unread. */
  .acct {
    flex: none;
    width: 3px;
    height: 12px;
    border-radius: 2px;
  }
  /* The category a decision model sorted the thread into: a quiet word -- the
     tab it is filed under already says what kind of mail it is; this says which
     of the person's own names for it. */
  .sorted {
    flex: none;
    max-width: 40%;
    overflow: hidden;
    font-size: 11px;
    font-weight: 500;
    color: var(--fg-subtle);
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  /* A follow-up's pill: the same quiet word, in the accent, since why it is at
     the top is the one thing on the row worth saying first. */
  .sorted.waiting {
    color: var(--journal-accent, var(--accent));
    font-weight: 600;
  }

  /* A follow-up row and its tick. The row keeps its own card; the tick sits
     in a gutter the row leaves at its right edge, so it covers nothing. */
  .follow-row {
    position: relative;
  }
  .row.follow {
    padding-right: calc(var(--sp-3) + 28px);
  }
  /* Hovering the tick is still hovering the row it belongs to. */
  .follow-row:hover .row:not(.sel):not(.checked) {
    background: var(--bg-hover);
  }

  /* An invitation row and its answers. Room is left under the row's two
     lines for the three small buttons, which sit in that space rather than
     inside the row button so answering never opens the thread. */
  .invite-row {
    position: relative;
  }
  .row.invite {
    padding-bottom: calc(var(--sp-2) + 28px);
  }
  .invite-row:hover .row:not(.sel):not(.checked) {
    background: var(--bg-hover);
  }
  .invite-actions {
    position: absolute;
    right: calc(var(--sp-2) + var(--sp-3));
    bottom: var(--sp-2);
    display: flex;
    gap: 6px;
  }
  .invite-act {
    padding: 2px 9px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--bg-raised);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 500;
    transition:
      background var(--fast) var(--ease),
      color var(--fast) var(--ease),
      border-color var(--fast) var(--ease);
  }
  .invite-act:hover,
  .invite-act:focus-visible {
    border-color: var(--accent);
    color: var(--accent);
    outline: none;
  }
  .follow-done {
    position: absolute;
    top: 50%;
    right: calc(var(--sp-2) + 6px);
    translate: 0 -50%;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    color: var(--fg-faint);
    transition:
      background var(--fast) var(--ease),
      color var(--fast) var(--ease);
  }
  .follow-done:hover,
  .follow-done:focus-visible {
    background: color-mix(in oklab, var(--accent) 14%, transparent);
    color: var(--journal-accent, var(--accent));
    outline: none;
  }

  .sorted-mark {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex: none;
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--fg-muted);
  }

  /* The open thread's Priority mark in the reading pane's header. */
  .priority-mark {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex: none;
    color: var(--journal-accent, var(--accent));
    font-size: var(--text-xs);
    font-weight: 600;
  }

  /* Beside the list, out of the flow so the list can widen under it as it
     goes (see `slide`), and as wide as what the list leaves. */
  .main {
    position: absolute;
    top: 0;
    right: 0;
    height: 100%;
    width: calc(100% - var(--list-at));
    display: flex;
    flex-direction: column;
  }
  .thread-head {
    display: flex;
    flex-direction: column;
    flex: none;
  }
  .subject-block {
    padding: var(--sp-5) var(--sp-6) var(--sp-2);
  }
  .subject-block h1 {
    margin: 0;
    font-size: var(--text-xl);
    font-weight: 700;
    letter-spacing: -0.02em;
    line-height: var(--leading-tight);
    overflow-wrap: anywhere;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin: 6px 0 0;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  /* A small round dot between the facts, drawn rather than typed: the
     middle-dot glyph sits on whatever baseline the font gives it, which
     beside an 8px account dot and an icon read as a stray full stop. */
  .meta .sep {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: currentColor;
    opacity: 0.6;
    font-size: 0;
  }
  .meta-acct {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .meta .acct {
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  /* "Not a newsletter?": a word in the line, in the accent, not a button's
     box -- the snoozed banner's Unsnooze is the same kind of thing. */
  .meta-link {
    color: var(--journal-accent, var(--accent));
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .meta-link:hover {
    text-decoration: underline;
  }
  .meta-link.unsub {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .recent-actions {
    display: flex;
    gap: var(--sp-2);
    margin: var(--sp-2) 0 0;
    font-size: var(--text-xs);
    color: var(--fg-faint);
  }
  .recent-actions .sep {
    opacity: 0.5;
  }
  .snoozed-banner {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    margin: var(--sp-2) 0 0;
    padding: 4px var(--sp-3);
    border-radius: var(--radius-pill);
    background: color-mix(in oklab, var(--accent) 10%, transparent);
    color: var(--fg-muted);
    font-size: var(--text-xs);
  }
  .snoozed-banner .link {
    color: var(--journal-accent, var(--accent));
    font-weight: 600;
  }
  .summary-panel {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-4);
    border-bottom: 1px solid var(--border);
    background: color-mix(in oklab, var(--accent) 6%, transparent);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .summary-panel p {
    flex: 1;
    min-width: 0;
    margin: 0;
    line-height: var(--leading-normal);
  }
  .summary-panel .close {
    flex: none;
    display: grid;
    place-items: center;
    color: var(--fg-faint);
  }
  .summary-panel .close:hover {
    color: var(--fg);
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
  }

  /* Inset the way `MailThread`'s own messages are, so the reply lines up
     under the message it answers rather than running edge to edge. */
  /* Room at the end for the floating assistant button, which would otherwise
     sit on the reply's own tools once it is scrolled all the way down. */
  .inline-reply {
    padding: 0 var(--sp-5) var(--fab-clear);
    container-type: inline-size;
  }

  /* What the pane above does not say: how to pick more. */
  .bulk-hint kbd {
    padding: 0 4px;
    border-radius: 4px;
    background: var(--bg-hover);
    font-family: inherit;
    font-size: var(--text-xs);
    color: var(--fg-faint);
  }
  .bulk-hint {
    flex: none;
    margin: var(--sp-2) var(--sp-4);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    line-height: var(--leading-normal);
  }

  /* ── On a phone ─────────────────────────────────────────────────────
     One column. The list has the whole width; a thread, or a message being
     written, is a screen over it (`phoneDetail`). The list stays under it,
     scrolled where it was, only hidden -- so back finds it as it was left.
     Everything here is under `data-phone`: the desktop is as it was. */
  :global([data-phone]) .list {
    width: 100%;
    border-right: 0;
  }
  :global([data-phone]) .list.behind {
    visibility: hidden;
  }
  :global([data-phone]) .main {
    inset: 0;
    width: 100%;
  }

  :global([data-phone]) .follow-note {
    padding: var(--sp-1) var(--sp-1) var(--sp-1) var(--sp-3);
  }
  :global([data-phone]) .follow-note-link {
    min-height: 36px;
    padding: 0 var(--sp-1);
  }
  :global([data-phone]) .follow-note-dismiss {
    width: 36px;
    height: 36px;
  }
  :global([data-phone]) .load-more {
    min-height: 48px;
  }

  /* The last row clears the assistant's button, which floats over the end
     of the list. */
  :global([data-phone]) .thread-rows {
    padding-bottom: var(--fab-clear);
  }
  /* "Not needed" on a follow-up, in a gutter wide enough to hit. */
  :global([data-phone]) .row.follow {
    padding-right: calc(var(--sp-2) + 44px);
  }
  :global([data-phone]) .follow-done {
    width: 44px;
    height: 44px;
    right: 0;
  }

  :global([data-phone]) .subject-block {
    padding: var(--sp-4) var(--sp-4) var(--sp-2);
  }
  :global([data-phone]) .subject-block h1 {
    font-size: var(--text-lg);
  }
  :global([data-phone]) .snoozed-banner .link,
  :global([data-phone]) .meta-link {
    min-height: 32px;
    padding: 0 var(--sp-1);
  }
  :global([data-phone]) .summary-panel {
    max-height: 28vh;
    overflow-y: auto;
    padding: var(--sp-2) var(--sp-2) var(--sp-2) var(--sp-4);
  }
  :global([data-phone]) .summary-panel .close {
    width: 40px;
    height: 40px;
    margin: -8px 0;
  }
  :global([data-phone]) .main .scroll {
    padding-bottom: var(--fab-clear);
    overscroll-behavior: contain;
  }

  /* Writing a reply or a forward: a screen over the thread, as a new message
     is over the list. The thread under it is hidden, not taken out, so it is
     as it was when the reply goes. */
  :global([data-phone]) .main.replying .thread-head,
  :global([data-phone]) .main.replying .summary-panel,
  :global([data-phone]) .main.replying .scroll > :global(:not(.inline-reply)) {
    visibility: hidden;
  }
  :global([data-phone]) .inline-reply {
    position: absolute;
    inset: 0;
    z-index: 5;
    display: flex;
    flex-direction: column;
    padding: 0;
  }

  /* A phone's row is three lines, not the desktop's two squeezed: who and
     when, then the subject, then the start of the message, with a category
     or follow-up word wrapping under rather than taking width from them. */
  :global([data-phone]) .gist {
    flex-wrap: wrap;
  }
  :global([data-phone]) .words {
    display: flex;
    flex: 1 1 100%;
    flex-direction: column;
    gap: 1px;
    overflow: visible;
    white-space: normal;
  }
  :global([data-phone]) .subject,
  :global([data-phone]) .snippet {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global([data-phone]) .snippet {
    margin-left: 0;
  }
  /* Scrolled to its end, the last of it stands clear of the floating bar. */
  :global([data-phone]) .scroll::after {
    content: '';
    display: block;
    height: var(--bar-clear);
  }
</style>
