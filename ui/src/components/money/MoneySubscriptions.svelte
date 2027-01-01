<script lang="ts">
  // Money → Subscriptions: the recurring charges a person can cancel, what
  // they come to, and what about them is worth a look. The list is worked out
  // from the transactions (`money::subscriptions`); all that is kept is what
  // the person says about each.
  //
  // An answered row stays where it was, with an undo in place of its buttons,
  // until the pane is left. Moving it at once would take the undo away with
  // it.

  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { money } from '../../lib/money/money.svelte'
  import { formatMoney, readablePayee } from '../../lib/money/money'
  import { moneyHome } from '../../lib/money/moneyhome.svelte'
  import {
    answeredWords,
    priceWords,
    sectionOf,
    sections,
    verdictOf,
    whenWords,
    worthALook,
    worthSentence,
    type SectionId,
  } from '../../lib/money/subscriptions'
  import { plural } from '../../lib/format'
  import type { Subscription, SubscriptionVerdict } from '../../lib/types'
  import EmptyState from '../ui/EmptyState.svelte'
  import InfoTip from '../ui/InfoTip.svelte'
  import Loading from '../ui/Loading.svelte'
  import StatTile from '../ui/StatTile.svelte'

  void moneyHome.ensure('subscriptions')

  interface Answered {
    section: SectionId
    was: SubscriptionVerdict | null
    /** The day `was` was said, which an undo puts back with it. */
    on: string | null
    now: SubscriptionVerdict | null
  }

  let answered = $state<Record<string, Answered>>({})
  let busy = $state<string | null>(null)
  let failed = $state<string | null>(null)

  const report = $derived(moneyHome.subscriptions)
  const parts = $derived(
    sections(
      report?.subscriptions ?? [],
      Object.fromEntries(Object.entries(answered).map(([k, a]) => [k, a.section])),
    ),
  )
  const look = $derived(
    worthALook(report?.subscriptions ?? []).filter((w) => !(w.subscription.key in answered)),
  )

  const FOLDED: { id: SectionId; title: string }[] = [
    { id: 'stopped', title: 'Stopped' },
    { id: 'cancelled', title: 'Canceled' },
    { id: 'dismissed', title: 'Not subscriptions' },
  ]

  async function answer(s: Subscription, verdict: SubscriptionVerdict | null) {
    if (busy) return
    const before: Answered = {
      section: answered[s.key]?.section ?? sectionOf(s),
      was: verdictOf(s),
      on: s.markedOn,
      now: verdict,
    }
    busy = s.key
    failed = null
    answered = { ...answered, [s.key]: before }
    const kept = await moneyHome.mark(s.key, verdict)
    if (!kept) {
      forget(s.key)
      failed = `Couldn’t save that change to ${readablePayee(s.payee)}. Try again.`
    }
    busy = null
  }

  function forget(key: string) {
    answered = Object.fromEntries(Object.entries(answered).filter(([k]) => k !== key))
  }

  async function undo(s: Subscription) {
    const a = answered[s.key]
    if (!a || busy) return
    busy = s.key
    failed = null
    if (await moneyHome.mark(s.key, a.was, a.on)) forget(s.key)
    else failed = `Couldn’t restore ${readablePayee(s.payee)}. Try again.`
    busy = null
  }

  function charges(s: Subscription) {
    void money.showTransactions({ query: s.payee })
  }
</script>

<div
  class="subs scroll"
  use:pullToRefresh={{ refresh: () => money.syncNow(), disabled: money.links.length === 0 }}
