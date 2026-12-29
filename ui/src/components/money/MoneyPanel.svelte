<script lang="ts">
  // One of Money's own cards, drawn from `moneyHome` wherever it is placed:
  // on Money's overview (`moneyBoard`) or on the Overview. Which card is
  // `widget.type`; the `stock*` ones are `StockPanel`'s.
  //
  // Each card asks for the parts it draws when it mounts, so the Overview has
  // its figures with the Money app never opened. Pressing something opens the
  // place it counts, which is Money's to show -- the app is chosen first.

  import { untrack } from 'svelte'
  import type { Board } from '../../lib/boards/board.svelte'
  import type { Widget } from '../../lib/boards/dashboard'
  import { money } from '../../lib/money/money.svelte'
  import {
    CADENCE_LABELS,
    accountLabel,
    budgetShare,
    formatMoney,
    isLiability,
    mainCurrencyOf,
    monthLabel,
    monthShort,
    netWorthOf,
    readablePayee,
    shiftMonth,
  } from '../../lib/money/money'
  import {
    NONE,
    OTHERS,
    budgetRows,
    categoryColor,
    flowOf,
    netWorthSeries,
    pace,
    savedMonths,
    savingsRate,
    subscriptionRows,
    topAndOthers,
    trendOf,
    upcoming,
    type FlowNode,
    type SubscriptionFlag,
  } from '../../lib/money/moneyhome'
  import { moneyHome, type MoneyPart } from '../../lib/money/moneyhome.svelte'
  import { dateFormat, plural } from '../../lib/format'
  import { app } from '../../lib/state.svelte'
  import { isoDate, localeWeekStart, startOfDay } from '../../lib/time'
  import { currentDay } from '../../lib/today.svelte'
  import { shownColor } from '../../lib/ui/shown-color'
  import DayHeatmap from './DayHeatmap.svelte'
  import FlowDiagram from '../ui/charts/FlowDiagram.svelte'
  import LineChart from '../ui/charts/LineChart.svelte'
  import PairedColumns from '../ui/charts/PairedColumns.svelte'
  import SignedColumns from '../ui/charts/SignedColumns.svelte'
  import StackedColumns from '../ui/charts/StackedColumns.svelte'
  import Loading from '../ui/Loading.svelte'
  import StatTile from '../ui/StatTile.svelte'
  import StockPanel from './StockPanel.svelte'
  import { handedOver } from '../../lib/shell/handed-over'

  const { widget, board }: { widget: Widget; board: Board } = $props()

  const type = $derived(widget.type)
  const size = $derived(widget.size)
  const small = $derived(size === 'small')
  const large = $derived(size === 'large')
  /** Net worth has a card of its own on this page, so the month's figures
   *  leave it to that one. */
  const worthCarded = $derived(board.widgets.some((w) => w.type === 'moneyNetWorth'))

  // ── reading ──────────────────────────────────────────────────────────

  /** What each card draws beside `basics`. */
  const PARTS: Partial<Record<Widget['type'], MoneyPart[]>> = {
    moneyGlance: ['cashFlow'],
    moneyPace: ['daily'],
    moneyCashFlow: ['cashFlow'],
    moneyCategoryTrend: ['categoryMonths'],
    moneyHeatmap: ['daily'],
    moneySavings: ['cashFlow'],
    moneyUpcoming: ['recurring'],
    moneySubscriptions: ['subscriptions'],
  }

  /** The window of the two cards that have one, in days. */
  const days = $derived(widget.days ?? (type === 'moneyMerchants' ? 30 : 365))
  const worthDays = $derived(type === 'moneyGlance' ? 30 : days)

  function load(card: Widget['type'], window: number, worth: number) {
    void moneyHome.ensure('basics', ...(PARTS[card] ?? []))
    if (card === 'moneyGlance' || card === 'moneyNetWorth') void moneyHome.ensureNetWorth(worth)
    if (card === 'moneyMerchants') void moneyHome.ensureMerchants(window)
  }

  $effect(() => {
    if (widget.type.startsWith('stock')) return
    const card = type
    const window = days
    const worth = worthDays
    untrack(() => load(card, window, worth))
  })

  const accounts = $derived(moneyHome.accounts)
  const categories = $derived(moneyHome.categories ?? [])
  const summary = $derived(moneyHome.summary)

  const ready = $derived.by(() => {
    if (!accounts || !moneyHome.categories || !summary) return false
    switch (type) {
      case 'moneyGlance':
        return !!moneyHome.cashFlow && !!moneyHome.netWorth[worthDays]
      case 'moneyNetWorth':
        return !!moneyHome.netWorth[worthDays]
      case 'moneyMerchants':
        return !!moneyHome.merchants[days]
      case 'moneyPace':
      case 'moneyHeatmap':
        return !!moneyHome.daily
      case 'moneyCashFlow':
      case 'moneySavings':
        return !!moneyHome.cashFlow
      case 'moneyCategoryTrend':
        return !!moneyHome.categoryMonths
      case 'moneyUpcoming':
        return !!moneyHome.recurring
      case 'moneySubscriptions':
        return !!moneyHome.subscriptions
      default:
        return true
    }
  })

  // ── words ────────────────────────────────────────────────────────────

  const currency = $derived(summary?.currency ?? mainCurrencyOf(accounts ?? []))
  const fmt = (minor: number) => formatMoney(minor, currency)
  const signed = (minor: number) => formatMoney(minor, currency, { sign: true })
  const percent = (rate: number) => `${Math.round(rate * 100)}%`

  const today = $derived(currentDay())
  const month = $derived(today.slice(0, 7))

  function shortDate(day: string): string {
    return dateFormat({ day: 'numeric', month: 'short' }).format(startOfDay(day))
  }

  const category = (id: string | null) => categories.find((c) => c.id === id)

  function nameOf(id: string | null): string {
    if (id === OTHERS) return 'Everything else'
    if (id === null || id === NONE) return 'No category'
    return category(id)?.name ?? 'No category'
  }

  function colorOf(id: string | null): string {
    if (id === OTHERS) return 'var(--chart-rest)'
    return shownColor(categoryColor(category(id)))
  }

  /** The others, counted: "4 others". */
  const others = (n: number) => `${n} others`

  // ── opening things ───────────────────────────────────────────────────

  async function view(to: Parameters<typeof money.setView>[0]) {
    if (handedOver('money', `view:${to}`)) return
    if (!(await app.goTo('money'))) return
    money.setView(to)
  }

  async function transactions(filter: Parameters<typeof money.showTransactions>[0]) {
    if (handedOver('money', `txns:${JSON.stringify(filter ?? {})}`)) return
    if (!(await app.goTo('money'))) return
    void money.showTransactions(filter)
  }

  function showCategory(id: string, at: string = month) {
    // Several categories folded together are not one filter: the month's
    // report names them all.
    if (id === OTHERS) void view('reports')
    else void transactions({ category: id, month: at })
  }

  // ── each card ────────────────────────────────────────────────────────

  const worth = $derived(netWorthSeries(moneyHome.netWorth[worthDays] ?? []))
  const worthNow = $derived(worth.at(-1)?.value ?? netWorthOf(accounts ?? [], currency))
  const worthChange = $derived(worth.length > 1 ? worthNow - worth[0]!.value : null)
  /** The worth with its cents apart, to be set smaller. Whole where the locale
   *  or the currency writes it some other way. */
  const worthParts = $derived.by(() => {
    const text = fmt(worthNow)
    const split = /^(.*\d)([.,]\d{2})(\D*)$/.exec(text)
    return { whole: split?.[1] ?? text, cents: split?.[2] ?? '', tail: split?.[3] ?? '' }
  })

  const cashMonths = $derived(
    [...(moneyHome.cashFlow ?? [])].sort((a, b) => a.month.localeCompare(b.month)),
  )
  const lastMonth = $derived(cashMonths.find((m) => m.month === shiftMonth(month, -1)))

  const running = $derived(pace(moneyHome.daily ?? [], today))
  const paceNote = $derived.by(() => {
    if (!running.hasLast) return 'Nothing last month to compare with.'
    const gap = running.spent - running.lastSoFar
    if (gap === 0) return 'The same as at this point last month.'
    return `${fmt(Math.abs(gap))} ${gap > 0 ? 'more' : 'less'} than at this point last month.`
  })

  const saved = $derived(savedMonths(moneyHome.cashFlow ?? []).slice(large ? -12 : -6))
  const savedNow = $derived(summary ? savingsRate(summary.income, summary.spending) : null)
  /** Of what came in, the share gone out. Taken from the share kept, so that
   *  the two ends of the bar agree with the figure above it. Refunds can come
   *  to more than was spent, and then nothing has. */
  const outPercent = $derived(Math.max(0, 100 - Math.round((savedNow ?? 0) * 100)))

  const flow = $derived(summary ? flowOf(summary) : null)

  function flowNode(n: FlowNode) {
    const names: Partial<Record<FlowNode['kind'], [string, string]>> = {
      income: ['Income', 'var(--app-money)'],
      refunds: ['Refunds', 'var(--app-money)'],
      savings: ['From savings', 'var(--warning)'],
      saved: ['Saved', 'var(--app-money)'],
      others: [others(n.count ?? 0), 'var(--chart-rest)'],
    }
    const [name, color] = names[n.kind] ?? [nameOf(n.id), colorOf(n.id)]
    return { id: n.id, name, color, value: n.value, open: n.kind === 'category' }
  }

  const spent = $derived(
    (summary?.categories ?? [])
      .filter((c) => c.spent > 0)
      .map((c) => ({ id: c.categoryId ?? NONE, value: c.spent }))
      .sort((a, b) => b.value - a.value),
  )
  const spentTotal = $derived(spent.reduce((n, c) => n + c.value, 0))
  /** The bar's parts: six at most, whatever the list under it shows. */
  const shares = $derived.by(() => {
    const { head, others: rest } = topAndOthers(spent)
    return rest ? [...head, { id: OTHERS, value: rest.value }] : head
  })
  const spentRows = $derived(small ? spent.slice(0, 3) : large ? spent : shares)
  const share = (value: number) => (spentTotal ? Math.round((value / spentTotal) * 100) : 0)
  const spentTop = $derived(Math.max(1, ...spentRows.map((c) => c.value)))

  const trend = $derived(trendOf(moneyHome.categoryMonths ?? []))

  const payees = $derived((moneyHome.merchants[days] ?? []).slice(0, small ? 3 : large ? 10 : 6))
  const payeeTop = $derived(Math.max(1, ...payees.map((p) => p.spent)))

  const spending = $derived(
    (moneyHome.daily ?? [])
      .filter((d) => d.day <= today)
      .slice(large ? -371 : -182)
      .map((d) => ({ day: d.day, value: d.spending })),
  )

  const budgets = $derived(summary ? budgetRows(summary, categories) : [])
  const overCount = $derived(budgets.filter((b) => b.left < 0).length)
  const budgetLeftTotal = $derived(budgets.reduce((n, b) => n + b.left, 0))

  const shownAccounts = $derived(
    (accounts ?? []).filter((a) => !a.hidden).sort((a, b) => a.sortOrder - b.sortOrder),
  )
  const owned = $derived(
    netWorthOf(
      shownAccounts.filter((a) => !isLiability(a.kind)),
      currency,
    ),
  )
  const owed = $derived(
    -netWorthOf(
      shownAccounts.filter((a) => isLiability(a.kind)),
      currency,
    ),
  )

  const coming = $derived(upcoming(moneyHome.recurring ?? [], categories, today))

  const report = $derived(moneyHome.subscriptions)
  const subs = $derived(subscriptionRows(report?.subscriptions ?? [], today))
  const subsShown = $derived(subs.slice(0, small ? 0 : large ? 8 : 3))
  const flagged = $derived(subs.filter((s) => s.flag).length)

  const FLAGS: Record<SubscriptionFlag, string> = {
    after: 'Charged after you canceled',
    up: 'Price went up',
    new: 'New',
  }
