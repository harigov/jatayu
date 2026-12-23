<script lang="ts">
  // Settings → Accounts: the mailbox providers this vault has signed in to.
  //
  // An account is not mail's own settings screen -- see
  // `jatayu_core::account`'s module doc -- so this is a tab of its own
  // beside About You and the Assistant, not a section tucked under either.
  // The list, an "Add account" sheet, and a detail sheet to edit or remove
  // one are the whole of it; reading and sending mail is a later app.

  import { accounts } from '../lib/accounts.svelte'
  import { PROVIDER_LABELS, statusLabel } from '../lib/accounts'
  import { app } from '../lib/state.svelte'
  import { menu } from '../lib/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../lib/menu'
  import type { AccountId, AccountView } from '../lib/types'
  import AddAccount from './AddAccount.svelte'
  import AccountDetail from './AccountDetail.svelte'
  import ConfirmDialog from './ConfirmDialog.svelte'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'
  import SettingsSection from './settings/SettingsSection.svelte'

  void accounts.load()
  void accounts.loadPresets()

  let adding = $state(false)
  let detailId = $state<AccountId | null>(null)
  let pendingDelete = $state<AccountView | null>(null)

  const writable = $derived(app.status?.writable !== false)

  function providerLabel(account: AccountView): string {
    return accounts.preset(account.provider)?.label ?? PROVIDER_LABELS[account.provider]
  }

  function rowMenu(account: AccountView): MenuItem[] {
    return tidyMenu([
      { label: 'Edit…', icon: 'pencil', run: () => (detailId = account.id) },
      SEP,
      {
        label: 'Remove account…',
        icon: 'trash',
        danger: true,
        run: () => (pendingDelete = account),
      },
    ])
  }

  async function confirmRemove() {
    const account = pendingDelete
    pendingDelete = null
    if (account) await accounts.remove(account.id)
  }
</script>

<SettingsSection
  title="Mailboxes"
  info="An account holds how to reach a mailbox and how to sign in to it. Mail and Calendar both ask it, so signing in once is enough for both."
>
  <!-- The button up here, and solid: below the list it read as a stray line
       of text, and a long list pushed it out of sight. -->
  {#snippet aside()}
    <button class="btn btn-primary btn-sm add" disabled={!writable} onclick={() => (adding = true)}>
      <Icon name="plus" size={13} /> Add account
    </button>
  {/snippet}

  {#if accounts.loading && accounts.list.length === 0}
    <div class="set-pad"><Loading label="Loading accounts…" /></div>
  {:else if accounts.list.length === 0}
    <p class="set-pad set-empty">
      No mailboxes yet. Add one to read its mail offline and see its calendar alongside your own.
    </p>
  {:else}
    <ul class="rows set-rows">
      {#each accounts.list as account (account.id)}
        {@const st = statusLabel(account.status)}
        <li>
          <div
            class="row account set-row"
            role="button"
            tabindex="0"
            onclick={() => (detailId = account.id)}
            onkeydown={(e) => e.key === 'Enter' && (detailId = account.id)}
            oncontextmenu={(e) => menu.show(e, rowMenu(account))}
          >
            <div class="main set-words">
              <span class="address set-name">{account.address}</span>
              <span class="set-hint">{providerLabel(account)}</span>
            </div>

            <!-- One box so a phone can put what the account does and how it is
                 doing on a line of their own under its name; on a desktop it
                 is not a box at all. -->
            <div class="meta">
              <div class="services">
                {#if account.services.mail}<span class="tag">Mail</span>{/if}
                {#if account.services.calendar}<span class="tag">Calendar</span>{/if}
              </div>

              <span class="status tone-{st.tone}" title={st.detail ?? undefined}>
                <span class="dot"></span>
                {st.label}{#if st.detail}<span class="detail">: {st.detail}</span>{/if}
              </span>
            </div>

            <button
              class="more"
              title="What can be done to this account"
              aria-label="More, for {account.address}"
              onclick={(e) => {
                e.stopPropagation()
                menu.show(e, rowMenu(account))
              }}
            >
              <Icon name="more" size={15} />
            </button>
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</SettingsSection>

{#if adding}
  <AddAccount onclose={() => (adding = false)} />
{/if}

{#if detailId}
  <AccountDetail id={detailId} onclose={() => (detailId = null)} />
{/if}

{#if pendingDelete}
  <ConfirmDialog
    title={'Remove ' + pendingDelete.address + '?'}
    detail="The local copy of its mail is deleted from this vault. Nothing changes on the server itself — signing in again later starts a fresh copy."
    confirmLabel="Remove account"
    onconfirm={confirmRemove}
    oncancel={() => (pendingDelete = null)}
  />
{/if}

<style>
  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .row {
    flex-wrap: nowrap;
    gap: var(--sp-3);
    cursor: pointer;
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .main {
    flex: 1 1 auto;
  }
  .address {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta {
    display: contents;
  }
  .services {
    display: flex;
    gap: var(--sp-1);
    flex: none;
  }

  .status {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
    max-width: 220px;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .status .detail {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-faint);
  }
  .status .dot {
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--fg-faint);
  }
  /* Three states, three colours: it was accent for fine and danger for
     both a warning and a failure, so "needs a look" read as "broken". */
  .status.tone-warn .dot {
    background: var(--warning);
  }
  .status.tone-error .dot {
    background: var(--danger);
  }
  .status.tone-ok .dot {
    background: var(--success);
  }

  .more {
    display: grid;
    flex: none;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: var(--radius-sm);
    color: var(--fg-faint);
  }
  .more:hover {
    background: var(--bg-active);
    color: var(--fg);
  }

  /* A phone: the address gets the line, with what the account does and how it
     is doing under it, and a finger-sized button for its menu at the end. */
  :global([data-phone]) .add {
    min-height: 40px;
  }
  :global([data-phone]) .account {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 44px;
    grid-template-areas:
      'main more'
      'meta more';
    row-gap: var(--sp-1);
  }
  :global([data-phone]) .account .main {
    grid-area: main;
  }
  :global([data-phone]) .account .meta {
    grid-area: meta;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1) var(--sp-3);
    min-width: 0;
  }
  :global([data-phone]) .account .status {
    max-width: 100%;
    min-width: 0;
  }
  :global([data-phone]) .account .more {
    grid-area: more;
    width: 44px;
    height: 44px;
  }
</style>