>
  <div class="page page-column">
    {#if report === null}
      {#if moneyHome.error}
        <p class="error" role="alert">{moneyHome.error}</p>
        <button
          class="btn btn-outline retry"
          onclick={() => void moneyHome.ensure('subscriptions')}
        >
          Try again
        </button>
      {:else}
        <Loading />
      {/if}
    {:else if report.subscriptions.length === 0}
      <EmptyState lead="No subscriptions found yet." centred={false}>
        {#snippet note()}
          Regular charges show up here once your transactions include a few of them.
        {/snippet}
      </EmptyState>
    {:else}
      <section class="page-card totals" aria-label="What they come to">
        <StatTile label="A month" value={formatMoney(report.monthly, report.currency)} />
        <StatTile
          label="A year"
          value={formatMoney(report.yearly, report.currency)}
          note={`Active, in ${report.currency}`}
        />
      </section>

      {#if failed}<p class="error" role="alert">{failed}</p>{/if}

      {#if look.length > 0}
        <section class="page-card" aria-label="Worth a look">
          <h2 class="eyebrow">
            Worth a look
            <InfoTip
              label="Worth a look"
              text="New charges, price rises, and charges after you canceled."
            />
          </h2>
          <ul>
            {#each look as w (w.id)}
              <li class="look">
                <p>
                  {worthSentence({
                    ...w,
                    subscription: {
                      ...w.subscription,
                      payee: readablePayee(w.subscription.payee),
                    },
                  })}
                </p>
                <div class="buttons">
                  <button class="btn btn-sm btn-outline" onclick={() => charges(w.subscription)}>
                    See charges
                  </button>
                </div>
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      <section class="page-card" aria-label="Your subscriptions">
        <h2 class="eyebrow">Your subscriptions</h2>
        {#if parts.going.length === 0}
          <p class="quiet">No active subscriptions.</p>
        {:else}
          <ul>
            {#each parts.going as s (s.key)}{@render row(s)}{/each}
          </ul>
        {/if}
      </section>

      {#each FOLDED as f (f.id)}
        {#if parts[f.id].length > 0}
          <details class="page-card">
            <summary
              >{f.title} <span class="quiet">{plural(parts[f.id].length, 'item')}</span></summary
            >
            <ul>
              {#each parts[f.id] as s (s.key)}{@render row(s)}{/each}
            </ul>
          </details>
        {/if}
      {/each}
    {/if}
  </div>
</div>

{#snippet row(s: Subscription)}
  {@const a = answered[s.key]}
  <li class="row">
    <div class="main">
      <button class="payee" title="Show charges" onclick={() => charges(s)}
        >{readablePayee(s.payee)}</button
      >
      <span class="meta">
        {whenWords(s)} · {formatMoney(s.yearly, s.currency)} a year
      </span>
    </div>
    <span class="price">{priceWords(s)}</span>
    <div class="buttons">
      {#if a}
        <span class="said" role="status">{answeredWords(a.now)}</span>
        <button
          class="btn btn-sm btn-outline"
          disabled={busy !== null}
          onclick={() => void undo(s)}
        >
          Undo
        </button>
      {:else if s.state === 'cancelled'}
        {@render act(s, null, 'Still active')}
      {:else if s.state === 'dismissed'}
        {@render act(s, null, 'Restore')}
      {:else}
        {#if s.state === 'found'}{@render act(s, 'confirmed', 'Keep')}{/if}
        {@render act(s, 'dismissed', 'Not a subscription')}
        {@render act(s, 'cancelled', 'I canceled it')}
      {/if}
    </div>
  </li>
{/snippet}

{#snippet act(s: Subscription, verdict: SubscriptionVerdict | null, label: string)}
  <!-- Keeping it, or taking an answer back, is the button; turning one down is words. -->
  <button
    class="btn btn-sm"
    class:btn-outline={verdict === 'confirmed' || verdict === null}
    aria-label="{label}: {readablePayee(s.payee)}"
    disabled={busy !== null}
    onclick={() => void answer(s, verdict)}
  >
    {label}
  </button>
{/snippet}

<style>
  .subs {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    background: var(--bg);
  }
  .page {
    container-type: inline-size;
  }
  .totals {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(180px, 100%), 1fr));
    gap: var(--sp-4);
  }
  h2 {
    margin: 0 0 var(--sp-2);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li + li {
    border-top: 1px solid var(--border);
  }
  .row,
  .look {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2) var(--sp-3);
    padding: var(--sp-3) 0;
  }
  .look p {
    flex: 1 1 14rem;
    margin: 0;
    overflow-wrap: anywhere;
  }
  .main {
    flex: 1 1 12rem;
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .payee {
    align-self: flex-start;
    max-width: 100%;
    padding: 0;
    color: var(--fg);
    font-size: var(--text-base);
    font-weight: 500;
    text-align: left;
    overflow-wrap: anywhere;
  }
  .payee:hover {
    text-decoration: underline;
  }
  .meta,
  .said,
  .quiet {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .price {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--sp-1);
  }
  /* Beside the price where there is room, under it where there is not. */
  .row .buttons {
    flex: 1 1 100%;
  }
  @container (min-width: 46rem) {
    .row .buttons {
      flex: 0 0 21rem;
    }
  }
  summary {
    cursor: pointer;
    font-weight: 600;
  }
  details[open] summary {
    margin-bottom: var(--sp-2);
  }
  .retry {
    align-self: flex-start;
  }

  :global([data-phone]) .buttons .btn {
    height: 40px;
  }
  :global([data-phone]) summary {
    min-height: 36px;
  }
</style>