</script>

{#snippet quiet(text: string)}
  <p class="quiet">{text}</p>
{/snippet}

<!-- A name, its figure, and a quieter line under them. -->
{#snippet row(name: string, figure: string, note: string, onpick: () => void, warn?: boolean)}
  <button class="row" onclick={onpick}>
    <span class="line">
      <span class="name">{name}</span>
      <span class="figure">{figure}</span>
    </span>
    {#if note}<span class="note" class:warn>{note}</span>{/if}
  </button>
{/snippet}

<!-- A row of a ranking, on a bar as long as its share of the biggest. The
     quiet word follows the name, or stands by the figure. -->
{#snippet ranked(
  name: string,
  aside: string,
  figure: string,
  color: string,
  fill: number,
  onpick: () => void,
  dot: boolean,
)}
  <button class="ranked" class:keyed={dot} style="--c: {color}" onclick={onpick}>
    <span class="back" style="width: {fill * 100}%" aria-hidden="true"></span>
    {#if dot}<i></i>{/if}
    <span class="name" title={name}>{name}</span>
    {#if aside}<span class="aside">{aside}</span>{/if}
    <span class="figure">{figure}</span>
  </button>
{/snippet}

{#if widget.type.startsWith('stock')}
  <StockPanel {widget} {board} />
{:else if !ready}
  {#if moneyHome.error}
    <div class="state">
      {@render quiet('Your money figures couldn’t be loaded. Try again.')}
      <button class="btn btn-sm btn-outline" onclick={() => load(type, days, worthDays)}>
        Try again
      </button>
    </div>
  {:else}
    <Loading label="Loading your money…" />
  {/if}
{:else if shownAccounts.length === 0}
  <div class="state">
    {@render quiet('No accounts yet')}
    <button class="btn btn-sm btn-outline" onclick={() => void view('accounts')}>
      Add an account
    </button>
  </div>
{:else if type === 'moneyGlance'}
  <div class="stack">
    <div class="figures">
      <div class="four" class:three={worthCarded}>
        {#if !worthCarded}
          <div>
            <StatTile
              label="Net worth"
              value={fmt(worthNow)}
              note={worthChange === null ? '' : `${signed(worthChange)} in 30 days`}
              onpick={() => void view('reports')}
            />
          </div>
        {/if}
        <div>
          <StatTile
            label="In this month"
            value={fmt(summary!.income)}
            note={large && lastMonth ? `${fmt(lastMonth.income)} last month` : ''}
            onpick={() => void view('reports')}
          />
        </div>
        <div>
          <StatTile
            label="Out this month"
            value={fmt(summary!.spending)}
            note={large && lastMonth ? `${fmt(lastMonth.spending)} last month` : ''}
            onpick={() => void view('transactions')}
          />
        </div>
        <div>
          <StatTile
            label={summary!.net < 0 ? 'Overspent' : 'Left over'}
            value={fmt(Math.abs(summary!.net))}
            note={!large && savedNow !== null && savedNow > 0
              ? `${percent(savedNow)} of what came in`
              : ''}
            onpick={() => void view('budget')}
          />
        </div>
      </div>
    </div>
    {#if large && summary!.income > 0}
      {@const out = Math.max(0, summary!.spending)}
      {@const kept = summary!.income - out}
      <div class="month">
        <div
          class="split"
          role="img"
          aria-label="Of {fmt(summary!.income)} that came in this month, {fmt(out)} has gone out"
        >
          {#if out > 0}
            <span
              class="viz-part"
              style="flex: {Math.min(out, summary!.income)}; --c: var(--chart-rest)"
              title="Out: {fmt(out)}"
            ></span>
          {/if}
          {#if kept > 0}
            <span
              class="viz-part"
              style="flex: {kept}; --c: var(--app-money)"
              title="Left over: {fmt(kept)}"
            ></span>
          {/if}
        </div>
        <div class="ends">
          {#if kept < 0}
            <span>Out</span>
            <span>{fmt(-kept)} more than came in</span>
          {:else}
            <span>Out {outPercent}%</span>
            <span>Left over {100 - outPercent}%</span>
          {/if}
        </div>
      </div>
    {/if}
    {#if summary!.otherCurrencies.length > 0}
      {@render quiet(`Counted in ${currency}. Also held: ${summary!.otherCurrencies.join(', ')}.`)}
    {/if}
  </div>
{:else if type === 'moneyNetWorth'}
  {#if worth.length === 0}
    {@render quiet('Your net worth appears once an account has a balance.')}
  {:else}
    <div class="stack" data-fill>
      <div class="head">
        <button class="worth viz-hero" onclick={() => void view('accounts')}
          >{worthParts.whole}<span class="cents">{worthParts.cents}</span>{worthParts.tail}</button
        >
        {#if worthChange !== null}
          <span class="sub">
            {#if worthChange !== 0}
              <span class="way" role="img" aria-label={worthChange < 0 ? 'Down' : 'Up'}
                >{worthChange < 0 ? '▼' : '▲'}</span
              >
            {/if}
            {fmt(Math.abs(worthChange))} since {shortDate(worth[0]!.day)}
          </span>
        {/if}
      </div>
      <div class="floor">
        <LineChart bleed points={worth} height={large ? 190 : 120} format={fmt} label="Net worth" />
      </div>
    </div>
  {/if}
{:else if type === 'moneyPace'}
  <div class="stack" data-fill>
    <div class="pace">
      <button class="big" onclick={() => void transactions({ month })}>{fmt(running.spent)}</button>
      <span class="sub">{paceNote}</span>
      {#if large && running.hasLast}
        <span class="sub">{fmt(running.lastTotal)} was spent in all of last month.</span>
      {/if}
    </div>
    <div class="floor">
      <LineChart
        bleed
        points={running.current}
        compare={running.hasLast ? running.previous : undefined}
        compareLabel="Last month"
        baseline="zero"
        height={130}
        format={fmt}
        label="Spent so far this month"
      />
    </div>
  </div>
{:else if type === 'moneyCashFlow'}
  {#if cashMonths.every((m) => m.income === 0 && m.spending === 0)}
    {@render quiet('No income or spending in the last year.')}
  {:else}
    <div class="stack grow" data-fill>
      <PairedColumns
        groups={cashMonths.slice(large ? -12 : -6).map((m) => ({
          id: m.month,
          label: monthShort(m.month),
          title: monthLabel(m.month),
          a: m.income,
          b: m.spending,
        }))}
        aLabel="In"
        bLabel="Out"
        format={fmt}
        height={large ? 170 : 150}
        label="Income and spending by month"
      />
    </div>
  {/if}
{:else if type === 'moneyFlow'}
  {#if !flow || flow.total === 0}
    {@render quiet('No income or spending yet this month.')}
  {:else}
    <FlowDiagram
      sources={flow.sources.map(flowNode)}
      targets={flow.targets.map(flowNode)}
      format={fmt}
      label="Where this month’s money went"
      onpick={(id: string) => showCategory(id)}
    />
  {/if}
{:else if type === 'moneyCategories'}
  {#if spent.length === 0}
    {@render quiet('Nothing spent yet this month.')}
  {:else}
    <div class="stack">
      {#if !small}
        <div class="split" role="img" aria-label="This month’s spending by category">
          {#each shares as c (c.id)}
            <span
              class="viz-part"
              style="flex: {c.value}; --c: {colorOf(c.id)}"
              title="{nameOf(c.id)}: {fmt(c.value)} ({share(c.value)}%)"
            ></span>
          {/each}
        </div>
      {/if}
      <div class="rows">
        {#each spentRows as c (c.id)}
          {@render ranked(
            c.id === OTHERS ? others(spent.length - shares.length + 1) : nameOf(c.id),
            small ? '' : `${share(c.value)}%`,
            fmt(c.value),
            colorOf(c.id),
            c.value / spentTop,
            () => showCategory(c.id),
            true,
          )}
        {/each}
      </div>
    </div>
  {/if}
{:else if type === 'moneyCategoryTrend'}
  <StackedColumns
    columns={trend.months.map((m) => ({
      id: m.month,
      label: monthShort(m.month),
      title: monthLabel(m.month),
      segments: m.segments,
    }))}
    keys={trend.keys.map((id) => ({
      id,
      name: id === OTHERS ? 'Everything else' : nameOf(id),
      color: colorOf(id),
    }))}
    format={fmt}
    height={large ? 190 : 150}
    label="Spending by category, month by month"
    onpick={showCategory}
  />
{:else if type === 'moneyMerchants'}
  {#if payees.length === 0}
    {@render quiet('No payments in this period.')}
  {:else}
    <div class="rows payees">
      {#each payees as p (p.payee)}
        {@render ranked(
          readablePayee(p.payee) || 'No payee',
          small ? '' : plural(p.count, 'payment'),
          fmt(p.spent),
          'var(--app-money)',
          Math.max(0, p.spent / payeeTop),
          () => void transactions({ query: p.payee }),
          false,
        )}
      {/each}
    </div>
  {/if}
{:else if type === 'moneyHeatmap'}
  {#if spending.every((d) => d.value === 0)}
    {@render quiet('No spending yet.')}
  {:else}
    <DayHeatmap
      days={spending}
      weekStart={localeWeekStart()}
      format={fmt}
      label="Spending by day"
      onpick={(day: string) => void transactions({ month: day.slice(0, 7) })}
    />
  {/if}
{:else if type === 'moneySavings'}
  {#if saved.every((m) => m.rate === null)}
    {@render quiet('This appears once you have income.')}
  {:else}
    <div class="stack" class:grow={!small} data-fill={small ? undefined : true}>
      <StatTile
        label="Left over this month"
        value={savedNow === null ? '—' : percent(savedNow)}
        note={savedNow === null
          ? 'Nothing has come in yet'
          : summary!.net < 0
            ? `Spent ${fmt(-summary!.net)} more than came in`
            : `${fmt(summary!.net)} of ${fmt(summary!.income)}`}
        warn={savedNow !== null && savedNow < 0}
        onpick={() => void view('reports')}
      />
      {#if !small}
        <SignedColumns
          columns={saved.map((m) => ({
            id: m.month,
            label: monthShort(m.month),
            title: monthLabel(m.month),
            // Past minus one hundred percent the column says no more, and
            // would flatten every other month.
            value: m.rate === null ? null : Math.max(-1, m.rate),
          }))}
          format={percent}
          height={large ? 150 : 110}
          label="Share of income left over, month by month"
        />
      {/if}
    </div>
  {/if}
{:else if type === 'moneyBudgets'}
  {#if budgets.length === 0}
    <div class="state">
      {@render quiet('No budgets yet.')}
      <button class="btn btn-sm btn-outline" onclick={() => void view('budget')}>
        Set budget
      </button>
    </div>
  {:else if small}
    <StatTile
      label={budgetLeftTotal < 0 ? 'Over budget by' : 'Left in budgets'}
      value={fmt(Math.abs(budgetLeftTotal))}
      note={overCount ? `${plural(overCount, 'budget')} running over` : 'All within budget'}
      warn={overCount > 0}
      onpick={() => void view('budget')}
    />
  {:else}
    <div class="budgets">
      {#each large ? budgets : budgets.slice(0, 5) as b (b.id)}
        {@const over = b.left < 0}
        <button class="budget" style="--c: {colorOf(b.id)}" onclick={() => void view('budget')}>
          <span class="line">
            <i></i>
            <span class="name">{nameOf(b.id)}</span>
            <span class="figure">{fmt(b.spent)} of {fmt(b.budget)}</span>
          </span>
          {#if over}
            <!-- All of it is what was spent: up to the budget, then past it. -->
            <span class="meter over" aria-hidden="true">
              {#if b.budget > 0}<span class="viz-bar" style="flex: {b.budget}"></span>{/if}
              <span class="viz-bar" style="flex: {-b.left}"></span>
            </span>
          {:else}
            <span class="meter viz-track" aria-hidden="true">
              {#if b.spent > 0}
                <span class="viz-bar" style="width: {budgetShare(b.spent, b.budget) * 100}%"></span>
              {/if}
            </span>
          {/if}
          <span class="note" class:warn={over}>
            {over ? `Over by ${fmt(-b.left)}` : `${fmt(b.left)} left`}
          </span>
        </button>
      {/each}
    </div>
  {/if}
{:else if type === 'moneyAccounts'}
  <div class="stack">
    <div class="tiles">
      <StatTile label="In accounts" value={fmt(owned)} onpick={() => void view('accounts')} />
      <StatTile label="Owed" value={fmt(owed)} onpick={() => void view('accounts')} />
    </div>
    {#if !small}
      <div class="rows">
        {#each large ? shownAccounts : shownAccounts.slice(0, 5) as a (a.id)}
          {@render row(
            accountLabel(a),
            a.balance === null || a.balance === undefined
              ? '—'
              : formatMoney(a.balance, a.currency),
            [
              isLiability(a.kind) ? 'Owed' : '',
              large && a.balanceAt ? `as of ${shortDate(isoDate(new Date(a.balanceAt)))}` : '',
            ]
              .filter(Boolean)
              .join(', '),
            () => void transactions({ account: a.id }),
          )}
        {/each}
      </div>
    {/if}
  </div>
{:else if type === 'moneyUpcoming'}
  {#if coming.length === 0}
    {@render quiet('Nothing expected in the next month.')}
  {:else}
    <div class="rows">
      {#each coming.slice(0, small ? 3 : large ? 12 : 6) as r (`${r.accountId}-${r.payee}-${r.next}-${r.amount}`)}
        {@const due = startOfDay(r.next)}
        <button class="due" onclick={() => void transactions({ query: r.payee })}>
          <time class="leaf" datetime={r.next}>
            <span class="of">{dateFormat({ month: 'short' }).format(due)}</span>
            <span class="day">{dateFormat({ day: 'numeric' }).format(due)}</span>
          </time>
          <span class="who">
            <span class="name">{readablePayee(r.payee) || 'No payee'}</span>
            {#if !small}<span class="note">{CADENCE_LABELS[r.cadence]}</span>{/if}
          </span>
          <span class="figure">{formatMoney(r.amount, r.currency, { sign: r.amount > 0 })}</span>
        </button>
      {/each}
    </div>
  {/if}
{:else if type === 'moneySubscriptions'}
  {#if !report || subs.length === 0}
    {@render quiet('No subscriptions found yet.')}
  {:else}
    <div class="stack">
      <StatTile
        label="A month"
        value={formatMoney(report.monthly, report.currency)}
        note={small && flagged
          ? `${flagged} to look at`
          : `${formatMoney(report.yearly, report.currency)} a year`}
        onpick={() => void view('subscriptions')}
      />
      {#if subsShown.length > 0}
        <div class="rows">
          {#each subsShown as { sub, flag } (sub.key)}
            {@render row(
              readablePayee(sub.payee),
              formatMoney(sub.amount, sub.currency),
              flag === 'up' && sub.previousAmount !== null
                ? `${FLAGS.up} from ${formatMoney(sub.previousAmount, sub.currency)}`
                : flag
                  ? FLAGS[flag]
                  : CADENCE_LABELS[sub.cadence],
              () => void view('subscriptions'),
              flag === 'after' || flag === 'up',
            )}
          {/each}
        </div>
      {/if}
    </div>
  {/if}
{/if}

<style>
  .state {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-3);
  }
  .quiet {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .stack {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .tiles {
    --tile: 150px;
    container-type: inline-size;
    display: grid;
    /* Both in a line, or one under the other. */
    grid-template-columns: repeat(auto-fit, minmax(min(100%, var(--tile)), 1fr));
    gap: var(--sp-3) var(--sp-4);
  }
  /* On a phone an amount in the tens of thousands is wider than half a card. */
  .tiles :global(.tile .value) {
    font-size: clamp(var(--text-md), 8cqi, var(--text-xl));
  }
  .figures {
    container-type: inline-size;
  }
  /* All four in a line, or two and two, with a hairline between neighbours. */
  .four {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    row-gap: var(--sp-4);
  }
  .four > div {
    min-width: 0;
    padding-left: var(--sp-4);
    border-left: 1px solid var(--border);
  }
  .four > div:nth-child(odd) {
    padding: 0 var(--sp-4) 0 0;
    border-left: 0;
  }
  .four :global(.tile .value) {
    font-size: clamp(var(--text-md), 7cqi, var(--text-xl));
    white-space: nowrap;
  }
  @container (min-width: 680px) {
    .four {
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }
    .four > div:nth-child(2) {
      padding-right: var(--sp-4);
    }
    .four > div:nth-child(3) {
      padding: 0 var(--sp-4);
      border-left: 1px solid var(--border);
    }
    .four :global(.tile .value) {
      font-size: clamp(var(--text-md), 3.4cqi, var(--text-xl));
    }
  }
  /* Three go in one line or one under another, never two and one. */
  .four.three {
    grid-template-columns: minmax(0, 1fr);
  }
  .four.three > div {
    padding: 0;
    border-left: 0;
  }
  @container (min-width: 440px) {
    .four.three {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
    .four.three > div + div {
      padding-left: var(--sp-4);
      border-left: 1px solid var(--border);
    }
    .four.three :global(.tile .value) {
      font-size: clamp(var(--text-md), 4.6cqi, var(--text-xl));
    }
  }
  .month .split {
    height: 8px;
  }
  .month {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    margin-top: var(--sp-1);
  }
  .ends {
    display: flex;
    justify-content: space-between;
    gap: var(--sp-2);
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--sp-1) var(--sp-4);
  }
  .pace {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-1);
  }
  .worth,
  .big {
    padding: 0;
    border: 0;
    background: none;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    cursor: pointer;
  }
  .worth {
    font-family: inherit;
  }
  .cents {
    color: var(--fg-muted);
    font-size: var(--text-xl);
  }
  .big {
    color: var(--fg);
    font: inherit;
    font-size: var(--text-3xl);
    font-weight: 600;
    line-height: var(--leading-tight);
  }
  .sub {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .way {
    font-size: var(--text-2xs);
  }
  /* A chart at the foot of its card, however tall the card beside it is. */
  .floor {
    min-width: 0;
    margin-top: auto;
  }
  /* Columns take whatever height the card has over. */
  .grow > :global(.chart) {
    flex: 1;
  }
  .grow :global(.plot) {
    flex: 1 0 auto;
  }
  .split {
    display: flex;
    gap: 3px;
    height: 26px;
  }
  .split span {
    min-width: 4px;
    border-radius: min(var(--radius-sm), 50%);
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .row,
  .ranked,
  .budget,
  .due {
    width: 100%;
    min-width: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .row:hover .name,
  .row:focus-visible .name,
  .ranked:hover .name,
  .ranked:focus-visible .name,
  .budget:hover .name,
  .budget:focus-visible .name,
  .due:hover .name,
  .due:focus-visible .name {
    text-decoration: underline;
  }
  .row,
  .budget {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: var(--sp-1) 0;
  }
  .ranked {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-height: 34px;
    padding: 0;
  }
  /* The share as a line under the row, so it never cuts through the words. */
  .back {
    position: absolute;
    bottom: 0;
    left: 0;
    height: 3px;
    min-width: 4px;
    border-radius: var(--radius-pill);
    background: color-mix(in oklab, var(--c) 55%, transparent);
  }
  /* A payee's count follows the name; a category's share stands by its
     amount. */
  .payees .name {
    flex: 0 1 auto;
  }
  .payees .figure {
    margin-left: auto;
  }
  .aside {
    flex: none;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .keyed .figure {
    min-width: 5.5em;
    text-align: right;
  }
  .budgets {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .meter {
    display: flex;
    height: 8px;
    overflow: hidden;
    border-radius: var(--radius-pill);
  }
  .meter > span {
    min-width: 4px;
    border-radius: var(--radius-pill);
  }
  /* The gap is where the budget was. */
  .meter.over {
    gap: 2px;
  }
  .due {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-1) 0;
  }
  .leaf {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: center;
    width: 40px;
    line-height: var(--leading-tight);
    font-variant-numeric: tabular-nums;
  }
  .of {
    color: var(--fg-subtle);
    font-size: var(--text-2xs);
  }
  .day {
    color: var(--fg);
    font-size: var(--text-md);
    font-weight: 600;
  }
  .who {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  /* In a column the name is as tall as its words, not a share of the height. */
  .who .name {
    flex: none;
  }
  .line {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    min-width: 0;
  }
  i {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--c);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .figure {
    flex: none;
    color: var(--fg);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .note {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .note.warn {
    color: var(--danger);
  }
  :global([data-phone]) .row,
  :global([data-phone]) .ranked,
  :global([data-phone]) .budget,
  :global([data-phone]) .due {
    min-height: 40px;
  }
</style>
