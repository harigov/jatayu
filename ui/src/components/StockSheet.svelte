<script lang="ts">
  // Adding a stock, or changing one: which it is, and -- all of it optional
  // -- what is owned, when to say something, and whether to bring its results
  // into the Feed.
  //
  // What is typed is read as digits (`lib/stocks.ts`), never through a float.

  import { onDestroy, untrack } from 'svelte'
  import { focusOnMount } from '../lib/focus'
  import { money } from '../lib/money.svelte'
  import { formatMoney, minorExponent, parseMoney, plainMoney } from '../lib/money'
  import {
    PRICE_PLACES,
    SHARES_PLACES,
    costFromEach,
    eachFromCost,
    formatPrice,
    inputFrom,
    parseScaled,
    plainScaled,
    tickerOf,
    titleOf,
  } from '../lib/stocks'
  import { stocks } from '../lib/stocks.svelte'
  import { todayIso } from '../lib/time'
  import type { Stock, StockInput, SymbolMatch } from '../lib/types'
  import Sheet from './Sheet.svelte'

  interface Props {
    /** The one being changed; absent for a new one. */
    stock?: Stock | null
    onclose: () => void
    onsaved?: (stock: Stock) => void
  }

  const { stock = null, onclose, onsaved }: Props = $props()

  const SEARCH_WAIT = 300
  const PAID_AS: { value: 'total' | 'each'; label: string }[] = [
    { value: 'total', label: 'Paid altogether' },
    { value: 'each', label: 'Paid a share' },
  ]

  // Read once: the list is re-read under an open sheet, and what somebody has
  // typed must not be put back.
  const from = untrack(() => (stock ? inputFrom(stock) : null))

  let chosen = $state<{ symbol: string; exchange: string; name: string; currency: string } | null>(
    from
      ? {
          symbol: from.symbol,
          exchange: from.exchange ?? '',
          name: from.name ?? '',
          currency: from.currency ?? '',
        }
      : null,
  )
  let query = $state('')
  let matches = $state.raw<SymbolMatch[]>([])
  let searching = $state(false)
  let asked = 0
  let timer: ReturnType<typeof setTimeout> | null = null

  let shares = $state(from?.shares ? plainScaled(from.shares, SHARES_PLACES) : '')
  let paidAs = $state<'total' | 'each'>('total')
  let paid = $state(from?.cost != null ? plainMoney(from.cost, from.currency ?? '') : '')
  let heldSince = $state(from?.heldSince ?? '')
  let heldIn = $state(from?.heldIn ?? '')
  let above = $state(from?.alertAbove != null ? plainScaled(from.alertAbove, PRICE_PLACES, 2) : '')
  let below = $state(from?.alertBelow != null ? plainScaled(from.alertBelow, PRICE_PLACES, 2) : '')
  let follow = $state(from?.followEarnings ?? false)
  let typedCurrency = $state(money.mainCurrency)
  let saving = $state(false)
  let error = $state<string | null>(null)

  /** A ticker typed rather than found has no currency until its first price. */
  const currency = $derived(chosen?.currency || typedCurrency.trim().toUpperCase())
  const typed = $derived(tickerOf(query))
  const accounts = $derived(money.accounts.filter((a) => !a.hidden || a.id === heldIn))

  const owned = $derived(parseScaled(shares, SHARES_PLACES))

  /** The other way of saying what was paid, so a slip of a place shows. */
  const paidHint = $derived.by(() => {
    if (!owned || !paid.trim()) return ''
    if (paidAs === 'total') {
      const total = parseMoney(paid, currency)
      if (total === null || total <= 0) return ''
      return `That is ${formatPrice(eachFromCost(total, owned, currency), currency)} a share.`
    }
    const each = parseScaled(paid, PRICE_PLACES)
    if (!each) return ''
    return `That is ${formatMoney(costFromEach(owned, each, currency), currency)} altogether.`
  })

  function typing() {
    if (timer) clearTimeout(timer)
    const q = query.trim()
    const mine = ++asked
    if (!q) {
      matches = []
      searching = false
      return
    }
    searching = true
    timer = setTimeout(async () => {
      const found = await stocks.search(q)
      // Typed on since: this answers a question nobody is asking now.
      if (mine !== asked) return
      matches = found
      searching = false
    }, SEARCH_WAIT)
  }

  onDestroy(() => {
    asked += 1
    if (timer) clearTimeout(timer)
  })

  function pick(m: { symbol: string; exchange: string; name: string; currency: string }) {
    chosen = { symbol: m.symbol, exchange: m.exchange, name: m.name, currency: m.currency }
    error = null
  }

  function pickTyped() {
    if (typed) pick({ symbol: typed, exchange: '', name: '', currency: '' })
  }

  /** What to send, or the sentence about what is wrong with it. */
  function read(): StockInput | string {
    if (!chosen) return 'Choose a stock first.'
    let count: number | null = null
    if (shares.trim()) {
      count = parseScaled(shares, SHARES_PLACES)
      if (count === null) return 'Shares are a number with up to six decimal places.'
      if (count === 0) count = null
    }
    let cost: number | null = null
    if (paid.trim() && count !== null) {
      if (!/^[A-Z]{3}$/.test(currency)) return 'The currency is a three-letter code, like USD.'
      if (paidAs === 'total') {
        cost = parseMoney(paid, currency)
      } else {
        const each = parseScaled(paid, PRICE_PLACES)
        cost = each === null ? null : costFromEach(count, each, currency)
      }
      if (cost === null || cost <= 0 || !Number.isSafeInteger(cost)) {
        return minorExponent(currency) === 0
          ? 'What you paid is a whole number above zero.'
          : 'What you paid is an amount above zero.'
      }
    } else if (paid.trim()) {
      return 'Say how many shares you paid that for.'
    }
    const alerts: (number | null)[] = []
    for (const text of [above, below]) {
      if (!text.trim()) {
        alerts.push(null)
        continue
      }
      const price = parseScaled(text, PRICE_PLACES)
      if (!price) return 'An alert is a price above zero, with up to four decimal places.'
      alerts.push(price)
    }
    const [alertAbove = null, alertBelow = null] = alerts
    if (alertAbove !== null && alertBelow !== null && alertAbove <= alertBelow) {
      return 'The price to rise to has to be above the price to fall to.'
    }
    return {
      id: from?.id ?? null,
      symbol: chosen.symbol,
      exchange: chosen.exchange,
      name: chosen.name,
      currency: chosen.currency || (cost !== null ? currency : ''),
      shares: count,
      cost,
      heldSince: count !== null && heldSince ? heldSince : null,
      heldIn: count !== null && heldIn ? heldIn : null,
      alertAbove,
      alertBelow,
      followEarnings: follow,
    }
  }

  async function save() {
    if (saving) return
    const input = read()
    if (typeof input === 'string') {
      error = input
      return
    }
    saving = true
    error = null
    const saved = await stocks.save(input)
    saving = false
    if (!saved) {
      error = stocks.error ?? 'It could not be saved.'
      return
    }
    onsaved?.(saved)
    onclose()
  }

  const title = $derived(stock ? `Change ${titleOf(stock)}` : 'Add a stock')
