<script lang="ts">
  // Settings → Accounts: the mailbox providers this vault has signed in to.
  //
  // An account is not mail's own settings screen -- see
  // `jatayu_core::account`'s module doc -- so this is a tab of its own
  // beside About You and the Assistant, not a section tucked under either.
  // The list, an "Add account" sheet, and a detail sheet to edit or remove
  // one are the whole of it; reading and sending mail is a later app. The
  // phone app has a second section under them: what is on the phone itself,
  // its contacts and an iPhone's calendars.

  import { accounts } from '../../../lib/accounts/accounts.svelte'
  import { PROVIDER_LABELS, statusLabel } from '../../../lib/accounts/accounts'
  import { mobileShell } from '../../../lib/api'
  import { calendar } from '../../../lib/calendar/calendar.svelte'
  import { PhoneCalendarPicker } from '../../../lib/phone/phone-calendars.svelte'
  import { phoneContacts } from '../../../lib/phone/phone-contacts.svelte'
  import { app } from '../../../lib/state.svelte'
  import { menu } from '../../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../../lib/ui/menu'
  import type { AccountId, AccountView } from '../../../lib/types'
  import AddAccount from '../../accounts/AddAccount.svelte'
  import AccountDetail from '../../accounts/AccountDetail.svelte'
  import PhoneCalendarsRow from '../../calendar/PhoneCalendarsRow.svelte'
  import PhoneContactsRow from '../../library/PhoneContactsRow.svelte'
  import ConfirmDialog from '../../ui/ConfirmDialog.svelte'
  import Icon from '../../ui/Icon.svelte'
  import IconButton from '../../ui/IconButton.svelte'
  import Loading from '../../ui/Loading.svelte'
  import SettingsSection from '../SettingsSection.svelte'

  void accounts.load()
  void accounts.loadPresets()

  const calendars = new PhoneCalendarPicker()
  if (mobileShell) {
    void phoneContacts.load()
    // What is in Jatayu already is read first: it decides what starts checked.
    void calendar.start().then(() => calendars.load())
  }
  const contactsHere = $derived(phoneContacts.available && app.supportsLibrary)
  const calendarsHere = $derived(calendars.available && app.supportsCalendar)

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
  title="Accounts"
  info="Sign in once and both Mail and Calendar can use the account."
>
  <!-- The button up here: below the list it read as a stray line of text,
       and a long list pushed it out of sight. -->
  {#snippet aside()}
    <button class="btn btn-outline btn-sm add" disabled={!writable} onclick={() => (adding = true)}>
      <Icon name="plus" size={13} /> Add account
    </button>
  {/snippet}

  {#if accounts.loading && accounts.list.length === 0}
    <div class="set-pad"><Loading label="Loading accounts…" /></div>
  {:else if accounts.list.length === 0}
    <p class="set-pad set-empty">
      No accounts yet. Add one to read its mail offline and see its calendar with yours.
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

            <IconButton
              icon="more"
              label="More, for {account.address}"
              size="small"
              class="more"
              menu
              onclick={(e: MouseEvent) => {
                e.stopPropagation()
                menu.show(e, rowMenu(account))
              }}
            />
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</SettingsSection>

{#if mobileShell && (contactsHere || calendarsHere)}
  <SettingsSection title="On this phone">
    {#if contactsHere}<PhoneContactsRow setting />{/if}
    {#if calendarsHere}<PhoneCalendarsRow picker={calendars} setting />{/if}
  </SettingsSection>
{/if}

{#if adding}
  <AddAccount onclose={() => (adding = false)} />
{/if}

{#if detailId}
  <AccountDetail id={detailId} onclose={() => (detailId = null)} />
{/if}

{#if pendingDelete}
  <ConfirmDialog
    title={'Remove ' + pendingDelete.address + '?'}
    detail="The copy of its mail in your vault is deleted. Nothing changes at your email provider."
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
    gap: var(--sp-2);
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
  :global([data-phone]) .account :global(.icon-button.more) {
    grid-area: more;
    width: 44px;
    height: 44px;
  }
</style>
