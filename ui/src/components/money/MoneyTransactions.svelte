<script lang="ts">
  // The transactions list: one month, narrowed by account and category,
  // searched from the bar at the top of the window.
  //
  // Rows are calm and dense, because a month is a couple of hundred of them:
  // a heading for each day, then who it was, its category, the account when the
  // list is not already one account's, and the amount on the right in
  // tabular figures so the column reads down. A pending one says so; one left
  // out of reports is dimmed and its amount struck through.
  //
  // Picking works the way the mail list's does. A row's tick box (or
  // Ctrl/Cmd+click) ticks it; Shift+click ticks everything from the last one
  // ticked; and once anything is ticked, the filter bar gives way to what can
  // be done to all of them at once. A plain click opens the row in the rail.
  //
  // j and k step through the list, x ticks the open row, and Escape unticks
  // everything and then closes it: those are `shortcuts.svelte.ts`'s Money rows.
  //
  // Deleting asks first -- the store does the asking (`money.question`) --
  // and is offered only for what was imported or typed in.

  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { untrack } from 'svelte'
  import { money } from '../../lib/money/money.svelte'
  import { formatMoney, parseMoney, payeeName } from '../../lib/money/money'
  import { friendlyDate } from '../../lib/format'
  import { focusOnMount } from '../../lib/ui/focus'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { details, phone } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import type { ListBarSpec } from '../../lib/ui/list-bar'
  import { askByVoice } from '../../lib/ui/action-pane.svelte'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import type { MoneyCategoryId, NewTxn, Txn } from '../../lib/types'
  import DateField from '../ui/DateField.svelte'
  import DetailShell from '../ui/DetailShell.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import MoneyAmount from './MoneyAmount.svelte'
  import MoneyCategoryPicker from './MoneyCategoryPicker.svelte'
  import Loading from '../ui/Loading.svelte'
  import Sheet from '../ui/Sheet.svelte'
  import SwipeRow from '../ui/SwipeRow.svelte'
  import VirtualList from '../ui/VirtualList.svelte'

  /** The bar over the list, which `MoneyView` makes for every pane. */
  let { spec }: { spec: ListBarSpec } = $props()

  const rows = $derived(money.page?.txns ?? [])
  const picked = $derived(new Set(money.selected))
  /** The ticked rows that are in the loaded page -- what the bar can say anything about. */
  const pickedRows = $derived(rows.filter((t) => picked.has(t.id)))
  const allPicked = $derived(rows.length > 0 && pickedRows.length === rows.length)
  /** Only what was imported or typed in can be deleted; a bank's own rows come back on sync. */
  const deletable = $derived(pickedRows.length > 0 && pickedRows.every((t) => money.canDelete(t)))
  const allExcluded = $derived(pickedRows.length > 0 && pickedRows.every((t) => t.excluded))

  const narrowed = $derived(
    money.accountFilter !== null || money.categoryFilter !== null || money.query.trim() !== '',
  )
  const manualAccounts = $derived(money.visibleAccounts.filter((a) => !a.linkId))

  // ── Filters ─────────────────────────────────────────────────────────
  //
  // The account and category menus, and the chips for what is in force, are
  // the list bar's (`MoneyView`).

  function clearFilters() {
    if (money.query.trim() !== '') money.setQuery('')
    if (money.categoryFilter !== null) void money.setCategory(null)
    if (money.accountFilter !== null) void money.setAccount(null)
  }

  // ── Rows ────────────────────────────────────────────────────────────

  type Line = { id: string; day: string } | { id: string; txn: Txn }

  /** The rows as they are drawn: each day's under its name. */
  const lines = $derived.by(() => {
    const out: Line[] = []
    let day = ''
    for (const t of rows) {
      if (t.date !== day) {
        day = t.date
        out.push({ id: `day:${day}`, day })
      }
      out.push({ id: t.id, txn: t })
    }
    return out
  })

  const picking = $derived(money.selected.length > 0 || money.selecting)

  function clickRow(e: MouseEvent, t: Txn) {
    if (e.shiftKey) money.toggleSelect(t.id, true)
    else if (e.ctrlKey || e.metaKey) money.toggleSelect(t.id)
    // Once anything is ticked a tap ticks another, as in any list of things
    // to choose; with nothing ticked it opens the row over the list.
    else if (phone.on && picking) money.toggleSelect(t.id)
    else {
      money.open(money.openId === t.id ? null : t.id)
      if (money.openId !== null) details.open('money')
    }
  }

  /** Shift+click would otherwise also select the text of every row between. */
  function noTextRange(e: MouseEvent) {
    if (e.shiftKey) e.preventDefault()
  }

  function rowMenu(t: Txn): MenuItem[] {
    const ids = picked.has(t.id) && money.selected.length > 1 ? [...money.selected] : [t.id]
    const many = ids.length > 1
    return tidyMenu([
      !many && { label: 'Open', icon: 'eye', run: () => money.open(t.id) },
      {
        label: picked.has(t.id) ? 'Deselect' : 'Select',
        icon: 'tick',
        run: () => money.toggleSelect(t.id),
      },
      SEP,
      {
        label: t.excluded ? 'Include in reports' : 'Leave out of reports',
        icon: t.excluded ? 'eye' : 'hidden',
        hint: many ? String(ids.length) : undefined,
        run: () => void money.setExcluded(ids, !t.excluded),
      },
      !!t.category && {
        label: 'Remove category',
        icon: 'tag',
        hint: many ? String(ids.length) : undefined,
        run: () => void money.categorize(ids, null),
      },
      SEP,
      ids.every((id) => {
        const row = rows.find((r) => r.id === id)
        return !!row && money.canDelete(row)
      }) && {
        label: 'Delete…',
        icon: 'trash',
        danger: true,
        hint: many ? String(ids.length) : undefined,
        run: () => void money.deleteTxns(ids),
      },
    ])
  }

  // ── Many at once ────────────────────────────────────────────────────

  function categorizePicked(id: MoneyCategoryId | null) {
    return money.categorize([...money.selected], id)
  }

  function deletePicked() {
    const ids = pickedRows.filter((t) => money.canDelete(t)).map((t) => t.id)
    if (ids.length > 0) void money.deleteTxns(ids)
  }

  // ── The ticked ──────────────────────────────────────────────────────
  //
  // What can be done to the ticked is in the action pane, over the list
  // beside a pointer and floating at a phone's foot; its way back unticks
  // them. A phone's top bar says how many, and has the way back too.

  const categorizeItems = (): MenuItem[] => {
    const groups = new Map<string, MenuItem[]>()
    for (const c of money.activeCategories) {
      const heading = c.group.trim() || 'Other'
      const items = groups.get(heading) ?? []
      items.push({ label: c.name, run: () => void categorizePicked(c.id) })
      groups.set(heading, items)
    }
    return [
      { label: 'No category', run: () => void categorizePicked(null) },
      SEP,
      ...[...groups].map(([label, items]) => ({ label, items })),
    ]
  }

  const ticked = $derived<ActionPaneSpec>({
    selected: money.selected.length,
    back: phone.on
      ? undefined
      : { label: 'Clear selection', shortcut: 'money:untick', run: () => money.clearSelection() },
    main: { id: 'categorise', label: 'Categorize', icon: 'tag', menu: categorizeItems },
    voice: askByVoice(),
    actions: [
      {
        id: 'leave-out',
        label: allExcluded ? 'Include' : 'Leave out',
        icon: allExcluded ? 'eye' : 'hidden',
        run: () => void money.setExcluded([...money.selected], !allExcluded),
      },
      !allPicked && {
        id: 'tick-all',
        label: 'Select all',
        icon: 'tick',
        run: () => money.selectAll(),
      },
      deletable && {
        id: 'delete',
        label: 'Delete…',
        icon: 'trash',
        danger: true,
        run: deletePicked,
      },
    ],
  })

  inTopBar(() =>
    !picking
      ? null
      : {
          title:
            money.selected.length > 0 ? `${money.selected.length} selected` : 'Select transactions',
          back: { label: 'Transactions', run: () => money.clearSelection() },
        },
  )

  // ── A transaction typed in ──────────────────────────────────────────

  let newAccount = $state<string>('')
  let newDate = $state('')
  let newPayee = $state('')
  let newAmount = $state('')
  let newIncoming = $state(false)
  let newCategory = $state<MoneyCategoryId | null>(null)
  let newError = $state<string | null>(null)
  let saving = $state(false)

  function today(): string {
    const d = new Date()
    const pad = (n: number) => String(n).padStart(2, '0')
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
  }

  // The sheet is the store's to open -- the Add button, and `c` from the
  // shortcut table, both set `money.adding` -- so the form starts afresh
  // each time it does, wherever the asking came from.
  $effect(() => {
    if (!money.adding) return
    untrack(() => {
      const filtered = manualAccounts.find((a) => a.id === money.accountFilter)
      newAccount = filtered?.id ?? manualAccounts[0]?.id ?? ''
      newDate = today()
      newPayee = ''
      newAmount = ''
      newIncoming = false
      newCategory = null
      newError = null
    })
  })

  async function saveNew() {
    const account = money.accountById(newAccount)
    if (!account) {
      newError = 'Choose an account.'
      return
    }
    const parsed = parseMoney(newAmount, account.currency)
    if (parsed === null || parsed === 0) {
      newError = 'Enter the amount as a number, like 25.50.'
      return
    }
    if (!newPayee.trim()) {
      newError = 'Enter who it was.'
      return
    }
    const amount = newIncoming ? Math.abs(parsed) : -Math.abs(parsed)
    const txn: NewTxn = {
      accountId: account.id,
      date: newDate || today(),
      amount,
      payee: newPayee.trim(),
      category: newCategory,
    }
    saving = true
    const made = await money.addManual(txn)
    saving = false
    if (!made) {
      newError = 'The transaction couldn’t be saved. Try again.'
      return
    }
    money.closeAdd()
    money.open(made.id)
  }
