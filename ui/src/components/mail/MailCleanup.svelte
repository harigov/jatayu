<script lang="ts">
  // Quick cleanup: who filled the Inbox most over the last week, month,
  // quarter or year, or ever -- counting only what of theirs is still there --
  // and a way to archive or bin all of it, one sender or several at a time.
  // Or, turned round, who left the most mail older than one of those spans:
  // a sender's back catalogue cleared out, their last month kept. Then only
  // conversations with nothing newer count, since the buttons move whole
  // conversations and a reply from last week is not old mail.
  //
  // Narrowed three ways at once: to one account (it opens on the one the
  // list column was showing, or on every account from the unified Inbox), to
  // one of the person's own categories -- and to the senders whose name or
  // address holds what was typed. The category picks conversations rather
  // than senders, so a shop's receipts stay put when its promotions are
  // cleared out.
  //
  // Every sender is asked for at once, and the list is paged and filtered
  // here: the count costs the same however many rows come back, and typing
  // then narrows rows already on hand rather than running the count again
  // for each word.
  //
  // The list is `inbox_senders`' answer as it stands; acting on a sender
  // hands the store exactly the conversations that answer named
  // (`InboxSender.threads`), so what goes is what the row said, never a
  // fresh "from:" search that might have caught something else since. The
  // dialog stays open afterwards -- clearing out a newsletter is rarely the
  // only thing somebody opened this to do -- and asks again quietly behind
  // the rows it has already dropped.
  //
  // Two more things can be done with a sender than moving their mail. They
  // can be asked to stop (`unsubscribe`), with their conversations archived
  // as well or left where they are; the row then says "Unsubscribed" rather
  // than offering it again as new. And they can be filed under another of
  // the person's categories (`file_threads`, scope sender), their new mail
  // with them -- how the newsletters that are not newsletters get out of
  // that tab in bulk. Both hand over the row's own conversations and
  // accounts, never a bare address, for the reason the archive does.
  //
  // And a sender can be stopped, whether or not they honour an unsubscribe:
  // blocked, or marked as spam (`mail.blockSenders`). Either reaches past the
  // Inbox to everything of theirs, now and as it arrives, which is why it
  // names the address where the rest name conversations.
  //
  // What to tick is the other half: `lib/mail/senders.ts` has the filters, the
  // order and the menu, shared with the panel's noisy senders. Some filters
  // ask about every email a sender ever sent, which takes a moment to count,
  // so the rows come first and the count behind them. "Select likely spam"
  // narrows to those senders as it ticks them, so what is about to go is
  // what is on screen. Everything that moves mail is undone from the pill at
  // the foot of the window (`undo.svelte.ts`), or with Z, from in here too.

  import { untrack } from 'svelte'
  import { accounts } from '../../lib/accounts/accounts.svelte'
  import { focusOnMount } from '../../lib/ui/focus'
  import { humanBytes, plural } from '../../lib/format'
  import type { IconName } from '../../lib/icons'
  import { isTyping } from '../../lib/ui/keys'
  import { senderMatches, threadListDate } from '../../lib/mail/mail'
  import * as mailApi from '../../lib/mail/mail-api'
  import { mail } from '../../lib/mail/mail.svelte'
  import { noisyQuery } from '../../lib/mail/mailhome'
  import { mailHome } from '../../lib/mail/mailhome.svelte'
  import type { MenuItem } from '../../lib/ui/menu'
  import { menu } from '../../lib/ui/menu.svelte'
  import { notify } from '../../lib/ui/notify.svelte'
  import { openExternal } from '../../lib/shell/open-external'
  import { phone } from '../../lib/phone/phone.svelte'
  import {
    filterCounts,
    nameSenders,
    passes,
    SENDER_FILTERS,
    SENDER_SORTS,
    senderFacts,
    senderMenu,
    sortSenders,
    type SenderFilter,
    type SenderSort,
  } from '../../lib/mail/senders'
  import { sorting } from '../../lib/mail/sorting.svelte'
  import { handle } from '../../lib/state.svelte'
  import type {
    AccountId,
    InboxSender,
    InboxSendersArgs,
    SenderRef,
    SortCategory,
    ThreadId,
    UnsubscribeOutcome,
    UnsubscribeVia,
  } from '../../lib/types'
  import { undo } from '../../lib/ui/undo.svelte'
  import {
    askedLine,
    manyDetail,
    needsAttention,
    sortOutcomes,
    summarize,
  } from '../../lib/mail/unsubscribe'
  import ChoiceDialog from '../ui/ChoiceDialog.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Loading from '../ui/Loading.svelte'
  import MailRemoveAll from './MailRemoveAll.svelte'
  import Sheet from '../ui/Sheet.svelte'
  import UnsubscribeResults from './UnsubscribeResults.svelte'
  import Segmented from '../ui/Segmented.svelte'

  let {
    accountId,
    kind = '',
    onclose,
  }: {
    /** The account to open on, or `null` for every mail account. */
    accountId: AccountId | null
    /** The category to open on, spelt as `sort` spells it -- `own:<id>`
     *  from a category tab in Mail -- or every one when absent. Only where
     *  it starts: the menu changes it from there. */
    kind?: string
    onclose: () => void
  } = $props()

  /** `days: null` is all time -- everything still in the Inbox, however old,
   *  which is what clearing out years of newsletters needs. `within` is the
   *  span in words for the sentences that name it, absent for all time. */
  const PERIODS: { days: number | null; label: string; within?: string }[] = [
    { days: 7, label: '7 days', within: 'the last 7 days' },
    { days: 30, label: '30 days', within: 'the last 30 days' },
    { days: 90, label: '90 days', within: 'the last 90 days' },
    { days: 365, label: '1 year', within: 'the last year' },
    { days: null, label: 'All time' },
  ]
  /** `inbox_senders`' most: as many senders as one Inbox can hold. */
  const ALL = 20_000
  /** Senders on one page. */
  const PAGE = 50
  /** How many of a sender's conversations, newest first, are handed over
   *  to find how to leave their list. The header that counts is on their
   *  newest mail, and a sender with years of it would otherwise send
   *  thousands; "and archive" still takes every one. */
  const LOOK_IN = 20
  /** Senders asked to stop in one `unsubscribe`, and senders re-filed in
   *  one `set_sender_category`: well inside what one call takes, so "Select
   *  all" over a long list goes in turns rather than being refused. */
  const ASK_AT_ONCE = 100
  const MOVE_AT_ONCE = 1000

  let days = $state<number | null>(30)
  /** Counting mail older than `days` rather than within it. */
  let older = $state(false)
  let account = $state<AccountId | null>(untrack(() => accountId))
  /** `''` for every category, `own:<id>` for one of the person's own
   *  categories. */
  let sort = $state(untrack(() => kind))
  let query = $state('')
  /** A phone's sheet of filters, over the list. */
  let filtering = $state(false)
  /** The filters in force, all of them at once. */
  let on = $state.raw<ReadonlySet<SenderFilter>>(new Set())
  let order = $state<SenderSort>('emails')
  let page = $state(0)
  /** Every sender for the period, account and kind. Only ever replaced
   *  whole, never edited in place -- `.raw`, as the store's own `threads`
   *  is. */
  let senders = $state.raw<InboxSender[]>([])
  /** Asking `inbox_senders` -- the period, account or kind just changed.
   *  Not set by the quiet re-ask after an action, which has rows to show. */
  let loading = $state(true)
  /** Has any answer landed yet -- what tells "nothing here" from "not yet". */
  let loaded = $state(false)
  let failed = $state(false)
  /** Reading every sender's whole history, behind rows already shown. */
  let counting = $state(false)
  /** An archive, a delete, an unsubscribe or a move is on its way. */
  let busy = $state(false)
  /** By sender address, the key `inbox_senders` groups on. */
  let selected = $state<Set<string>>(new Set())
  /** The last tick made, where a Shift+click starts its run from. */
  let anchor: string | null = null
  /** What can be done with the ticked senders. */
  type Deed = 'archive' | 'trash' | 'spam' | 'block' | 'read'
  /** A bulk action waiting on a yes, because it reaches rows on other
   *  pages, or would block somebody the person has written to. */
  type Asking = { list: InboxSender[]; unseen: number; known: number } & (
    { deed: Deed } | { deed: 'file'; to: SortCategory } | { deed: 'domain'; domain: string }
  )
  let asking = $state<Asking | null>(null)
  /** An unsubscribe waiting on how: with the senders' conversations
   *  archived too, or left where they are. Always asked -- it writes to
   *  them in the person's name, and cannot be taken back. `unseen` counts
   *  the senders on other pages, which the question mentions. */
  let unsubscribing = $state.raw<{ list: InboxSender[]; unseen: number } | null>(null)
  /** What an unsubscribe left over: pages to open, and senders it could not
   *  reach. Listed until the person says they are done. */
  let leftOver = $state.raw<UnsubscribeOutcome[] | null>(null)
  /** An action here took senders off the list: an empty list then means the
   *  work is done, not that nothing matched. */
  let cleared = $state(false)
  /** "Remove all…" for a row’s sender: every account the row names, asked in
   *  MailRemoveAll's own dialog, since its counts are the whole mailbox's. */
  let removingAll = $state<SenderRef[] | null>(null)

  let dialog = $state<HTMLElement>()
  let selectAll = $state<HTMLInputElement>()
  let scroller = $state<HTMLElement>()

  /** Which ask is current, so a slow answer for "1 year" cannot land on top
   *  of the quicker one for "7 days" that was asked for after it. */
  let generation = 0

  const period = $derived(PERIODS.find((p) => p.days === days) ?? PERIODS[1]!)
  const mailAccounts = $derived(accounts.list.filter((a) => a.services.mail))
  /** The person's own categories, as Settings → Mail lists them. */
  const ownCategories = $derived(sorting.sorting?.categories ?? [])
  // Read afresh rather than from whenever Mail first loaded it: whether a
  // decision model is on, which the note below says, may have changed
  // since in Settings.
  void sorting.refresh()

  /** The category picked, as the menu names it -- `''` for every one. */
  const sortLabel = $derived(ownCategories.find((c) => `own:${c.id}` === sort)?.name ?? '')

  /** Who this is looking through, in words, where there is no menu to say
   *  it: one account's address, or every account's -- which, with only
   *  one, is still just that one address. */
  const scopeLabel = $derived.by(() => {
    if (account) return accounts.account(account)?.address ?? 'This account'
    const only = mailAccounts.length === 1 ? mailAccounts[0] : undefined
    return only ? only.address : 'All accounts'
  })

  const words = $derived(query.trim())
  const matching = $derived(senders.filter((s) => senderMatches(s, words)))
  /** Every sender the filters let through, across every page, in order. */
  const rows = $derived(
    sortSenders(
      matching.filter((s) => passes(s, on)),
      order,
    ),
  )
  const counts = $derived(filterCounts(matching, on))
  /** Has every sender's history been read yet? */
  const counted = $derived(senders.some((s) => !!s.history))
  /** A filter in force is still waiting on it, so no row can be shown. */
  const waiting = $derived(
    senders.length > 0 && !counted && SENDER_FILTERS.some((f) => f.history && on.has(f.id)),
  )
  const spammers = $derived(senders.filter((s) => s.likelySpam && !s.blocked))
  const pages = $derived(Math.max(1, Math.ceil(rows.length / PAGE)))
  /** `page`, kept inside the list as an archive shortens it. */
  const at = $derived(Math.min(page, pages - 1))
  const shown = $derived(rows.slice(at * PAGE, (at + 1) * PAGE))

  const chosen = $derived(rows.filter((s) => selected.has(s.email)))
  const chosenThreads = $derived(threadsOf(chosen))
  /** The ticked senders whose mail says how to leave their list. */
  const unsubscribable = $derived(chosen.filter((s) => !!s.unsubscribe))
  const blockable = $derived(chosen.filter((s) => !s.blocked))
  /** The category the list is narrowed to, which "Move to…" leaves out. */
  const inCategory = $derived(sort.startsWith('own:') ? sort.slice(4) : null)
  const pageSelected = $derived(shown.length > 0 && shown.every((s) => selected.has(s.email)))

  const periodLabel = $derived(
    older ? `Older than ${period.label}` : days === null ? 'All time' : `Last ${period.label}`,
  )
  /** What a phone says is narrowing the list, each taken off by its own press.
   *  The period is not among them: there is always one. */
  const applied = $derived.by(() => {
    const list: { key: string; label: string; remove: () => void }[] = []
    if (account && mailAccounts.length > 1) {
      list.push({
        key: 'account',
        label: scopeLabel,
        remove: () => {
          account = null
          restart()
        },
      })
    }
    if (sort) {
      list.push({
        key: 'category',
        label: sortLabel || 'Unnamed category',
        remove: () => {
          sort = ''
          restart()
        },
      })
    }
    if (order !== 'emails') {
      list.push({
        key: 'order',
        label: SENDER_SORTS.find((o) => o.id === order)?.label ?? order,
        remove: () => {
          order = 'emails'
          restart()
        },
      })
    }
    for (const f of SENDER_FILTERS) {
      if (on.has(f.id)) list.push({ key: f.id, label: f.label, remove: () => filterBy(f.id) })
    }
    return list
  })

  // A header checkbox's third state is a DOM property with no attribute
  // behind it, so it is set on the element rather than in the markup.
  $effect(() => {
    if (selectAll)
      selectAll.indeterminate = !pageSelected && shown.some((s) => selected.has(s.email))
  })

  /** What the period, account and kind ask `inbox_senders` for. */
  function filters(): InboxSendersArgs {
    return {
      days: older ? null : days,
      olderThanDays: older ? days : null,
      accounts: account ? [account] : null,
      limit: ALL,
      category: null,
      sortedAs: inCategory,
    }
  }

  // Asked again whenever the period, the account or the kind changes, and
  // for nothing else: the ask itself is untracked, so neither the rows it
  // writes once the answer lands nor anything the call reads on its way
  // out can send it round a second time.
  $effect(() => {
    const ask = filters()
    untrack(() => void load(ask))
  })

  async function load(ask: InboxSendersArgs, quiet = false) {
    const token = ++generation
    if (!quiet) {
      loading = true
      // A tick was a choice about the conversations a row named under the
      // old filters. Under new ones the same sender's row names others --
      // last year's mail, say, where it named the old -- so no tick
      // carries over.
      selected = new Set()
      cleared = false
    }
    try {
      // Rows already saying what was counted go on saying it: asked again
      // without, a filter in force would find nobody.
      const again = quiet && counted
      const found = await mailApi.inboxSenders(again ? { ...ask, history: true } : ask)
      if (token !== generation) return
      show(found)
      loaded = true
      failed = false
    } catch (e) {
      if (token !== generation) return
      failed = true
      await handle(e)
    } finally {
      if (token === generation) loading = false
    }
    if (token === generation && !failed && senders.length > 0 && !counted) await count(ask, token)
  }

  /** The same rows with every sender's history. It reads every message there
   *  is, so the list is on screen first; until this lands the filters that
   *  need it wait, and only they are lost if it fails. */
  async function count(ask: InboxSendersArgs, token: number) {
    counting = true
    try {
      const found = await mailApi.inboxSenders({ ...ask, history: true })
      if (token === generation) show(found)
    } catch (e) {
      if (token === generation) await handle(e)
    } finally {
      if (token === generation) counting = false
    }
  }

  function show(found: InboxSender[]) {
    senders = found
    // A sender who has dropped out of the new answer cannot stay ticked:
    // "Archive" would count conversations no longer on screen.
    dropHidden()
  }

  /** Untick whoever is no longer listed: they would be acted on unseen, or
   *  come back ticked once the filter that hid them is off. While a filter
   *  waits for the count nobody is listed, and nobody is unticked for it. */
  function dropHidden() {
    if (waiting) return
    const listed = new Set(rows.map((s) => s.email))
    if ([...selected].every((email) => listed.has(email))) return
    selected = new Set([...selected].filter((email) => listed.has(email)))
  }

  // An Undo puts mail back, wherever it was pressed, and with it the senders
  // whose rows went.
  let undone = untrack(() => mail.undone)
  $effect(() => {
    if (mail.undone === undone) return
    undone = mail.undone
    untrack(() => void load(filters(), true))
  })

  function turn(toOlder: boolean) {
    older = toOlder
    // "Older than all time" would be nothing at all.
    if (older && days === null) days = 30
    restart()
  }

  /** Back to the first page, scrolled to its top: under a new filter the
   *  rows are a different list. */
  function restart() {
    turnTo(0)
  }

  function turnTo(next: number) {
    page = next
    scroller?.scrollTo({ top: 0 })
    // On a phone the sheet's middle scrolls, controls and all, not the list.
    dialog?.parentElement?.scrollTo({ top: 0 })
  }

  /** What the lead says is read out with the dialog's name. `Sheet` draws the
   *  element that takes the attribute, so it is set from inside it. */
  function describesDialog(node: HTMLElement) {
    node.closest('[role="dialog"]')?.setAttribute('aria-describedby', node.id)
  }

  function typed() {
    restart()
    dropHidden()
  }

  function filterBy(filter: SenderFilter) {
    const next = new Set(on)
    if (!next.delete(filter)) next.add(filter)
    on = next
    typed()
  }

  function clearFilters() {
    on = new Set()
    query = ''
    typed()
  }

  /** Every conversation a set of senders' rows names, once each -- two
   *  senders in one thread (a reply-all) would otherwise send it twice. */
  function threadsOf(list: readonly InboxSender[]): ThreadId[] {
    return [...new Set(list.flatMap((s) => s.threads))]
  }

  function nameOf(sender: InboxSender): string {
    return sender.name || sender.email
  }

  /** The line under a sender's name. A phone shows two lines of it, so there
   *  the date goes last: the counts and any warning are what somebody acts on. */
  function factsOf(s: InboxSender): string[] {
    const counts = [
      plural(s.messages, 'message'),
      `${s.unread.toLocaleString()} unread`,
      ...(order === 'space' ? [humanBytes(s.bytes)] : []),
    ]
    const date = threadListDate(s.latest)
    if (!phone.on) return [...counts, date, ...senderFacts(s)]
    // Its button's word, where a phone has no button.
    const stopped = s.unsubscribedAt && !s.ignoredUnsubscribe ? ['Unsubscribed'] : []
    return [...counts, ...stopped, ...senderFacts(s), date]
  }

  function removeAllFrom(sender: InboxSender) {
    removingAll = refsOf([sender])
  }

  /** Every account each of `list` writes to, with their address. */
  function refsOf(list: readonly InboxSender[]): SenderRef[] {
    return list.flatMap((s) => s.accounts.map((account) => ({ account, email: s.email })))
  }

  /** "Petra Raman, The Economist and 3 others" -- the Undo's own words. */
  function namesOf(list: readonly InboxSender[]): string {
    return nameSenders(list.map(nameOf))
  }

  /** A press on a row's tick. With Shift held, every row from the last one
   *  pressed to this goes the way this one went. */
  function tick(e: MouseEvent & { currentTarget: HTMLInputElement }, email: string) {
    const ticked = e.currentTarget.checked
    const order = rows.map((s) => s.email)
    const to = order.indexOf(email)
    const from = e.shiftKey && anchor ? order.indexOf(anchor) : -1
    const run = from < 0 ? [email] : order.slice(Math.min(from, to), Math.max(from, to) + 1)
    const next = new Set(selected)
    for (const one of run) {
      if (ticked) next.add(one)
      else next.delete(one)
    }
    anchor = email
    selected = next
  }

  /** The header checkbox: this page's rows, all on or all off. */
  function togglePage() {
    const next = new Set(selected)
    for (const s of shown) {
      if (pageSelected) next.delete(s.email)
      else next.add(s.email)
    }
    selected = next
  }

  function selectEvery() {
    selected = new Set(rows.map((s) => s.email))
  }

  /** Narrow to the likely spam and tick all of it: one press, and what is
   *  ticked is what is on screen to be looked over. */
  function selectSpam() {
    query = ''
    on = new Set<SenderFilter>(['likelySpam'])
    restart()
    selectEvery()
  }

  /** The keys of a list, while this is the dialog on top. The shortcut table
   *  stands down under a dialog, so they are read here. */
  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.altKey || e.shiftKey || menu.at) return
    if (asking || unsubscribing || leftOver || removingAll) return
    // A tick is an input, and nothing is typed into one.
    const box = e.target instanceof HTMLInputElement && e.target.type === 'checkbox'
    if (isTyping(e.target) && !box) return
    const key = e.key.toLowerCase()
    if (key === 'a' && (e.ctrlKey || e.metaKey)) {
      e.preventDefault()
      if (!busy) selectEvery()
    } else if (key === 'z' && !e.repeat && undo.latest) {
      e.preventDefault()
      void undo.take()
    }
  }

  /** How many of `list` are on other pages than the one showing. */
  function offPage(list: readonly InboxSender[]): number {
    const onPage = new Set(shown.map((s) => s.email))
    return list.filter((s) => !onPage.has(s.email)).length
  }

  /** Whether to ask first, and about what. Not for the move itself, which
   *  can be undone: for rows on other pages, which "Select all" reaches with
   *  nobody having looked at them, and for blocking somebody the person has
   *  written to. */
  function asks(list: InboxSender[], stops: boolean) {
    const unseen = offPage(list)
    const known = stops && list.length > 1 ? list.filter((s) => s.answered).length : 0
    return unseen > 0 || known > 0 ? { list, unseen, known } : null
  }

  function bulk(deed: Deed, senders: InboxSender[] = chosen) {
    const stops = deed === 'spam' || deed === 'block'
    const list = stops ? senders.filter((s) => !s.blocked) : senders
    const why = asks(list, stops)
    if (why) asking = { deed, ...why }
    else void act(deed, list)
  }

  /** "Move to…"'s choice, asked first on the same terms as `bulk`. */
  function fileUnder(list: InboxSender[], to: SortCategory) {
    const why = asks(list, false)
    if (why) asking = { deed: 'file', to, ...why }
    else void file(list, to)
  }

  /** Yes to `bulk`'s question. Taken out of `asking` before it is cleared,
   *  which takes the dialog down. */
  function answered() {
    const question = asking
    asking = null
    if (!question) return
    if (question.deed === 'file') void file(question.list, question.to)
    else if (question.deed === 'domain') void blockDomain(question.domain, question.list)
    else void act(question.deed, question.list)
  }

  /** Whether it went. What moves mail says so in the pill, with its Undo. */
  function carryOut(deed: Deed, list: readonly InboxSender[], ids: ThreadId[]): Promise<boolean> {
    switch (deed) {
      case 'archive':
        return mail.archiveThreads(ids, `from ${namesOf(list)}`)
      case 'trash':
        return mail.trashThreads(ids, `from ${namesOf(list)}`)
      case 'spam':
      case 'block': {
        const who = {
          addresses: list.map((s) => s.email),
          domains: [],
          spam: deed === 'spam',
        }
        return mail.blockSenders(who, refsOf(list), namesOf(list))
      }
      case 'read':
        return mail.markThreadsRead(ids)
    }
  }

  async function act(deed: Deed, list: readonly InboxSender[]) {
    if (busy) return
    const ids = threadsOf(list)
    if (ids.length === 0) return
    busy = true
    let ok = false
    try {
      ok = await carryOut(deed, list, ids)
    } finally {
      busy = false
    }
    if (ok && deed === 'read') {
      const read = new Set(list.map((s) => s.email))
      senders = senders.map((s) => (read.has(s.email) ? { ...s, unread: 0 } : s))
      notify.success(`Marked ${plural(ids.length, 'conversation')} as read`, {
        body: `From ${namesOf(list)}.`,
      })
    } else if (ok) {
      dropRows(list, ids)
    }
    // Asked again either way -- after a failure partway, some of it did go.
    void load(filters(), true)
  }

  /** Off the list at once, without waiting on the re-ask: the senders acted
   *  on, and anybody else whose every conversation was among those -- a
   *  thread two of them shared, say. */
  function dropRows(list: readonly InboxSender[], ids: readonly ThreadId[]) {
    const gone = new Set(ids)
    const acted = new Set(list.map((s) => s.email))
    senders = senders.filter((s) => !acted.has(s.email) && !s.threads.every((t) => gone.has(t)))
    cleared = true
    dropHidden()
    // The button just pressed may have gone with its row; focus would
    // otherwise fall out of the dialog to the page behind it.
    dialog?.focus()
  }

  /** "Block everyone at…": asked first when that reaches somebody the
   *  person has written to, listed here or not. */
  function askBlockDomain(domain: string) {
    const list = senders.filter((s) => s.domain === domain)
    if (list.some((s) => s.domainKnown || s.answered)) {
      asking = { deed: 'domain', domain, list, unseen: 0, known: 0 }
    } else void blockDomain(domain, list)
  }

  /** Everybody at one domain, `list` among them: whoever writes from it
   *  next, too. */
  async function blockDomain(domain: string, list: readonly InboxSender[]) {
    if (busy) return
    busy = true
    let ok = false
    try {
      const who = { addresses: [], domains: [domain], spam: false }
      ok = await mail.blockSenders(who, refsOf(list), `everyone at ${domain}`)
    } finally {
      busy = false
    }
    if (ok) dropRows(list, threadsOf(list))
    void load(filters(), true)
  }

  /** A row's menu, for every ticked sender when it is one of them. */
  function menuFor(sender: InboxSender): MenuItem[] {
    const list = selected.has(sender.email) && chosen.length > 1 ? chosen : [sender]
    const [only] = list.length === 1 ? list : []
    const open = list.some((s) => !s.blocked)
    const { domain } = sender
    return senderMenu({
      who: only ? nameOf(only) : list.length,
      show: only && (() => showMail(only)),
      markRead: () => bulk('read', list),
      categories: moveItems(list),
      unsubscribe: list.some((s) => !!s.unsubscribe) ? () => askUnsubscribe(list) : null,
      archive: () => bulk('archive', list),
      spam: open ? () => bulk('spam', list) : undefined,
      block: open ? () => bulk('block', list) : undefined,
      blockDomain: only && open && domain ? { domain, run: () => askBlockDomain(domain) } : null,
      removeAll: only && (() => removeAllFrom(only)),
      trash: () => bulk('trash', list),
    })
  }

  function showMail(sender: InboxSender) {
    onclose()
    void mailHome.showMail(noisyQuery(sender))
  }

  // ── Unsubscribing ───────────────────────────────────────────────────

  /** One row's Unsubscribe, or the ticked rows': always asked first. */
  function askUnsubscribe(list: readonly InboxSender[]) {
    if (busy || list.length === 0) return
    unsubscribing = { list: [...list], unseen: offPage(list) }
  }

  /** An answer to `askUnsubscribe`'s question, taken out of it before the
   *  question goes, as `answered` does. */
  function unsubscribeAnswered(archive: boolean) {
    const question = unsubscribing
    unsubscribing = null
    if (question) void unsubscribeFrom(question.list, archive)
  }

  /** The row's Unsubscribe, in a few words: how they would be asked. */
  function wayTitle(via: UnsubscribeVia): string {
    switch (via) {
      case 'oneClick':
        return 'Unsubscribe in one click'
      case 'mail':
        return 'Unsubscribe by sending them a message'
      case 'web':
        return 'Unsubscribe on their website'
    }
  }

  /** What unsubscribing from one sender does, by the way their mail
   *  offers. */
  function wayDetail(via: UnsubscribeVia | null | undefined, name: string): string {
    switch (via) {
      case 'oneClick':
        return `${name} is asked to take you off their list, in one click. Nothing opens in your browser.`
      case 'mail':
        return `A message goes from your address asking ${name} to take you off their list.`
      case 'web':
        return `${name} only unsubscribes on their website, so it opens in your browser for you to finish there.`
      default:
        return `${name} gives no way to unsubscribe.`
    }
  }

  /** `unsubscribing`'s question in words, and its two answers -- the one
   *  that reaches further second, as `ChoiceDialog` orders them. */
  const unsubscribeQuestion = $derived.by(() => {
    if (!unsubscribing) return null
    const { list, unseen } = unsubscribing
    const [only] = list
    if (list.length === 1 && only) {
      const name = nameOf(only)
      const asked = askedLine(only.unsubscribedAt)
      const how = `${wayDetail(only.unsubscribe, name)} Messages already in your Inbox stay there unless you archive them too.`
      const web = only.unsubscribe === 'web'
      return {
        title: asked ? `Unsubscribe from ${name} again?` : `Unsubscribe from ${name}?`,
        detail: asked ? `${asked}. ${how}` : how,
        plain: web ? 'Open their website' : 'Unsubscribe only',
        archive: web ? 'Open website and archive' : 'Unsubscribe and archive',
      }
    }
    // Senders whose mail names no way out are still handed over: the
    // answer lists them afterwards, and "and archive" clears them out too.
    const without = list.filter((s) => !s.unsubscribe).length
    const parts = [manyDetail(list.length - without)]
    if (without > 0) {
      parts.push(
        `${plural(without, 'other sender gives', 'other senders give')} no way to unsubscribe.`,
      )
    }
    if (unseen > 0) {
      parts.push(`${plural(unseen, 'of them is', 'of them are')} on other pages.`)
    }
    return {
      title: `Unsubscribe from ${plural(list.length, 'sender')}?`,
      detail: parts.join(' '),
      plain: 'Unsubscribe only',
      archive: 'Unsubscribe and archive',
    }
  })

  /**
   * Ask `list`'s senders to take the person off their lists, then archive
   * their conversations when that was the answer -- only once the asking
   * went: if it failed outright, their mail stays where it was, to try
   * again from. One sender's failure is theirs alone; the outcomes say who
   * was asked, whose page is left to open and who could not be reached.
   * The rows asked say "Unsubscribed" straight away, or leave with their
   * conversations, as `act` drops them. A long selection is asked in turns
   * (`ASK_AT_ONCE`), each sender by their newest conversations
   * (`LOOK_IN`).
   */
  /** The senders the last press was on, so one whose email waited can be
   *  sent theirs from the results, by their own newest conversations. */
  let pressedFor: readonly InboxSender[] = []

  /** One sender's unsubscribe email, pressed for on its own. */
  async function sendUnsubscribe(o: UnsubscribeOutcome): Promise<UnsubscribeOutcome | null> {
    const sender = pressedFor.find((s) => s.email === o.email)
    if (!sender) return null
    try {
      const [result] = await mailApi.unsubscribe(sender.threads.slice(0, LOOK_IN), [o.email])
      return result ?? null
    } catch (e) {
      await handle(e)
      return null
    }
  }

  async function unsubscribeFrom(list: readonly InboxSender[], archive: boolean) {
    if (busy) return
    pressedFor = list
    const ids = threadsOf(list)
    if (ids.length === 0) return
    busy = true
    // The rows to mark are the ones the press was on -- unless another
    // answer replaced them meanwhile, which then has the say.
    const token = generation
    const outcomes: UnsubscribeOutcome[] = []
    let failed = false
    let archived = false
    try {
      for (let at = 0; at < list.length; at += ASK_AT_ONCE) {
        const part = list.slice(at, at + ASK_AT_ONCE)
        const look = [...new Set(part.flatMap((s) => s.threads.slice(0, LOOK_IN)))]
        outcomes.push(
          ...(await mailApi.unsubscribe(
            look,
            part.map((s) => s.email),
          )),
        )
      }
      if (archive) archived = await mail.archiveThreads(ids, `from ${namesOf(list)}`)
    } catch (e) {
      failed = true
      await handle(e)
    } finally {
      busy = false
    }
    // After a failure partway, the senders already asked still were.
    const heard = !failed || outcomes.length > 0
    if (heard) {
      // Every sender pressed for -- or, after a failure partway, the ones
      // it reached.
      const acted = new Set(failed ? outcomes.map((o) => o.email) : list.map((s) => s.email))
      if (archived) {
        const gone = new Set(ids)
        senders = senders.filter((s) => !acted.has(s.email) && !s.threads.every((t) => gone.has(t)))
        cleared = true
      } else if (token === generation) {
        const asked = new Set(outcomes.filter((o) => o.done).map((o) => o.email))
        const now = new Date().toISOString()
        senders = senders.map((s) => (asked.has(s.email) ? { ...s, unsubscribedAt: now } : s))
      }
      // Done with: a tick left on would only invite the same press again.
      const kept = (email: string) => !acted.has(email) && senders.some((s) => s.email === email)
      selected = new Set([...selected].filter(kept))
      // The button just pressed may have gone with its row.
      dialog?.focus()
    }
    void load(filters(), true)
    // A page is opened straight away only when it was the way out the
    // question named for a single sender: after a refused one-click request
    // it is listed instead, since the question said nothing would open.
    const promised = list.length === 1 && list[0]?.unsubscribe === 'web'
    if (heard) await report(outcomes, promised)
  }

  /**
   * Say how an unsubscribe went. A single page left to open is opened
   * straight away when `promised` (the question said a page would open) --
   * the person pressed Unsubscribe on that one sender, and finishing there
   * is the rest of the same press -- and anything else left
   * over (several pages, a sender it could not reach, a page the browser
   * would not take) is listed, with a button for each page.
   */
  async function report(outcomes: UnsubscribeOutcome[], promised: boolean) {
    const [web] = sortOutcomes(outcomes).pages
    if (promised && outcomes.length === 1 && web?.url && (await openExternal(web.url))) {
      notify.success(`Finish unsubscribing from ${web.name || web.email} on their website`, {
        body: 'It is open in your browser.',
      })
      return
    }
    const said = summarize(outcomes)
    const opts = said.body ? { body: said.body } : {}
    if (said.ok) notify.success(said.title, opts)
    else notify.warn(said.title, opts)
    if (needsAttention(outcomes)) leftOver = outcomes
  }

  // ── Filing senders under another kind of mail ───────────────────────

  /** "Move to…"'s menu: every category but the one the list is narrowed
   *  to, which is where these senders already are. */
  function moveItems(list: InboxSender[]): MenuItem[] {
    return ownCategories
      .filter((c) => c.id !== inCategory)
      .map((c) => ({ label: c.name || 'Unnamed category', run: () => fileUnder(list, c) }))
  }

  /**
   * File every message from `list`'s senders under `to`, in each account
   * they write to, and keep their new mail there -- the newsletters that
   * are not, moved where they belong. In a category, their rows leave at
   * once; the quiet re-ask settles the rest.
   */
  async function file(list: readonly InboxSender[], to: SortCategory) {
    if (busy || list.length === 0) return
    const ids = threadsOf(list)
    busy = true
    let moved = false
    try {
      for (let at = 0; at < ids.length; at += MOVE_AT_ONCE) {
        const part = new Set(ids.slice(at, at + MOVE_AT_ONCE))
        const whose = list.filter((s) => s.threads.some((id) => part.has(id)))
        const emails = whose.map((s) => s.email)
        await mailApi.fileThreads([...part], to.id, 'sender', emails)
      }
      moved = true
    } catch (e) {
      await handle(e)
    } finally {
      busy = false
    }
    if (moved) {
      const acted = new Set(list.map((s) => s.email))
      if (inCategory) {
        senders = senders.filter((s) => !acted.has(s.email))
        cleared = true
      }
      selected = new Set([...selected].filter((email) => !acted.has(email)))
      notify.success(`Moved ${plural(list.length, 'sender')} to ${to.name || 'that category'}`, {
        body: 'Their new mail goes there too.',
      })
      dialog?.focus()
    }
    // Asked again either way -- after a failure partway, some of them did
    // move -- and Mail's own list and tab counts, behind this dialog, too.
    void mail.refresh()
    void mail.refreshCategoryCounts()
    void load(filters(), true)
  }

  /** The question `bulk` and "Move to…" ask, in words. */
  const question = $derived.by(() => {
    if (!asking) return null
    const { deed, list, unseen, known } = asking
    const from = plural(list.length, 'sender')
    const what = plural(threadsOf(list).length, 'conversation')
    const parts: string[] = []
    if (deed === 'block' || deed === 'spam' || deed === 'domain') {
      const where = deed === 'spam' ? 'Spam' : 'Trash'
      parts.push(
        `All their mail moves to ${where}, including new mail. Conversations you replied to or starred stay.`,
      )
    }
    if (known > 0) parts.push(`You’ve written to ${known.toLocaleString()} of them.`)
    if (deed === 'domain') {
      parts.push('That includes somebody you’ve written to, or keep in Contacts.')
    }
    if (unseen > 0) {
      parts.push(`${plural(unseen, 'of them is', 'of them are')} on other pages.`)
    }
    const [title, yes] = (() => {
      switch (asking.deed) {
        case 'archive':
          return [`Archive ${what} from ${from}?`, 'Archive']
        case 'trash':
          return [`Move ${what} from ${from} to Trash?`, 'Move to Trash']
        case 'spam':
          return [`Mark ${from} as spam?`, 'Mark as spam']
        case 'block':
          return [`Block ${from}?`, 'Block']
        case 'domain':
          return [`Block everyone at ${asking.domain}?`, 'Block']
        case 'read':
          return [`Mark ${what} from ${from} read?`, 'Mark read']
        case 'file':
          return [`Move ${from} to ${asking.to.name || 'that category'}?`, 'Move']
      }
    })()
    const danger = deed !== 'archive' && deed !== 'read' && deed !== 'file'
    return { title, yes, danger, detail: parts.join(' ') }
  })

  /** Beside the header's tick. */
  const chosenLine = $derived.by(() => {
    if (chosen.length === 0) return pages > 1 ? 'Select page' : 'Select all'
    const senders = `${chosen.length.toLocaleString()} selected`
    return phone.on ? senders : `${senders}, ${plural(chosenThreads.length, 'conversation')}`
  })

  /** What the ticked senders' buttons do, the most wanted first. A phone has
   *  room for the first four, and the rest under ⋯. */
  const deeds = $derived.by(() => {
    const mails = plural(chosenThreads.length, 'conversation')
    const none = 'Select a sender first'
    const any = chosen.length > 0
    const stop = blockable.length > 0
    const blocked = any && !stop ? 'Already blocked' : none
    type Button = {
      label: string
      icon: IconName
      title: string
      ready: boolean
      danger?: boolean
      menu?: boolean
      run: (e: MouseEvent) => void
    }
    const list: Button[] = [
      {
        label: 'Archive',
        icon: 'archive',
        title: any ? `Archive ${mails}` : none,
        ready: any,
        run: () => bulk('archive'),
      },
      {
        label: 'Trash',
        icon: 'trash',
        title: any ? `Move ${mails} to Trash` : none,
        ready: any,
        danger: true,
        run: () => bulk('trash'),
      },
      {
        label: 'Mark as spam',
        icon: 'alert',
        title: stop ? 'Move their mail to Spam, including new mail' : blocked,
        ready: stop,
        danger: true,
        run: () => bulk('spam'),
      },
      {
        label: 'Block',
        icon: 'ban',
        title: stop ? 'Move their mail to Trash, including new mail' : blocked,
        ready: stop,
        danger: true,
        run: () => bulk('block'),
      },
    ]
    if (phone.on) {
      list.push({
        label: 'More',
        icon: 'more',
        title: any ? 'More' : none,
        ready: any,
        menu: true,
        run: (e) =>
          menu.show(
            e,
            senderMenu({
              who: chosen.length,
              markRead: () => bulk('read'),
              categories: moveItems(chosen),
              unsubscribe: unsubscribable.length > 0 ? () => askUnsubscribe(chosen) : null,
            }),
          ),
      })
      return list
    }
    list.push(
      {
        label: 'Mark read',
        icon: 'check',
        title: any ? `Mark ${mails} read` : none,
        ready: any,
        run: () => bulk('read'),
      },
      {
        label: 'Move to…',
        icon: 'tag',
        title: any ? 'Move their mail, old and new, to a category' : none,
        ready: any && ownCategories.length > 0,
        menu: true,
        run: (e) =>
          menu.show(e, [{ kind: 'heading', label: 'Move their mail to' }, ...moveItems(chosen)]),
      },
      {
        label: 'Unsubscribe',
        icon: 'mail-x',
        title:
          unsubscribable.length > 0
            ? `Ask ${plural(unsubscribable.length, 'sender')} to take you off their list`
            : any
              ? 'None of these senders gives a way to unsubscribe'
              : none,
        ready: unsubscribable.length > 0,
        run: () => askUnsubscribe(chosen),
      },
    )
    return list
  })

  /** What an empty list says, given what it was narrowed to. */
  const emptyHint = $derived.by(() => {
    const within = older
      ? ` older than ${period.label}`
      : period.within
        ? ` from ${period.within}`
        : ''
    const under = sortLabel ? ` under ${sortLabel}` : ''
    if (cleared && !words) return 'All done.'
    if (on.size > 0 && matching.length > 0) return 'No senders match these filters.'
    if (words) return `No sender in your Inbox matches “${words}”${under}${within}.`
    if (sortLabel) return `Nothing in your Inbox${under}${within}.`
    return `Nothing in your Inbox${within}.`
  })

  /** Why a list under one of the person's own categories can come up
   *  short: only a thread a decision model has sorted carries one, and it
   *  sorts recent mail unasked, older mail only when asked. `''` when the
   *  period sits inside what it has been sorting. */
  const sortNote = $derived.by(() => {
    if (!sort.startsWith('own:')) return ''
    const view = sorting.view
    if (!view?.decisionModel) {
      return 'No mail is being sorted by category. Choose a Sorting model in Settings → Models.'
    }
    const reach = view.sorting.windowDays
    if (!older && days !== null && days <= reach) return ''
    return `Only sorted mail is counted: the last ${plural(reach, 'day')}, plus older mail you asked Jatayu to sort.`
  })
