<script lang="ts">
  // Where the money went: a year of cash flow, the month's spending by
  // category, and net worth over time.
  //
  // Three questions, three forms, and never a donut:
  //
  //   cash flow     paired columns per month, money in beside money out --
  //                 two magnitudes compared month by month, from one baseline
  //   by category   a ranked table with a bar per row (`RankTable`), because
  //                 every row is a name worth reading and carries two figures
  //   net worth     the app's line chart, as on the Overview, because it is a
  //                 level that exists on every day in between
  //
  // The colours follow `MoneyAmount`: money in is the theme's green, money out
  // the neutral text colour. Neutral rather than a second hue on purpose --
  // it keeps the two apart by lightness as well as hue, so they still
  // separate for somebody who cannot tell green from orange, and the fixed
  // order (in on the left, out on the right), the legend and the table under
  // each chart mean colour is never the only way to tell them apart.
  //
  // Labels are sparse. Each column says its month and nothing else; the
  // figures are in the tooltip and in the table, which is the chart's
  // accessible twin rather than an extra.

  import { money } from '../../lib/money/money.svelte'
  import { formatMoney, monthLabel, thisMonth } from '../../lib/money/money'
  import { dateFormat } from '../../lib/format'
  import type { MoneyCategoryId } from '../../lib/types'
  import { phone } from '../../lib/phone/phone.svelte'
  import { shownColor } from '../../lib/ui/shown-color'
  import { swipeBetween } from '../../lib/ui/swipe-between'
  import LineChart from '../ui/charts/LineChart.svelte'
  import RankTable from '../ui/RankTable.svelte'

  const currency = $derived(money.mainCurrency)
  const month = $derived(money.month || thisMonth())

  function fmt(minor: number, compact = false): string {
    return formatMoney(minor, currency, { compact })
  }

  // ── Cash flow ──────────────────────────────────────────────────────

  const flow = $derived(
    money.cashFlow.map((m) => ({
      month: m.month,
      // Bars cannot go below the axis; a month whose refunds outweighed
      // its spending draws none, and the totals below still count it.
      income: Math.max(0, m.income),
      spending: Math.max(0, m.spending),
    })),
  )
  const flowCeiling = $derived(Math.max(1, ...flow.map((m) => Math.max(m.income, m.spending))))
  const flowTotals = $derived(
    money.cashFlow.reduce(
      (t, m) => ({ income: t.income + m.income, spending: t.spending + m.spending }),
      {
        income: 0,
        spending: 0,
      },
    ),
  )

  const shortMonth = dateFormat({ month: 'short' })
  const shortMonthYear = dateFormat({ month: 'short', year: '2-digit' })

  /** "Nov", or "Jan 26" where a year turns, so twelve columns say where they are. */
  function columnLabel(m: string, i: number): string {
    const at = new Date(`${m}-01T00:00:00`)
    return i === 0 || m.endsWith('-01') ? shortMonthYear.format(at) : shortMonth.format(at)
  }

  function pct(value: number): number {
    return (value / flowCeiling) * 100
  }

  // ── Spending by category ───────────────────────────────────────────

  const spendRows = $derived.by(() => {
    const summary = money.summary
    if (!summary) return []
    return summary.categories
      .filter((c) => c.spent !== 0)
      .map((c) => {
        const category = money.categoryById(c.categoryId)
        // Signed: a category refunded more than it spent shows below zero.
        const spent = c.spent
        const budget = c.budget ?? category?.budget ?? null
        return {
          id: c.categoryId ?? 'none',
          name: category?.name ?? 'No category',
          dot: category?.color ? shownColor(category.color) : undefined,
          detail: c.count === 1 ? '1 transaction' : `${c.count} transactions`,
          value: Math.max(0, spent),
          cells: [fmt(spent), budget ? fmt(budget) : '—'],
          onpick: () => showCategory(c.categoryId),
          pickLabel: `Show ${category?.name ?? 'uncategorized'} transactions`,
        }
      })
      .sort((a, b) => b.value - a.value)
  })

  function showCategory(id: MoneyCategoryId | null) {
    money.setView('transactions')
    void money.setCategory(id ?? 'none')
  }

  // ── Net worth ──────────────────────────────────────────────────────

  const worth = $derived(
    money.netWorth.map((p) => ({
      day: p.day,
      value: p.assets - Math.abs(p.liabilities),
      assets: p.assets,
      liabilities: Math.abs(p.liabilities),
    })),
  )
  const worthLast = $derived(worth[worth.length - 1])
  const dayFormat = dateFormat({ day: 'numeric', month: 'short', year: 'numeric' })
  function dayLabel(iso: string): string {
    return dayFormat.format(new Date(`${iso}T00:00:00`))
  }
