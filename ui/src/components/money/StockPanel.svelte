<script lang="ts">
  // The stock cards, drawn from the `stocks` store wherever they are placed.
  // `MoneyPanel` hands every card whose type starts with "stock" here.
  //
  // Up and down are said by a sign and an arrow; the colour only repeats it.
  //
  // A card about one line -- the portfolio, one stock -- says the figure large
  // and runs the line out to its edges, so it is last in the card.

  import { untrack } from 'svelte'
  import type { Board } from '../../lib/boards/board.svelte'
  import type { Widget } from '../../lib/boards/dashboard'
  import { plural } from '../../lib/format'
  import { formatMoney } from '../../lib/money/money'
  import { money } from '../../lib/money/money.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { app } from '../../lib/state.svelte'
  import {
    ARROWS,
    WINDOWS,
    changeWords,
    colorFor,
    direction,
    formatPrice,
    gainWords,
    heldRows,
    moreWords,
    priceAge,
    sortRows,
    titleOf,
    windowChange,
  } from '../../lib/money/stocks'
  import { stocks } from '../../lib/money/stocks.svelte'
  import type { StockId, StockRow } from '../../lib/types'
  import LineChart from '../ui/charts/LineChart.svelte'
  import Sparkline from '../ui/charts/Sparkline.svelte'
  import Loading from '../ui/Loading.svelte'
  import ShareBar from '../ui/ShareBar.svelte'
  import { handedOver } from '../../lib/shell/handed-over'

  const { widget, board }: { widget: Widget; board: Board } = $props()

  const portfolio = $derived(stocks.portfolio)
  const rows = $derived(portfolio?.stocks ?? [])
  const currency = $derived(portfolio?.currency ?? '')
  const held = $derived(heldRows(rows, currency))
  const days = $derived(widget.days ?? (widget.type === 'stockPrice' ? 90 : 365))
  const windowWords = $derived(
    WINDOWS.find((w) => w.days === days)?.words ?? `the last ${days} days`,
  )
  /** The chosen stock of a one-stock card, else the first. */
  const one = $derived(
    widget.type === 'stockPrice' ? (stocks.row(widget.subject) ?? rows[0]) : undefined,
  )
  const closes = $derived(one ? stocks.prices[`${one.stock.id}:${days}`] : undefined)
  const history = $derived(stocks.history[days])
  const moved = $derived(closes ? windowChange(closes) : null)

  const LIMITS = { small: 4, medium: 6, large: 12 } as const
  const limit = $derived(LIMITS[widget.size] ?? 6)
  const watched = $derived(sortRows(rows, 'value').slice(0, limit))

  const gains = $derived(
    held
      .filter((r) => r.gain !== null)
      .sort((a, b) => (b.gain ?? 0) - (a.gain ?? 0))
      .slice(0, limit),
  )
  const widest = $derived(Math.max(1, ...gains.map((r) => Math.abs(r.gain ?? 0))))

  /** Whether a line stands on the card's foot, which the card is then told. */
  const drawn = $derived(
    widget.type === 'stockPrice'
      ? (closes?.length ?? 0) > 1
      : widget.type === 'stockPortfolio' && held.length > 0 && (history?.length ?? 0) > 1,
  )
  /** Holdings in another currency are left out of a total, and the card says so. */
  const leftOut = $derived(held.length > 0 ? (portfolio?.otherCurrencies ?? []) : [])

  // Untracked: the reads write the state they look at.
  $effect(() => {
    untrack(() => void stocks.ensure())
  })
  $effect(() => {
    const window = days
    if (widget.type === 'stockPortfolio') untrack(() => void stocks.ensureHistory(window))
  })
  $effect(() => {
    const id = one?.stock.id
    const window = days
    if (id) untrack(() => void stocks.ensurePrices(id, window))
  })

  async function list() {
    if (handedOver('money', 'view:stocks')) return
    await app.goTo('money')
    money.setView('stocks')
  }

  async function open(id: StockId) {
    if (handedOver('money', `stock:${id}`)) return
    await app.goTo('money')
    money.setView('stocks')
    money.openStock(id)
  }

  async function add() {
    if (handedOver('money', 'add:')) return
    await app.goTo('money')
    money.setView('stocks')
    money.addStock()
  }
</script>

