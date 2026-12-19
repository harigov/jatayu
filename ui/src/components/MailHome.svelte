<script lang="ts">
  // The mail home: what the reading pane shows when nothing is open. Counts
  // that open their lists, a fortnight of arrivals split personal and bulk,
  // the noisiest senders, one-click suggestions, a short "worth a look" list
  // and what the tidy pass did today.
  //
  // Each suggestion is a typed `MailRecommendationKind`; the words and buttons
  // are mapped here, never turned into commands from server-supplied text.

  import { onMount } from 'svelte'
  import { dateFormat, plural, relativeTime } from '../lib/format'
  import { categoryPreviewSentence } from '../lib/mail'
  import {
    bulkSentence,
    noisyLine,
    recommendationActions,
    recommendationText,
    tidiedLine,
  } from '../lib/mailhome'
  import { mailHome } from '../lib/mailhome.svelte'
  import * as mailApi from '../lib/mail-api'
  import { accounts } from '../lib/accounts.svelte'
  import { mail } from '../lib/mail.svelte'
  import { notify } from '../lib/notify.svelte'
  import { sorting } from '../lib/sorting.svelte'
  import { handle } from '../lib/state.svelte'
  import { needsAttention, summarize, unsubscribeLabel } from '../lib/unsubscribe'
  import type {
    AccountId,
    HomeDay,
    NoisySender,
    PreviewCounts,
    MailRecommendation,
    SenderRef,
    UnsubscribeOutcome,
    UnsubscribeVia,
  } from '../lib/types'
  import ConfirmDialog from './ConfirmDialog.svelte'
  import Loading from './Loading.svelte'
  import MailRemoveAll from './MailRemoveAll.svelte'
  import StatTile from './StatTile.svelte'
  import UnsubscribeResults from './UnsubscribeResults.svelte'

  const data = $derived(mailHome.data)
  const counts = $derived(data?.counts ?? null)
  const days = $derived(data?.days ?? [])
  const noisy = $derived(data?.noisy ?? [])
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
  const tidied = $derived(data?.tidied ?? null)
  const recommendations = $derived(data?.recommendations ?? [])
  const worthALook = $derived(data?.worthALook ?? [])

  let ready = $state(false)
  let busy = $state<string | null>(null)
  let removeAll = $state<{ senders: SenderRef[]; withUnsubscribe: boolean } | null>(null)
  let unsubscribeAsk = $state<{
    account: AccountId
    email: string
    name: string
    via: UnsubscribeVia | null
  } | null>(null)
  let leftOver = $state.raw<readonly UnsubscribeOutcome[] | null>(null)
  let pendingSetting = $state<{
    categoryId: string
    name: string
    kind: 'archive' | 'trash'
    days: number
    preview: PreviewCounts
  } | null>(null)

  onMount(() => {
    ready = true
  })

  // Load once on arrival, then reload quietly when the mail underneath
  // moves -- a thread read or archived, a count changing, the category list
  // saved -- a moment after it settles, without ever putting a spinner over a
  // page that already has something to show.
  let primed = false
  $effect(() => {
    if (!ready) return
    void mail.threads.length
    void mail.unreadCounts.size
    void mail.followUps.length
    void mail.invites.length
    void sorting.view
    if (!primed) {
      primed = true
      void mailHome.refresh({ quiet: true })
      return
    }
    mailHome.refreshSoon()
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
    }
  }

  async function confirmUnsubscribe() {
    const ask = unsubscribeAsk
    if (!ask) return
    unsubscribeAsk = null
    await runUnsubscribe(ask.account, ask.email, ask.name)
  }

  async function runUnsubscribe(account: AccountId, email: string, name: string) {
    await runBusy(`unsub:${email}`, async () => {
      const outcomes = await mailHome.unsubscribeSender(account, email, name)
      if (outcomes.length === 0) return
      const said = summarize(outcomes)
      const opts = said.body
        ? { key: 'mail-unsubscribe', body: said.body }
        : { key: 'mail-unsubscribe' }
      if (said.ok) notify.success(said.title, opts)
      else notify.warn(said.title, opts)
      if (needsAttention(outcomes)) leftOver = outcomes
    })
  }

  async function sendUnsubscribe(o: UnsubscribeOutcome): Promise<UnsubscribeOutcome | null> {
    return mailHome.sendUnsubscribeEmail(o)
  }

  async function screenOut(sender: NoisySender) {
    await runBusy(`screen:${sender.account}:${sender.email}`, async () => {
      await mailApi.screenSender({
        account: sender.account,
        email: sender.email,
        verdict: 'block',
      })
      notify.success(`Screened out ${sender.name || sender.email}`)
      await mail.refresh()
      await mailHome.refresh({ quiet: true })
    })
  }

  async function undoLastTidy(run: string) {
    await runBusy('undo-tidy', async () => {
      await sorting.undoTidy(run)
      await mail.refresh()
      await mailHome.refresh({ quiet: true })
    })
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

<div class="mail-home scroll">
  <div class="page">
    {#if !data}
      {#if mailHome.error}
        <div class="state">
          <p class="quiet">The mail home could not be read: {mailHome.error}</p>
          <button class="btn btn-outline" onclick={() => void mailHome.refresh()}>Try again</button>
        </div>
      {:else}
        <Loading label="Reading your mail…" centred />
      {/if}
    {:else}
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

      <section class="page-card" aria-labelledby="home-arrived">
        <h2 class="eyebrow" id="home-arrived">Arrived, last 14 days</h2>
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
      </section>

      {#if noisy.length > 0}
        <section class="page-card" aria-labelledby="home-noisy">
          <h2 class="eyebrow" id="home-noisy">Noisy senders this week</h2>
          <ul class="sender-rows">
            {#each noisy as sender (`${sender.account}:${sender.email}`)}
              <li>
                <span class="what">
                  <b>{sender.name || sender.email}</b>
                  {#if sender.name && sender.name !== sender.email}
                    <small>{sender.email}</small>
                  {/if}
                  <small
                    >{noisyLine(sender)}{#if sharedSenders.has(sender.email)}{` · ${accountName(
                        sender.account,
                      )}`}{/if}</small
                  >
                </span>
                <span class="acts">
                  <button
                    class="btn btn-sm btn-outline"
                    disabled={busy !== null}
                    onclick={() => openRemoveAll(sender)}>Remove all…</button
                  >
                  {#if sender.unsubscribe}
                    <button
                      class="btn btn-sm btn-outline"
                      disabled={busy !== null}
                      onclick={() => askUnsubscribe(sender)}>Unsubscribe…</button
                    >
                  {/if}
                  <button
                    class="btn btn-sm btn-outline"
                    disabled={busy !== null}
                    onclick={() => void screenOut(sender)}>Screen out</button
                  >
                </span>
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      {#if recommendations.length > 0}
        <section class="page-card" aria-labelledby="home-suggestions">
          <h2 class="eyebrow" id="home-suggestions">Suggestions</h2>
          <ul class="recs">
            {#each recommendations as rec (rec.id)}
              <li>
                <span class="rec-text">{recommendationText(rec.kind)}</span>
                <span class="rec-acts">
                  {#each recommendationActions(rec.kind) as act (act.id)}
                    <button
                      class="btn btn-sm"
                      class:btn-primary={act.primary}
                      class:btn-outline={!act.primary}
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
        </section>
      {/if}

      {#if worthALook.length > 0}
        <section class="page-card" aria-labelledby="home-worth">
          <h2 class="eyebrow" id="home-worth">Worth a look</h2>
          <ul class="look">
            {#each worthALook as t (t.id)}
              <li>
                <button class="look-row list-row" onclick={() => void mail.openThreadById(t.id)}>
                  <span class="who">{t.from.name || t.from.email}</span>
                  <span class="subject">{t.subject || '(no subject)'}</span>
                  <span class="when">{relativeTime(t.date)}</span>
                </button>
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      {#if tidied && tidied.today > 0}
        {@const runId = tidied.lastRun}
        <div class="tidied" role="status">
          <span>{tidiedLine(tidied)}</span>
          {#if runId}
            <span aria-hidden="true">·</span>
            <button class="link" disabled={busy !== null} onclick={() => void undoLastTidy(runId)}
              >Undo</button
            >
          {/if}
        </div>
      {/if}
    {/if}
  </div>
</div>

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
  .mail-home {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    background: var(--bg);
  }
  .page {
    max-width: var(--page-w);
    margin: 0 auto;
    padding: var(--sp-4) var(--sp-6) var(--fab-clear);
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }
  .state {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-6) 0;
  }
  .tiles {
    --tile-label-case: none;
    --tile-label-track: 0;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
    gap: var(--sp-4) var(--sp-5);
    padding: var(--sp-2) 0;
  }
  .page-card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .page-card > h2.eyebrow {
    margin: 0;
    font-size: var(--text-base);
    font-weight: 600;
    letter-spacing: normal;
    text-transform: none;
    color: var(--fg);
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
    background: var(--accent);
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
    color: var(--fg-faint);
    font-size: var(--text-xs);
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
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .what small {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .acts,
  .rec-acts {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .rec-text {
    flex: 1 1 180px;
    min-width: 0;
    font-size: var(--text-sm);
    color: var(--fg);
  }
  .quiet-dismiss {
    padding: 0 4px;
    color: var(--fg-faint);
    font-size: var(--text-xs);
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
    gap: 1px var(--sp-3);
    padding: var(--sp-2) var(--sp-3);
    align-items: baseline;
  }
  .look-row .who {
    grid-area: who;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
    font-size: var(--text-sm);
  }
  .look-row .when {
    grid-area: when;
    color: var(--fg-faint);
    font-size: var(--text-xs);
    white-space: nowrap;
  }
  .look-row .subject {
    grid-area: subject;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .tidied {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .tidied .link {
    color: var(--accent);
    font-weight: 600;
  }
  .tidied .link:hover {
    text-decoration: underline;
  }
  :global([data-phone]) .page {
    padding: var(--sp-3) var(--sp-3) var(--fab-clear);
    gap: var(--sp-4);
  }
  :global([data-phone]) .tiles {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-4) var(--sp-3);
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
