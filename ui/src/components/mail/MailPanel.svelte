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
  import { dateFormat, plural, relativeTime, weekdayNarrow } from '../../lib/format'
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
  import Avatar from '../ui/Avatar.svelte'
  import BackColumns from '../ui/charts/BackColumns.svelte'
  import StackedColumns from '../ui/charts/StackedColumns.svelte'
  import InfoTip from '../ui/InfoTip.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Loading from '../ui/Loading.svelte'
  import MailRemoveAll from './MailRemoveAll.svelte'
  import UnsubscribeResults from './UnsubscribeResults.svelte'
  import { handedOver } from '../../lib/shell/handed-over'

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

  const fortnight = $derived(days.slice(-14))
  const quietFortnight = $derived(fortnight.every((day) => dayTotal(day) === 0))

  /** The two parts of a day's mail, as they stack from the baseline. */
  const ARRIVAL_KEYS = [
    { id: 'personal', name: 'Personal', color: 'var(--app-mail)' },
    { id: 'bulk', name: 'Bulk', color: 'var(--chart-rest)' },
  ]

  function shortDate(iso: string): string {
    const at = new Date(`${iso}T00:00:00`)
    return dateFormat({ day: 'numeric', month: 'short' }).format(at)
  }

  function dayTitle(day: HomeDay): string {
    return `${shortDate(day.date)}: ${day.personal} personal, ${day.bulk} bulk`
  }

  const arrivals = $derived(
    fortnight.map((day) => {
      const at = new Date(`${day.date}T00:00:00`)
      return {
        id: day.date,
        label: weekdayNarrow(at),
        title: dateFormat({ weekday: 'short', month: 'short', day: 'numeric' }).format(at),
        segments: [
          { id: 'personal', value: day.personal },
          { id: 'bulk', value: day.bulk },
        ],
      }
    }),
  )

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
      notify.success(`Marked ${plural(ids.length, 'conversation')} from ${nameOf(sender)} as read`)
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
      if (handedOver('mail', `thread:${id}`)) return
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
        return `A message asking to unsubscribe goes to ${ask.name} from your address.`
      case 'web':
        return `${ask.name} only unsubscribes on their website, so it opens in your browser for you to finish there.`
      default:
        return `${ask.name} is asked to take you off their list.`
    }
  })
  const unsubscribeConfirm = $derived(
    unsubscribeAsk?.via === 'web' ? 'Open their website' : unsubscribeLabel(unsubscribeAsk?.via),
  )
</script>

