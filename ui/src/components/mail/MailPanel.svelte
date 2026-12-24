<script lang="ts">
  // One of Mail's own cards, drawn from Mail's store wherever it is placed:
  // on Mail's own page (`mailBoard`) or on the Overview. Which card is
  // `widget.type` -- one of the `WIDGETS` entries whose `panelHost` is
  // 'mail'. `board.section` is null on the Overview.
  //
  // Each suggestion is a typed `MailRecommendationKind`; the words and buttons
  // are mapped here, never turned into commands from server-supplied text.
  // The dialogs a card raises (remove all, unsubscribe, an automatic setting,
  // what an unsubscribe left over) live here too, so a card works the same
  // wherever it sits.

  import { onMount, untrack } from 'svelte'
  import type { Board } from '../../lib/boards/board.svelte'
  import type { Widget } from '../../lib/boards/dashboard'
  import { dateFormat, plural, relativeTime } from '../../lib/format'
  import { categoryPreviewSentence } from '../../lib/mail/mail'
  import {
    bulkSentence,
    noisyLine,
    noisyQuery,
    recommendationActions,
    recommendationTarget,
    recommendationText,
  } from '../../lib/mail/mailhome'
  import { mailHome } from '../../lib/mail/mailhome.svelte'
  import * as mailApi from '../../lib/mail/mail-api'
  import { accounts } from '../../lib/accounts/accounts.svelte'
  import { mail } from '../../lib/mail/mail.svelte'
  import type { MenuItem } from '../../lib/ui/menu'
  import { menu } from '../../lib/ui/menu.svelte'
  import { notify } from '../../lib/ui/notify.svelte'
  import { senderMenu } from '../../lib/mail/senders'
  import { sorting } from '../../lib/mail/sorting.svelte'
  import { app, handle } from '../../lib/state.svelte'
  import { needsAttention, summarize, unsubscribeLabel } from '../../lib/mail/unsubscribe'
  import type {
    AccountId,
    HomeDay,
    NoisySender,
    PreviewCounts,
    MailRecommendation,
    SenderRef,
    SortCategory,
    ThreadId,
    UnsubscribeOutcome,
    UnsubscribeVia,
  } from '../../lib/types'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Loading from '../ui/Loading.svelte'
  import MailRemoveAll from './MailRemoveAll.svelte'
  import StatTile from '../ui/StatTile.svelte'
  import UnsubscribeResults from './UnsubscribeResults.svelte'

  const { widget, board }: { widget: Widget; board: Board } = $props()

  /** What a row's click does, said on it: off the mail home, it leaves
   *  the page for Mail. */
  const elsewhere = $derived(board.section !== 'mail')
  function showTitle(what: 'mail' | 'screener'): string {
    const said = { mail: 'Show this mail', screener: 'Show the Screener' }[what]
    return elsewhere ? `${said} in Mail` : said
  }

  const data = $derived(mailHome.data)
  const counts = $derived(data?.counts ?? null)
  const days = $derived(data?.days ?? [])
  const noisy = $derived(mailHome.noisy)
  /** Addresses that show up in more than one account's rows: those rows
   *  name their account too. */
  const sharedSenders = $derived.by(() => {
    const seen = new Set<string>()
    const shared = new Set<string>()
    for (const row of noisy) {
      if (seen.has(row.email)) shared.add(row.email)
      seen.add(row.email)
    }
    return shared
  })

  function accountName(id: string): string {
    const account = accounts.account(id)
    return account ? account.displayName || account.address : ''
  }
  const recommendations = $derived(data?.recommendations ?? [])
  const worthALook = $derived(data?.worthALook ?? [])

  let busy = $state<string | null>(null)
  let removeAll = $state<{ senders: SenderRef[]; withUnsubscribe: boolean } | null>(null)
  let unsubscribeAsk = $state<{
    account: AccountId
    email: string
    name: string
    via: UnsubscribeVia | null
    sender: NoisySender
  } | null>(null)
  let leftOver = $state.raw<readonly UnsubscribeOutcome[] | null>(null)
  let pendingSetting = $state<{
    categoryId: string
    name: string
    kind: 'archive' | 'trash'
    days: number
    preview: PreviewCounts
  } | null>(null)

  // On the Overview the Mail app may never have been opened, so the card asks
  // for its own figures; on Mail's page the home has usually loaded already.
  onMount(() => {
    void mailHome.ensureFresh()
    // What the noisy senders' "Move to category" lists.
    if (widget.type === 'mailNoisy' && !sorting.sorting) void sorting.refresh()
  })

  // Mail moved, or a sender blocked, from anywhere in this window -- the
  // list, Quick cleanup, an Undo -- can change every card here.
  // An Undo is read for at once: a noisy sender's row comes back with it.
  let acted = untrack(() => mail.acted)
  let undone = untrack(() => mail.undone)
  $effect(() => {
    if (mail.acted === acted) return
    const wait = mail.undone === undone ? undefined : 0
    acted = mail.acted
    undone = mail.undone
    untrack(() => mailHome.refreshSoon(wait))
  })

  function dayTotal(day: HomeDay): number {
    return day.personal + day.bulk
  }

  const chart = $derived.by(() => {
    const totals = days.map(dayTotal)
    const ceiling = Math.max(1, ...totals)
    let peakIndex = -1
    for (let i = 0; i < days.length; i++) {
      if (peakIndex < 0 || (totals[i] ?? 0) > (totals[peakIndex] ?? 0)) peakIndex = i
    }
    const lastIndex = days.length - 1
    const labelled = new Set<number>()
    if (peakIndex >= 0 && (totals[peakIndex] ?? 0) > 0) labelled.add(peakIndex)
    if (lastIndex >= 0 && (totals[lastIndex] ?? 0) > 0 && lastIndex !== peakIndex) {
      const gap = lastIndex - peakIndex
      if (gap > 2 || (totals[lastIndex] ?? 0) !== (totals[peakIndex] ?? 0)) {
        labelled.add(lastIndex)
      }
    }
    return {
      ceiling,
      peakIndex,
      lastIndex,
      labelled,
      first: days[0],
      last: days[lastIndex],
      peakTotal: peakIndex >= 0 ? (totals[peakIndex] ?? 0) : 0,
    }
  })

  function shortDate(iso: string): string {
    const at = new Date(`${iso}T00:00:00`)
    return dateFormat({ day: 'numeric', month: 'short' }).format(at)
  }

  function dayTitle(day: HomeDay): string {
    return `${shortDate(day.date)} — ${day.personal} personal, ${day.bulk} bulk`
  }

  function lift(i: number): number {
    const n = days.length
    if (n === 0) return 0
    const reach = Math.max(2, Math.ceil(n * 0.2))
    const at = n > 1 ? i / (n - 1) : 0.5
    const [from, to] = at < 0.15 ? [0, reach] : at > 0.85 ? [n - 1 - reach, n - 1] : [i - 2, i + 2]
    let highest = 0
    for (let j = Math.max(0, from); j < Math.min(n, to + 1); j++) {
      const day = days[j]
      if (day) highest = Math.max(highest, dayTotal(day))
    }
    return (highest / chart.ceiling) * 100
  }

  async function runBusy(key: string, work: () => Promise<void>) {
    if (busy !== null) return
    busy = key
    try {
      await work()
    } catch (e) {
      await handle(e)
    } finally {
      busy = null
    }
  }

  async function openAutoSetting(
    categoryId: string,
    name: string,
    kind: 'archive' | 'trash',
    days: number,
  ) {
    // The card may sit on the Overview with Mail's sorting never read.
    if (!sorting.sorting) await sorting.refresh()
    const list = sorting.sorting
    const found = list?.categories.find((c) => c.id === categoryId)
    if (!list || !found) {
      notify.warn('That category is no longer in your list.')
      return
    }
    const draft = structuredClone($state.snapshot(found))
    draft.settings = {
      ...(draft.settings ?? {}),
      ...(kind === 'archive' ? { archiveAfterDays: days } : { trashAfterDays: days }),
    }
    const preview = await mailApi.previewCategory(draft)
    pendingSetting = { categoryId, name, kind, days, preview }
  }

  const settingTitle = $derived.by(() => {
    const p = pendingSetting
    if (!p) return ''
    return p.kind === 'trash'
      ? `Move to Trash after ${plural(p.days, 'day')}?`
      : `Archive after ${plural(p.days, 'day')}?`
  })

  const settingDetail = $derived.by(() => {
    const p = pendingSetting
    if (!p) return ''
    const sentence = categoryPreviewSentence(p.preview)
    return p.kind === 'trash'
      ? `In ${p.name}: ${sentence} Trash holds them until you empty it.`
      : `In ${p.name}: ${sentence}`
  })

  async function confirmSetting() {
    const p = pendingSetting
    if (!p) return
    pendingSetting = null
    await runBusy(`setting:${p.categoryId}`, async () => {
      await mailHome.setCategorySetting(p.categoryId, p.kind, p.days)
      notify.success('Saved')
      await mailHome.refresh({ quiet: true })
    })
  }

  async function runAction(rec: MailRecommendation, action: string) {
    const kind = rec.kind
    if (action === 'archiveOld' && kind.type === 'archiveOld') {
      await runBusy(rec.id, async () => {
        const done = await mailHome.archiveOld(kind.category, kind.days)
        if (done === 0) notify.info('Nothing is left to archive.')
      })
    } else if (
      action === 'auto' &&
      (kind.type === 'archiveOld' || kind.type === 'archiveAutomatically')
    ) {
      await runBusy(`${rec.id}:preview`, () =>
        openAutoSetting(kind.category, kind.name, 'archive', kind.days),
      )
    } else if (action === 'unsubscribe' && kind.type === 'unsubscribe') {
      await runUnsubscribe(kind.account, kind.email, kind.name ?? kind.email)
    } else if (action === 'trash' && kind.type === 'clearCodes') {
      await runBusy(rec.id, async () => {
        const done = await mailHome.clearCodes(kind.category)
        if (done === 0) notify.info('No old sign-in codes are left.')
      })
    } else if (action === 'autoTrash' && kind.type === 'clearCodes') {
      const name =
        sorting.sorting?.categories.find((c) => c.id === kind.category)?.name || 'Sign-in codes'
      await runBusy(`${rec.id}:preview`, () => openAutoSetting(kind.category, name, 'trash', 1))
    } else if (action === 'archiveInvites' && kind.type === 'archiveInvites') {
      await runBusy(rec.id, async () => {
        const done = await mailHome.archiveInvites()
        if (done === 0) notify.info('No past invitations are left in your Inbox.')
      })
    } else if (action === 'turnOnScreener' && kind.type === 'turnOnScreener') {
      await runBusy(rec.id, async () => {
        await mailHome.turnOnScreener()
        notify.success('The Screener is on')
      })
    }
  }

  function openRemoveAll(sender: NoisySender) {
    removeAll = {
      senders: [{ account: sender.account, email: sender.email }],
      withUnsubscribe: false,
    }
  }

  function askUnsubscribe(sender: NoisySender) {
    unsubscribeAsk = {
      account: sender.account,
      email: sender.email,
      name: sender.name || sender.email,
      via: sender.unsubscribe ?? null,
      sender,
    }
  }

  async function confirmUnsubscribe() {
    const ask = unsubscribeAsk
    if (!ask) return
    unsubscribeAsk = null
    // Asked, by whichever way: dealt with, unless they go on writing.
    await mailHome.dealWith(ask.sender, () => runUnsubscribe(ask.account, ask.email, ask.name), {
      putAway: true,
    })
  }

  /** Answers whether they were asked. */
  async function runUnsubscribe(account: AccountId, email: string, name: string): Promise<boolean> {
    let asked = false
    await runBusy(`unsub:${email}`, async () => {
      const outcomes = await mailHome.unsubscribeSender(account, email, name)
      if (outcomes.length === 0) return
      asked = true
      const said = summarize(outcomes)
      const opts = said.body
        ? { key: 'mail-unsubscribe', body: said.body }
        : { key: 'mail-unsubscribe' }
      if (said.ok) notify.success(said.title, opts)
      else notify.warn(said.title, opts)
      if (needsAttention(outcomes)) leftOver = outcomes
    })
    return asked
  }

  async function sendUnsubscribe(o: UnsubscribeOutcome): Promise<UnsubscribeOutcome | null> {
    return mailHome.sendUnsubscribeEmail(o)
  }

  // ── What can be done with a noisy sender ────────────────────────────
  //
  // Every one of them takes the row off at once and brings up the next. What
  // moves their mail can be undone from the pill, and the row comes back.

  function nameOf(sender: NoisySender): string {
    return sender.name || sender.email
  }

  function archiveFrom(sender: NoisySender) {
    void mailHome.dealWith(sender, (ids) => mail.archiveThreads(ids, `from ${nameOf(sender)}`))
  }

  function trashFrom(sender: NoisySender) {
    void mailHome.dealWith(sender, (ids) => mail.trashThreads(ids, `from ${nameOf(sender)}`))
  }

  function block(sender: NoisySender, spam: boolean) {
    const refs = [{ account: sender.account, email: sender.email }]
    const who = { addresses: [sender.email], domains: [], spam }
    void mailHome.dealWith(sender, () => mail.blockSenders(who, refs, nameOf(sender)))
  }

  function markReadFrom(sender: NoisySender) {
    const read = async (ids: ThreadId[]) => {
      if (!(await mail.markThreadsRead(ids))) return false
      notify.success(`Marked ${plural(ids.length, 'conversation')} from ${nameOf(sender)} read`)
      return true
    }
    void mailHome.dealWith(sender, read, { putAway: true })
  }

  function fileFrom(sender: NoisySender, category: SortCategory) {
    const file = async (ids: ThreadId[]) => {
      // Any of theirs will do: all of their mail is filed, and what comes.
      const some = ids.slice(0, 20)
      if (!(await mail.fileThreads(some, category.id, 'sender', [sender.email]))) return false
      notify.success(`Moved ${nameOf(sender)} to ${category.name || 'that category'}`, {
        body: 'Their new mail goes there too.',
      })
      return true
    }
    void mailHome.dealWith(sender, file, { putAway: true })
  }

  function noisyMenu(sender: NoisySender): MenuItem[] {
    return senderMenu({
      who: nameOf(sender),
      show: () => showSender(sender),
      markRead: () => markReadFrom(sender),
      categories: (sorting.sorting?.categories ?? []).map((c) => ({
        label: c.name || 'Unnamed category',
        run: () => fileFrom(sender, c),
      })),
      putAway: () => void mailHome.dealWith(sender, async () => true, { putAway: true }),
      unsubscribe: sender.unsubscribe ? () => askUnsubscribe(sender) : null,
      archive: () => archiveFrom(sender),
      spam: () => block(sender, true),
      block: () => block(sender, false),
      removeAll: () => openRemoveAll(sender),
      trash: () => trashFrom(sender),
    })
  }

  /** A "Worth a look" row: the thread in Mail, which off the mail page
   *  means going there first, so the thread is not opened out of sight. */
  async function openLook(id: ThreadId) {
    if (elsewhere) {
      if (!(await app.goTo('mail'))) return
      await mail.start()
    }
    await mail.openThreadById(id)
  }

  /** A sender's row: the mail from that address, in Mail's list. */
  function showSender(sender: NoisySender) {
    void mailHome.showMail(noisyQuery(sender))
  }

  /** A suggestion's row: the mail it is about, or the list that holds it. */
  function showRecommendation(rec: MailRecommendation) {
    const kind = rec.kind
    const codes =
      kind.type === 'clearCodes'
        ? sorting.sorting?.categories.find((c) => c.id === kind.category)?.name
        : undefined
    const target = recommendationTarget(kind, codes)
    if (target.type === 'search') void mailHome.showMail(target.query)
    else void mailHome.openScreener()
  }

  const unsubscribeTitle = $derived(
    unsubscribeAsk ? `Unsubscribe from ${unsubscribeAsk.name}?` : '',
  )
  const unsubscribeDetail = $derived.by(() => {
    const ask = unsubscribeAsk
    if (!ask) return ''
    switch (ask.via) {
      case 'oneClick':
        return `${ask.name} is asked to take you off their list. Nothing opens in your browser.`
      case 'mail':
        return `An unsubscribe email goes to ${ask.name} from your address.`
      case 'web':
        return `${ask.name} only unsubscribes on their website, so their page opens in your browser to finish there.`
      default:
        return `You are asked to be taken off ${ask.name}'s list.`
    }
  })
  const unsubscribeConfirm = $derived(
    unsubscribeAsk?.via === 'web' ? 'Open their page' : unsubscribeLabel(unsubscribeAsk?.via),
  )
