<script lang="ts">
  // The Mail app's main pane: the thread list, `VirtualList`-backed so a
  // hundred-thousand-message mailbox costs the same DOM as a hundred, and
  // the reading pane beside it -- the journal's `EntryList` + `Editor` shape,
  // folded into one component the way the library and the todo app do.

  import { onMount, untrack } from 'svelte'
  import { userAgentMac } from '../../lib/platform'
  import { accounts } from '../../lib/accounts/accounts.svelte'
  import { accountColor } from '../../lib/ui/avatar'
  import {
    MAIL_ONLY,
    categoryTabCount,
    followUpScope,
    followUpStall,
    isBulkCategory,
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
    threadRowDate,
    unifiedMailboxId,
    waitingOnYou,
    weekdayAndTime,
    draftsShownInThread,
    messagesShownInThread,
    withDateSections,
    withFollowUpSections,
    type ListRow,
    type MailOnly,
  } from '../../lib/mail/mail'
  import { listening } from '../../lib/player/listen.svelte'
  import { mail } from '../../lib/mail/mail.svelte'
  import { screener } from '../../lib/mail/screener.svelte'
  import * as mailApi from '../../lib/mail/mail-api'
  import { notify } from '../../lib/ui/notify.svelte'
  import { openExternal } from '../../lib/shell/open-external'
  import { panels } from '../../lib/ui/panels.svelte'
  import { closesOnBack, details, phone } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import type { TopBarAction } from '../../lib/ui/topbar'
  import { toTopBar, type ListBarSpec, type ListBarView } from '../../lib/ui/list-bar'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { swipeBetween } from '../../lib/ui/swipe-between'
  import type { SwipeAction } from '../../lib/ui/swipe'
  import { sorting } from '../../lib/mail/sorting.svelte'
  import { app, handle } from '../../lib/state.svelte'
  import {
    askedLine,
    manyDetail,
    needsAttention,
    offerDetail,
    summarize,
    unsubscribeLabel,
  } from '../../lib/mail/unsubscribe'
  import { todo } from '../../lib/todo/todo.svelte'
  import { calendar } from '../../lib/calendar/calendar.svelte'
  import { notes } from '../../lib/notes/notes.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import ActionPane from '../ui/ActionPane.svelte'
  import { compactCount, plural, relativeTime } from '../../lib/format'
  import { todayIso } from '../../lib/time'
  import type { IconName } from '../../lib/icons'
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
  } from '../../lib/types'
  import ChoiceDialog from '../ui/ChoiceDialog.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Loading from '../ui/Loading.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import MailCleanup from './MailCleanup.svelte'
  import MailCompose from './MailCompose.svelte'
  import MailFollowUpBanner from './MailFollowUpBanner.svelte'
  import MailHome from './MailHome.svelte'
  import MailLabelPicker from './MailLabelPicker.svelte'
  import MailScheduled from './MailScheduled.svelte'
  import MailOutbox from './MailOutbox.svelte'
  import OutboxAlert from './OutboxAlert.svelte'
  import MailRemoveAll from './MailRemoveAll.svelte'
  import MailReplyBar from './MailReplyBar.svelte'
  import MailScreener from './MailScreener.svelte'
  import MailSnoozePicker from './MailSnoozePicker.svelte'
  import MailThread from './MailThread.svelte'
  import MailThreadDrafts from './MailThreadDrafts.svelte'
  import ThreadRow from './ThreadRow.svelte'
  import PaneResizer from '../ui/PaneResizer.svelte'
  import UnsubscribeResults from './UnsubscribeResults.svelte'
  import VirtualList from '../ui/VirtualList.svelte'
  import { pinned } from '../../lib/shell/appwindow'
  import { handedOver } from '../../lib/shell/handed-over'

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
          : 'Outbox'
        : mail.mailbox
          ? mailboxDisplayName(mail.mailbox)
          : 'Mail',
  )

  /** Is the list every account's, under a name that does not say so? "Sent"
   *  alone would read as one account's Sent; "All inboxes" already says it. */
  const everyAccount = $derived(
    !screener.open &&
      (mail.sendsView
        ? mail.sendsView.account === null
        : unifiedView && !!mail.mailbox && mail.mailbox.id !== unifiedMailboxId('inbox')),
  )

  const mailAccounts = $derived(accounts.list.filter((a) => a.services.mail))

  /** Every mail account, in the order their dots take `accountColor`'s
   *  palette -- the order Settings and the sidebar list them in. */
  const accountIds = $derived(mailAccounts.map((a) => a.id))

  /** A row's account dot, only while the list really holds more than one
   *  account's mail: a dot the same on every row says nothing. */
  const accountDots = $derived(
    unifiedView && new Set(mail.shownThreads.map((t) => t.accountId)).size > 1 ? accountIds : null,
  )

  /** The line under the heading: how much of what is listed is unread, from
   *  the same count the sidebar row shows -- nothing until that has loaded,
   *  rather than a "0 unread" that is not yet true. */
  const unreadLine = $derived.by(() => {
    if (screener.open) {
      return screener.count > 0 ? `${screener.count.toLocaleString()} waiting` : ''
    }
    const sends = mail.sendsView
    if (sends?.list === 'scheduled') {
      const waiting = mail.scheduled.filter(
        (s) => sends.account === null || s.draft.accountId === sends.account,
      ).length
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
    if (unread > 0) return `${unread.toLocaleString()} unread`
    // Good news in an Inbox, and nothing to say in Sent or Trash.
    return box?.role === 'inbox' ? 'Nothing unread' : ''
  })

  /** Each category chip's mark. `user` for Important, which is mail a
   *  person wrote to you; a plain ring for whatever the rules could not place,
   *  since the three dots are the menu at the end of the row. */
  const TAB_ICONS: Record<MailCategory | 'all', IconName> = {
    all: 'inbox',
    priority: 'flag',
    important: 'user',
    other: 'circle',
    newsletter: 'newspaper',
    promotion: 'tag',
    notification: 'bell',
  }

  const ONLY_ICONS: Record<MailOnly, IconName> = {
    unread: 'mail',
    starred: 'star',
    attachments: 'paperclip',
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

  /** One category as the list bar's view, `null` for All. */
  function categoryView(category: SortCategory | null): ListBarView {
    const key = category?.id ?? null
    const count = categoryTabCount(mail.categoryCounts, key)
    const number = tabNumber(count)
    return {
      id: key ?? 'all',
      label: category ? category.name || 'Unnamed category' : 'All',
      icon: category ? TAB_ICONS[category.treatAs] : TAB_ICONS.all,
      count: number ? compactCount(number) : undefined,
      fresh: count.unread > 0,
      on: mail.category === key,
      run: () => mail.setCategory(key),
    }
  }

  /** About what a chip takes: its padding, its words and, on the open one,
   *  its number. A row that guesses short wraps rather than breaking. */
  function chipWidth(label: string, number?: number | string): number {
    return 26 + label.length * 6.8 + (number ? 8 + String(number).length * 7 : 0)
  }

  /** The categories over the list, in words: All and the tabs for as long as
   *  they fit, then More for the rest -- named for the open one when it is
   *  one of those. Only the open chip says its number, so that more of them
   *  have room to say their name. A phone's title menu lists every one. */
  function categoryViews(): ListBarView[] {
    if (phone.on) return [null, ...categories].map(categoryView)
    const chips = [null, ...visibleTabs].map((c) => {
      const view = categoryView(c)
      if (view.on) return { category: c, view }
      const unread = categoryTabCount(mail.categoryCounts, c?.id ?? null).unread
      // The dot alone on a closed one; how much is in its title.
      const title = unread > 0 ? `${view.label}, ${unread.toLocaleString()} unread` : undefined
      return { category: c, view: { ...view, count: undefined, title } }
    })
    // The bar's padding and the strip's own.
    const room = (listWidth || 400) - 38
    const widths = chips.map(({ view }) => chipWidth(view.label, view.count))
    const all = widths.reduce((sum, w) => sum + w, 0)
    let shown = chips.length
    if (hiddenCategories.length > 0 || all > room) {
      const openOne = categories.find((c) => c.id === mail.category)
      const openAt = chips.findIndex(({ view }) => view.on)
      for (shown = chips.length; shown > 1; shown--) {
        const inside = openAt >= 0 && openAt < shown
        const more = !inside && openOne ? categoryView(openOne) : null
        const taken = widths.slice(0, shown).reduce((sum, w) => sum + w, 0)
        if (taken + chipWidth(more?.label ?? 'More', more?.count) <= room) break
      }
    }
    const views = chips.slice(0, shown).map(({ view }) => view)
    const rest = [...chips.slice(shown).map((c) => c.category!), ...hiddenCategories]
    if (rest.length === 0) return views
    const open = rest.find((c) => c.id === mail.category)
    const more = open ? categoryView(open) : null
    views.push({
      id: 'more',
      label: more ? more.label : 'More',
      count: more?.count,
      on: !!open,
      run: () => {},
      menu: () => moreCategoryMenu(rest),
    })
    return views
  }

  /** The "More" menu at the end of the tab strip: every category that is
   *  not shown as a tab, with its count. */
  function moreCategoryMenu(rest: SortCategory[]): MenuItem[] {
    return rest.map((category) => {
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
    return at ? relativeTime(at) : undefined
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
  const NEWSLETTER_TIP = 'Unsubscribe from many senders at once.'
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
    (mail.openThread?.recentActions ?? []).flatMap((action) => {
      const text = recentActionLine(action)
      return text === null ? [] : [{ text, failed: action.state.type === 'failed' }]
    }),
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

  /** Rows that go wherever a conversation can be moved: marking it as
   *  spam -- or, in Spam, saying it is not -- and blocking whoever sent it,
   *  or all of them. Spam is these conversations; a block is their next mail
   *  too. Not in Sent or Drafts, which are the person's own. */
  function unwantedItems(
    ids: ThreadId[],
    senders: { ref: SenderRef; name: string }[],
  ): (MenuItem | false)[] {
    if (!unsubscribable) return []
    const spam = mail.emptiableRole === 'spam'
    return [
      spam
        ? { label: 'Not spam', icon: 'inbox', run: () => void mail.notSpamMany(ids) }
        : { label: 'Mark as spam', icon: 'alert', run: () => void mail.spamMany(ids) },
      blockItem(senders),
    ]
  }

  function blockItem(senders: { ref: SenderRef; name: string }[]): MenuItem | false {
    if (senders.length === 0) return false
    const names = new Map(senders.map((s) => [s.ref.email.toLowerCase(), s.name || s.ref.email]))
    const who = names.size === 1 ? [...names.values()][0]! : plural(names.size, 'sender')
    return {
      label: `Block ${who}`,
      icon: 'ban',
      run: () =>
        void mail.blockSenders(
          { addresses: [...names.keys()], domains: [] },
          senders.map((s) => s.ref),
          who,
        ),
    }
  }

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
        label: `Trash all from ${who}…`,
        icon: 'trash',
        danger: true,
        run: () => openRemoveAll(refs, false),
      },
      unsubscribable && {
        label: `Trash all and unsubscribe…`,
        icon: 'mail-x',
        danger: true,
        run: () => openRemoveAll(refs, true),
      },
    ]
  }

  /** The "Remove all" rows for one message's sender, for the open thread's
   *  sender menu. Empty when it is one of the account's own addresses. */
  function senderRemoveItems(message: MailMessageDetail): MenuItem[] {
    if (isOwn(message)) return []
    const sender = senderOf(message)
    return tidyMenu([blockItem([sender]), ...removeAllItems([sender])])
  }

  function isOwn(message: MailMessageDetail): boolean {
    return accounts.ownAddresses(message.accountId).has(message.from.email.toLowerCase())
  }

  function senderOf(message: MailMessageDetail): { ref: SenderRef; name: string } {
    return {
      ref: { account: message.accountId, email: message.from.email },
      name: message.from.name || message.from.email,
    }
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
    const sender = removeWho
      ? [
          {
            ref: { account: t.accountId, email: removeWho.email },
            name: removeWho.name || removeWho.email,
          },
        ]
      : []
    return tidyMenu([
      { label: 'Open', icon: 'inbox', run: () => void mail.openThreadById(t.id) },
      // No Ctrl-click on a phone: a long press picks the first, and a tap
      // picks each one after it -- see `clickRow`.
      phone.on && { label: 'Select', icon: 'check', run: () => mail.toggleChecked(t.id) },
      // First after Open on a follow-up: being done with what it is waiting
      // on is the one thing its place at the top asks of somebody.
      t.followUp && {
        label: 'Remove from follow-ups',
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
        label: `Always prioritize ${vip.name || vip.email}`,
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
      { label: 'Archive', icon: 'archive', run: () => void mail.archive(t.id) },
      ...unwantedItems([t.id], sender),
      SEP,
      ...removeAllItems(sender),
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
   * What swiping a row to the right does: read or unread, then snooze. A
   * follow-up's first is to be done with it instead. Nothing for Sent and
   * Drafts, which hold what the person wrote. The same are in the row's menu.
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
    // A follow-up's own: being done with what it waits on.
    const done: SwipeAction | null = t.followUp
      ? {
          label: 'Remove from follow-ups',
          icon: 'tick',
          color: 'var(--success)',
          goes: true,
          run: () => mail.dismissFollowUp(t.id),
        }
      : null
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
    return done ? [done, second] : [first, second]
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
    if (isUnifiedMailbox(box)) return `every account’s ${mailboxDisplayName(box)}`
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
    else notify.success(`Deleted ${plural(count, 'conversation')} forever`, { body: name })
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
      { label: 'Archive', icon: 'archive', run: () => void mail.archiveMany(ids) },
      ...unwantedItems(ids, pickedRemoveSenders),
      SEP,
      ...removeAllItems(pickedRemoveSenders),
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

  /** What a row in the list does, and says, that only the list knows. */
  const rows = {
    swipeRight,
    swipeLeft,
    click: clickRow,
    menu: menuFor,
    date: rowDate,
    accountLabel,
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
      notify.info('This sender gives no way to unsubscribe.', { key: 'mail-unsubscribe' })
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
            label: web ? 'Open their website' : unsubscribeLabel(offer.via),
            run: () => void unsubscribeOne(ids, offer, false),
          },
          {
            label: web ? 'Open website and archive' : 'Unsubscribe and archive',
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
        notify.info('Their website is open in your browser', {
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
  /** Under this width the list and the overview beside it are each too narrow
   *  to read, so the list has the window until the overview is asked for. */
  const WIDE = 960
  let windowWidth = $state(window.innerWidth)
  let homeAsked = $state(false)
  // Picking another mailbox puts the list back first.
  let lastMailbox = untrack(() => mail.selectedMailbox)
  $effect(() => {
    const box = mail.selectedMailbox
    if (box !== lastMailbox) {
      lastMailbox = box
      phoneHome = false
      homeAsked = false
    }
  })

  /** Beside the list, the mail home shows when nothing is open -- the list
   *  keeps its usual width and the pane is never left empty. Picking threads
   *  leaves it where it is, so nothing on the page moves under the pointer. */
  const homeShown = $derived(
    !phone.on &&
      (windowWidth >= WIDE || homeAsked) &&
      mail.composing === null &&
      (mail.selectedThread === null || mail.checked.size > 0) &&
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
   *  the mail home with nothing open. A phone's picked threads are picked in
   *  the list, so the thread is not over it then. */
  const paneOpen = $derived(
    (mail.composing !== null && !mail.composeInline) ||
      ((!phone.on || mail.checked.size === 0) && mail.openThread !== null) ||
      homeShown,
  )

  // ── On a phone ───────────────────────────────────────────────────────
  //
  // There is room for the list or for what was opened from it, never both:
  // see `details` in `lib/phone/phone.svelte.ts`. The reading pane -- a thread, or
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

  // With threads picked, back lets go of them before it leaves the list.
  closesOnBack(
    () => phone.on && mail.checked.size > 0,
    () => mail.clearChecked(),
    { step: true },
  )

  // A phone's ‹ › and sideways swipe on the subject: the list's next and
  // previous, as `j` and `k` are. Neither for a thread the list does not hold.
  const threadStep = $derived.by(() => {
    const at = mail.shownThreads.findIndex((t) => t.id === mail.selectedThread)
    const by = (step: 1 | -1) =>
      at >= 0 && mail.shownThreads[at + step] ? () => mail.moveSelection(step) : null
    return { prev: by(-1), next: by(1) }
  })

  /** The open thread's scrolling box. Another thread starts at its top. */
  let threadScroll = $state<HTMLElement | null>(null)
  const openId = $derived(mail.openThread?.thread.id)
  $effect(() => {
    if (openId && phone.on) untrack(() => threadScroll)?.scrollTo(0, 0)
  })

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
                if (handedOver('todo', task.id)) return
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
          const event = {
            day: todayIso(),
            // The next whole hour, kept inside today.
            startMinutes: Math.min((new Date().getHours() + 1) * 60, 23 * 60),
            minutes: 60,
            title: subject,
          }
          if (handedOver('calendar', `new:${JSON.stringify(event)}`)) return
          if (!(await app.goTo('calendar'))) return
          await calendar.newEvent(event)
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
          // Written before another window is asked to read it.
          if (pinned && pinned !== 'notes' && notes.open) {
            await notes.flush()
            if (handedOver('notes', `note:${notes.open.id}`)) return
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
    const theirs = [...open.messages].reverse().find((m) => !isOwn(m))
    return tidyMenu([
      // A phone's way to it: the waiting line under the subject is words only.
      !!open.thread.followUp && {
        label: 'Remove from follow-ups',
        icon: 'tick',
        run: () => void mail.dismissFollowUp(open.thread.id),
      },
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
        label: offer.askedAt ? 'Unsubscribe again' : 'Unsubscribe',
        icon: 'mail-x',
        run: () => unsubscribeOpen(open.thread.id, offer),
      },
      ...unwantedItems([open.thread.id], theirs ? [senderOf(theirs)] : []),
      SEP,
      ...bridgeItems(open, newest),
      SEP,
      canListen && {
        label: listeningToOpen ? 'Stop reading aloud' : 'Listen to a summary',
        icon: listeningToOpen ? 'stop' : 'play',
        run: toggleListen,
      },
      canSummarize && {
        label: 'Summarize',
        icon: 'sparkle',
        disabled: mail.summarizing,
        run: () => void mail.summarizeOpenThread(),
      },
    ])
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
        label: 'Archive',
        icon: 'archive',
        run: () => void mail.archive(open.thread.id),
      },
      {
        id: 'snooze',
        label: 'Snooze…',
        icon: 'clock',
        run: () => (mail.wantsSnooze = [open.thread.id]),
      },
      mail.emptiableRole === 'trash' && box
        ? {
            id: 'delete-forever',
            label: 'Delete forever…',
            icon: 'trash',
            danger: true,
            run: () => (mail.wantsForever = { ids: [open.thread.id], mailbox: box }),
          }
        : {
            id: 'trash',
            label: 'Trash',
            icon: 'trash',
            run: () => void mail.trash(open.thread.id),
          },
      {
        id: 'priority',
        label: priority ? 'Remove from priority' : 'Mark as priority',
        icon: 'flag',
        on: priority,
        run: () => void mail.setPriority(open.thread.id, !priority),
      },
      {
        id: 'unread',
        label: 'Mark unread',
        shortcut: 'mail:mark-unread',
        icon: 'mail',
        run: () => void mail.markUnread(open.thread.id),
      },
      {
        id: 'label',
        label: 'Label…',
        icon: 'tag',
        run: () => (mail.wantsLabel = [open.thread.id]),
      },
      canSummarize && {
        id: 'summarise',
        label: 'Summarize',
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
      shortcut: key === 'unread' ? 'mail:only-unread' : undefined,
      checked: mail.only.has(key),
      run: () => mail.toggleOnly(key),
    }))

  let listWidth = $state(0)

  /** On a phone, the category the list is narrowed to: its views are behind
   *  the title, so the title is what says which one is open. */
  const phoneCategory = $derived(
    phone.on && showTabs && !mail.sendsView && !mail.searchQuery.trim()
      ? (categories.find((c) => c.id === mail.category) ?? null)
      : null,
  )

  /** The list’s one bar: beside a pointer it is drawn over the list, on a
   *  phone it is the top bar. */
  const listSpec = $derived.by((): ListBarSpec => {
    const box = mail.mailbox
    const tabs = showTabs && !mail.sendsView && !mail.searchQuery.trim()
    const views = tabs ? categoryViews() : undefined
    const narrowed = phoneCategory ? categoryCountOf(phoneCategory.id) : null
    return {
      title: phoneCategory ? phoneCategory.name || 'Unnamed category' : heading,
      detail:
        (narrowed
          ? [heading, narrowed.unread > 0 && `${narrowed.unread.toLocaleString()} unread`]
          : [everyAccount && 'All accounts', unreadLine]
        )
          .filter(Boolean)
          .join(' · ') || undefined,
      views,
      viewsLabel: 'Mail categories',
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
        label: 'New message',
        icon: 'pencil',
        shortcut: 'app:new',
        run: () => void mail.compose(),
      },
      actions: [
        {
          id: 'sync',
          label: syncing ? 'Syncing…' : syncHint ? `Sync now. Last synced ${syncHint}` : 'Sync now',
          row: syncing ? undefined : { label: 'Sync now', hint: syncHint },
          icon: 'refresh',
          busy: syncing,
          disabled: syncing,
          run: () => void mail.syncAll(syncScope.length > 0 ? syncScope : undefined),
        },
      ],
      more: () =>
        tidyMenu([
          // A window too narrow to keep it beside the list.
          !phone.on &&
            !homeShown &&
            mail.openThread === null &&
            windowWidth < WIDE && {
              label: 'Overview',
              icon: 'grid',
              run: () => (homeAsked = true),
            },
          { label: 'Quick cleanup', icon: 'broom', run: () => openCleanup() },
          !mail.sendsView &&
            !!mail.emptiableRole &&
            !!box &&
            (mail.threads.length > 0 || mail.only.size > 0) && {
              label: `Empty ${mailboxDisplayName(box)}…`,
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
        label: 'Archive',
        icon: 'archive',
        run: () => void mail.archiveMany(ids),
      },
      mail.emptiableRole !== 'trash' && {
        id: 'trash',
        label: 'Trash',
        icon: 'trash',
        run: () => void mail.trashMany(ids),
      },
      !!mail.emptiableRole &&
        !!box && {
          id: 'delete-forever',
          label: 'Delete forever…',
          // Elsewhere the keys move to the trash.
          shortcut: mail.emptiableRole === 'trash' ? undefined : 'none',
          icon: 'trash',
          danger: true,
          run: () => (mail.wantsForever = { ids, mailbox: box }),
        },
      unread
        ? {
            id: 'mark-read',
            label: 'Mark read',
            icon: 'check',
            run: () => void mail.markReadMany(ids),
          }
        : {
            id: 'mark-unread',
            label: 'Mark unread',
            icon: 'mail',
            run: () => void mail.markUnreadMany(ids),
          },
      !inSnoozedView && {
        id: 'snooze',
        label: 'Snooze…',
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
          label: 'Unsubscribe…',
          icon: 'mail-x',
          run: () => (mail.wantsUnsubscribe = ids),
        },
    ]
  })

  /** What the picked threads' action pane offers: archive first, the rest in
   *  order, and what the row menu has beyond them under ⋯. */
  const bulkSpec = $derived<ActionPaneSpec>({
    selected: mail.checked.size,
    back: phone.on ? undefined : { label: 'Clear the selection', run: () => mail.clearChecked() },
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
        title: phoneHomeShown ? 'Overview' : undefined,
        back: { label: heading, run: () => closeDetail() },
        step:
          mail.openThread && (threadStep.prev || threadStep.next)
            ? {
                prev: {
                  label: 'Previous conversation',
                  run: () => threadStep.prev?.(),
                  disabled: !threadStep.prev,
                },
                next: {
                  label: 'Next conversation',
                  run: () => threadStep.next?.(),
                  disabled: !threadStep.next,
                },
              }
            : undefined,
        // Everything to do with it is in the action pane (`MailReplyBar`).
      }
    }

    // The overview is a row of the title's menu, over the categories.
    const bar = toTopBar(listSpec)
    const overview: MenuItem = { label: 'Overview', icon: 'grid', run: () => (phoneHome = true) }
    const views = bar.views
    return { ...bar, views: () => tidyMenu([overview, SEP, ...(views?.() ?? [])]) }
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

<svelte:window onfocus={() => mail.windowShown()} bind:innerWidth={windowWidth} />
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
    data-key-list
    data-mail-pane
    bind:clientWidth={listWidth}
  >
    <!-- One row at the top: what can be done to the picked threads takes the
       list's bar, since it is about them and not about the list. A phone's is
       the last thing in the section. -->
    {#if mail.checked.size > 0 && !phone.on && !mail.sendsView && !screener.open}
      <ActionPane spec={bulkSpec} label="Actions for the selected conversations" />
      <p class="sr-only">
        Shift-click or Shift+Down selects a range, {modKey}-click adds one, and X selects the
        highlighted one.
      </p>
    {:else}
      <ListBar spec={listSpec} />
    {/if}

    <!-- Whether or not a thread is open: the list column is always here. -->
    <OutboxAlert inOutbox={mail.sendsView?.list === 'outbox'} />

    {#if screener.open}
      <MailScreener />
    {:else if mail.sendsView?.list === 'scheduled'}
      <MailScheduled accountId={mail.sendsView.account} />
    {:else if mail.sendsView?.list === 'outbox'}
      <MailOutbox accountId={mail.sendsView.account} />
    {:else}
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
          <IconButton icon="close" label="Hide this tip" size="small" onclick={hideNewsletterBar} />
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
            Follow-ups aren’t running. {followUpsNotice}
          </span>
          <button class="follow-note-link" onclick={() => panels.openSettings('sorting')}>
            Open settings
          </button>
          <IconButton
            icon="close"
            label="Dismiss until it changes"
            size="small"
            onclick={() => sorting.dismissStall(followUpsNotice)}
          />
        </div>
      {/if}

      {#if mail.searchQuery.trim()}
        <p class="hint operator-hint">
          Try <code>from:</code>, <code>to:</code>, <code>subject:</code>,
          <code>has:attachment</code>, <code>before:</code>, <code>after:</code>, <code>in:</code>,
          <code>category:</code> or <code>is:unread</code>.
        </p>
        {#if mail.searching && mail.searchResults.length === 0}
          <Loading label="Searching…" centred />
        {:else if mail.searchResults.length === 0}
          <div class="empty-pull" use:pullToRefresh={{ refresh: pullList }}>
            <EmptyState lead="Nothing matched “{mail.searchQuery}”">
              {#snippet note()}Try fewer words, or a different spelling.{/snippet}
              {#snippet action()}
                <!-- The server stops after many pages with nothing kept, on a
                   large mailbox; the cursor is where it would go on from. -->
                {#if mail.searchCursor}
                  <button
                    class="btn btn-outline"
                    disabled={mail.searching}
                    onclick={() => void mail.loadMoreSearchResults()}
                  >
                    Search further back
                  </button>
                {/if}
              {/snippet}
            </EmptyState>
          </div>
        {:else}
          <!-- `SearchMailResult.threads` is the same `Thread` shape every other
             row already draws from -- see `types.ts`'s own doc on why a
             search hit is not a narrower type of its own. -->
          <div class="scroll thread-rows" use:pullToRefresh={{ refresh: pullList }}>
            {#each searchRows as row (rowKey(row))}
              {#if row.type === 'header'}
                <div class="date-section" aria-hidden="true">{row.label}</div>
              {:else}
                <ThreadRow thread={threadOf(row)} unified={unifiedView} dots={accountDots} {rows} />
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
        <div class="empty-pull" use:pullToRefresh={{ refresh: pullList }}>
          <EmptyState lead={onlyEmptyLead(mail.only)}>
            {#snippet action()}
              <button class="btn btn-outline" onclick={() => mail.setOnly(new Set())}>
                Show all mail
              </button>
            {/snippet}
          </EmptyState>
        </div>
      {:else if listEmpty}
        {@const copy = mailboxEmptyCopy(mail.mailbox, inSnoozedView)}
        {@const clear = mail.mailbox?.role === 'inbox' && !inSnoozedView}
        <div class="empty-pull" use:pullToRefresh={{ refresh: pullList }}>
          <EmptyState lead={clear ? 'All clear.' : copy.lead}>
            {#snippet note()}{clear && syncHint ? `Checked ${syncHint}.` : copy.note}{/snippet}
          </EmptyState>
        </div>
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
            {#snippet children(row: ListRow)}
              {#if row.type === 'header'}
                <div class="date-section" aria-hidden="true">{row.label}</div>
              {:else}
                <ThreadRow
                  thread={threadOf(row)}
                  followUp={followUpOf(row)}
                  invite={inviteOf(row)}
                  unified={unifiedView}
                  dots={accountDots}
                  {rows}
                />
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
        defaultWidth={400}
        min={340}
        max={640}
      />
    {/if}
    {#if phone.on && mail.checked.size > 0 && !mail.sendsView}
      <ActionPane spec={bulkSpec} label="Actions for the selected conversations" />
    {/if}
  </section>

  <!-- The open thread's subject and what is said about it: who, how many,
     whether it is snoozed or waiting on somebody. -->
  {#snippet subjectBlock(open: ThreadDetail)}
    <!-- Not the messages under it: a wide one needs a sideways drag for itself. -->
    <div class="subject-block" use:swipeBetween={{ ...threadStep, moves: () => threadScroll }}>
      <h1>{open.thread.subject || '(no subject)'}</h1>
      <div class="meta dotted">
        <span>{plural(open.messages.length, 'message')}</span>
        {#if openAccount && mailAccounts.length > 1}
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
          <span class="priority-mark"><Icon name="flag" size={12} /> Priority</span>
        {/if}
        {#if sorting.categoryOf(open.thread)}
          <span
            class="sorted-mark"
            title={open.thread.sortedAs?.by === 'person' ? 'Sorted by you' : 'Sorted by Jatayu'}
          >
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
          <button
            class="meta-link unsub"
            aria-haspopup="dialog"
            title={askedLine(offer.askedAt) ?? unsubscribeLabel(offer.via)}
            data-shortcut="mail:unsubscribe"
            onclick={() => unsubscribeOpen(open.thread.id, offer)}
          >
            <Icon name="mail-x" size={12} />
            {offer.askedAt ? 'Unsubscribe again' : 'Unsubscribe'}
          </button>
        {/if}
        {#if open.thread.category === 'newsletter'}
          <!-- Filed as a newsletter, which plenty of mail is by mistake: the
               way out is a word away rather than under Move to category. -->
          <button
            class="meta-link"
            aria-haspopup="menu"
            title="Move this sender to another category"
            onclick={(e) => menu.show(e, notNewsletterItems([open.thread.id], 'Move to '))}
          >
            Not a newsletter?
          </button>
        {/if}
        {#if open.thread.snoozedUntil && new Date(open.thread.snoozedUntil) > new Date()}
          <span class="snoozed-banner">
            <Icon name="clock" size={13} />
            <span>Snoozed until {weekdayAndTime(open.thread.snoozedUntil)}</span>
            <button class="link" onclick={() => void mail.unsnooze(open.thread.id)}>Unsnooze</button
            >
          </span>
        {/if}
        <MailFollowUpBanner detail={open} />
      </div>
      {#if recentActionLines.length > 0}
        <p class="recent-actions dotted">
          {#each recentActionLines as line, i (i)}
            <span class:failed={line.failed}>{line.text}</span>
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
            <!-- While threads are ticked the list's pane acts on them, and so
               do the keys: this one keeps its room, unseen, so that there is
               one set of actions and the thread does not move. -->
            <div class:held={mail.checked.size > 0}>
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
            </div>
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
            <IconButton
              icon="close"
              label="Dismiss the summary"
              size="small"
              onclick={() => mail.dismissSummary()}
            />
          </div>
        {/if}
        {#if listeningToOpen && listening.sentences.length > 0}
          <!-- What the voice has said so far, in the summary's place and style.
               The sentence being said is not marked yet. -->
          <div class="summary-panel">
            <Icon name="play" size={14} />
            <p>{listening.sentences.join(' ')}</p>
            <IconButton
              icon="close"
              label="Stop reading aloud"
              size="small"
              onclick={() => listening.stop()}
            />
          </div>
        {/if}
        <div class="scroll" bind:this={threadScroll}>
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
        <MailHome
          onclose={!phone.on && windowWidth < WIDE ? () => (homeAsked = false) : undefined}
        />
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
    detail={`${count === 1 ? 'Its' : 'Their'} messages in ${where} are deleted forever, from your mail account too. This can’t be undone.`}
    confirmLabel="Delete forever"
    onconfirm={confirmForever}
    oncancel={() => (mail.wantsForever = null)}
  />
{/if}

{#if mail.wantsEmpty}
  <ConfirmDialog
    title={`Empty ${mailboxDisplayName(mail.wantsEmpty)}?`}
    detail={`Everything in ${emptyScope(mail.wantsEmpty)} is deleted forever, from your mail account too. This can’t be undone.`}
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
    --list-at: max(340px, min(var(--mail-list-w), 100% - 360px));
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
  .list:global(.sliding) > :global(*) {
    width: var(--slide-w);
    flex-shrink: 0;
  }

  .hint {
    padding: var(--sp-4);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .operator-hint {
    padding: var(--sp-2) var(--sp-4);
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
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .load-more:hover {
    background: var(--bg-hover);
  }

  /* Why there are no follow-ups at the top: one line on the list itself (two
     at most, the whole of it in the title), the way to mend it as words, and a
     cross. */
  .follow-note {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin: 0 var(--sp-4) var(--sp-2);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: 18px;
  }
  .follow-note > :global(svg) {
    flex: none;
    color: var(--fg-subtle);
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
    color: var(--accent);
    font-weight: 500;
    white-space: nowrap;
  }
  .follow-note-link:hover {
    text-decoration: underline;
  }

  /* ── Rows ───────────────────────────────────────────────────────── */

  /* What each row's width query measures (`ThreadRow`). */
  .thread-rows {
    flex: 1;
    min-height: 0;
    padding-bottom: var(--sp-2);
    container-type: inline-size;
  }

  /* A grouping heading over a run of rows -- a date, or a follow-up section
     -- never a button, never focusable: `j`/`k` and a row's own context menu
     read `mail.shownThreads`, which never contains one of these, so there is
     nothing here for either to skip over by accident. On the rows' left
     edge. */
  .date-section {
    padding: var(--sp-4) var(--sp-4) var(--sp-1);
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--fg-muted);
  }

  .sorted-mark {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex: none;
  }

  /* The open thread's Priority mark in the reading pane's header. */
  .priority-mark {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex: none;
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
  .held {
    visibility: hidden;
  }
  .subject-block {
    max-width: 808px;
    padding: var(--sp-5) var(--sp-6) var(--sp-2);
  }
  .subject-block h1 {
    margin: 0;
    font-size: var(--text-lg);
    font-weight: 600;
    letter-spacing: var(--track-title);
    line-height: 24px;
    overflow-wrap: anywhere;
  }
  .meta {
    margin: var(--sp-1) 0 0;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .meta-acct {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .meta .acct {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  /* "Not a newsletter?": a word in the line, in the accent, not a button's
     box -- Unsnooze is the same kind of thing. */
  .meta-link {
    color: var(--accent);
    font-weight: 500;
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
    margin: var(--sp-2) 0 0;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .recent-actions .failed {
    color: var(--danger);
  }
  .snoozed-banner {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .snoozed-banner .link {
    color: var(--accent);
    font-weight: 500;
  }
  .summary-panel {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-6);
    border-bottom: 1px solid var(--border);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .summary-panel > :global(svg) {
    flex: none;
    margin-top: 2px;
    color: var(--wing-ink);
  }
  .summary-panel p {
    flex: 1;
    min-width: 0;
    margin: 0;
    line-height: var(--leading-normal);
  }
  /* Its button is taller than a line of the summary. */
  .summary-panel :global(.icon-button) {
    margin: -4px 0;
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
    max-width: 808px;
    padding: 0 var(--sp-6) var(--fab-clear);
    container-type: inline-size;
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

  :global([data-phone]) .follow-note-link {
    min-height: 40px;
    padding: 0 var(--sp-1);
  }
  :global([data-phone]) .follow-note :global(.icon-button) {
    width: 40px;
    height: 40px;
  }
  :global([data-phone]) .load-more {
    min-height: 48px;
  }

  /* The last row clears the assistant's button, which floats over the end
     of the list. */
  :global([data-phone]) .thread-rows {
    padding-bottom: var(--fab-clear);
  }
  :global([data-phone]) .subject-block {
    padding: var(--sp-4) var(--sp-4) var(--sp-2);
  }
  :global([data-phone]) .snoozed-banner .link,
  :global([data-phone]) .meta-link {
    min-height: 40px;
    padding: 0 var(--sp-1);
  }
  :global([data-phone]) .summary-panel {
    max-height: 28vh;
    overflow-y: auto;
    padding: var(--sp-2) var(--sp-2) var(--sp-2) var(--sp-4);
  }
  :global([data-phone]) .date-section {
    padding-top: var(--sp-5);
  }
  :global([data-phone]) .summary-panel :global(.icon-button) {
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

  /* Scrolled to its end, the last of it stands clear of the floating bar. */
  :global([data-phone]) .scroll::after {
    content: '';
    display: block;
    height: var(--bar-clear);
  }
</style>
