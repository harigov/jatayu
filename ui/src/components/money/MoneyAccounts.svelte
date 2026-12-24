<script lang="ts">
  // Where accounts come from: the banks connected through Plaid, and the
  // accounts kept by hand and filled from a bank's export.
  //
  // A bank is one sign-in (Plaid calls it an Item) with one or more accounts
  // under it. Its card says when it last synced, or what went wrong, or that
  // the bank wants the person to sign in again -- in which case nothing syncs
  // until they do, and the button to do it is on the card. Disconnecting
  // comes in two kinds, side by side in the bank's menu: keep the history as
  // accounts kept by hand, or let it go with the connection. Either way the
  // store asks before it does anything, saying exactly what will go.
  //
  // An account can be hidden: it stays synced and in the vault, and leaves
  // the sidebar, the list and net worth. That is how a closed card or a
  // child's account stops being in the way without its history being lost.

  import { money } from '../../lib/money/money.svelte'
  import { formatMoney, isLiability } from '../../lib/money/money'
  import { relativeTime } from '../../lib/format'
  import { focusOnMount } from '../../lib/ui/focus'
  import { phone } from '../../lib/phone/phone.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { alsoInTopBar } from '../../lib/ui/topbar.svelte'
  import type { AccountKind, BankAccount, BankAccountId, LinkSummary } from '../../lib/types'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import MoneyAmount from './MoneyAmount.svelte'
  import MoneyConnect from './MoneyConnect.svelte'
  import MoneyImport from './MoneyImport.svelte'

  const KIND_LABELS: Record<AccountKind, string> = {
    cash: 'Checking or savings',
    credit: 'Credit card',
    loan: 'Loan',
    investment: 'Investment',
    other: 'Other',
  }

  const keysMissing = $derived(money.plaid !== null && !money.plaid.configured)
  const manual = $derived(money.accounts.filter((a) => !a.linkId))
  const nothing = $derived(money.links.length === 0 && money.accounts.length === 0)

  function accountsOf(s: LinkSummary): BankAccount[] {
    return money.accounts.filter((a) => a.linkId === s.link.id)
  }

  // What a sync found is the store's `note`, which `MoneyView` shows under
  // whichever pane is open.

  function connect() {
    void money.connectBank()
  }

  // ── Renaming in place ──────────────────────────────────────────────

  /** `link:<id>` or `account:<id>` while its name is being edited. */
  let renaming = $state<string | null>(null)
  let draftName = $state('')

  function startRename(key: string, name: string) {
    renaming = key
    draftName = name
  }

  async function finishRename(save: () => Promise<void>) {
    if (renaming === null) return
    renaming = null
    await save()
  }

  function renameKeys(e: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    if (e.key === 'Enter') {
      e.preventDefault()
      e.currentTarget.blur()
    } else if (e.key === 'Escape') {
      e.preventDefault()
      e.stopPropagation()
      renaming = null
    }
  }

  async function renameLink(s: LinkSummary) {
    const name = draftName.trim()
    if (!name || name === s.link.name) return
    await money.saveLink({ ...$state.snapshot(s.link), name })
  }

  async function renameAccount(a: BankAccount) {
    const name = draftName.trim()
    if (!name || name === a.name) return
    await money.saveAccount({ ...$state.snapshot(a), name })
  }

  /** The rarer things to do to a bank, behind its "more" button and a right-click. */
  function linkMenu(s: LinkSummary): MenuItem[] {
    const link = s.link
    return tidyMenu([
      s.needsLogin && {
        label: 'Sign in again',
        icon: 'lock',
        run: () => void money.connectBank(link.id),
      },
      !s.needsLogin &&
        !link.paused && {
          label: 'Sync now',
          icon: 'refresh',
          run: () => void money.syncNow(link.id),
        },
      SEP,
      { label: 'Rename', icon: 'pencil', run: () => startRename(`link:${link.id}`, link.name) },
      {
        label: link.paused ? 'Resume syncing' : 'Pause syncing',
        icon: link.paused ? 'play' : 'stop',
        run: () => void money.saveLink({ ...$state.snapshot(link), paused: !link.paused }),
      },
      SEP,
      // The two kinds of disconnecting, each asked about by the store with
      // what it will do spelt out.
      {
        label: 'Disconnect, keep history…',
        icon: 'close',
        run: () => void money.disconnect(link.id, true),
      },
      {
        label: 'Disconnect, delete history…',
        icon: 'trash',
        danger: true,
        run: () => void money.disconnect(link.id, false),
      },
    ])
  }

  /** What an account's row does: a right-click, and on a phone its one button,
   *  where four in a row took a line of their own under every account. */
  function accountMenu(a: BankAccount): MenuItem[] {
    return tidyMenu([
      { label: 'Rename', icon: 'pencil', run: () => startRename(`account:${a.id}`, a.name) },
      {
        label: a.hidden ? 'Show account' : 'Hide account',
        icon: a.hidden ? 'eye' : 'hidden',
        run: () => void money.saveAccount({ ...$state.snapshot(a), hidden: !a.hidden }),
      },
      !a.linkId && { label: 'Import a statement…', icon: 'upload', run: () => openImport(a.id) },
      SEP,
      !a.linkId && {
        label: 'Delete…',
        icon: 'trash',
        danger: true,
        run: () => void money.deleteAccount(a.id),
      },
    ])
  }

  // ── A new manual account ───────────────────────────────────────────

  let creating = $state(false)
  let newName = $state('')
  let newKind = $state<AccountKind>('cash')
  let newCurrency = $state('')
  let createError = $state<string | null>(null)

  function startCreate() {
    creating = true
    newName = ''
    newKind = 'cash'
    newCurrency = money.mainCurrency
    createError = null
  }

  async function create() {
    const name = newName.trim()
    const currency = newCurrency.trim().toUpperCase()
    if (!name) {
      createError = 'Give the account a name.'
      return
    }
    if (!/^[A-Z]{3}$/.test(currency)) {
      createError = 'Use a three-letter currency code, like USD or EUR.'
      return
    }
    const made = await money.createManualAccount(name, newKind, currency)
    if (!made) {
      createError = 'The account couldn’t be added. Try again.'
      return
    }
    creating = false
  }

  // ── Importing ──────────────────────────────────────────────────────

  let importing = $state(false)
  let importInto = $state<BankAccountId | null>(null)

  // What this pane adds to its page's bar: see `MoneyView`.
  alsoInTopBar(() => [
    !keysMissing && {
      id: 'connect',
      label: 'Connect a bank',
      icon: 'plus',
      primary: true,
      disabled: money.linking !== null,
      run: connect,
    },
    { id: 'new-account', label: 'New account', icon: 'wallet', run: startCreate },
    { id: 'import', label: 'Import a statement', icon: 'upload', run: () => openImport() },
  ])

  function openImport(id: BankAccountId | null = null) {
    importInto = id
    importing = true
  }