</script>

{#snippet loading()}
  {#if mailHome.error}
    <p class="quiet">The mail home could not be read: {mailHome.error}</p>
    <button class="btn btn-sm btn-outline" onclick={() => void mailHome.refresh()}>Try again</button
    >
  {:else}
    <Loading label="Reading your mail…" />
  {/if}
{/snippet}

{#if !data}
  <div class="state">{@render loading()}</div>
{:else if widget.type === 'mailCounts'}
  <div class="tiles">
    <StatTile
      label="Waiting on you"
      value={String((counts?.replies ?? 0) + (counts?.invites ?? 0))}
      onpick={() => void mailHome.openInbox(false)}
    />
    <StatTile
      label="Follow up"
      value={String(counts?.nudges ?? 0)}
      onpick={() => void mailHome.openInbox(false)}
    />
    <StatTile
      label="In the Screener"
      value={String(counts?.screener ?? 0)}
      onpick={() => void mailHome.openScreener()}
    />
    <StatTile
      label="Unread in the Inbox"
      value={String(counts?.inboxUnread ?? 0)}
      onpick={() => void mailHome.openInbox(true)}
    />
  </div>
{:else if widget.type === 'mailArrivals'}
  <div class="arrivals">
    <div class="legend" aria-hidden="true">
      <span class="key"><i class="swatch personal"></i>Personal</span>
      <span class="key"><i class="swatch bulk"></i>Bulk</span>
    </div>
    <div class="chart">
      <div
        class="plot"
        role="img"
        aria-label="Mail that arrived in the Inbox each day for the last 14 days, split into personal and bulk"
      >
        {#each days as day, i (day.date)}
          {@const total = dayTotal(day)}
          {@const pct = total > 0 ? Math.max(3, (total / chart.ceiling) * 100) : 0}
          {@const at = days.length > 1 ? i / (days.length - 1) : 0.5}
          <div class="slot" title={dayTitle(day)}>
            {#if chart.labelled.has(i)}
              <span
                class="tip"
                class:start={at < 0.15}
                class:end={at > 0.85}
                style="bottom: calc({lift(i)}% + 4px)">{total.toLocaleString()}</span
              >
            {/if}
            {#if total > 0}
              <div class="col-stack" style="height: {pct}%">
                {#if day.bulk > 0}
                  <span class="seg bulk" style="flex: {day.bulk} 1 0"></span>
                {/if}
                {#if day.personal > 0}
                  <span class="seg personal" style="flex: {day.personal} 1 0"></span>
                {/if}
              </div>
            {/if}
          </div>
        {/each}
      </div>
      <div class="axis">
        <span>{chart.first ? shortDate(chart.first.date) : ''}</span>
        <span class="cap">
          {#if chart.peakTotal > 0}
            {chart.peakTotal.toLocaleString()} at most
          {:else}
            Nothing arrived
          {/if}
        </span>
        <span>{chart.last ? shortDate(chart.last.date) : ''}</span>
      </div>
    </div>
    {#if bulkSentence(days)}
      <p class="sentence">{bulkSentence(days)}</p>
    {/if}
  </div>
{:else if widget.type === 'mailNoisy'}
  {#if noisy.length === 0}
    <p class="quiet">No noisy senders this week.</p>
  {:else}
    <ul class="sender-rows">
      {#each noisy as sender (`${sender.account}:${sender.email}`)}
        <li oncontextmenu={(e) => menu.show(e, noisyMenu(sender))}>
          <button class="row-main" title={showTitle('mail')} onclick={() => showSender(sender)}>
            <span class="what">
              <b>{nameOf(sender)}</b>
              {#if sender.name && sender.name !== sender.email}
                <small>{sender.email}</small>
              {/if}
              <small
                >{noisyLine(sender)}{#if sharedSenders.has(sender.email)}{` · ${accountName(
                    sender.account,
                  )}`}{/if}</small
              >
            </span>
          </button>
          <span class="acts">
            <span class="icons">
              <IconButton icon="archive" label="Archive" onclick={() => archiveFrom(sender)} />
              <IconButton
                icon="ban"
                label="Block {nameOf(sender)}"
                onclick={() => block(sender, false)}
              />
              <IconButton icon="trash" label="Trash" danger onclick={() => trashFrom(sender)} />
              <IconButton
                icon="more"
                label="More"
                menu
                onclick={(e: MouseEvent) => menu.show(e, noisyMenu(sender))}
              />
            </span>
            {#if sender.unsubscribe}
              <button
                class="btn btn-sm btn-outline"
                disabled={busy !== null}
                onclick={() => askUnsubscribe(sender)}>Unsubscribe…</button
              >
            {/if}
          </span>
        </li>
      {/each}
    </ul>
  {/if}
{:else if widget.type === 'mailSuggestions'}
  {#if recommendations.length === 0}
    <p class="quiet">Nothing to suggest right now.</p>
  {:else}
    <ul class="recs">
      {#each recommendations as rec (rec.id)}
        <li>
          <button
            class="row-main rec-text"
            title={showTitle(
              recommendationTarget(rec.kind).type === 'search' ? 'mail' : 'screener',
            )}
            onclick={() => showRecommendation(rec)}>{recommendationText(rec.kind)}</button
          >
          <span class="rec-acts">
            {#each recommendationActions(rec.kind) as act (act.id)}
              <button
                class="btn btn-sm"
                class:btn-outline={act.primary}
                disabled={busy !== null}
                onclick={() => void runAction(rec, act.id)}>{act.label}</button
              >
            {/each}
            <button
              class="quiet-dismiss"
              disabled={busy !== null}
              title="Dismiss for 30 days"
              onclick={() => void mailHome.dismiss(rec.id)}>Dismiss</button
            >
          </span>
        </li>
      {/each}
    </ul>
  {/if}
{:else if widget.type === 'mailWorthALook'}
  {#if worthALook.length === 0}
    <p class="quiet">Nothing unread worth a look.</p>
  {:else}
    <ul class="look">
      {#each worthALook as t (t.id)}
        <li>
          <button class="look-row list-row" onclick={() => void openLook(t.id)}>
            <span class="who">{t.from.name || t.from.email}</span>
            <span class="subject">{t.subject || '(no subject)'}</span>
            <span class="when">{relativeTime(t.date)}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
{/if}

{#if removeAll}
  <MailRemoveAll
    senders={removeAll.senders}
    withUnsubscribe={removeAll.withUnsubscribe}
    ondone={() => void mailHome.refresh({ quiet: true })}
    onclose={() => {
      removeAll = null
      void mailHome.refresh({ quiet: true })
    }}
  />
{/if}

{#if unsubscribeAsk}
  <ConfirmDialog
    title={unsubscribeTitle}
    detail={unsubscribeDetail}
    confirmLabel={unsubscribeConfirm}
    danger={false}
    confirmDisabled={busy !== null}
    onconfirm={() => void confirmUnsubscribe()}
    oncancel={() => (unsubscribeAsk = null)}
  />
{/if}

{#if pendingSetting}
  <ConfirmDialog
    title={settingTitle}
    detail={settingDetail}
    confirmLabel="Save"
    danger={false}
    confirmDisabled={busy !== null}
    onconfirm={() => void confirmSetting()}
    oncancel={() => (pendingSetting = null)}
  />
{/if}

{#if leftOver}
  <UnsubscribeResults
    outcomes={leftOver}
    send={sendUnsubscribe}
    onclose={() => (leftOver = null)}
  />
{/if}

<style>
  .state {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-3);
  }
  .tiles {
    --tile: 120px;
    display: grid;
    /* All four in a line, or two and two: never one left over by itself. */
    grid-template-columns: repeat(
      auto-fit,
      minmax(
        max(
          var(--tile),
          min(50% - var(--sp-5) / 2 - 1px, (4 * var(--tile) + 3 * var(--sp-5) - 100%) * 999)
        ),
        1fr
      )
    );
    gap: var(--sp-4) var(--sp-5);
  }
  .arrivals {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .legend {
    display: flex;
    gap: var(--sp-4);
    flex-wrap: wrap;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .key {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .swatch {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 2px;
  }
  .swatch.personal,
  .seg.personal {
    background: var(--app-mail);
  }
  .swatch.bulk,
  .seg.bulk {
    background: color-mix(in oklab, var(--fg-muted) 38%, transparent);
  }
  .chart {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .plot {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    height: 96px;
    padding-top: var(--sp-4);
  }
  .slot {
    position: relative;
    flex: 1 1 0;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: flex-end;
  }
  .col-stack {
    display: flex;
    flex-direction: column-reverse;
    gap: 2px;
    width: 100%;
    max-width: 20px;
    margin: 0 auto;
  }
  .seg {
    display: block;
    width: 100%;
    min-height: 2px;
    border-radius: 0;
  }
  .seg:last-child {
    border-radius: 4px 4px 0 0;
  }
  .tip {
    position: absolute;
    left: 50%;
    translate: -50% 0;
    white-space: nowrap;
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .tip.start {
    left: 0;
    translate: 0 0;
  }
  .tip.end {
    left: auto;
    right: 0;
    translate: 0 0;
  }
  .axis {
    display: flex;
    justify-content: space-between;
    gap: var(--sp-2);
    padding-top: var(--sp-1);
    border-top: 1px solid var(--border);
    color: var(--fg-subtle);
    font-size: var(--text-2xs);
    font-variant-numeric: tabular-nums;
  }
  .axis .cap {
    text-align: center;
  }
  .sentence {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .sender-rows,
  .recs,
  .look {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .sender-rows li,
  .recs li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--sp-2) var(--sp-3);
    padding: var(--sp-2) 0;
    border-top: 1px solid var(--border);
  }
  .sender-rows li:first-child,
  .recs li:first-child {
    border-top: 0;
  }
  .what {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    flex: 1 1 180px;
  }
  .what b {
    font-weight: 500;
    overflow-wrap: anywhere;
  }
  .what small {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .acts,
  .rec-acts {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .icons {
    display: flex;
    align-items: center;
  }
  .rec-text {
    flex: 1 1 180px;
    min-width: 0;
    font-size: var(--text-sm);
    color: var(--fg);
  }
  .quiet-dismiss {
    padding: 0 4px;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .quiet-dismiss:hover,
  .quiet-dismiss:focus-visible {
    color: var(--fg);
    text-decoration: underline;
  }
  .look li {
    border-top: 1px solid var(--border);
  }
  .look li:first-child {
    border-top: 0;
  }
  .look-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    grid-template-areas:
      'who when'
      'subject subject';
    width: calc(100% + var(--sp-4));
    margin-inline: calc(-1 * var(--sp-2));
    gap: 1px var(--sp-3);
    padding: var(--sp-2);
    align-items: baseline;
  }
  .look-row .who {
    grid-area: who;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 500;
    font-size: var(--text-base);
  }
  .look-row .when {
    grid-area: when;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .look-row .subject {
    grid-area: subject;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  /* The part of a row that shows its mail: a button over the text, so the
     keyboard reaches it, with the row's own buttons beside it. */
  .row-main {
    flex: 1 1 180px;
    min-width: 0;
    padding: var(--sp-1) var(--sp-2);
    margin: calc(var(--sp-1) * -1) calc(var(--sp-2) * -1);
    border-radius: var(--radius);
    border: 0;
    background: none;
    text-align: left;
    color: inherit;
    cursor: pointer;
  }
  .row-main:hover,
  .row-main:focus-visible {
    background: var(--bg-hover);
  }
  /* Beside a pointer a sender's buttons wait for it, so the list reads as
     names. */
  @media (hover: hover) {
    .icons {
      opacity: 0;
    }
    .sender-rows li:hover .icons,
    .sender-rows li:focus-within .icons {
      opacity: 1;
    }
  }
  /* Beside a pointer the icons come up before the button, so the button stands
     on the card's edge whether or not they show. A finger always has them, and
     they follow it. */
  :global([data-phone]) .icons {
    order: 1;
    opacity: 1;
  }
  :global([data-phone]) .acts,
  :global([data-phone]) .rec-acts {
    width: 100%;
  }
  :global([data-phone]) .acts .btn,
  :global([data-phone]) .rec-acts .btn {
    min-height: 40px;
  }
</style>
