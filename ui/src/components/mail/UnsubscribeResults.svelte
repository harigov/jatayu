<script lang="ts">
  // What is left after unsubscribing from several senders: the ones whose
  // way out is an email from the person's address (never sent in a press over
  // several senders -- each waits for its own Send, through `send`), the ones
  // who only unsubscribe on a web page, each with a button that opens it in the
  // browser (never fetched here: a page is for the person to finish), and
  // the ones it could not reach, with why. Senders already asked are only
  // counted -- the toast said who.
  //
  // Shown by whoever unsubscribed (Mail's list and thread, Quick Cleanup,
  // the Feed) when `needsAttention(outcomes)`; taken down with `onclose`.

  import { focusOnMount } from '../../lib/ui/focus'
  import { openExternal } from '../../lib/shell/open-external'
  import { plural } from '../../lib/format'
  import { sortOutcomes } from '../../lib/mail/unsubscribe'
  import type { UnsubscribeOutcome } from '../../lib/types'
  import Sheet from '../ui/Sheet.svelte'

  let {
    outcomes,
    onclose,
    send,
  }: {
    outcomes: readonly UnsubscribeOutcome[]
    onclose: () => void
    /** Send one sender's unsubscribe email: a press of its own for them.
     *  Answers how it went, or `null` when the ask itself failed (said
     *  already). Without it those senders are only listed. */
    send?: (o: UnsubscribeOutcome) => Promise<UnsubscribeOutcome | null>
  } = $props()

  const sorted = $derived(sortOutcomes(outcomes))
  /** Pages opened, and pages the browser would not take (shown to copy). */
  let opened = $state<ReadonlySet<number>>(new Set())
  let refused = $state<ReadonlySet<number>>(new Set())
  /** Emails sent, being sent, and those whose send came back without it. */
  let sent = $state<ReadonlySet<number>>(new Set())
  let sending = $state<ReadonlySet<number>>(new Set())
  let unsent = $state<ReadonlyMap<number, string>>(new Map())

  async function sendOne(o: UnsubscribeOutcome, at: number) {
    if (!send || sending.has(at) || sent.has(at)) return
    sending = new Set([...sending, at])
    try {
      const result = await send(o)
      if (result?.done) sent = new Set([...sent, at])
      else if (result)
        unsent = new Map([...unsent, [at, sentence(result.error) || 'It wasn’t sent.']])
    } finally {
      const rest = new Set(sending)
      rest.delete(at)
      sending = rest
    }
  }

  /** The service's reasons are written to follow a colon ("their mail
   *  names no way to unsubscribe"); on a line of their own they start with
   *  a capital and end with a stop. */
  function sentence(reason: string | null | undefined): string {
    const r = (reason ?? '').trim()
    if (!r) return ''
    return r.charAt(0).toUpperCase() + r.slice(1) + (/[.!?]$/.test(r) ? '' : '.')
  }

  // Rows are told apart by place, not by who: in the Feed two newsletters
  // from one address can share a title too (one found, one followed by
  // hand), and a keyed list with two equal keys does not draw at all.
  async function open(o: UnsubscribeOutcome, at: number) {
    if (!o.url) return
    const ok = await openExternal(o.url)
    if (ok) opened = new Set([...opened, at])
    else refused = new Set([...refused, at])
  }

  const title = $derived(
    sorted.confirm.length
      ? `${plural(sorted.confirm.length, 'sender needs', 'senders need')} a message from you`
      : sorted.pages.length
        ? `${plural(sorted.pages.length, 'sender unsubscribes', 'senders unsubscribe')} on their website`
        : `Couldn’t unsubscribe from ${plural(sorted.failed.length, 'sender')}`,
  )
</script>

<Sheet {title} onclose={() => onclose()}>
  {#if sorted.done.length}
    <p class="hint">
      Asked {plural(sorted.done.length, 'sender')} to take you off their
      {sorted.done.length === 1 ? 'list' : 'lists'}.
    </p>
  {/if}

  {#if sorted.confirm.length}
    <p class="hint">
      Each of these needs a message from your address. Nothing goes until you press Send.
    </p>
    <ul class="results" aria-label="Senders that need a message from you">
      {#each sorted.confirm as o, i (i)}
        <li>
          <span class="who">
            <b>{o.name || o.email}</b>
            {#if o.name && o.name !== o.email}<small>{o.email}</small>{/if}
            {#if unsent.has(i)}<small>{unsent.get(i)}</small>{/if}
          </span>
          {#if send}
            <button
              class="btn btn-sm"
              class:btn-outline={!sent.has(i)}
              disabled={sending.has(i) || sent.has(i)}
              onclick={() => void sendOne(o, i)}
              >{sent.has(i) ? 'Sent' : sending.has(i) ? 'Sending…' : 'Send'}</button
            >
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if sorted.pages.length}
    <p class="hint">Open each website and finish there. You stay subscribed until you do.</p>
    <ul class="results" aria-label="Senders to finish on their website">
      {#each sorted.pages as o, i (i)}
        <li>
          <span class="who">
            <b>{o.name || o.email}</b>
            {#if o.name && o.name !== o.email}<small>{o.email}</small>{/if}
            {#if refused.has(i) && o.url}
              <small class="copy"
                >Your browser didn’t open it. Copy the link:
                <input
                  class="field"
                  readonly
                  value={o.url}
                  onfocus={(e) => e.currentTarget.select()}
                />
              </small>
            {/if}
          </span>
          <button
            class="btn btn-sm"
            class:btn-outline={!opened.has(i)}
            onclick={() => void open(o, i)}>{opened.has(i) ? 'Opened' : 'Open website'}</button
          >
        </li>
      {/each}
    </ul>
  {/if}

  {#if sorted.failed.length}
    <ul class="results" aria-label="Senders Jatayu couldn’t reach">
      {#each sorted.failed as o, i (i)}
        <li>
          <span class="who">
            <b>{o.name || o.email}</b>
            <small>{sentence(o.error) || 'They give no way to unsubscribe.'}</small>
          </span>
        </li>
      {/each}
    </ul>
  {/if}

  {#snippet footer()}
    <span class="spacer"></span>
    <button class="btn" use:focusOnMount onclick={() => onclose()}>Done</button>
  {/snippet}
</Sheet>

<style>
  .hint {
    margin: 0;
  }
  .hint + .hint {
    margin-top: var(--sp-2);
  }
  .results {
    list-style: none;
    margin: var(--sp-3) 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .results li {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }
  .who {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }
  .who b {
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .who small {
    color: var(--fg-muted);
    font-size: var(--text-xs);
    overflow-wrap: anywhere;
  }
  .copy .field {
    margin-top: var(--sp-1);
    width: 100%;
    font-size: var(--text-xs);
  }
  .results .btn {
    flex: none;
  }
</style>