<div class="stock-card" data-board={board.id} data-fill={drawn ? '' : undefined}>
  {#if portfolio === null}
    {#if stocks.error}
      <p class="quiet" role="alert">{stocks.error}</p>
      <button class="btn btn-sm btn-outline" onclick={() => void stocks.ensure()}>Try again</button>
    {:else}
      <Loading />
    {/if}
  {:else if rows.length === 0}
    <p class="quiet">No stocks followed yet.</p>
    <button class="btn btn-sm btn-outline" onclick={() => void add()}>Add a stock</button>
  {:else if widget.type === 'stockWatchlist'}
    <ul class="list" class:small={widget.size === 'small'}>
      {#each watched as r (r.stock.id)}
        <li>
          <button class="row" onclick={() => void open(r.stock.id)}>
            <span class="who">
              <span class="name">{titleOf(r.stock)}</span>
              <span class="sub"
                >{[r.stock.symbol, priceAge(r.day)].filter(Boolean).join(' · ')}</span
              >
            </span>
            {#if widget.size !== 'small' && r.spark.length > 1}
              <span class="spark">
                <Sparkline
                  values={r.spark}
                  color={colorFor(r.stock.id, rows)}
                  width={phone.on ? 56 : 96}
                  height={30}
                  label="{r.stock.symbol}, the last month"
                />
              </span>
            {/if}
            <span class="figures">
              <span class="price"
                >{r.price === null ? '—' : formatPrice(r.price, r.stock.currency)}</span
              >
              {@render change(r)}
            </span>
          </button>
        </li>
      {/each}
    </ul>
    {#if moreWords(rows.length, limit)}
      <button class="more" onclick={() => void list()}>
        {moreWords(rows.length, limit)}
      </button>
    {/if}
  {:else if widget.type === 'stockPrice'}
    {#if one}
      <button class="head" onclick={() => void open(one.stock.id)}>
        <span class="name">{titleOf(one.stock)}</span>
        <span class="big">
          {one.price === null ? '—' : formatPrice(one.price, one.stock.currency)}
        </span>
        {#if moved}
          <span class="delta {direction(moved.change)}">
            <span aria-hidden="true">{ARROWS[direction(moved.change)]}</span>
            {changeWords(moved.change, moved.percent, one.stock.currency)}
            <span class="sub">over {windowWords}</span>
          </span>
        {/if}
        {#if priceAge(one.day)}<span class="sub">{priceAge(one.day)}</span>{/if}
      </button>
      {#if closes === undefined}
        <Loading />
      {:else if closes.length < 2}
        <p class="quiet">The chart appears after a few days of prices.</p>
      {:else}
        <LineChart
          points={closes.map((c) => ({ day: c.day, value: c.close }))}
          color={colorFor(one.stock.id, rows)}
          height={widget.size === 'small' ? 90 : 150}
          format={(v: number) => formatPrice(v, one.stock.currency)}
          baseline="fit"
          label="{titleOf(one.stock)} price over {windowWords}"
          bleed
        />
      {/if}
    {/if}
  {:else if held.length === 0}
    <p class="quiet">
      {rows.some((r) => r.value !== null)
        ? `You don’t own shares priced in ${currency}.`
        : 'No shares to value yet. Add how many you own to a stock.'}
    </p>
  {:else if widget.type === 'stockPortfolio'}
    <p class="head">
      <span class="big">{formatMoney(portfolio.value, currency)}</span>
      <span class="delta {direction(portfolio.gainToday)}">
        <span aria-hidden="true">{ARROWS[direction(portfolio.gainToday)]}</span>
        {formatMoney(portfolio.gainToday, currency, { sign: true })} last day
      </span>
      {#if portfolio.gain !== null}
        <span class="since delta {direction(portfolio.gain)}">
          <span aria-hidden="true">{ARROWS[direction(portfolio.gain)]}</span>
          {gainWords(portfolio.gain, portfolio.cost, currency)} since bought
        </span>
      {/if}
    </p>
    {@render others()}
    {#if history === undefined}
      <Loading />
    {:else if history.length < 2}
      <p class="quiet">The chart appears after a few days of prices.</p>
    {:else}
      <LineChart
        points={history}
        height={180}
        format={(v: number) => formatMoney(Math.round(v), currency)}
        baseline="fit"
        label="What your shares were worth over {windowWords}"
        bleed
      />
    {/if}
  {:else if widget.type === 'stockAllocation'}
    <ShareBar
      slices={held.map((r) => ({
        id: r.stock.id,
        name: titleOf(r.stock),
        color: colorFor(r.stock.id, rows),
        value: r.value ?? 0,
        label: formatMoney(r.value ?? 0, currency),
      }))}
    />
    {@render others()}
  {:else if widget.type === 'stockGains'}
    {#if gains.length === 0}
      <p class="quiet">Add what you paid to see each gain or loss.</p>
    {:else}
      <ul class="gains">
        {#each gains as r (r.stock.id)}
          {@const gain = r.gain ?? 0}
          <li>
            <button class="gain" onclick={() => void open(r.stock.id)}>
              <span class="name">{titleOf(r.stock)}</span>
              <span class="delta {direction(gain)}">
                <span aria-hidden="true">{ARROWS[direction(gain)]}</span>
                {gainWords(gain, r.stock.cost ?? null, currency)}
              </span>
              <span class="track viz-track" aria-hidden="true">
                <span
                  class="bar viz-bar {direction(gain)}"
                  style="width: {(Math.abs(gain) / widest) * 50}%"
                ></span>
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    {@render others()}
  {/if}
</div>

{#snippet others()}
  {#if leftOut.length > 0}
    <p class="sub">
      Not counting {plural(leftOut.length, 'other currency', 'other currencies')}:
      {leftOut.join(', ')}.
    </p>
  {/if}
{/snippet}

{#snippet change(r: StockRow)}
  {#if r.changePercent !== null}
    <span class="delta {direction(r.change)}">
      <span aria-hidden="true">{ARROWS[direction(r.change)]}</span>
      {r.changePercent > 0 ? '+' : ''}{r.changePercent.toFixed(2)}%
    </span>
  {/if}
{/snippet}

<style>
  .stock-card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .stock-card > .btn {
    align-self: flex-start;
  }
  p,
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .quiet,
  .sub {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .sub {
    font-size: var(--text-xs);
  }
  .row,
  .gain,
  .head,
  .more {
    border-radius: var(--radius-sm);
    text-align: left;
  }
  button.row:hover,
  button.gain:hover,
  button.head:hover {
    background: var(--bg-hover);
  }
  /* The hover reaches past the words, which stay on the card's own margin. */
  .row,
  .gain {
    width: calc(100% + var(--sp-4));
    margin: 0 calc(-1 * var(--sp-2));
    padding: var(--sp-1) var(--sp-2);
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: 48px;
  }
  .who {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .name,
  .who .sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .spark {
    flex: none;
  }
  .figures {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: flex-end;
    min-width: 5rem;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .price {
    font-weight: 600;
  }
  .row .name,
  .gain .name {
    font-weight: 500;
  }
  .more {
    align-self: flex-start;
    color: var(--accent);
    font-size: var(--text-sm);
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 var(--sp-3);
    width: 100%;
  }
  .head .name {
    flex: 1 1 100%;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .head .sub,
  .since {
    flex: 1 1 100%;
  }
  .big {
    color: var(--fg);
    font-size: var(--text-3xl);
    font-weight: 600;
    line-height: var(--leading-tight);
    letter-spacing: -0.02em;
    white-space: nowrap;
  }
  /* A tint towards the text colour, so the words stay readable in both themes. */
  .delta {
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .delta.up {
    color: color-mix(in oklab, var(--success) 75%, var(--fg));
  }
  .delta.down {
    color: color-mix(in oklab, var(--danger) 75%, var(--fg));
  }
  .delta.flat {
    color: var(--fg-subtle);
  }
  /* The line stands on the card's foot, however tall its neighbour makes it. */
  .stock-card > :global(.viz-bleed) {
    margin-top: auto;
  }
  .gain {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: var(--sp-1) var(--sp-2);
  }
  /* Losses grow left of the middle, gains right of it. */
  .track {
    position: relative;
    grid-column: 1 / -1;
    height: 10px;
    border-radius: var(--radius-pill);
  }
  .track::before {
    position: absolute;
    inset: -3px auto -3px 50%;
    width: 1px;
    background: var(--border-strong);
    content: '';
  }
  .bar {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 50%;
    border-radius: 0 var(--radius-pill) var(--radius-pill) 0;
  }
  .bar.up {
    --c: var(--success);
  }
  /* The same bar in a mirror, so that it is brightest where it has got to. */
  .bar.down {
    --c: var(--danger);
    transform: scaleX(-1);
    transform-origin: left;
  }
  :global([data-phone]) .sub {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .more {
    min-height: 40px;
  }
</style>
