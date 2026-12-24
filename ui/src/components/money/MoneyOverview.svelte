<script lang="ts">
  // Money's Overview: what needs you, when something does, then a page of
  // cards somebody arranges -- the figures, the charts, the subscriptions and
  // the stocks, from the one catalogue the other pages draw from.
  //
  // "Needs you" stays above the cards rather than being one of them: a bank
  // that wants signing in again stops syncing until it is, and spending
  // nobody has sorted is missing from every budget.

  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { money } from '../../lib/money/money.svelte'
  import { moneyHome } from '../../lib/money/moneyhome.svelte'
  import { stocks } from '../../lib/money/stocks.svelte'
  import { moneyBoard } from '../../lib/boards/board.svelte'
  import type { Widget } from '../../lib/boards/dashboard'
  import { formatMoney, monthLabel, thisMonth, upcomingCharges } from '../../lib/money/money'
  import { plural } from '../../lib/format'
  import BoardGrid from '../boards/BoardGrid.svelte'
  import Icon from '../ui/Icon.svelte'

  let { adding = $bindable(false) }: { adding?: boolean } = $props()

  const currency = $derived(money.mainCurrency)

  // What decides which cards have something to draw. A card left out never
  // mounts and so never asks for itself: the page asks here.
  void moneyHome.ensure('basics', 'recurring', 'subscriptions')
  void stocks.ensure()

  const summary = $derived(moneyHome.summary)
  const uncategorized = $derived(summary?.categories.find((c) => c.categoryId === null) ?? null)
  const needsYou = $derived(
    money.attention.length > 0 || (!!uncategorized && uncategorized.count > 0),
  )

  /**
   * A card with nothing to draw is left off until it has something. The
   * stocks' cards wait to be told there are stocks, so nobody who follows
   * none sees them come and go; Money's own are drawn while still loading.
   */
  function visible(w: Widget): boolean {
    const rows = stocks.portfolio?.stocks ?? []
    switch (w.type) {
      case 'stockWatchlist':
      case 'stockPrice':
        return rows.length > 0
      case 'stockPortfolio':
      case 'stockAllocation':
      case 'stockGains':
        return rows.some((r) => r.value !== null)
      case 'moneyBudgets':
        return summary === null || summary.budgeted > 0
      case 'moneySubscriptions':
        return moneyHome.subscriptions?.subscriptions.length !== 0
      case 'moneyUpcoming':
        return moneyHome.recurring === null || upcomingCharges(moneyHome.recurring, 31).length > 0
      default:
        return true
    }
  }

  /** Connect a bank -- or, with no Plaid keys yet, go where the Accounts pane says how. */
  function connect() {
    if (money.plaid && !money.plaid.configured) money.setView('accounts')
    else void money.connectBank()
  }
</script>

<div class="overview scroll" use:pullToRefresh={{ refresh: () => money.syncNow() }}>
  <div class="page">
    {#if needsYou}
      <section class="card page-card" aria-labelledby="ov-attention">
        <h2 class="eyebrow" id="ov-attention">Needs you</h2>
        <ul class="attention">
          {#each money.attention as s (s.link.id)}
            <li>
              <span class="mark bad"><Icon name="alert" size={16} /></span>
              <span class="what">
                <b>{s.link.name}</b>
                <span class="why">
                  {s.needsLogin
                    ? 'Sign in again. Nothing syncs until you do.'
                    : `Couldn’t sync: ${s.lastError ?? 'no reason given'}`}
                </span>
              </span>
              {#if s.needsLogin}
                <button
                  class="btn btn-sm btn-outline"
                  onclick={() => void money.connectBank(s.link.id)}
                >
                  Sign in again
                </button>
              {:else}
                <button
                  class="btn btn-sm btn-outline"
                  disabled={money.syncing}
                  onclick={() => void money.syncNow(s.link.id)}
                >
                  Try again
                </button>
              {/if}
            </li>
          {/each}
          {#if uncategorized && uncategorized.count > 0}
            <li>
              <span class="mark"><Icon name="tag" size={16} /></span>
              <span class="what">
                <b
                  >{plural(uncategorized.count, 'transaction needs', 'transactions need')} a category</b
                >
                <span class="why">
                  {formatMoney(uncategorized.spent, currency)} of {monthLabel(thisMonth())}'s
                  spending has no budget.
                </span>
              </span>
              <button
                class="btn btn-sm btn-outline"
                onclick={() => void money.showTransactions({ category: 'none' })}
              >
                Categorize
              </button>
            </li>
          {/if}
        </ul>
      </section>
    {/if}

    <BoardGrid board={moneyBoard} bind:adding {visible} />

    {#if money.links.length === 0 && money.accounts.length > 0}
      <p class="hint">
        All your accounts are added by hand.
        <button class="link inline" onclick={connect}>Connect a bank</button>
        and transactions arrive on their own.
      </p>
    {/if}
  </div>
</div>

<style>
  .overview {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .page {
    /* Wider than a page of words: a dozen cards, two and three abreast. */
    max-width: 84rem;
    margin: 0 auto;
    /* The cards' edge stands under the title. */
    padding: var(--sp-2) var(--sp-4) var(--fab-clear);
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .attention li {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) 0;
  }
  .attention li + li {
    border-top: 1px solid var(--border);
  }
  .mark {
    flex: none;
    display: grid;
    place-items: center;
    color: var(--fg-subtle);
  }
  .mark.bad {
    color: var(--danger);
  }
  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .what b {
    font-weight: 500;
    font-size: var(--text-base);
    color: var(--fg);
    overflow-wrap: anywhere;
  }
  .why {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    overflow-wrap: anywhere;
  }
  .attention .btn {
    flex: none;
  }

  .link {
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .link:hover {
    text-decoration: underline;
  }
  .link.inline {
    font-size: inherit;
  }
  .hint {
    margin: 0;
  }

  /* ── A phone ──────────────────────────────────────────────────────────
     What needs you is a line of words with its button under it. */
  :global([data-phone]) .page {
    padding: var(--sp-2) var(--sp-3) var(--fab-clear);
    gap: var(--sp-4);
  }
  :global([data-phone]) .attention li {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    row-gap: var(--sp-2);
  }
  :global([data-phone]) .attention .btn {
    grid-column: 2;
    justify-self: start;
    height: 40px;
  }
  :global([data-phone]) .link {
    display: inline-flex;
    align-items: center;
    min-height: 40px;
  }
  :global([data-phone]) .link.inline {
    display: inline;
    min-height: 0;
  }
</style>
