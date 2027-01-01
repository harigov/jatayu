<script lang="ts">
  // Money → Stocks: what the shares owned are worth, every stock followed,
  // and the one opened beside the list -- or over it, where there is no room
  // for both.
  //
  // Prices need the person's own free key from the price provider; without
  // one this says what it is for and takes it.

  import { untrack } from 'svelte'
  import { api } from '../../lib/api'
  import { money } from '../../lib/money/money.svelte'
  import { formatMoney } from '../../lib/money/money'
  import { relativeTime } from '../../lib/format'
  import { openExternal } from '../../lib/shell/open-external'
  import { panels } from '../../lib/ui/panels.svelte'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import {
    ARROWS,
    PRICES_SIGNUP,
    SORT_LABELS,
    WINDOWS,
    changeWords,
    colorFor,
    direction,
    formatPrice,
    gainWords,
    heldRows,
    inputFrom,
    priceAge,
    sharesWords,
    shortDay,
    sortRows,
    titleOf,
    windowChange,
    type SortBy,
  } from '../../lib/money/stocks'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { stocks } from '../../lib/money/stocks.svelte'
  import type { Stock, StockRow } from '../../lib/types'
  import LineChart from '../ui/charts/LineChart.svelte'
  import Prop from '../ui/Prop.svelte'
  import Sparkline from '../ui/charts/Sparkline.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Loading from '../ui/Loading.svelte'
  import StockSheet from './StockSheet.svelte'
  import Segmented from '../ui/Segmented.svelte'

  void stocks.ensure()

  let sortBy = $state<SortBy>('value')
  let allDays = $state(365)
  let days = $state(90)
  let editing = $state(false)
  let removing = $state(false)
  let toggling = $state(false)
  let key = $state('')
  let savingKey = $state(false)
  let keyFailed = $state(false)

  const portfolio = $derived(stocks.portfolio)
  const rows = $derived(portfolio?.stocks ?? [])
  const sorted = $derived(sortRows(rows, sortBy))
  const currency = $derived(portfolio?.currency ?? '')
  const held = $derived(heldRows(rows, currency))
  const history = $derived(stocks.history[allDays])
  const open = $derived(stocks.row(money.stockOpen))
  const closes = $derived(open ? stocks.prices[`${open.stock.id}:${days}`] : undefined)
  const moved = $derived(closes ? windowChange(closes) : null)
  const counted = $derived(open ? money.accountById(open.stock.heldIn) : undefined)

  // Untracked: the reads write the state they look at.
  $effect(() => {
    const window = allDays
    if (held.length > 0) untrack(() => void stocks.ensureHistory(window))
  })
  $effect(() => {
    const id = open?.stock.id
    const window = days
    if (id) untrack(() => void stocks.ensurePrices(id, window))
  })

  // On a phone the stock is over the list, so back returns to the list.
  closesOnBack(
    () => phone.on && money.stockOpen !== null,
    () => money.openStock(null),
    { step: true },
  )

  async function saveKey() {
    const typed = key.trim()
    if (!typed || savingKey) return
    savingKey = true
    keyFailed = false
    const ok = await stocks.saveKey(typed)
    // Whatever the answer, the key does not stay in the field.
    key = ''
    keyFailed = !ok
    savingKey = false
  }

  async function setFollow(on: boolean) {
    if (!open) return
    toggling = true
    await stocks.save({ ...inputFrom(open.stock), followEarnings: on })
    toggling = false
  }

  /** Who the SEC is told is asking; `null` until read. */
  let secContact = $state<string | null>(null)
  void api
    .resultsContact()
    .then((stored) => (secContact = stored))
    .catch(() => {})

  async function remove() {
    const id = open?.stock.id
    removing = false
    if (id && (await stocks.remove(id))) money.openStock(null)
  }
</script>

<div
  class="stocks scroll"
  use:pullToRefresh={{
    refresh: () => stocks.updatePrices(),
    disabled: (stocks.portfolio?.stocks.length ?? 0) === 0,
  }}
