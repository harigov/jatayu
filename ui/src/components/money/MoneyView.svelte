<script lang="ts">
  // The Money app's main pane: a heading, the month it is looking at, and
  // whichever of the eight panes the sidebar has chosen -- with a
  // transaction's detail as a rail on the right when one is open.
  //
  // The heading is drawn here once for every pane, so moving between them
  // never moves the title or the month: the list, the Budget and the Reports
  // look at one month, and the arrows beside the title step it for all three.
  // The Overview's cards say their own stretch of time, and Subscriptions,
  // Stocks, Accounts and Rules are not about a month: they show no arrows.
  //
  // Until there is anything at all -- no bank, no account -- the panes that
  // would only be empty say how to start instead. Budget, Accounts and Rules
  // stay reachable: categories and budgets can be set before the first
  // transaction arrives. So do Stocks, which need no bank at all.

  import { untrack } from 'svelte'
  import { money, type MoneyView as Pane } from '../../lib/money/money.svelte'
  import { formatMoney, monthLabel, thisMonth } from '../../lib/money/money'
  import { moneyBoard } from '../../lib/boards/board.svelte'
  import { stocks } from '../../lib/money/stocks.svelte'
  import { plural } from '../../lib/format'
  import { SEP, type MenuItem } from '../../lib/ui/menu'
  import { details, phone } from '../../lib/phone/phone.svelte'
  import { inTopBar, topbar } from '../../lib/ui/topbar.svelte'
  import { toTopBar, withAdded, type ListBarSpec } from '../../lib/ui/list-bar'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import MoneyAccounts from './MoneyAccounts.svelte'
  import MoneyBudget from './MoneyBudget.svelte'
  import MoneyConnect from './MoneyConnect.svelte'
  import MoneyImport from './MoneyImport.svelte'
  import MoneyOverview from './MoneyOverview.svelte'
  import MoneyReports from './MoneyReports.svelte'
  import MoneyRules from './MoneyRules.svelte'
  import MoneyStocks from './MoneyStocks.svelte'
  import MoneySubscriptions from './MoneySubscriptions.svelte'
  import MoneyTransactions from './MoneyTransactions.svelte'
  import MoneyTxnDetail from './MoneyTxnDetail.svelte'

  // Loaded when the view appears rather than when the store is imported, so
  // a vault whose owner never opens Money never reads a bank. `ready` is the
  // view's own: the lists are empty before they load as well as after, and
  // "connect a bank" for the length of one read is a flash of the wrong
  // sentence.
  let ready = $state(false)
  void money.start().finally(() => (ready = true))

  let importing = $state(false)
  /** The catalogue of cards is open, asked for from the bar and drawn by the
   *  Overview's grid. */
  let adding = $state(false)

  const nothing = $derived(ready && money.links.length === 0 && money.accounts.length === 0)
  const view = $derived(money.view)
  const blank = $derived(
    nothing &&
      (view === 'overview' ||
        view === 'transactions' ||
        view === 'subscriptions' ||
        view === 'reports'),
  )
  const monthly = $derived(view === 'transactions' || view === 'budget' || view === 'reports')
  const month = $derived(money.month || thisMonth())
  const everyMonth = $derived(view === 'transactions' && money.everyMonth)
  const atNow = $derived(!everyMonth && month >= thisMonth())
  const openTxn = $derived(view === 'transactions' ? money.txn : null)
  const keysMissing = $derived(money.plaid !== null && !money.plaid.configured)

  // A phone shows the transaction opened from the list over the list, with a
  // way back (see `details`). Whichever way it came open -- a tap on a row, one
  // just typed in -- it is shown over the list, and going back -- the button,
  // Android's -- closes it in the store too.
  let wasOver = false
  $effect(() => {
    const over = details.isOpen('money')
    untrack(() => {
      if (wasOver && !over && money.openId !== null) money.open(null)
    })
    wasOver = over
  })
  $effect(() => {
    const id = money.openId
    untrack(() => {
      if (!phone.on) return
      if (id !== null) details.open('money')
      else details.close('money')
    })
  })
  const covered = $derived(openTxn !== null && details.isOpen('money'))

  const TITLES: Record<Pane, string> = {
    overview: 'Overview',
    transactions: 'Transactions',
    budget: 'Budget',
    subscriptions: 'Subscriptions',
    stocks: 'Stocks',
    reports: 'Reports',
    accounts: 'Accounts',
    rules: 'Rules',
  }

  const sub = $derived.by(() => {
    const currency = money.mainCurrency
    switch (view) {
      case 'transactions': {
        const page = money.page
        if (!page) return ''
        const sums = page.sums
          .filter((s) => s.amount !== 0)
          .map((s) => formatMoney(s.amount, s.currency, { sign: true }))
        return [plural(page.total, 'transaction'), ...sums].join(' · ')
      }
      case 'budget': {
        const s = money.summary
        if (!s) return ''
        return s.budgeted > 0
          ? `${formatMoney(Math.abs(s.spending), currency)} spent of ${formatMoney(s.budgeted, currency)} budgeted`
          : `${formatMoney(Math.abs(s.spending), currency)} spent`
      }
      case 'accounts': {
        const banks = money.links.length
        const accounts = money.accounts.length
        return banks > 0
          ? `${plural(banks, 'bank')} · ${plural(accounts, 'account')}`
          : plural(accounts, 'account')
      }
      case 'overview': {
        const n = money.accounts.length
        return n > 0 ? `Across ${plural(n, 'account')}` : ''
      }
      case 'stocks': {
        const n = stocks.portfolio?.stocks.length ?? 0
        return n > 0 ? plural(n, 'stock') : ''
      }
      case 'rules':
        return money.rules.length > 0 ? plural(money.rules.length, 'rule') : ''
      case 'reports':
        return 'The last twelve months'
      default:
        return ''
    }
  })

  // ── The list bar ─────────────────────────────────────────────────────
  //
  // The heading, the month, what narrows the list and the sync are one spec,
  // for every pane: the bar over the pane beside a pointer, and the top bar on
  // a phone. A pane with a button of its own (a new rule, a new category) adds
  // it with `alsoInTopBar` rather than drawing a header.

  const accountItems = (): MenuItem[] => [
    {
      label: 'All accounts',
      checked: money.accountFilter === null,
      run: () => void money.setAccount(null),
    },
    ...money.visibleAccounts.map((a) => ({
      label: `${a.name}${a.mask ? ` ··${a.mask}` : ''}`,
      checked: money.accountFilter === a.id,
      run: () => void money.setAccount(a.id),
    })),
  ]

  const categoryItems = (): MenuItem[] => {
    const groups = new Map<string, MenuItem[]>()
    for (const c of money.activeCategories) {
      const heading = c.group.trim() || 'Other'
      const rows = groups.get(heading) ?? []
      rows.push({
        label: c.name,
        checked: money.categoryFilter === c.id,
        run: () => void money.setCategory(c.id),
      })
      groups.set(heading, rows)
    }
    return [
      {
        label: 'Any category',
        checked: money.categoryFilter === null,
        run: () => void money.setCategory(null),
      },
      {
        label: 'No category',
        checked: money.categoryFilter === 'none',
        run: () => void money.setCategory('none'),
      },
      SEP,
      ...[...groups].map(([label, items]) => ({ label, items })),
    ]
  }

  const narrowing = $derived(
    [
      money.accountById(money.accountFilter)?.name,
      money.categoryFilter === 'none'
        ? 'No category'
        : money.categoryFilter
          ? money.categoryById(money.categoryFilter)?.name
          : undefined,
      money.query.trim() ? `“${money.query.trim()}”` : undefined,
    ].filter((n): n is string => !!n),
  )

  const filterMenu = (): MenuItem[] => [
    {
      label: 'Account',
      icon: 'wallet',
      checked: money.accountFilter !== null,
      items: accountItems(),
    },
    {
      label: 'Category',
      icon: 'tag',
      checked: money.categoryFilter !== null,
      items: categoryItems(),
    },
  ]

  /** The narrowing in force: the account, the category and the search, each
   *  with its way out. */
  const activeFilters = $derived.by(() => {
    const out: NonNullable<ListBarSpec['active']> = []
    const account = money.accountById(money.accountFilter)
    if (account)
      out.push({ id: 'account', label: account.name, clear: () => void money.setAccount(null) })
    if (money.categoryFilter !== null) {
      out.push({
        id: 'category',
        label:
          money.categoryFilter === 'none'
            ? 'No category'
            : (money.categoryById(money.categoryFilter)?.name ?? 'Category'),
        clear: () => void money.setCategory(null),
      })
    }
    if (money.query.trim() !== '') {
      out.push({
        id: 'query',
        label: `“${money.query.trim()}”`,
        clear: () => money.setQuery(''),
      })
    }
    return out
  })

  function clearFilters() {
    if (money.query.trim() !== '') money.setQuery('')
    if (money.categoryFilter !== null) void money.setCategory(null)
    if (money.accountFilter !== null) void money.setAccount(null)
  }

  /** "Nov 2026": the bar has little room for the long name. */
  const shortMonth = $derived(
    new Date(`${month}-01T00:00:00`).toLocaleDateString(undefined, {
      month: 'short',
      year: 'numeric',
    }),
  )

  /** The pane's own line: what it counts, after the month where it has one. */
  const barDetail = $derived.by(() => {
    if (view !== 'transactions') return [monthly ? shortMonth : '', sub].filter(Boolean).join(' · ')
    const page = money.page
    const sums = (page?.sums ?? [])
      .filter((s) => s.amount !== 0)
      .map((s) => formatMoney(s.amount, s.currency, { sign: true }))
    return [
      everyMonth ? 'Every month' : shortMonth,
      ...narrowing,
      page ? String(page.total) : '',
      ...sums,
    ]
      .filter(Boolean)
      .join(' · ')
  })

  /** Every bank, now: what a sync brings is on the Overview and the panes
   *  about transactions. Stocks have their prices instead. */
  const syncAction = $derived(
    money.links.length > 0
      ? {
          id: 'sync',
          label: money.syncing ? 'Syncing…' : 'Sync every bank now',
          icon: 'refresh' as const,
          busy: money.syncing,
          disabled: money.syncing,
          run: () => void money.syncNow(),
        }
      : undefined,
  )

  const actions = $derived.by((): ListBarSpec['actions'] => {
    if (view === 'stocks') {
      return [
        {
          id: 'prices',
          label: stocks.refreshing ? 'Updating…' : 'Update prices',
          icon: 'refresh',
          busy: stocks.refreshing,
          disabled: stocks.refreshing,
          run: () => void stocks.updatePrices(),
        },
      ]
    }
    const out: NonNullable<ListBarSpec['actions']> = []
    if (view === 'overview') {
      out.push(
        { id: 'add-card', label: 'Add a card', icon: 'plus', run: () => (adding = true) },
        {
          id: 'arrange',
          label: moneyBoard.editing ? 'Done arranging' : 'Arrange this page',
          icon: 'grip',
          on: moneyBoard.editing || undefined,
          run: () => (moneyBoard.editing = !moneyBoard.editing),
        },
      )
    }
    if (syncAction) out.push(syncAction)
    return out.length > 0 ? out : undefined
  })

  const main = $derived.by((): ListBarSpec['main'] => {
    if (view === 'stocks') {
      return { id: 'add-stock', label: 'Add a stock', icon: 'plus', run: () => money.addStock() }
    }
    return view === 'transactions' && money.visibleAccounts.some((a) => !a.linkId)
      ? { id: 'add', label: 'Add transaction', icon: 'plus', run: () => money.openAdd() }
      : undefined
  })

  const listSpec = $derived<ListBarSpec>(
    blank
      ? { title: TITLES[view] }
      : {
          title: TITLES[view],
          detail: sub || undefined,
          step: monthly
            ? {
                prev: { label: 'The month before', run: () => void money.shiftMonth(-1) },
                next: {
                  label: 'The month after',
                  run: () => void money.shiftMonth(1),
                  disabled: month >= thisMonth(),
                },
                today: {
                  label: 'This month',
                  run: () => void money.setMonth(thisMonth()),
                  disabled: atNow,
                },
                label: everyMonth ? 'Every month' : monthLabel(month),
              }
            : undefined,
          filter: view === 'transactions' ? filterMenu : undefined,
          active: view === 'transactions' ? activeFilters : undefined,
          clear: clearFilters,
          main,
          actions,
        },
  )

  // A transaction opened over the list, and the ticked rows, have bars of
  // their own: `MoneyTxnDetail` and `MoneyTransactions`. A phone has the month
  // in the line under the title, as it has no label beside its arrows.
  inTopBar(() => ({
    ...toTopBar(listSpec),
    detail: blank ? undefined : barDetail,
  }))

  function connect() {
    if (keysMissing) money.setView('accounts')
    else void money.connectBank()
  }