</script>

{#snippet pager()}
  <span class="range">
    {(at * PAGE + 1).toLocaleString()}–{(at * PAGE + shown.length).toLocaleString()} of
    {rows.length >= ALL ? `the top ${ALL.toLocaleString()}` : rows.length.toLocaleString()}
  </span>
  <span class="spacer"></span>
  <IconButton
    icon="chevron"
    label="Previous page"
    class="cleanup-prev"
    disabled={at === 0}
    onclick={() => turnTo(at - 1)}
  />
  <IconButton
    icon="chevron"
    label="Next page"
    disabled={at >= pages - 1}
    onclick={() => turnTo(at + 1)}
  />
{/snippet}

{#snippet periods()}
  <Segmented
    value={older}
    options={[
      { value: false, label: 'Last', disabled: busy },
      { value: true, label: 'Older than', disabled: busy },
    ]}
    onchange={turn}
    label="Which mail"
  />
  <Segmented
    value={days}
    options={PERIODS.filter((p) => !older || p.days !== null).map((p) => ({
      value: p.days,
      label: p.label,
      disabled: busy,
    }))}
    onchange={(value: number | null) => {
      days = value
      restart()
    }}
    label={older ? 'Older than' : 'Over the last'}
  />
{/snippet}

{#snippet whose()}
  {#if mailAccounts.length > 1}
    <label class="scope">
      <Icon name="inbox" size={12} />
      <select bind:value={account} aria-label="Which account" disabled={busy} onchange={restart}>
        <option value={null}>All accounts</option>
        {#each mailAccounts as a (a.id)}
          <option value={a.id}>{a.address}</option>
        {/each}
      </select>
    </label>
  {:else}
    <span class="scope" title="Looking through {scopeLabel}">
      <Icon name="inbox" size={12} />
      {scopeLabel}
    </span>
  {/if}
{/snippet}

{#snippet find()}
  <label class="find">
    <Icon name="search" size={13} />
    <input
      type="search"
      placeholder="Filter by name or address"
      aria-label="Filter senders by name or address"
      spellcheck="false"
      autocomplete="off"
      bind:value={query}
      oninput={typed}
      onkeydown={(e) => {
        // The first Escape in the filter box empties it, as a search
        // field's does; prevented, so the sheet waits for the next one.
        if (e.key !== 'Escape' || !query) return
        e.preventDefault()
        query = ''
        typed()
      }}
      use:focusOnMount
    />
  </label>
{/snippet}

{#snippet kinds()}
  <select
    class="kind"
    class:on={sort !== ''}
    bind:value={sort}
    aria-label="Category"
    disabled={busy}
    onchange={restart}
  >
    <option value="">All categories</option>
    {#each ownCategories as c (c.id)}
      <option value="own:{c.id}">{c.name || 'Unnamed category'}</option>
    {/each}
  </select>
  <select class="kind" bind:value={order} aria-label="Order" onchange={restart}>
    {#each SENDER_SORTS as o (o.id)}
      <option value={o.id}>{o.label}</option>
    {/each}
  </select>
{/snippet}

{#snippet reasons()}
  <div class="controls chips" role="group" aria-label="Only senders who are">
    {#each SENDER_FILTERS as f (f.id)}
      {@const known = counted || !f.history}
      <!-- A filter nobody passes is left out rather than shown with a 0. -->
      {#if !known || senders.length === 0 || counts[f.id] > 0 || on.has(f.id)}
        <button
          class="chip"
          class:on={on.has(f.id)}
          aria-pressed={on.has(f.id)}
          title={known ? f.title : counting ? 'Counting their mail…' : 'Couldn’t count their mail'}
          disabled={busy || (!on.has(f.id) && !known)}
          onclick={() => filterBy(f.id)}
        >
          {f.label}
          {#if known && senders.length > 0}<span class="n">{counts[f.id].toLocaleString()}</span
            >{/if}
        </button>
      {/if}
    {/each}
    {#if on.size > 0}
      <button class="every" disabled={busy} onclick={clearFilters}>Clear filters</button>
    {/if}
  </div>
{/snippet}

<svelte:window {onkeydown} />

<Sheet
  title="Quick cleanup"
  size="large"
  sheetClass="cleanup-sheet"
  {onclose}
  footer={pages > 1 ? pager : undefined}
>
  <div class="cleanup" tabindex="-1" bind:this={dialog}>
    <p class="lead" id="mail-cleanup-lead" use:describesDialog>
      Clear out many senders at once.
      {#if older}
        These have the most mail older than {period.label} in your Inbox. Conversations with newer messages
        are left out.
      {:else}
        These filled your Inbox most{period.within ? ` in ${period.within}` : ''}, counting what’s
        still there.
      {/if}
    </p>

    {#if phone.on}
      <!-- A phone has no room for every control at once: the search, one
           button for the rest, and what is chosen among them. -->
      <div class="controls narrow">
        {@render find()}
        <button class="btn btn-outline filters" onclick={() => (filtering = true)}>
          <Icon name="filter" size={14} />
          Filters
        </button>
      </div>
      <div class="applied" role="group" aria-label="Filters in use">
        <button class="chip" onclick={() => (filtering = true)}>{periodLabel}</button>
        {#each applied as a (a.key)}
          <button
            class="chip on"
            disabled={busy}
            aria-label="Remove filter {a.label}"
            onclick={a.remove}
          >
            {a.label}
            <Icon name="close" size={12} />
          </button>
        {/each}
      </div>
    {:else}
      <div class="controls">
        {@render periods()}
        {@render whose()}
      </div>

      <div class="controls narrow">
        {@render find()}
        {@render kinds()}
      </div>

      {@render reasons()}
    {/if}
    {#if sortNote}
      <p class="note">{sortNote}</p>
    {/if}

    <div class="bulk">
      <div class="picking">
        <label class="all">
          <input
            type="checkbox"
            bind:this={selectAll}
            checked={pageSelected}
            disabled={busy || shown.length === 0}
            onchange={togglePage}
          />
          <span>
            {chosenLine}
          </span>
        </label>
        {#if pages > 1 && chosen.length < rows.length}
          <button class="every" disabled={busy} onclick={selectEvery}>
            Select all {rows.length.toLocaleString()}
          </button>
        {/if}
        {#if chosen.length > 0}
          <button class="every" disabled={busy} onclick={() => (selected = new Set())}>
            Clear
          </button>
        {/if}
        <span class="spacer"></span>
        <!-- One line on a phone, where this gives way to what is ticked. -->
        <button
          class="btn btn-sm btn-outline"
          class:ticked={chosen.length > 0}
          title="Senders with several signs of spam, whom you have never written to"
          disabled={busy || loading || spammers.length === 0}
          onclick={selectSpam}
        >
          <Icon name="alert" size={13} />
          {spammers.length > 0
            ? `Select ${spammers.length.toLocaleString()} likely spam`
            : counting || loading
              ? 'Looking for spam…'
              : 'No likely spam'}
        </button>
      </div>
      {#if !phone.on || chosen.length > 0}
        <div class="deeds" role="group" aria-label="With the selected senders">
          {#each deeds as d (d.label)}
            <button
              class="btn btn-sm"
              class:btn-ghost-danger={d.danger}
              title={d.title}
              aria-haspopup={d.menu ? 'menu' : undefined}
              disabled={busy || loading || !d.ready}
              onclick={d.run}
            >
              <Icon name={d.icon} size={14} />
              {d.label}
            </button>
          {/each}
        </div>
      {/if}
    </div>

    <div class="scroll body" aria-busy={loading} bind:this={scroller}>
      {#if rows.length === 0}
        {#if loading}
          <Loading label="Reading your mail…" centred />
        {:else if waiting && counting}
          <Loading label="Counting each sender’s mail…" centred />
        {:else if failed}
          <EmptyState lead="Couldn’t load senders.">
            {#snippet note()}Try another period, or try again in a moment.{/snippet}
          </EmptyState>
        {:else if loaded && (on.size > 0 || words)}
          <EmptyState lead={waiting ? 'Couldn’t count their mail just now.' : emptyHint}>
            {#snippet action()}
              <button class="btn btn-outline" onclick={clearFilters}>Clear filters</button>
            {/snippet}
          </EmptyState>
        {:else if loaded}
          <EmptyState lead={emptyHint} />
        {/if}
      {:else}
        <ul class="senders" class:stale={loading}>
          {#each shown as s (s.email)}
            {@const ticked = selected.has(s.email)}
            <li
              class="sender"
              class:on={ticked}
              oncontextmenu={(e) => !busy && !loading && menu.show(e, menuFor(s))}
            >
              <label class="pick">
                <input
                  type="checkbox"
                  checked={ticked}
                  disabled={busy}
                  onclick={(e) => tick(e, s.email)}
                />
                <span class="who">
                  <span class="line">
                    <span class="name">{nameOf(s)}</span>
                    {#if s.likelySpam && !s.blocked}<span class="suspect">Likely spam</span>{/if}
                    {#if s.name}<span class="email">{s.email}</span>{/if}
                  </span>
                  <span class="facts">
                    {factsOf(s).join(' · ')}
                  </span>
                </span>
              </label>
              <!-- On a phone a row is who and what they sent, with ⋯ for the
                   rest: ticking one brings its buttons to the top. -->
              {#if !phone.on}
                <!-- Asked already: said quietly, and pressed again to ask again
                     (a list that kept writing, or a page never finished). -->
                {#if s.unsubscribedAt}
                  {@const asked = askedLine(s.unsubscribedAt) ?? 'You asked to unsubscribe'}
                  {#if s.unsubscribe}
                    <button
                      class="act out asked"
                      title="{asked}. Select to ask again."
                      disabled={busy || loading}
                      onclick={() => askUnsubscribe([s])}
                    >
                      <Icon name="check" size={13} />
                      Unsubscribed
                    </button>
                  {:else}
                    <span class="mark out" title={asked}>
                      <Icon name="check" size={13} />
                      Unsubscribed
                    </span>
                  {/if}
                {:else if s.unsubscribe}
                  <button
                    class="act out"
                    title={wayTitle(s.unsubscribe)}
                    disabled={busy || loading}
                    onclick={() => askUnsubscribe([s])}
                  >
                    <Icon name="mail-x" size={13} />
                    Unsubscribe
                  </button>
                {/if}
              {/if}
              <span class="icons">
                {#if !phone.on}
                  <IconButton
                    icon="archive"
                    label="Archive"
                    size="small"
                    disabled={busy || loading}
                    onclick={() => void act('archive', [s])}
                  />
                  <IconButton
                    icon="ban"
                    label={s.blocked ? 'Blocked' : `Block ${nameOf(s)}`}
                    size="small"
                    danger
                    disabled={busy || loading || s.blocked}
                    onclick={() => void act('block', [s])}
                  />
                  <IconButton
                    icon="trash"
                    label="Trash"
                    size="small"
                    danger
                    disabled={busy || loading}
                    onclick={() => void act('trash', [s])}
                  />
                {/if}
                <IconButton
                  icon="more"
                  label="More"
                  size={phone.on ? 'large' : 'small'}
                  menu
                  disabled={busy || loading}
                  onclick={(e: MouseEvent) => menu.show(e, menuFor(s))}
                />
              </span>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  </div>
  {#if phone.on && filtering}
    <Sheet title="Filters" sheetClass="cleanup-filters" onclose={() => (filtering = false)}>
      <div class="filtering">
        {@render periods()}
        {@render whose()}
        <div class="kinds-row">{@render kinds()}</div>
        {@render reasons()}
      </div>
      {#snippet footer()}
        <span class="spacer"></span>
        <button class="btn btn-primary" onclick={() => (filtering = false)}>Done</button>
      {/snippet}
    </Sheet>
  {/if}
</Sheet>

{#if question}
  <ConfirmDialog
    title={question.title}
    detail={question.detail}
    confirmLabel={question.yes}
    danger={question.danger}
    onconfirm={answered}
    oncancel={() => (asking = null)}
  />
{/if}

{#if unsubscribeQuestion}
  <ChoiceDialog
    title={unsubscribeQuestion.title}
    detail={unsubscribeQuestion.detail}
    options={[
      { label: unsubscribeQuestion.plain, run: () => unsubscribeAnswered(false) },
      { label: unsubscribeQuestion.archive, run: () => unsubscribeAnswered(true) },
    ]}
    oncancel={() => (unsubscribing = null)}
  />
{/if}

{#if leftOver}
  <UnsubscribeResults
    outcomes={leftOver}
    send={sendUnsubscribe}
    onclose={() => {
      leftOver = null
      dialog?.focus()
    }}
  />
{/if}

{#if removingAll}
  <MailRemoveAll
    senders={removingAll}
    ondone={() => {
      const acted = new Set(removingAll?.map((r) => r.email) ?? [])
      selected = new Set([...selected].filter((email) => !acted.has(email)))
      cleared = true
      void load(filters(), true)
    }}
    onclose={() => {
      removingAll = null
      dialog?.focus()
    }}
  />
{/if}

<style>
  /* A fixed height, so the dialog does not move as the list arrives or is
     narrowed. The controls stay put and the senders scroll under them. */
  :global(.sheet.cleanup-sheet) {
    height: min(860px, calc(100dvh - var(--sp-10)));
  }
  :global(.sheet.cleanup-sheet > .sheet-body) {
    display: flex;
    flex-direction: column;
    overflow: hidden;
    padding: 0;
  }
  .cleanup {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .cleanup:focus {
    outline: none;
  }
  .lead {
    margin: 0;
    padding: 0 var(--sp-5) var(--sp-3);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .range {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  :global(.icon-button.cleanup-prev > svg) {
    transform: rotate(180deg);
  }

  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    padding: 0 var(--sp-5) var(--sp-3);
  }
  /* The shared `.seg-group`, kept to its words on the one line. */
  .controls :global(.seg-opt) {
    white-space: nowrap;
  }
  .scope {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    margin-left: auto;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .controls select {
    min-width: 0;
    height: 28px;
    padding: 0 var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-raised);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    text-overflow: ellipsis;
    cursor: pointer;
  }
  .scope select {
    max-width: 200px;
  }
  .controls select:disabled {
    opacity: 0.6;
  }

  /* The filter box and the kind of mail, under the period: the two ways
     into a list too long to read down. */
  .narrow {
    flex-wrap: nowrap;
  }
  .find {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    height: 32px;
    padding: 0 var(--sp-2);
    background: var(--bg-raised);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    color: var(--fg-subtle);
    transition:
      border-color var(--fast) var(--ease),
      box-shadow var(--fast) var(--ease);
  }
  .find:focus-within {
    border-color: var(--accent);
    box-shadow: 0 0 0 3px color-mix(in oklab, var(--accent) 18%, transparent);
  }
  .find input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: none;
    background: none;
    color: var(--fg);
    font-size: var(--text-sm);
    user-select: text;
  }
  /* The box around it draws the focus instead. */
  .find input:focus-visible {
    outline: none;
  }
  .find input::placeholder {
    color: var(--fg-faint);
  }
  .narrow .kind {
    flex: none;
    max-width: 200px;
    height: 32px;
    border-radius: var(--radius);
  }
  /* A kind picked is a filter in force, and says so. */
  .narrow .kind.on {
    color: var(--fg);
    border-color: var(--accent);
  }

  /* The filters: any number of them at once, each saying how many it would
     leave. */
  .chips {
    gap: var(--sp-1);
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    height: var(--ctl-sm);
    padding: 0 var(--sp-3);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-weight: 500;
    white-space: nowrap;
  }
  .chip:hover {
    background: var(--bg-active);
    color: var(--fg);
  }
  .chip:disabled {
    opacity: 0.5;
    pointer-events: none;
  }
  .chip.on {
    background: var(--bg-active);
    box-shadow: inset 0 0 0 1px var(--border-strong);
    color: var(--fg);
  }
  .chip .n {
    color: var(--fg-subtle);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  .chips .every {
    margin-left: var(--sp-1);
  }

  /* What is ticked, and under it what to do with that: always both, so the
     rows do not move as the first of them is ticked. */
  .bulk {
    padding: var(--sp-2) var(--sp-5);
    border-top: 1px solid var(--border);
    border-bottom: 1px solid var(--border);
  }
  .picking,
  .deeds {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
  }
  .picking {
    gap: var(--sp-2) var(--sp-3);
    min-height: 28px;
  }
  .picking .spacer {
    flex: 1;
  }
  /* Its first icon under the tick above it. */
  .deeds {
    margin: var(--sp-1) 0 0 calc(-1 * var(--sp-3));
  }
  .note {
    margin: 0;
    padding: 0 var(--sp-5) var(--sp-3);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }

  .every {
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--accent);
  }
  .every:hover {
    text-decoration: underline;
  }
  .all {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-muted);
    cursor: pointer;
  }

  input[type='checkbox'] {
    flex: none;
    width: 17px;
    height: 17px;
    margin: 0;
    accent-color: var(--accent);
    cursor: pointer;
  }

  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .senders {
    margin: 0;
    padding: var(--sp-1) 0 var(--sp-2);
    list-style: none;
    transition: opacity var(--fast) var(--ease);
  }
  /* An answer for another period on its way: the rows shown are the last
     period's, so they recede rather than vanish into "Loading…". */
  .senders.stale {
    opacity: 0.55;
  }
  .sender {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: 6px var(--sp-5);
  }
  .sender:hover,
  .sender.on {
    background: var(--bg-hover);
  }
  .pick {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    cursor: pointer;
    /* A Shift+click ticks a run of rows, and would select their words. */
    user-select: none;
  }
  .who {
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .line {
    min-width: 0;
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
  }
  .suspect {
    flex: none;
    color: var(--danger);
    font-size: var(--text-xs);
    font-weight: 500;
  }
  .icons {
    flex: none;
    display: flex;
    align-items: center;
  }
  .name,
  .email {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* The address gives way before the name does. */
  .name {
    flex: 0 1 auto;
    font-size: var(--text-base);
    font-weight: 500;
    color: var(--fg);
  }
  .email {
    flex: 0 100 auto;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .facts {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .act {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: var(--ctl-sm);
    padding: 0 var(--sp-2);
    border-radius: var(--radius-pill);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .act:hover {
    background: var(--bg-active);
    color: var(--fg);
  }
  .act:disabled {
    opacity: 0.45;
    pointer-events: none;
  }
  /* Already asked: said, not offered, until it is hovered. */
  .act.asked {
    color: var(--fg-subtle);
  }
  .act.asked:hover {
    color: var(--fg);
  }
  .mark {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: var(--ctl-sm);
    padding: 0 var(--sp-2);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }

  /* ── On a phone ─────────────────────────────────────────────────────
     The whole height: the controls stacked, each sender a name over a line
     of its numbers and two buttons, every one a finger tall. The controls
     take most of a screen, so they scroll away with the list rather than
     leaving it a row and a half. Under `data-phone`; the desktop's sheet is
     as it was. */
  :global([data-phone] .sheet.cleanup-sheet) {
    height: 100dvh;
  }
  :global([data-phone] .sheet.cleanup-sheet > .sheet-body) {
    display: block;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 0;
  }
  :global([data-phone]) .lead {
    padding-inline: var(--sp-4);
  }
  :global([data-phone]) .body {
    overflow: visible;
  }
  :global([data-phone]) .controls {
    padding: 0 var(--sp-4) var(--sp-2);
  }
  :global([data-phone]) .find {
    flex: 1;
    height: 44px;
  }
  :global([data-phone]) .find input {
    font-size: var(--text-md);
  }
  :global([data-phone]) .filters {
    flex: none;
    min-height: 44px;
  }
  .applied {
    display: flex;
    gap: var(--sp-1);
    overflow-x: auto;
    padding: 0 var(--sp-4) var(--sp-2);
  }
  .applied .chip {
    flex: none;
  }
  .filtering {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: var(--sp-3);
  }
  .filtering :global(.seg-opt) {
    flex: 1;
    min-width: 0;
    padding: 0 var(--sp-2);
    white-space: nowrap;
  }
  .filtering .scope {
    display: flex;
    margin-left: 0;
  }
  .filtering select {
    min-width: 0;
    height: 44px;
    padding: 0 var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
    color: var(--fg);
    font-size: var(--text-md);
  }
  .filtering .scope select {
    flex: 1;
    max-width: none;
  }
  .kinds-row {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .filtering .chips {
    padding: 0;
  }
  :global([data-phone]) .chip {
    height: 40px;
    font-size: var(--text-sm);
  }
  /* Stays at the top as the rows go by, or ticking one half way down would
     mean scrolling back up to do anything about it. */
  :global([data-phone]) .bulk {
    position: sticky;
    top: 0;
    z-index: 1;
    padding: var(--sp-1) var(--sp-4);
    background: var(--bg-raised);
  }
  :global([data-phone]) .picking .all {
    min-height: 44px;
  }
  :global([data-phone]) .picking .btn {
    min-height: 40px;
  }
  /* A button for each, its word under its icon. */
  :global([data-phone]) .deeds {
    flex-wrap: nowrap;
    margin: 0 calc(-1 * var(--sp-2));
  }
  :global([data-phone]) .deeds .btn {
    flex: 1 1 0;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    height: 50px;
    padding: 0;
    font-size: var(--text-xs);
    border-radius: var(--radius);
  }
  :global([data-phone]) .every {
    min-height: 44px;
  }
  :global([data-phone]) input[type='checkbox'] {
    width: 22px;
    height: 22px;
  }
  :global([data-phone]) .picking .btn.ticked {
    display: none;
  }
  :global([data-phone]) .sender {
    padding: var(--sp-1) var(--sp-2) var(--sp-1) var(--sp-4);
    border-bottom: 1px solid var(--border);
  }
  :global([data-phone]) .pick {
    min-height: 52px;
  }
  :global([data-phone]) .line {
    flex-wrap: wrap;
    gap: 0 var(--sp-2);
  }
  :global([data-phone]) .name {
    font-size: var(--text-base);
  }
  :global([data-phone]) .email,
  :global([data-phone]) .facts {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .facts {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    white-space: normal;
  }
</style>