>
  <div class="page page-column" class:split={!!open}>
    {#if stocks.error}<p class="error wide" role="alert">{stocks.error}</p>{/if}

    {#if stocks.setup && !stocks.setup.configured}
      <section class="page-card wide" aria-label="Prices key">
        <h2>Prices need a free key</h2>
        <p class="hint">
          Get daily prices with a free Twelve Data key. Only tickers and searches are sent to them,
          never what you own.
        </p>
        <button class="link" onclick={() => void openExternal(PRICES_SIGNUP)}>
          Get a free key <Icon name="link" size={13} />
        </button>
        <form
          class="key"
          onsubmit={(e) => {
            e.preventDefault()
            void saveKey()
          }}
        >
          <input
            class="field"
            type="password"
            bind:value={key}
            aria-label="Prices key"
            placeholder="Paste your key"
            autocomplete="new-password"
            spellcheck="false"
          />
          <button class="btn btn-primary" type="submit" disabled={savingKey || !key.trim()}>
            {savingKey ? 'Saving…' : 'Save key'}
          </button>
        </form>
        {#if keyFailed}<p class="error" role="alert">
            The key wasn’t saved. Check it and try again.
          </p>{/if}
      </section>
    {/if}

    {#if portfolio === null}
      {#if stocks.error}
        <button class="btn btn-outline start" onclick={() => void stocks.ensure()}>Try again</button
        >
      {:else}
        <Loading />
      {/if}
    {:else if rows.length === 0}
      <div class="wide">
        <EmptyState lead="No stocks yet." centred={false}>
          {#snippet note()}
            Follow a stock or fund to see its price. Add your shares to see what they’re worth.
          {/snippet}
          {#snippet action()}
            <!-- The title row's + is the filled one. -->
            <button class="btn btn-outline" onclick={() => money.addStock()}>Add a stock</button>
          {/snippet}
        </EmptyState>
      </div>
    {:else}
      {#if held.length > 0}
        <section class="page-card wide" aria-label="Your shares">
          <div class="head">
            <span class="big">{formatMoney(portfolio.value, currency)}</span>
            {@render delta(
              portfolio.gainToday,
              `${formatMoney(portfolio.gainToday, currency, { sign: true })} last day`,
            )}
            {#if portfolio.gain !== null}
              {@render delta(
                portfolio.gain,
                `${gainWords(portfolio.gain, portfolio.cost, currency)} since bought`,
              )}
            {/if}
            <span class="spacer"></span>
            {@render windows(allDays, (d) => (allDays = d), 'Portfolio window')}
          </div>
          {#if history === undefined}
            <Loading />
          {:else if history.length < 2}
            <p class="hint">The chart appears after a few days of prices.</p>
          {:else}
            <LineChart
              points={history}
              height={180}
              format={(v: number) => formatMoney(Math.round(v), currency)}
              baseline="fit"
              label="What your shares were worth"
            />
          {/if}
          {#if portfolio.otherCurrencies.length > 0}
            <p class="hint">
              Totals are in {currency}. {portfolio.otherCurrencies.join(', ')} isn’t included.
            </p>
          {/if}
        </section>
      {/if}

      <section class="page-card list" aria-label="Stocks">
        <Segmented
          value={sortBy}
          options={Object.entries(SORT_LABELS).map(([value, label]) => ({
            value: value as SortBy,
            label,
          }))}
          onchange={(value: SortBy) => (sortBy = value)}
          label="Sort by"
          class="sort"
        />
        <ul>
          {#each sorted as r (r.stock.id)}
            {@render item(r)}
          {/each}
        </ul>
      </section>

      {#if open}
        {@const s = open.stock}
        <section class="page-card detail" aria-label={titleOf(s)}>
          <div class="title">
            <div>
              <h2>{titleOf(s)}</h2>
              <p class="sub">{[s.symbol, s.exchange].filter(Boolean).join(' · ')}</p>
            </div>
            <IconButton
              icon="close"
              label="Back to the list"
              size="small"
              onclick={() => money.openStock(null)}
            />
          </div>

          <div class="head">
            <span class="big">
              {open.price === null ? '—' : formatPrice(open.price, s.currency)}
            </span>
            {#if open.change !== null}
              {@render delta(open.change, changeWords(open.change, open.changePercent, s.currency))}
            {/if}
          </div>
          {#if priceAge(open.day)}
            <p class="sub">
              {priceAge(open.day)}{open.fetchedAt
                ? `, checked ${relativeTime(open.fetchedAt)}`
                : ''}
            </p>
          {/if}
          {#if open.error}<p class="error">{open.error}</p>{/if}

          {@render windows(days, (d) => (days = d), 'Price window')}
          {#if closes === undefined}
            <Loading />
          {:else if closes.length < 2}
            <p class="hint">The chart appears after a few days of prices.</p>
          {:else}
            <LineChart
              points={closes.map((c) => ({ day: c.day, value: c.close }))}
              color={colorFor(s.id, rows)}
              height={180}
              format={(v: number) => formatPrice(v, s.currency)}
              baseline="fit"
              label="{titleOf(s)} price"
            />
            {#if moved}
              {@render delta(
                moved.change,
                `${changeWords(moved.change, moved.percent, s.currency)} over this period`,
              )}
            {/if}
          {/if}

          <div class="props">
            {#if open.yearHigh !== null && open.yearLow !== null}
              <Prop label="Year high"><span>{formatPrice(open.yearHigh, s.currency)}</span></Prop>
              <Prop label="Year low"><span>{formatPrice(open.yearLow, s.currency)}</span></Prop>
            {/if}
            {#if s.shares}
              <Prop label="You own"><span>{sharesWords(s.shares)}</span></Prop>
              {#if open.value !== null}
                <Prop label="Worth"><span>{formatMoney(open.value, s.currency)}</span></Prop>
              {/if}
              {#if s.cost != null}
                <Prop label="Paid"><span>{formatMoney(s.cost, s.currency)}</span></Prop>
              {/if}
              {#if open.gain !== null}
                <Prop label="Gain">
                  <span
                    >{@render delta(
                      open.gain,
                      gainWords(open.gain, s.cost ?? null, s.currency),
                    )}</span
                  >
                </Prop>
              {/if}
              {#if s.heldSince}
                <Prop label="Held since"><span>{shortDay(s.heldSince)}</span></Prop>
              {/if}
              {#if counted}
                <Prop label="Counted in"><span>{counted.name}</span></Prop>
              {/if}
            {/if}
            <Prop label="Tell me at">
              <span>
                {[
                  s.alertAbove != null ? `${formatPrice(s.alertAbove, s.currency)} or more` : '',
                  s.alertBelow != null ? `${formatPrice(s.alertBelow, s.currency)} or less` : '',
                ]
                  .filter(Boolean)
                  .join(', ') || 'Not set'}
              </span>
            </Prop>
          </div>

          <label class="check-row">
            <input
              type="checkbox"
              checked={s.followEarnings}
              disabled={toggling}
              onchange={(e) => void setFollow(e.currentTarget.checked)}
            />
            <span>
              <b>Follow results</b>
              <small>Quarterly results arrive in the Feed.</small>
            </span>
          </label>
          {#if s.followEarnings && secContact === ''}
            <button class="link" onclick={() => panels.openSettings('money')}>
              Add your email for the SEC
            </button>
          {/if}

          <div class="actions">
            <button class="btn btn-outline" onclick={() => (editing = true)}>Edit</button>
            <button class="btn btn-ghost-danger" onclick={() => (removing = true)}>Remove</button>
          </div>
        </section>
      {/if}
    {/if}
  </div>
</div>

{#if money.stockAdding}
  <StockSheet
    onclose={() => (money.stockAdding = false)}
    onsaved={(s: Stock) => money.openStock(s.id)}
  />
{:else if editing && open}
  <StockSheet stock={open.stock} onclose={() => (editing = false)} />
{/if}

{#if removing && open}
  <ConfirmDialog
    title="Remove {titleOf(open.stock)}?"
    detail={open.stock.shares
      ? `Your ${sharesWords(open.stock.shares)}, cost and price history are deleted.`
      : 'Its price history and price notifications are deleted.'}
    confirmLabel="Remove"
    onconfirm={() => void remove()}
    oncancel={() => (removing = false)}
  />
{/if}

{#snippet delta(amount: number, words: string)}
  <span class="delta {direction(amount)}">
    <span aria-hidden="true">{ARROWS[direction(amount)]}</span>
    {words}
  </span>
{/snippet}

{#snippet windows(value: number, pick: (days: number) => void, label: string)}
  <Segmented
    {value}
    options={WINDOWS.map((w) => ({ value: w.days, label: w.label, name: w.words }))}
    onchange={pick}
    {label}
    class="windows"
  />
{/snippet}

{#snippet item(r: StockRow)}
  <li>
    <button
      class="row"
      class:on={open?.stock.id === r.stock.id}
      aria-current={open?.stock.id === r.stock.id}
      onclick={() => money.openStock(r.stock.id)}
    >
      <span class="who">
        <span class="name">{titleOf(r.stock)}</span>
        <span class="sub">{[r.stock.symbol, priceAge(r.day)].filter(Boolean).join(' · ')}</span>
      </span>
      {#if r.spark.length > 1}
        <span class="spark">
          <Sparkline
            values={r.spark}
            color={colorFor(r.stock.id, rows)}
            width={72}
            height={24}
            label="{r.stock.symbol}, the last month"
          />
        </span>
      {/if}
      <span class="figures">
        <span>{r.price === null ? '—' : formatPrice(r.price, r.stock.currency)}</span>
        {#if r.change !== null && r.changePercent !== null}
          {@render delta(
            r.change,
            `${r.changePercent > 0 ? '+' : ''}${r.changePercent.toFixed(2)}%`,
          )}
        {/if}
      </span>
      <span class="worth">
        {#if r.value !== null}
          {formatMoney(r.value, r.stock.currency)}
          <span class="sub">{r.stock.shares ? sharesWords(r.stock.shares) : ''}</span>
        {/if}
      </span>
    </button>
  </li>
{/snippet}

<style>
  .stocks {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    background: var(--bg);
    container-type: inline-size;
  }
  .page {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-content: start;
    align-items: start;
  }
  .wide {
    grid-column: 1 / -1;
  }
  .page.split {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  }
  /* No room for both: the stock opened takes the list's place. */
  @container (max-width: 760px) {
    .page.split {
      grid-template-columns: minmax(0, 1fr);
    }
    .page.split > .list,
    .page.split > .wide {
      display: none;
    }
  }
  section {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  h2,
  p,
  ul {
    margin: 0;
  }
  h2 {
    font-size: var(--text-md);
    overflow-wrap: anywhere;
  }
  ul {
    padding: 0;
    list-style: none;
  }
  .hint,
  .sub {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .sub {
    font-size: var(--text-xs);
  }
  .link {
    display: inline-flex;
    align-self: flex-start;
    align-items: center;
    gap: var(--sp-1);
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .key {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .key .field {
    flex: 1 1 12rem;
    width: auto;
    min-width: 0;
  }
  .start {
    justify-self: start;
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--sp-1) var(--sp-3);
  }
  .spacer {
    flex: 1;
  }
  .big {
    font-size: var(--text-xl);
    font-weight: 600;
  }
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
  :global(.seg-group.sort),
  :global(.seg-group.windows) {
    align-self: flex-start;
  }
  li + li {
    border-top: 1px solid var(--border);
  }
  .list {
    container-type: inline-size;
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    width: 100%;
    min-height: 52px;
    padding: var(--sp-2);
    border-radius: var(--radius);
    text-align: left;
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .row.on {
    background: var(--bg-selected);
  }
  .who {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .name {
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .spark {
    flex: none;
  }
  .figures,
  .worth {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: flex-end;
    font-variant-numeric: tabular-nums;
  }
  .worth {
    min-width: 6.5rem;
  }
  /* A narrow list keeps the name, the price and the change. */
  @container (max-width: 440px) {
    .spark,
    .worth {
      display: none;
    }
  }
  .title {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-3);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }

  /* Already in a card: the facts need no second one. */
  :global([data-phone]) .detail .props {
    border: 0;
  }
  :global([data-phone]) .detail .props :global(.prop) {
    padding-inline: 0;
  }
  :global([data-phone]) .sub {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .title :global(.icon-button) {
    width: 44px;
    height: 44px;
  }
</style>