</script>

<main
  class="money"
  class:covered
  class:card-page={view !== 'transactions' && view !== 'budget' && view !== 'rules'}
  style:--tint={money.accent}
>
  <div class="pane">
    <!-- A phone has this in its top bar: `inTopBar`, above. The transactions
         draw it themselves, over their own list. -->
    {#if view !== 'transactions' || blank}
      <ListBar spec={phone.on ? listSpec : withAdded(listSpec, topbar.added)} />
    {/if}

    {#if blank}
      <EmptyState lead="Connect a bank or import a file.">
        {#snippet icon()}<Icon name="landmark" size={30} weight={1.3} />{/snippet}
        {#snippet note()}
          {#if keysMissing}
            Banks are connected through Plaid, with keys from your own Plaid account — add them
            under Settings → Money first. A statement downloaded from your bank (OFX, QFX or CSV)
            can be imported without them.
          {:else}
            Transactions from a connected bank arrive by themselves. Or keep an account by hand and
            import the statements your bank lets you download. Everything stays in this vault.
          {/if}
        {/snippet}
        {#snippet action()}
          <div class="actions">
            <button class="btn btn-primary" disabled={money.linking !== null} onclick={connect}>
              {keysMissing ? 'Set up a bank' : 'Connect a bank'}
            </button>
            <button class="btn" onclick={() => (importing = true)}>Import a file</button>
          </div>
        {/snippet}
      </EmptyState>
    {:else if view === 'overview'}
      <MoneyOverview bind:adding />
    {:else if view === 'transactions'}
      <MoneyTransactions spec={listSpec} />
    {:else if view === 'budget'}
      <MoneyBudget />
    {:else if view === 'subscriptions'}
      <MoneySubscriptions />
    {:else if view === 'stocks'}
      <MoneyStocks />
    {:else if view === 'reports'}
      <MoneyReports />
    {:else if view === 'accounts'}
      <MoneyAccounts />
    {:else if view === 'rules'}
      <MoneyRules />
    {/if}

    <!-- What the last thing done came to: a sync, an import, rules run, a
         bank connected. The store clears it on the next move. -->
    {#if money.note}
      <p class="note" role="status">{money.note}</p>
    {/if}
  </div>

  {#if openTxn}
    <MoneyTxnDetail txn={openTxn} />
  {/if}
</main>

<!-- The sign-in in flight, over whichever pane started it. -->
<MoneyConnect />

{#if importing}
  <MoneyImport onclose={() => (importing = false)} />
{/if}

<style>
  .money {
    /* As tall as the stage by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    flex: 1;
    min-width: 0;
    display: flex;
  }
  .pane {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .note {
    flex: none;
    margin: 0;
    padding: var(--sp-2) var(--sp-6);
    border-top: 1px solid var(--border);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--sp-2);
  }

  /* ── A phone ──────────────────────────────────────────────────────────
     A transaction opened is a page laid over the list (which keeps its
     place, out of sight under it). */
  :global([data-phone]) .money {
    position: relative;
  }
  :global([data-phone]) .money.covered .pane {
    visibility: hidden;
  }
  :global([data-phone]) .money > :global(.detail) {
    position: absolute;
    inset: 0;
    z-index: 3;
    width: auto;
  }
  :global([data-phone]) .pane {
    padding-top: var(--sp-2);
  }
  :global([data-phone]) .note {
    padding: var(--sp-2) var(--sp-4);
    font-size: var(--text-sm);
  }
</style>
