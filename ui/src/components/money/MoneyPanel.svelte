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
  import { localeWeekStart, startOfDay } from '../../lib/time'
  import { currentDay } from '../../lib/today.svelte'
  import DayHeatmap from './DayHeatmap.svelte'
  import FlowDiagram from '../ui/charts/FlowDiagram.svelte'
  import LineChart from '../ui/charts/LineChart.svelte'
  import PairedColumns from '../ui/charts/PairedColumns.svelte'
  import SignedColumns from '../ui/charts/SignedColumns.svelte'
  import StackedColumns from '../ui/charts/StackedColumns.svelte'
  import Loading from '../ui/Loading.svelte'
  import StatTile from '../ui/StatTile.svelte'
  import StockPanel from './StockPanel.svelte'

  const { widget, board }: { widget: Widget; board: Board } = $props()

  const type = $derived(widget.type)
  const size = $derived(widget.size)
  const small = $derived(size === 'small')
  const large = $derived(size === 'large')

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
    if (id === OTHERS) return 'var(--fg-faint)'
    return categoryColor(category(id))
  }

  /** The others, counted: "4 others". */
  const others = (n: number) => `${n} others`

  // ── opening things ───────────────────────────────────────────────────

  async function view(to: Parameters<typeof money.setView>[0]) {
    if (!(await app.goTo('money'))) return
    money.setView(to)
  }

  async function transactions(filter: Parameters<typeof money.showTransactions>[0]) {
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

  const cashMonths = $derived(
    [...(moneyHome.cashFlow ?? [])].sort((a, b) => a.month.localeCompare(b.month)),
  )
  const lastMonth = $derived(cashMonths.find((m) => m.month === shiftMonth(month, -1)))

  const running = $derived(pace(moneyHome.daily ?? [], today))
  const paceNote = $derived.by(() => {
    if (!running.hasLast) return 'Nothing last month to compare with.'
    const gap = running.spent - running.lastSoFar
    if (gap === 0) return 'The same as by this day last month.'
    return `${fmt(Math.abs(gap))} ${gap > 0 ? 'more' : 'less'} than by this day last month.`
  })

  const saved = $derived(savedMonths(moneyHome.cashFlow ?? []).slice(large ? -12 : -6))
  const savedNow = $derived(summary ? savingsRate(summary.income, summary.spending) : null)

  const flow = $derived(summary ? flowOf(summary) : null)

  function flowNode(n: FlowNode) {
    const names: Partial<Record<FlowNode['kind'], [string, string]>> = {
      income: ['Income', 'var(--success)'],
      refunds: ['Refunds', 'var(--success)'],
      savings: ['From savings', 'var(--warning)'],
      saved: ['Saved', 'var(--success)'],
      others: [others(n.count ?? 0), 'var(--fg-faint)'],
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
    after: 'Charged after you cancelled',
    up: 'Price went up',
    new: 'New',
  }
</script>

{#snippet quiet(text: string)}
  <p class="quiet">{text}</p>
{/snippet}

<!-- A name, its figure, and under them how much of the biggest it is. -->
{#snippet row(
  name: string,
  figure: string,
  note: string,
  onpick: () => void,
  dot?: string,
  fill?: number,
  warn?: boolean,
)}
  <button class="row" onclick={onpick}>
    <span class="line">
      {#if dot}<i style="background: {dot}"></i>{/if}
      <span class="name">{name}</span>
      <span class="figure">{figure}</span>
    </span>
    {#if fill !== undefined}
      <span class="track" style="--c: {warn ? 'var(--danger)' : (dot ?? 'var(--app-money)')}">
        <span style="width: {fill * 100}%"></span>
      </span>
    {/if}
    {#if note}<span class="note" class:warn>{note}</span>{/if}
  </button>
{/snippet}

{#if widget.type.startsWith('stock')}
  <StockPanel {widget} {board} />
{:else if !ready}
  {#if moneyHome.error}
    <div class="state">
      {@render quiet('These figures could not be read.')}
      <button class="btn btn-sm btn-outline" onclick={() => load(type, days, worthDays)}>
        Try again
      </button>
    </div>
  {:else}
    <Loading label="Reading your money…" />
  {/if}
{:else if shownAccounts.length === 0}
  <div class="state">
    {@render quiet('No accounts yet.')}
    <button class="btn btn-sm btn-outline" onclick={() => void view('accounts')}>
      Add an account
    </button>
  </div>
{:else if type === 'moneyGlance'}
  <div class="stack">
    <div class="tiles">
      <StatTile
        label="Net worth"
        value={fmt(worthNow)}
        note={worthChange === null ? '' : `${signed(worthChange)} in 30 days`}
        onpick={() => void view('reports')}
      />
      <StatTile
        label="In this month"
        value={fmt(summary!.income)}
        note={large && lastMonth ? `${fmt(lastMonth.income)} last month` : ''}
        onpick={() => void view('reports')}
      />
      <StatTile
        label="Out this month"
        value={fmt(summary!.spending)}
        note={large && lastMonth ? `${fmt(lastMonth.spending)} last month` : ''}
        onpick={() => void view('transactions')}
      />
      <StatTile
        label={summary!.net < 0 ? 'Overspent' : 'Left over'}
        value={fmt(Math.abs(summary!.net))}
        note={savedNow !== null && savedNow > 0 ? `${percent(savedNow)} of what came in` : ''}
        onpick={() => void view('budget')}
      />
    </div>
    {#if large && worth.length > 1}
      <!-- The figure it would name is the first tile above. -->
      <div class="mini">
        <LineChart points={worth} height={56} format={fmt} label="Net worth over 30 days" />
      </div>
    {/if}
    {#if summary!.otherCurrencies.length > 0}
      {@render quiet(`Counted in ${currency}. Also held: ${summary!.otherCurrencies.join(', ')}.`)}
    {/if}
  </div>
{:else if type === 'moneyNetWorth'}
  {#if worth.length === 0}
    {@render quiet('No balances yet, so there is nothing to draw.')}
  {:else}
    <div class="stack">
      <div class="head">
        <button class="big" onclick={() => void view('accounts')}>{fmt(worthNow)}</button>
        {#if worthChange !== null}
          <span class="sub">
            {worthChange < 0 ? '↓' : worthChange > 0 ? '↑' : ''}
            {signed(worthChange)} since {shortDate(worth[0]!.day)}
          </span>
        {/if}
      </div>
      <LineChart points={worth} height={large ? 180 : 110} format={fmt} label="Net worth" />
    </div>
  {/if}
{:else if type === 'moneyPace'}
  <div class="stack">
    <div class="head">
      <button class="big" onclick={() => void transactions({ month })}>{fmt(running.spent)}</button>
      <span class="sub">{paceNote}</span>
    </div>
    <LineChart
      points={running.current}
      compare={running.hasLast ? running.previous : undefined}
      compareLabel="Last month"
      baseline="zero"
      height={large ? 180 : 100}
      format={fmt}
      label="Spent so far this month"
    />
    {#if large && running.hasLast}
      {@render quiet(`${fmt(running.lastTotal)} was spent in all of last month.`)}
    {/if}
  </div>
{:else if type === 'moneyCashFlow'}
  {#if cashMonths.every((m) => m.income === 0 && m.spending === 0)}
    {@render quiet('Nothing has moved in the last year.')}
  {:else}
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
      height={large ? 160 : 100}
      label="Income and spending by month"
    />
  {/if}
{:else if type === 'moneyFlow'}
  {#if !flow || flow.total === 0}
    {@render quiet('Nothing has moved yet this month.')}
  {:else}
    <FlowDiagram
      sources={flow.sources.map(flowNode)}
      targets={flow.targets.map(flowNode)}
      format={fmt}
      label="Where this month's money went"
      onpick={(id: string) => showCategory(id)}
    />
  {/if}
{:else if type === 'moneyCategories'}
  {#if spent.length === 0}
    {@render quiet('Nothing spent yet this month.')}
  {:else}
    <div class="stack">
      {#if !small}
        <div class="bar" role="img" aria-label="This month's spending by category">
          {#each shares as c (c.id)}
            <span
              style="flex: {c.value}; background: {colorOf(c.id)}"
              title="{nameOf(c.id)}: {fmt(c.value)} ({share(c.value)}%)"
            ></span>
          {/each}
        </div>
      {/if}
      <div class="rows">
        {#each spentRows as c (c.id)}
          {@render row(
            c.id === OTHERS ? others(spent.length - shares.length + 1) : nameOf(c.id),
            small ? fmt(c.value) : `${share(c.value)}% · ${fmt(c.value)}`,
            '',
            () => showCategory(c.id),
            colorOf(c.id),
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
    height={large ? 180 : 110}
    label="Spending by category, month by month"
    onpick={showCategory}
  />
{:else if type === 'moneyMerchants'}
  {#if payees.length === 0}
    {@render quiet('Nobody paid in this window.')}
  {:else}
    <div class="rows">
      {#each payees as p (p.payee)}
        {@render row(
          p.payee || 'No payee',
          fmt(p.spent),
          small ? '' : plural(p.count, 'payment'),
          () => void transactions({ query: p.payee }),
          undefined,
          small ? undefined : Math.max(0, p.spent / payeeTop),
        )}
      {/each}
    </div>
  {/if}
{:else if type === 'moneyHeatmap'}
  {#if spending.every((d) => d.value === 0)}
    {@render quiet('No spending to show yet.')}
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
    {@render quiet('No income yet, so there is no share to show.')}
  {:else}
    <div class="stack">
      <StatTile
        label="Kept this month"
        value={savedNow === null ? '—' : percent(savedNow)}
        note={savedNow === null
          ? 'Nothing has come in yet'
          : summary!.net < 0
            ? `${fmt(-summary!.net)} more out than in`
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
          height={large ? 140 : 80}
          label="Share of income kept, month by month"
        />
      {/if}
    </div>
  {/if}
{:else if type === 'moneyBudgets'}
  {#if budgets.length === 0}
    <div class="state">
      {@render quiet('No budgets yet.')}
      <button class="btn btn-sm btn-outline" onclick={() => void view('budget')}>
        Set a budget
      </button>
    </div>
  {:else if small}
    <StatTile
      label={budgetLeftTotal < 0 ? 'Over budget by' : 'Left in budgets'}
      value={fmt(Math.abs(budgetLeftTotal))}
      note={overCount ? `${plural(overCount, 'budget')} running over` : 'None running over'}
      warn={overCount > 0}
      onpick={() => void view('budget')}
    />
  {:else}
    <div class="rows">
      {#each large ? budgets : budgets.slice(0, 5) as b (b.id)}
        {@render row(
          nameOf(b.id),
          `${fmt(b.spent)} of ${fmt(b.budget)}`,
          b.left < 0 ? `Over by ${fmt(-b.left)}` : `${fmt(b.left)} left`,
          () => void view('budget'),
          colorOf(b.id),
          budgetShare(b.spent, b.budget),
          b.left < 0,
        )}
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
              large && a.balanceAt ? `as of ${shortDate(a.balanceAt.slice(0, 10))}` : '',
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
        {@render row(
          r.payee || 'No payee',
          formatMoney(r.amount, r.currency, { sign: r.amount > 0 }),
          small
            ? shortDate(r.next)
            : `${shortDate(r.next)} · ${CADENCE_LABELS[r.cadence].toLowerCase()}`,
          () => void transactions({ query: r.payee }),
        )}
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
              sub.payee,
              formatMoney(sub.amount, sub.currency),
              flag === 'up' && sub.previousAmount !== null
                ? `${FLAGS.up} from ${formatMoney(sub.previousAmount, sub.currency)}`
                : flag
                  ? FLAGS[flag]
                  : CADENCE_LABELS[sub.cadence],
              () => void view('subscriptions'),
              undefined,
              undefined,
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
    /* All four in a line, or two and two: never one left over by itself. */
    grid-template-columns: repeat(
      auto-fit,
      minmax(
        min(
          50% - var(--sp-4) / 2 - 1px,
          max(var(--tile), (4 * var(--tile) + 3 * var(--sp-4) - 100%) * 999)
        ),
        1fr
      )
    );
    gap: var(--sp-3) var(--sp-4);
  }
  /* On a phone an amount in the tens of thousands is wider than half a card. */
  .tiles :global(.value) {
    font-size: clamp(var(--text-md), 8cqi, var(--text-xl));
  }
  .mini :global(svg text) {
    display: none;
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--sp-1) var(--sp-3);
  }
  .big {
    padding: 0;
    border: 0;
    background: none;
    color: var(--fg);
    font: inherit;
    font-size: var(--text-xl);
    font-weight: 600;
    cursor: pointer;
  }
  .sub {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .bar {
    display: flex;
    gap: 2px;
    height: 10px;
    overflow: hidden;
    border-radius: var(--radius-pill);
  }
  .bar span {
    min-width: 3px;
  }
  .rows {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .row {
    display: flex;
    flex-direction: column;
    gap: 3px;
    width: 100%;
    padding: var(--sp-1) 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .row + .row {
    border-top: 1px solid var(--border);
  }
  .row:hover .name,
  .row:focus-visible .name {
    text-decoration: underline;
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
  }
  .track {
    display: block;
    height: 5px;
    overflow: hidden;
    border-radius: var(--radius-pill);
    background: color-mix(in oklab, var(--c) 16%, transparent);
  }
  .track span {
    display: block;
    height: 100%;
    border-radius: var(--radius-pill);
    background: var(--c);
  }
  .note {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .note.warn {
    color: var(--danger);
  }
</style>