</script>

<div class="accounts scroll">
  <div class="page page-column">
    <MoneyConnect inline />

    {#if nothing && !creating}
      <EmptyState lead="No accounts yet" centred={false}>
        {#snippet note()}
          Connect a bank and its transactions arrive on their own, or add an account by hand.
        {/snippet}
      </EmptyState>
    {/if}

    {#each money.links as s (s.link.id)}
      {@const link = s.link}
      {@const linkKey = `link:${link.id}`}
      <section
        class="card page-card"
        class:paused={link.paused}
        aria-label={link.name}
        oncontextmenu={(e) => menu.show(e, linkMenu(s))}
      >
        <div class="card-head">
          <span class="bank-mark" aria-hidden="true"><Icon name="landmark" size={16} /></span>
          <div class="titles">
            {#if renaming === linkKey}
              <input
                class="rename"
                bind:value={draftName}
                aria-label="Name of this bank"
                autocomplete="off"
                onkeydown={renameKeys}
                onblur={() => void finishRename(() => renameLink(s))}
                use:focusOnMount
              />
            {:else}
              <span class="name">{link.name}</span>
            {/if}
            <span class="status" class:bad={s.needsLogin || !!s.lastError}>
              {#if s.needsLogin}
                <Icon name="alert" size={13} />
                <span>Your bank wants you to sign in again. Nothing syncs until you do.</span>
              {:else if s.lastError}
                <Icon name="alert" size={13} />
                <span>Couldn’t sync: {s.lastError}</span>
              {:else if link.paused}
                Paused. Nothing syncs until you resume.
              {:else if s.lastOk}
                Last synced {relativeTime(s.lastOk)}.{#if s.nextAt}&#32;Next sync {relativeTime(
                    s.nextAt,
                  )}.{/if}
              {:else}
                Not synced yet.
              {/if}
            </span>
          </div>
          <div class="card-actions">
            {#if s.needsLogin}
              <button
                class="btn btn-sm btn-outline"
                disabled={money.linking !== null}
                onclick={() => void money.connectBank(link.id)}
              >
                Sign in again
              </button>
            {:else}
              <button
                class="btn btn-sm btn-outline"
                disabled={money.syncing || link.paused}
                onclick={() => void money.syncNow(link.id)}
              >
                Sync now
              </button>
            {/if}
            <IconButton
              icon="more"
              label="More for {link.name}"
              size="small"
              menu
              onclick={(e: MouseEvent) => menu.show(e, linkMenu(s))}
            />
          </div>
        </div>

        <ul class="accts">
          {#each accountsOf(s) as a (a.id)}
            {@render accountRow(a)}
          {:else}
            <li class="empty-accts">This bank sent no accounts. Try Sync now.</li>
          {/each}
        </ul>
      </section>
    {/each}

    {#if manual.length > 0 || creating}
      <section class="card page-card" aria-label="Added by hand">
        <div class="card-head">
          <span class="bank-mark" aria-hidden="true"><Icon name="pencil" size={16} /></span>
          <div class="titles">
            <span class="name">Added by hand</span>
            <span class="status"
              >You fill these by importing statements or typing transactions.</span
            >
          </div>
        </div>

        <ul class="accts">
          {#each manual as a (a.id)}
            {@render accountRow(a)}
          {/each}
        </ul>

        {#if creating}
          <form
            class="create"
            onsubmit={(e) => {
              e.preventDefault()
              void create()
            }}
          >
            <input
              class="field"
              bind:value={newName}
              placeholder="Account name"
              aria-label="Account name"
              autocomplete="off"
              use:focusOnMount
            />
            <select class="field" bind:value={newKind} aria-label="Kind of account">
              {#each Object.entries(KIND_LABELS) as [value, label] (value)}
                <option {value}>{label}</option>
              {/each}
            </select>
            <input
              class="field currency"
              bind:value={newCurrency}
              maxlength="3"
              aria-label="Currency"
              autocomplete="off"
              spellcheck="false"
            />
            <button type="submit" class="btn btn-primary">Add</button>
            <button type="button" class="btn" onclick={() => (creating = false)}>Cancel</button>
          </form>
          {#if createError}<p class="error">{createError}</p>{/if}
        {/if}
      </section>
    {/if}
  </div>
</div>

{#snippet accountRow(a: BankAccount)}
  {@const key = `account:${a.id}`}
  {@const owed = isLiability(a.kind)}
  <li
    class="acct"
    class:is-hidden={a.hidden}
    oncontextmenu={(e) => renaming !== key && menu.show(e, accountMenu(a))}
  >
    <div class="acct-main">
      {#if renaming === key}
        <input
          class="rename"
          bind:value={draftName}
          aria-label="Name of this account"
          autocomplete="off"
          onkeydown={renameKeys}
          onblur={() => void finishRename(() => renameAccount(a))}
          use:focusOnMount
        />
      {:else}
        <button
          class="acct-name"
          title="Show transactions"
          onclick={() => {
            money.setView('transactions')
            void money.setAccount(a.id)
          }}
        >
          {a.name}
        </button>
      {/if}
      <span class="acct-meta">
        {KIND_LABELS[a.kind]}{a.subtype &&
        !KIND_LABELS[a.kind].toLowerCase().includes(a.subtype.toLowerCase())
          ? ` · ${a.subtype}`
          : ''}{a.mask ? ` · ··${a.mask}` : ''}{a.hidden
          ? ' · hidden from lists and net worth'
          : ''}
      </span>
    </div>
    <div class="acct-balance">
      {#if a.balance != null}
        <MoneyAmount amount={owed ? -a.balance : a.balance} currency={a.currency} tone={false} />
        <span class="acct-sub">
          {#if owed}
            owed{#if a.limit != null}&nbsp;· {formatMoney(a.limit, a.currency)} limit{/if}
          {:else if a.available != null && a.available !== a.balance}
            {formatMoney(a.available, a.currency)} available
          {/if}
        </span>
      {:else}
        <span class="acct-sub">No balance yet</span>
      {/if}
    </div>
    <div class="acct-actions">
      {#if phone.on}
        <IconButton
          icon="more"
          label="Actions for {a.name}"
          size="small"
          menu
          onclick={(e: MouseEvent) => menu.show(e, accountMenu(a))}
        />
      {:else}
        <IconButton
          icon={a.hidden ? 'hidden' : 'eye'}
          label={a.hidden ? `Show ${a.name}` : `Hide ${a.name}`}
          size="small"
          on={a.hidden}
          onclick={() => void money.saveAccount({ ...$state.snapshot(a), hidden: !a.hidden })}
        />
        <IconButton
          icon="pencil"
          label="Rename {a.name}"
          size="small"
          onclick={() => startRename(key, a.name)}
        />
        {#if !a.linkId}
          <IconButton
            icon="upload"
            label="Import into {a.name}"
            size="small"
            onclick={() => openImport(a.id)}
          />
          <IconButton
            icon="trash"
            label="Delete {a.name}"
            size="small"
            danger
            onclick={() => void money.deleteAccount(a.id)}
          />
        {/if}
      {/if}
    </div>
  </li>
{/snippet}

{#if importing}
  <MoneyImport accountId={importInto} onclose={() => (importing = false)} />
{/if}

<style>
  .accounts {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .page {
    gap: var(--sp-4);
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .card.paused .name {
    color: var(--fg-subtle);
  }
  .card-head {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
  }
  .bank-mark {
    flex: none;
    display: grid;
    place-items: center;
    width: 16px;
    height: 20px;
    color: var(--fg-subtle);
  }
  .titles {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name {
    font-size: var(--text-base);
    font-weight: 600;
    color: var(--fg);
    overflow-wrap: anywhere;
  }
  .status {
    display: inline;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    overflow-wrap: anywhere;
  }
  .status.bad {
    display: flex;
    gap: 6px;
    color: var(--danger);
  }
  .status :global(svg) {
    vertical-align: -2px;
  }
  .card-actions {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .accts {
    margin: var(--sp-2) 0 0;
    padding: 0;
    list-style: none;
  }
  .acct {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: 48px;
    padding: var(--sp-2) 0 var(--sp-2) 28px;
    border-top: 1px solid var(--border);
  }
  .acct.is-hidden .acct-name,
  .acct.is-hidden .acct-balance {
    color: var(--fg-subtle);
  }
  .acct:hover .acct-actions,
  .acct:focus-within .acct-actions {
    opacity: 1;
  }
  .acct-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .acct-name {
    align-self: flex-start;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: left;
    font-size: var(--text-base);
    color: var(--fg);
  }
  .acct-name:hover {
    text-decoration: underline;
    text-decoration-color: var(--fg-faint);
    text-underline-offset: 2px;
  }
  .acct-meta {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .acct-balance {
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 1px;
    color: var(--fg);
  }
  .acct-sub {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  /* As wide on a row with two buttons as on one with four, so the amounts
     stand in one column. */
  .acct-actions {
    flex: none;
    display: flex;
    justify-content: flex-end;
    width: calc(4 * 28px + 3 * 2px);
    gap: 2px;
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  .empty-accts {
    padding: var(--sp-2) 0 0 28px;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }

  .rename {
    width: 100%;
    max-width: 320px;
    height: var(--ctl);
    padding: 0 var(--sp-2);
    border: 1px solid var(--accent);
    border-radius: var(--radius-sm);
    background: var(--bg-raised);
    color: var(--fg);
    font-size: var(--text-base);
    user-select: text;
  }
  .rename:focus {
    outline: none;
  }

  .create {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 180px 70px auto auto;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
    padding-left: 28px;
  }
  /* A currency's code as it is written, however it is typed. */
  .currency {
    text-transform: uppercase;
  }
  .error {
    margin-left: 28px;
  }

  /* ── A phone ──────────────────────────────────────────────────────────
     A bank is its name and how it is doing, with its buttons on a row under
     that; an account is its name and balance, with its four buttons on a row
     under them, shown at a finger's size and not on hover; the form to start
     one is a column. */
  :global([data-phone]) .page {
    padding: var(--sp-2) var(--sp-3) var(--fab-clear);
  }
  :global([data-phone]) .card {
    padding: var(--sp-4);
  }
  :global([data-phone]) .card-head {
    flex-wrap: wrap;
  }
  :global([data-phone]) .card-actions {
    flex: 1 1 100%;
    margin-left: 28px;
  }
  :global([data-phone]) .card-actions .btn {
    min-height: 40px;
  }
  :global([data-phone]) .card :global(.icon-button) {
    width: 44px;
    height: 44px;
  }
  :global([data-phone]) .acct {
    gap: var(--sp-2);
    padding-left: 0;
  }
  :global([data-phone]) .acct-main {
    flex: 1 1 0;
  }
  :global([data-phone]) .acct-name {
    min-height: 36px;
  }
  :global([data-phone]) .acct-actions {
    width: auto;
    margin-right: calc(var(--sp-3) * -1);
    opacity: 1;
  }
  :global([data-phone]) .acct-sub {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .empty-accts {
    padding-left: 0;
  }
  :global([data-phone]) .rename {
    max-width: none;
    height: 44px;
  }
  :global([data-phone]) .create {
    grid-template-columns: minmax(0, 1fr) 80px;
    padding-left: 0;
  }
  :global([data-phone]) .create > :first-child {
    grid-column: 1 / -1;
  }
  :global([data-phone]) .error {
    margin-left: 0;
  }
</style>