</script>

<Sheet label={title} sheetClass="stock-sheet" {onclose}>
  <div class="sheet-scroll">
    <h2>{title}</h2>

    {#if !chosen}
      <form
        onsubmit={(e) => {
          e.preventDefault()
          if (matches[0]) pick(matches[0])
          else pickTyped()
        }}
      >
        <label class="field-label" for="stock-search">Company, fund or ticker</label>
        <input
          id="stock-search"
          class="field"
          bind:value={query}
          oninput={typing}
          placeholder="Apple, or AAPL"
          autocomplete="off"
          spellcheck="false"
          use:focusOnMount
        />
      </form>
      <p class="hint" role="status">
        {#if searching}
          Searching…
        {:else if query.trim() && matches.length === 0}
          Nothing found. You can still use a ticker you know.
        {/if}
      </p>
      <ul class="matches">
        {#each matches as m (`${m.symbol}:${m.exchange}`)}
          <li>
            <button type="button" onclick={() => pick(m)}>
              <b>{m.symbol}</b>
              <span class="name">{m.name}</span>
              <span class="where"
                >{[m.exchangeName || m.exchange, m.currency].filter(Boolean).join(' · ')}</span
              >
            </button>
          </li>
        {/each}
      </ul>
      {#if typed}
        <button type="button" class="btn btn-sm btn-outline" onclick={pickTyped}>
          Use “{typed}” as the ticker
        </button>
      {/if}
      <div class="sheet-row">
        <span class="spacer"></span>
        <button type="button" class="btn" onclick={onclose}>Cancel</button>
      </div>
    {:else}
      <form
        class="form"
        onsubmit={(e) => {
          e.preventDefault()
          void save()
        }}
      >
        <div class="picked">
          <span>
            <b>{chosen.symbol}</b>
            {chosen.name}
          </span>
          {#if !from}
            <button type="button" class="btn btn-sm btn-outline" onclick={() => (chosen = null)}>
              Change
            </button>
          {/if}
        </div>

        <fieldset>
          <legend>What you own</legend>
          <p class="hint">Leave empty to only follow its price.</p>
          <label>
            <span class="field-label">Shares</span>
            <input class="field" bind:value={shares} inputmode="decimal" autocomplete="off" />
          </label>
          <div class="seg-group" role="radiogroup" aria-label="What you paid is">
            {#each PAID_AS as { value, label } (value)}
              <button
                type="button"
                class="seg-opt"
                class:on={paidAs === value}
                role="radio"
                aria-checked={paidAs === value}
                onclick={() => {
                  // A figure typed for the one is not the other.
                  if (paidAs !== value) paid = ''
                  paidAs = value
                }}>{label}</button
              >
            {/each}
          </div>
          <label>
            <span class="field-label">
              {paidAs === 'total' ? 'What they cost altogether' : 'What one share cost'}
            </span>
            <input class="field" bind:value={paid} inputmode="decimal" autocomplete="off" />
          </label>
          {#if paidHint}<p class="hint">{paidHint}</p>{/if}
          {#if !chosen.currency}
            <label>
              <span class="field-label">The stock’s currency</span>
              <input class="field" bind:value={typedCurrency} maxlength="3" autocomplete="off" />
            </label>
          {/if}
          <label>
            <span class="field-label">Held since</span>
            <input class="field" type="date" bind:value={heldSince} max={todayIso()} />
          </label>
          <label>
            <span class="field-label">Already counted in</span>
            <select class="field" bind:value={heldIn}>
              <option value="">No account</option>
              {#each accounts as a (a.id)}
                <option value={a.id}>{a.name}{a.mask ? ` ··${a.mask}` : ''}</option>
              {/each}
            </select>
          </label>
          <p class="hint">
            Pick the account whose balance already includes these shares, so your net worth does not
            count them twice.
          </p>
        </fieldset>

        <fieldset>
          <legend>Tell me when the price</legend>
          <label>
            <span class="field-label">Rises to</span>
            <input class="field" bind:value={above} inputmode="decimal" autocomplete="off" />
          </label>
          <label>
            <span class="field-label">Falls to</span>
            <input class="field" bind:value={below} inputmode="decimal" autocomplete="off" />
          </label>
        </fieldset>

        <label class="check-row">
          <input type="checkbox" bind:checked={follow} />
          <span>
            <b>Follow results</b>
            <small>Quarterly results arrive in the Feed, for companies that file in the US.</small>
          </span>
        </label>

        {#if error}<p class="error" role="alert">{error}</p>{/if}
        <div class="sheet-row">
          <span class="spacer"></span>
          <button type="button" class="btn" onclick={onclose}>Cancel</button>
          <button type="submit" class="btn btn-primary" disabled={saving}>
            {saving ? 'Saving…' : from ? 'Save' : 'Add'}
          </button>
        </div>
      </form>
    {/if}
  </div>
</Sheet>

<style>
  :global(:root:not([data-phone]) .sheet.stock-sheet) {
    top: 8%;
    max-height: 84vh;
  }
  h2 {
    margin: 0 0 var(--sp-3);
    font-size: var(--text-md);
  }
  .form,
  fieldset {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  fieldset {
    margin: 0;
    padding: 0;
    border: 0;
  }
  legend {
    margin-bottom: var(--sp-2);
    padding: 0;
    font-weight: 600;
  }
  .hint {
    margin: 0;
  }
  .matches {
    margin: var(--sp-2) 0;
    padding: 0;
    list-style: none;
  }
  .matches button {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 var(--sp-2);
    width: 100%;
    min-height: 40px;
    padding: var(--sp-2);
    border-radius: var(--radius-sm);
    text-align: left;
  }
  .matches button:hover,
  .matches button:focus-visible {
    background: var(--bg-hover);
  }
  .name,
  .picked span {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .where {
    flex: 1 1 100%;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .picked {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
  }
</style>