</script>

<section class="list" class:picking style:--tint={money.accent}>
  <!-- A phone has this in its top bar: `MoneyView`. -->
  <ListBar {spec} />
  <DetailShell spec={money.selected.length > 0 && ticked} label="Actions for selected transactions">
    {#if money.loading && rows.length === 0}
      <Loading label="Loading transactions" centred />
    {:else if rows.length === 0}
      {#if narrowed}
        <EmptyState lead="Nothing matches.">
          {#snippet note()}{money.everyMonth
              ? 'No transactions match these filters.'
              : 'No transactions this month match these filters.'}{/snippet}
          {#snippet action()}
            <button class="btn" onclick={clearFilters}>Clear filters</button>
          {/snippet}
        </EmptyState>
      {:else}
        <EmptyState lead="Nothing this month.">
          {#snippet note()}
            No transactions this month. If you expected some, sync your banks.
          {/snippet}
          {#snippet action()}
            <button class="btn" onclick={() => void money.shiftMonth(-1)}>Previous month</button>
          {/snippet}
        </EmptyState>
      {/if}
    {:else}
      <!-- The scrolling parent `VirtualList` measures; see `StoryList`. -->
      <div
        class="scroll txn-rows"
        data-key-list
        use:pullToRefresh={{ refresh: () => money.syncNow() }}
      >
        <VirtualList
          items={lines}
          getKey={(line: Line) => line.id}
          selectedId={money.openId}
          onEndReached={() => void money.loadMore()}
        >
          {#snippet children(line: Line)}
            {#if 'txn' in line}
              {@render txnRow(line.txn)}
            {:else if 'day' in line}
              <h2 class="day">{friendlyDate(line.day)}</h2>
            {/if}
          {/snippet}
        </VirtualList>
        {#if money.page?.nextOffset != null}
          <button class="load-more" disabled={money.loading} onclick={() => void money.loadMore()}>
            {money.loading ? 'Loading…' : 'Load more'}
          </button>
        {/if}
      </div>
    {/if}
  </DetailShell>
</section>

{#snippet txnRow(t: Txn)}
  {@const isPicked = picked.has(t.id)}
  {@const category = money.categoryById(t.category)}
  {@const account = money.accountFilter ? null : money.accountById(t.accountId)}
  {@const name = payeeName(t)}
  <SwipeRow
    disabled={picking}
    toRight={() => [
      {
        label: 'Select',
        icon: 'tick',
        color: 'var(--accent)',
        run: () => money.toggleSelect(t.id),
      },
    ]}
    toLeft={() => [
      {
        label: t.excluded ? 'Include in reports' : 'Leave out of reports',
        icon: t.excluded ? 'eye' : 'hidden',
        color: 'var(--warning)',
        run: () => void money.setExcluded([t.id], !t.excluded),
      },
    ]}
  >
    <div
      class="row list-row"
      class:sel={money.openId === t.id}
      class:picked={isPicked}
      class:excluded={t.excluded}
    >
      <button
        class="tickbox"
        role="checkbox"
        aria-checked={isPicked}
        aria-label="Select {name}"
        onmousedown={noTextRange}
        onclick={(e) => money.toggleSelect(t.id, e.shiftKey)}
      >
        {#if isPicked}<Icon name="tick" size={12} weight={2.5} />{/if}
      </button>
      <button
        class="main"
        data-row={t.id}
        aria-current={money.openId === t.id ? 'true' : undefined}
        onmousedown={noTextRange}
        onclick={(e) => clickRow(e, t)}
        oncontextmenu={(e) => menu.show(e, rowMenu(t))}
      >
        <span class="who">
          <span class="payee">{name}</span>
          {#if t.pending}<span class="pending">Pending</span>{/if}
          {#if t.note}<span class="has-note" title={t.note}><Icon name="pencil" size={11} /></span
            >{/if}
        </span>
        {#if category}
          <span class="chip" title={category.name}>
            {#if category.color}<span class="dot" style:background={category.color}></span>{/if}
            <span class="chip-name">{category.name}</span>
          </span>
        {:else}
          <span class="chip none">
            <span class="chip-name">No category</span>
          </span>
        {/if}
        {#if account}<span class="acct" title={account.name}>{account.name}</span>{/if}
        <span class="amt">
          <MoneyAmount amount={t.amount} currency={t.currency} struck={t.excluded} />
        </span>
      </button>
    </div>
  </SwipeRow>
{/snippet}

{#if money.adding}
  <Sheet
    title="Add a transaction"
    sheetClass="spills"
    onclose={() => money.closeAdd()}
    onsubmit={() => {
      if (!saving) void saveNew()
    }}
  >
    <form
      id="new-txn"
      class="new"
      onsubmit={(e) => {
        e.preventDefault()
        void saveNew()
      }}
    >
      <label class="field-label" for="new-account">Account</label>
      <button
        type="button"
        id="new-account"
        class="field account-pick"
        aria-haspopup="menu"
        use:focusOnMount
        onclick={(e) =>
          menu.show(
            e,
            manualAccounts.map((a) => ({
              label: a.name,
              checked: a.id === newAccount,
              run: () => (newAccount = a.id),
            })),
          )}
      >
        <span>{money.accountById(newAccount)?.name ?? 'Choose an account'}</span>
        <Icon name="chevron" size={12} />
      </button>

      <div class="pair">
        <div>
          <label class="field-label" for="new-date">Date</label>
          <DateField
            id="new-date"
            value={newDate}
            onchange={(day: string) => (newDate = day)}
            required
          />
        </div>
        <div>
          <label class="field-label" for="new-amount">Amount</label>
          <input
            id="new-amount"
            class="field"
            inputmode="decimal"
            autocomplete="off"
            placeholder={formatMoney(
              0,
              money.accountById(newAccount)?.currency ?? money.mainCurrency,
            )}
            bind:value={newAmount}
          />
        </div>
      </div>

      <div class="direction" role="radiogroup" aria-label="Type">
        <label>
          <input
            type="radio"
            name="new-dir"
            checked={!newIncoming}
            onchange={() => (newIncoming = false)}
          />
          Money out
        </label>
        <label>
          <input
            type="radio"
            name="new-dir"
            checked={newIncoming}
            onchange={() => (newIncoming = true)}
          />
          Money in
        </label>
      </div>

      <label class="field-label" for="new-payee">Payee</label>
      <input id="new-payee" class="field" autocomplete="off" bind:value={newPayee} />

      <span class="field-label">Category</span>
      <MoneyCategoryPicker
        value={newCategory}
        onchange={(id: MoneyCategoryId | null) => (newCategory = id)}
        label="Category"
      />

      {#if newError}<p class="error">{newError}</p>{/if}
    </form>
    {#snippet footer()}
      <span class="spacer"></span>
      <button class="btn" onclick={() => money.closeAdd()}>Cancel</button>
      <button type="submit" form="new-txn" class="btn btn-primary" disabled={saving}>Add</button>
    {/snippet}
  </Sheet>
{/if}

<style>
  .list {
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .account-pick {
    display: flex;
    align-items: center;
    justify-content: space-between;
    text-align: left;
  }
  .account-pick :global(svg) {
    rotate: 90deg;
  }

  .txn-rows {
    flex: 1;
    min-height: 0;
    padding-bottom: var(--fab-clear);
  }
  /* Under the title, at the pane's own margin. */
  .day {
    margin: 0;
    padding: var(--sp-4) var(--sp-4) var(--sp-1);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .load-more {
    width: 100%;
    padding: var(--sp-3);
    text-align: center;
    color: var(--accent);
    font-size: var(--text-sm);
  }
  .load-more:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  /* ── Rows ───────────────────────────────────────────────────────── */

  /* The shared `.list-row` card; inside it, the tick box in the gutter and
     one button for the rest of the row. Two buttons side by side rather than
     a box inside a button, which is not allowed to hold one. */
  .row {
    display: flex;
    align-items: center;
    min-height: 40px;
  }
  .row.picked {
    background: var(--bg-selected);
  }
  .row.excluded .main {
    color: var(--fg-subtle);
  }

  .tickbox {
    flex: none;
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    margin-left: var(--sp-2);
    border: 1px solid var(--border-strong);
    border-radius: 4px;
    color: var(--fg-on-accent);
    opacity: 0;
    transition:
      opacity var(--fast) var(--ease),
      background var(--fast) var(--ease);
  }
  /* Out of the way until wanted: on the row under the pointer, on a ticked
     row, on every row once anything is ticked, and on keyboard focus. */
  .row:hover .tickbox,
  .row.picked .tickbox,
  .tickbox:focus-visible,
  .list.picking .tickbox {
    opacity: 1;
  }
  .row.picked .tickbox {
    background: var(--accent);
    border-color: var(--accent);
  }

  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) var(--sp-2) var(--sp-2) var(--sp-3);
    text-align: left;
    color: var(--fg);
    font-size: var(--text-base);
  }
  .who {
    flex: 1 1 0;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .payee {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pending {
    flex: none;
    font-size: var(--text-xs);
    font-weight: 500;
    color: var(--fg-muted);
  }
  .has-note {
    flex: none;
    display: grid;
    place-items: center;
    color: var(--fg-faint);
  }

  /* A dot and the category's name: what the row is, not a thing to press. */
  .chip {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 150px;
    font-size: var(--text-xs);
    color: var(--fg-muted);
  }
  .chip.none {
    color: var(--fg-subtle);
  }
  .chip-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .acct {
    flex: none;
    max-width: 220px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .amt {
    flex: none;
    min-width: 6.5em;
    text-align: right;
  }

  /* A narrow pane keeps the payee, the category and the amount; the account
     can be read in the rail. */
  @container (max-width: 640px) {
    .acct {
      display: none;
    }
  }
  .list {
    container-type: inline-size;
  }

  /* ── Typing one in ─────────────────────────────────────────────── */

  .new {
    display: flex;
    flex-direction: column;
  }
  .new .field-label {
    margin-top: var(--sp-3);
  }
  .new > .field-label:first-child {
    margin-top: 0;
  }
  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-2);
  }
  .direction {
    display: flex;
    gap: var(--sp-4);
    margin-top: var(--sp-3);
  }
  .direction label {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-muted);
    cursor: pointer;
  }
  .error {
    margin-top: var(--sp-3);
  }

  /* ── A phone ──────────────────────────────────────────────────────────
     A row is two lines: who it was, with the amount at the far end, and
     under that the category. The box that ticks it is a finger's size, and is
     there only while picking. */
  :global([data-phone]) .list:not(.picking) .tickbox {
    display: none;
  }
  :global([data-phone]) .row {
    min-height: 64px;
  }
  :global([data-phone]) .tickbox {
    position: relative;
    width: 44px;
    height: 44px;
    margin: 0 0 0 var(--sp-1);
    border: 0;
    background: none;
    opacity: 1;
  }
  :global([data-phone]) .tickbox::before {
    content: '';
    position: absolute;
    inset: 12px;
    border: 1.5px solid var(--border-strong);
    border-radius: 6px;
    transition: background var(--fast) var(--ease);
  }
  /* The box is the ::before's; the button's own fill (a ticked row's) is not
     drawn, or a finger-sized square would be filled. */
  :global([data-phone]) .row.picked .tickbox {
    background: none;
    border-color: transparent;
  }
  :global([data-phone]) .row.picked .tickbox::before {
    border-color: var(--accent);
    background: var(--accent);
  }
  :global([data-phone]) .tickbox :global(svg) {
    position: relative;
  }

  :global([data-phone]) .main {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    grid-template-areas:
      'who  amt'
      'chip amt';
    align-items: center;
    gap: 2px var(--sp-3);
    padding: var(--sp-2);
  }
  :global([data-phone]) .who {
    grid-area: who;
    font-weight: 500;
  }
  :global([data-phone]) .chip {
    grid-area: chip;
    justify-self: start;
    max-width: 100%;
    min-width: 0;
    font-size: var(--text-sm);
  }
  :global([data-phone]) .acct {
    display: none;
  }
  :global([data-phone]) .pending {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .amt {
    grid-area: amt;
    min-width: 0;
    align-self: center;
    font-weight: 500;
  }
  :global([data-phone]) .load-more {
    min-height: 48px;
  }

  /* The typing-in sheet: a column, the pair of fields kept side by side. */
  :global([data-phone]) .direction label {
    min-height: 44px;
  }
</style>