</script>

<div class="reports scroll">
  <div
    class="page page-column"
    use:swipeBetween={{
      prev: () => money.shiftMonth(-1),
      next: month >= thisMonth() ? null : () => money.shiftMonth(1),
    }}
  >
    <!-- Cash flow -->
    <section class="card page-card" aria-labelledby="rep-flow">
      <div class="card-head">
        <h2 class="eyebrow" id="rep-flow">Income and spending</h2>
        <div class="legend" aria-hidden="true">
          <span class="key"><span class="swatch in"></span>In</span>
          <span class="key"><span class="swatch out"></span>Out</span>
        </div>
      </div>

      {#if flow.length === 0}
        <p class="none">Months appear here once you have income or spending.</p>
      {:else}
        <p class="sub">
          {fmt(flowTotals.income)} in and {fmt(flowTotals.spending)} out over {flow.length}
          {flow.length === 1 ? 'month' : 'months'},
          {flowTotals.income >= flowTotals.spending
            ? `${fmt(flowTotals.income - flowTotals.spending)} left over`
            : `${fmt(flowTotals.spending - flowTotals.income)} more out than in`}.
        </p>
        <div
          class="flow"
          role="img"
          aria-label="Money in and out for each of the last {flow.length} months; the table below has the figures"
        >
          {#each flow as m, i (m.month)}
            <div
              class="slot"
              class:current={m.month === month}
              title="{monthLabel(m.month)}: in {fmt(m.income)}, out {fmt(m.spending)}"
            >
              <div class="bars">
                {#if m.income > 0}
                  <span class="bar in" style:height="max(2px, {pct(m.income)}%)"></span>
                {:else}
                  <span class="bar gap"></span>
                {/if}
                {#if m.spending > 0}
                  <span class="bar out" style:height="max(2px, {pct(m.spending)}%)"></span>
                {:else}
                  <span class="bar gap"></span>
                {/if}
              </div>
              <span class="mlabel" class:skip={phone.on && (flow.length - 1 - i) % 2 === 1}>
                {columnLabel(m.month, i)}
              </span>
            </div>
          {/each}
        </div>
        <div class="axis">
          <span>Highest {fmt(flowCeiling, true)}</span>
        </div>
        <details class="twin">
          <summary>As a table</summary>
          <table>
            <thead>
              <tr>
                <th scope="col">Month</th>
                <th scope="col" class="num">In</th>
                <th scope="col" class="num">Out</th>
                <th scope="col" class="num">Left over</th>
              </tr>
            </thead>
            <tbody>
              {#each flow as m (m.month)}
                <tr>
                  <th scope="row">{monthLabel(m.month)}</th>
                  <td class="num">{fmt(m.income)}</td>
                  <td class="num">{fmt(m.spending)}</td>
                  <td class="num">{formatMoney(m.income - m.spending, currency, { sign: true })}</td
                  >
                </tr>
              {/each}
            </tbody>
          </table>
        </details>
      {/if}
    </section>

    <!-- Spending by category -->
    <section class="card page-card" aria-labelledby="rep-cats">
      <div class="card-head">
        <h2 class="eyebrow" id="rep-cats">Spending in {monthLabel(month)}</h2>
        {#if money.summary}
          <span class="card-figure">{fmt(money.summary.spending)}</span>
        {/if}
      </div>
      <RankTable
        head="Category"
        columns={['Spent', 'Budget']}
        rows={spendRows}
        limit={12}
        empty="No spending yet this month."
        color="var(--fg-muted)"
        figureWidth="7em"
      />
    </section>

    <!-- Net worth -->
    <section class="card page-card" aria-labelledby="rep-worth">
      <h2 class="eyebrow" id="rep-worth">Net worth</h2>

      {#if worth.length === 0}
        <p class="none">Net worth appears once an account has a balance, and grows day by day.</p>
      {:else}
        <!-- The chart names its last point, so the heading says no figure. -->
        <LineChart points={worth} height={180} format={fmt} label="Net worth" />
        {#if worthLast}
          <p class="sub">
            {fmt(worthLast.assets)} you have, minus {fmt(worthLast.liabilities)} you owe.
          </p>
        {/if}
        <details class="twin">
          <summary>As a table</summary>
          <table>
            <thead>
              <tr>
                <th scope="col">Day</th>
                <th scope="col" class="num">Assets</th>
                <th scope="col" class="num">Owed</th>
                <th scope="col" class="num">Net worth</th>
              </tr>
            </thead>
            <tbody>
              {#each worth.slice(-60).reverse() as p (p.day)}
                <tr>
                  <th scope="row">{dayLabel(p.day)}</th>
                  <td class="num">{fmt(p.assets)}</td>
                  <td class="num">{fmt(p.liabilities)}</td>
                  <td class="num">{fmt(p.value)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
          {#if worth.length > 60}<p class="none">The most recent 60 days.</p>{/if}
        </details>
      {/if}
    </section>
  </div>
</div>

<style>
  .reports {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    /* Money in and money out, as `MoneyAmount` colours them. */
    --money-in: var(--app-money);
    --money-out: var(--fg-muted);
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .card-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-3);
  }
  .card-figure {
    font-size: var(--text-md);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
    color: var(--fg);
  }
  .sub {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    line-height: var(--leading-snug);
  }
  .none {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    line-height: var(--leading-normal);
  }

  .legend {
    display: flex;
    gap: var(--sp-3);
    font-size: var(--text-xs);
    color: var(--fg-muted);
  }
  .key {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .swatch {
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .swatch.in {
    background: var(--money-in);
  }
  .swatch.out {
    background: var(--money-out);
  }

  /* ── Cash flow ─────────────────────────────────────────────────── */

  /* One slot per month, whether or not anything moved, so the spacing is
     time rather than data. The plot has a real height for the bars'
     percentages to resolve against -- see the house notes on the bar chart
     that drew nothing. */
  .flow {
    display: flex;
    align-items: stretch;
    gap: var(--sp-2);
    padding-top: var(--sp-2);
  }
  .slot {
    flex: 1 1 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-1);
    border-radius: var(--radius-sm);
  }
  .slot:hover {
    background: var(--bg-hover);
  }
  .bars {
    display: flex;
    align-items: flex-end;
    justify-content: center;
    gap: 2px;
    width: 100%;
    height: 160px;
    border-bottom: 1px solid var(--border);
  }
  /* Thin, 4px rounded at the data end, square on the baseline, and a 2px
     surface gap between the pair. */
  .bar {
    flex: 0 1 14px;
    min-width: 3px;
    border-radius: 4px 4px 0 0;
  }
  .bar.in {
    background: var(--money-in);
  }
  .bar.out {
    background: var(--money-out);
  }
  .bar.gap {
    height: 0;
  }
  .mlabel {
    font-size: var(--text-2xs);
    font-weight: 500;
    color: var(--fg-subtle);
    white-space: nowrap;
  }
  .slot.current .mlabel {
    color: var(--fg);
    font-weight: 600;
  }

  .axis {
    display: flex;
    justify-content: flex-end;
    color: var(--fg-subtle);
    font-size: var(--text-2xs);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }

  /* ── The tables under the charts ───────────────────────────────── */

  .twin summary {
    cursor: pointer;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .twin table {
    width: 100%;
    margin-top: var(--sp-2);
    border-collapse: collapse;
    font-size: var(--text-sm);
  }
  .twin th,
  .twin td {
    padding: 4px 0;
    text-align: left;
    font-weight: 400;
    color: var(--fg-muted);
    border-bottom: 1px solid var(--border);
  }
  .twin thead th {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .twin .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  /* ── A phone ──────────────────────────────────────────────────────────
     The cards are the page's width; the cash-flow chart gives its twelve
     columns room by naming every other month; the tables under the charts
     scroll inside their own box rather than the page's. */
  :global([data-phone]) .card {
    padding: var(--sp-4);
  }
  :global([data-phone]) .legend {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .card-head {
    flex-wrap: wrap;
  }
  :global([data-phone]) .flow {
    gap: 2px;
  }
  .mlabel.skip {
    visibility: hidden;
  }
  :global([data-phone]) .bars {
    height: 140px;
  }
  :global([data-phone]) .twin {
    overflow-x: auto;
  }
  :global([data-phone]) .twin summary {
    display: flex;
    align-items: center;
    min-height: 40px;
    font-size: var(--text-sm);
  }
  :global([data-phone]) .twin table {
    min-width: 22em;
  }
  :global([data-phone]) .twin th,
  :global([data-phone]) .twin td {
    padding: 8px 0;
    white-space: nowrap;
  }
</style>
