<script lang="ts">
  // "Remove all from a sender": count every conversation from the sender in
  // every folder but Trash and Spam, show what would move and what stays,
  // then hand the named threads to the ordinary trash (and unsubscribe)
  // commands. Shared by the mail list's menus, an open message's sender menu
  // and Quick Cleanup's row action, so all three ask the same question and
  // say the same thing afterwards.

  import { untrack } from 'svelte'
  import { accounts } from '../lib/accounts.svelte'
  import { plural } from '../lib/format'
  import * as mailApi from '../lib/mail-api'
  import { mail } from '../lib/mail.svelte'
  import { notify } from '../lib/notify.svelte'
  import { handle } from '../lib/state.svelte'
  import { needsAttention, summarize } from '../lib/unsubscribe'
  import type { SenderMail, SenderRef, ThreadId, UnsubscribeOutcome } from '../lib/types'
  import ConfirmDialog from './ConfirmDialog.svelte'
  import UnsubscribeResults from './UnsubscribeResults.svelte'

  let {
    senders,
    withUnsubscribe = false,
    ondone,
    onclose,
  }: {
    /** One (account, address) entry for each account the sender writes to. */
    senders: SenderRef[]
    /** Also ask each sender to take the person off their list, after moving. */
    withUnsubscribe?: boolean
    /** Called once the move has gone, so a caller with its own list can reload. */
    ondone?: () => void
    onclose: () => void
  } = $props()

  /** How many of a sender's newest conversations are handed over to find how
   *  to leave their list -- as Quick Cleanup does (`LOOK_IN`). The header
   *  that counts is on their newest mail, and a sender with thousands would
   *  otherwise send the whole lot to one `unsubscribe` call. */
  const LOOK_IN = 20

  let loading = $state(true)
  let busy = $state(false)
  let results = $state.raw<SenderMail[] | null>(null)
  /** What the unsubscribe left to finish -- pages to open, senders needing
   *  an email of their own -- listed until the person says they are done. */
  let leftOver = $state.raw<UnsubscribeOutcome[] | null>(null)
  let askedThreads: ThreadId[] = []
  let generation = 0

  $effect(() => {
    const list = senders
    const token = ++generation
    untrack(() => void load(list, token))
  })

  async function load(list: readonly SenderRef[], token: number) {
    loading = true
    try {
      const found = await mailApi.senderMail([...list])
      if (token !== generation) return
      results = found
    } catch (e) {
      if (token !== generation) return
      await handle(e)
      onclose()
    } finally {
      if (token === generation) loading = false
    }
  }

  const rows = $derived(results ?? [])
  const threads = $derived([...new Set(rows.flatMap((r) => r.threads))])
  const kept = $derived(rows.reduce((n, r) => n + r.kept, 0))

  /** The distinct senders by address, named as their newest mail named them. */
  const namedSenders = $derived.by(() => {
    const names = new Map<string, string>()
    for (const row of rows) {
      const key = row.email.toLowerCase()
      if (!names.has(key)) names.set(key, row.name || row.email)
    }
    return [...names.values()]
  })

  const loadingWho = $derived(
    senders.length === 1 ? senders[0]!.email : plural(senders.length, 'sender'),
  )

  const title = $derived.by(() => {
    if (loading) return `Remove all from ${loadingWho}?`
    const count = threads.length
    if (count === 0) {
      return namedSenders.length === 1
        ? `No conversations from ${namedSenders[0]} to move`
        : `No conversations from ${plural(namedSenders.length, 'sender')} to move`
    }
    const what = plural(count, 'conversation')
    return namedSenders.length === 1
      ? `Move ${what} from ${namedSenders[0]} to Trash?`
      : `Move ${what} from ${plural(namedSenders.length, 'sender')} to Trash?`
  })

  const detail = $derived.by(() => {
    if (loading) return 'Counting…'
    if (!results) return ''
    const accountNames = [
      ...new Set(rows.map((row) => accounts.account(row.account)?.address || 'their account')),
    ]
    const where =
      accountNames.length === 1
        ? accountNames[0]
        : accountNames.length === 2
          ? `${accountNames[0]} and ${accountNames[1]}`
          : `${accountNames.length} accounts`
    const parts = [`From every folder in ${where}.`]
    if (kept > 0) {
      parts.push(
        kept === 1
          ? '1 conversation you replied in or starred stays where it is.'
          : `${kept.toLocaleString()} conversations you replied in or starred stay where they are.`,
      )
    }
    parts.push(
      threads.length === 0
        ? 'There is nothing from them to move to Trash.'
        : 'Trash holds them until you empty it.',
    )
    return parts.join(' ')
  })

  const confirmLabel = $derived.by(() => {
    if (!loading && results && threads.length === 0) return 'Close'
    return withUnsubscribe ? 'Move to Trash and unsubscribe' : 'Move to Trash'
  })

  async function confirm() {
    if (loading || busy || !results) return
    if (threads.length === 0) {
      onclose()
      return
    }
    const ids = threads
    busy = true
    let moved = false
    try {
      moved = await mail.trashThreads(ids)
    } finally {
      busy = false
    }
    if (!moved) {
      onclose()
      return
    }
    ondone?.()
    void mail.refreshCategoryCounts()
    const from = namedSenders.length === 1 ? namedSenders[0] : plural(namedSenders.length, 'sender')
    notify.success(`Moved ${plural(ids.length, 'conversation')} to Trash`, {
      body: `from ${from}`,
    })
    if (!withUnsubscribe) {
      onclose()
      return
    }

    const look = [...new Set(rows.flatMap((row) => row.threads.slice(0, LOOK_IN)))]
    if (look.length === 0) {
      onclose()
      return
    }
    askedThreads = look
    const pending = notify.info('Unsubscribing…', { key: 'mail-unsubscribe', timeout: null })
    const outcomes = await mail.unsubscribeThreads(look, {
      senders: rows.map((row) => row.email),
    })
    if (pending !== null) notify.dismiss(pending)
    if (outcomes.length > 0) {
      const said = summarize(outcomes)
      const opts = said.body
        ? { key: 'mail-unsubscribe', body: said.body }
        : { key: 'mail-unsubscribe' }
      if (said.ok) notify.success(said.title, opts)
      else notify.warn(said.title, opts)
      if (needsAttention(outcomes)) {
        leftOver = outcomes
        return
      }
    }
    onclose()
  }

  /** One sender's unsubscribe email, pressed for on its own. */
  async function sendUnsubscribe(o: UnsubscribeOutcome): Promise<UnsubscribeOutcome | null> {
    const [result] = await mail.unsubscribeThreads(askedThreads, { senders: [o.email] })
    return result ?? null
  }
</script>

{#if leftOver}
  <UnsubscribeResults
    outcomes={leftOver}
    send={sendUnsubscribe}
    onclose={() => {
      leftOver = null
      onclose()
    }}
  />
{:else}
  <ConfirmDialog
    {title}
    {detail}
    {confirmLabel}
    confirmDisabled={loading || busy}
    onconfirm={() => void confirm()}
    oncancel={onclose}
  />
{/if}