{#snippet loading()}
  {#if mailHome.error}
    <p class="quiet">Couldn’t load your mail overview. {mailHome.error}</p>
    <button class="btn btn-sm btn-outline" onclick={() => void mailHome.refresh()}>Try again</button
    >
  {:else}
    <Loading label="Loading your mail…" />
  {/if}
{/snippet}

{#snippet figure(value: number, label: string, pick: () => void)}
  <button class="fig" onclick={pick}>
    <span class="num">{value.toLocaleString()}</span>
    <span class="label">{label}</span>
  </button>
{/snippet}

{#if !data}
  <div class="state">{@render loading()}</div>
{:else if widget.type === 'mailCounts'}
  <div class="glance" data-fill>
    <div class="figures">
      <div class="row">
        {@render figure(
          (counts?.replies ?? 0) + (counts?.invites ?? 0),
          'Your turn',
          () => void mailHome.openInbox(false),
        )}
        {@render figure(counts?.nudges ?? 0, 'Follow up', () => void mailHome.openInbox(false))}
        {@render figure(
          counts?.screener ?? 0,
          'In the Screener',
          () => void mailHome.openScreener(),
        )}
        {@render figure(
          counts?.inboxUnread ?? 0,
          'Unread in the Inbox',
          () => void mailHome.openInbox(true),
        )}
      </div>
    </div>
    <BackColumns
      columns={fortnight.map((day) => ({
        id: day.date,
        value: dayTotal(day),
        title: dayTitle(day),
      }))}
      height={56}
      label="Mail that arrived in the Inbox each day for the last 14 days"
    />
  </div>
{:else if widget.type === 'mailArrivals'}
  <div class="arrivals">
    {#if !quietFortnight && bulkSentence(days)}
      <p class="sentence">
        {bulkSentence(days)}
        <InfoTip
          label="Personal and bulk"
          text="Personal is mail in Priority and People. Bulk is everything else."
        />
      </p>
    {/if}
    <StackedColumns
      columns={arrivals}
      keys={ARRIVAL_KEYS}
      format={(v: number) => v.toLocaleString()}
      height={120}
      label="Mail that arrived in the Inbox each day for the last 14 days, split into personal and bulk"
      empty="Nothing arrived in the last 14 days."
    />
  </div>
{:else if widget.type === 'mailNoisy'}
  {#if noisy.length === 0}
    <p class="quiet">No noisy senders this week.</p>
  {:else}
    <ul class="sender-rows">
      {#each noisy as sender (`${sender.account}:${sender.email}`)}
        <li oncontextmenu={(e) => menu.show(e, noisyMenu(sender))}>
          <button
            class="row-main sender"
            title={showTitle('mail')}
            onclick={() => showSender(sender)}
          >
            <Avatar name={sender.name} email={sender.email} size={32} />
            <span class="what">
              <b title={nameOf(sender)}>{nameOf(sender)}</b>
              {#if sender.name && sender.name !== sender.email}
                <small class="address" title={sender.email}>{sender.email}</small>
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
            <span class="face">
              <Avatar name={t.from.name ?? ''} email={t.from.email} size={28} />
            </span>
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
  /* The four counts, and the fortnight they came out of along the foot. */
  .glance {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    min-width: 0;
  }
  .glance > :global(.viz-bleed) {
    margin-top: auto;
  }
  .figures {
    container-type: inline-size;
  }
  .row {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
  }
  .fig {
    display: flex;
    flex-direction: column;
    justify-content: flex-start;
    align-items: flex-start;
    gap: 2px;
    min-width: 0;
    padding: 0 var(--sp-4);
    border: 0;
    border-left: 1px solid var(--border);
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .fig:first-child {
    padding-left: 0;
    border-left: 0;
  }
  .fig:hover,
  .fig:focus-visible {
    background: var(--bg-hover);
  }
  .num {
    color: var(--fg);
    font-size: var(--text-3xl);
    font-weight: 600;
    line-height: 1.1;
    letter-spacing: -0.02em;
    white-space: nowrap;
  }
  .label {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }
  /* Two and two: never one left over by itself. */
  @container (max-width: 439px) {
    .row {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .fig:nth-child(odd) {
      padding-left: 0;
      border-left: 0;
    }
    .fig:nth-child(-n + 2) {
      padding-bottom: var(--sp-3);
    }
    .fig:nth-child(n + 3) {
      padding-top: var(--sp-3);
      border-top: 1px solid var(--border);
    }
  }
  .arrivals {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .sentence {
    margin: 0;
    color: var(--fg);
    font-size: var(--text-md);
    line-height: var(--leading-snug);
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
  .sender-rows {
    gap: var(--sp-3);
  }
  .recs {
    gap: var(--sp-5);
  }
  .look {
    gap: var(--sp-1);
  }
  .sender-rows li,
  .recs li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--sp-2) var(--sp-3);
  }
  .sender {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
  }
  .what {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    flex: 1;
  }
  .what b {
    font-weight: 500;
  }
  .what b,
  .what .address {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .what small {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  /* On its own line or beside the name, a row's buttons end at the right. */
  .acts {
    margin-left: auto;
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
    font-size: var(--text-base);
    line-height: var(--leading-snug);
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
  .look-row {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    grid-template-areas:
      'face who when'
      'face subject subject';
    width: calc(100% + var(--sp-4));
    margin-inline: calc(-1 * var(--sp-2));
    gap: 1px var(--sp-3);
    padding: var(--sp-2);
    align-items: baseline;
  }
  .look-row .face {
    grid-area: face;
    display: flex;
    align-self: center;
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
  :global([data-phone]) .rec-acts .btn,
  :global([data-phone]) .quiet-dismiss,
  :global([data-phone]) .rec-text {
    min-height: 40px;
  }
</style>
