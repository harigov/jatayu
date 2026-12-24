<script lang="ts">
  // Settings → Money: the Plaid keys banks are linked with.
  //
  // Plaid is the service between this app and a bank: it signs in to the
  // bank on the person's behalf and answers with accounts and transactions.
  // Jatayu has no Plaid account of its own -- the person brings theirs,
  // so their bank data is never routed through anybody else's -- and these
  // are its two credentials and which of Plaid's environments they belong
  // to.
  //
  // The secret is held in this component's own field until Save, sent once,
  // and the field is emptied whatever the answer: it is never put in the
  // store, never shown again, and nothing the service answers contains it.
  // What can be said about the keys afterwards is `PlaidSetup`: whether they
  // are set, for which environment, and the client id's last four
  // characters, which is enough to tell two sets of keys apart and no use to
  // anybody else.
  //
  // Below them, the one other key Money takes: the price provider's, for
  // stocks, held the same way. And the contact address the SEC asks for, which
  // is no secret from the person who typed it, so it is shown whole.

  import { onDestroy } from 'svelte'
  import { api } from '../../../lib/api'
  import { money } from '../../../lib/money/money.svelte'
  import { openExternal } from '../../../lib/shell/open-external'
  import { PRICES_SIGNUP } from '../../../lib/money/stocks'
  import { stocks } from '../../../lib/money/stocks.svelte'
  import type { PlaidEnvironment } from '../../../lib/types'
  import ConfirmDialog from '../../ui/ConfirmDialog.svelte'
  import Loading from '../../ui/Loading.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import SecretRow from '../SecretRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'

  /** Where Plaid lists an account's keys. A constant: nothing here opens an address from data. */
  const DASHBOARD = 'https://dashboard.plaid.com/developers/keys'

  const ENVIRONMENTS: { value: PlaidEnvironment; label: string }[] = [
    { value: 'production', label: 'Production' },
    { value: 'sandbox', label: 'Sandbox' },
  ]

  let clientId = $state('')
  let secret = $state('')
  let environment = $state<PlaidEnvironment>('production')
  let saving = $state(false)
  let confirming = $state(false)
  let notice = $state<{ text: string; bad: boolean } | null>(null)
  let noticeTimer: ReturnType<typeof setTimeout> | null = null

  function say(text: string, bad = false) {
    notice = { text, bad }
    if (noticeTimer) clearTimeout(noticeTimer)
    noticeTimer = setTimeout(() => {
      noticeTimer = null
      notice = null
    }, 5000)
  }

  onDestroy(() => {
    if (noticeTimer) clearTimeout(noticeTimer)
    // Belt and braces: the field is component state and goes with the
    // component, but there is no reason to leave it to the collector.
    secret = ''
  })

  // Fresh each time the tab opens, and the environment picker starts at
  // whatever the saved keys are for.
  void money.loadPlaid().then(() => {
    const saved = money.plaid?.environment
    if (saved) environment = saved
  })

  const setup = $derived(money.plaid)
  const canSave = $derived(!saving && clientId.trim() !== '' && secret.trim() !== '')

  async function save() {
    if (!canSave) return
    saving = true
    notice = null
    try {
      const ok = await money.savePlaid(clientId.trim(), secret.trim(), environment)
      if (ok) {
        clientId = ''
        say('Saved. Banks can be connected from the Money app.')
      } else {
        // The store has already said why, without the secret in it.
        say('The keys were not saved.', true)
      }
    } catch {
      say('The keys could not be saved.', true)
    } finally {
      // Whatever happened, the secret does not stay in the field.
      secret = ''
      saving = false
    }
  }

  async function remove() {
    confirming = false
    await money.clearPlaid()
    say('Keys removed.')
  }

  // ── The prices key ─────────────────────────────────────────────────

  let removingPrices = $state(false)
  let pricesNotice = $state<{ text: string; bad: boolean } | null>(null)

  void stocks.ensure()

  async function savePrices(key: string) {
    pricesNotice = null
    const ok = await stocks.saveKey(key)
    pricesNotice = ok
      ? { text: 'Saved.', bad: false }
      : { text: stocks.error ?? 'The key was not saved.', bad: true }
    // Taken or not, the key does not stay in the box.
    return true
  }

  async function removePrices() {
    removingPrices = false
    const ok = await stocks.clearKey()
    pricesNotice = ok
      ? { text: 'Key removed.', bad: false }
      : { text: 'The key could not be removed.', bad: true }
  }

  // ── Who the SEC is told is asking ──────────────────────────────────

  /** The address that is set; empty for none, or before it is read. */
  let contact = $state('')
  let typedContact = $state('')
  let savingContact = $state(false)
  let contactNotice = $state<{ text: string; bad: boolean } | null>(null)

  void api
    .resultsContact()
    .then((stored) => (contact = stored))
    .catch(() => {})

  async function saveContact(next: string) {
    if (savingContact) return
    savingContact = true
    contactNotice = null
    try {
      contact = await api.saveResultsContact(next)
      typedContact = ''
      contactNotice = { text: contact ? 'Saved.' : 'Removed.', bad: false }
    } catch (e) {
      contactNotice = { text: e instanceof Error ? e.message : 'That was not saved.', bad: true }
    } finally {
      savingContact = false
    }
  }
</script>

<SettingsSection
  title="Bank links"
  note="Bank data goes from Plaid to this vault and nowhere else. Free for ten sign-ins."
  info="Plaid is the service many budgeting apps use to read accounts and transactions from a bank. Jatayu uses keys from your own Plaid account. Connecting is read-only: nothing here can move money."
>
  {#if setup === null}
    <div class="set-pad"><Loading /></div>
  {:else if setup.configured}
    <SettingRow
      label="Plaid keys"
      hint="Set for {setup.environment === 'sandbox'
        ? 'the sandbox'
        : 'production'}{setup.clientIdHint ? `, client id …${setup.clientIdHint}` : ''}."
    >
      <button
        type="button"
        class="btn btn-sm btn-outline btn-ghost-danger"
        onclick={() => (confirming = true)}
      >
        Remove keys
      </button>
    </SettingRow>
  {:else}
    <p class="set-pad">
      No keys yet. In Plaid’s dashboard, under Developers → Keys, copy the client id and the secret
      for the environment you want.
    </p>
  {/if}
  <div class="set-pad">
    <button type="button" class="set-textlink" onclick={() => void openExternal(DASHBOARD)}>
      Plaid’s dashboard
    </button>
  </div>

  <!-- The two keys and their environment are one thing to save, so they are
       one form of their own rather than rows that save themselves. -->
  <form
    class="set-rows"
    onsubmit={(e) => {
      e.preventDefault()
      void save()
    }}
  >
    <SettingRow label="Client id" for="plaid-client" stack>
      <input
        id="plaid-client"
        class="field"
        bind:value={clientId}
        placeholder={setup?.configured ? 'Replace the client id' : 'From Plaid’s dashboard'}
        spellcheck="false"
        autocomplete="off"
      />
    </SettingRow>
    <SettingRow
      label="Secret"
      for="plaid-secret"
      info="Sealed in the vault, so unreadable while it is locked. Sent only to Plaid, never to the assistant or an export. Each bank’s own sign-in token is sealed the same way."
      stack
    >
      <input
        id="plaid-secret"
        class="field"
        type="password"
        bind:value={secret}
        placeholder={setup?.configured ? 'Replace the secret' : 'The secret for this environment'}
        spellcheck="false"
        autocomplete="new-password"
      />
    </SettingRow>
    <!-- Not drawn until the saved keys have answered: before then it showed
         Production and flipped to Sandbox a moment later. -->
    {#if setup !== null}
      <ChoiceRow
        label="Environment"
        hint="Production is your real banks. Sandbox is Plaid’s test banks."
        info="Each environment has its own secret. A bank stays with the environment it was connected in, so switching does not move existing connections."
        value={environment}
        options={ENVIRONMENTS}
        onchange={(next: PlaidEnvironment) => (environment = next)}
      />
    {/if}
    <div class="set-pad set-buttons end">
      {#if notice}
        <span class="said" class:bad={notice.bad} role="status">{notice.text}</span>
      {/if}
      <button class="btn btn-outline" type="submit" disabled={!canSave}>
        {saving ? 'Saving…' : 'Save keys'}
      </button>
    </div>
  </form>
</SettingsSection>

<SettingsSection
  title="Stock prices"
  note="Tickers and searches go to Twelve Data; a company’s public number goes to the SEC."
  info="Followed tickers and what you search for go to Twelve Data with your key. How many shares you own, what you paid and your alerts are never sent."
>
  <SecretRow
    label="Twelve Data key"
    info="Sealed in the vault, so unreadable while it is locked. Sent only to Twelve Data, never to the assistant or an export."
    stored={!!stocks.setup?.configured}
    storedNote={stocks.setup?.keyHint ? `Ends in ${stocks.setup.keyHint}` : null}
    link={{ label: 'Get a free key', onclick: () => openExternal(PRICES_SIGNUP) }}
    placeholder="From Twelve Data"
    onsave={savePrices}
    onremove={() => (removingPrices = true)}
  />
  {#if pricesNotice}
    <p class="set-pad said" class:bad={pricesNotice.bad} role="status">{pricesNotice.text}</p>
  {/if}
</SettingsSection>

<SettingsSection
  title="Company results"
  note="Your email goes to the SEC with each request for results, and to nobody else."
>
  {#if contact}
    <SettingRow label="Contact" hint={contact}>
      <button
        type="button"
        class="btn btn-sm btn-outline btn-ghost-danger"
        disabled={savingContact}
        onclick={() => void saveContact('')}
      >
        Remove
      </button>
    </SettingRow>
  {/if}
  <form
    class="set-rows"
    onsubmit={(e) => {
      e.preventDefault()
      if (typedContact.trim()) void saveContact(typedContact)
    }}
  >
    <SettingRow
      label="Email address"
      for="sec-contact"
      hint="Optional, but without it the SEC may refuse."
      info="The SEC publishes company results and asks who is fetching them."
      stack
    >
      <div class="set-inline">
        <input
          id="sec-contact"
          class="field"
          type="email"
          bind:value={typedContact}
          spellcheck="false"
          autocomplete="email"
        />
        <button
          class="btn btn-outline"
          type="submit"
          disabled={savingContact || !typedContact.trim()}
        >
          {savingContact ? 'Saving…' : 'Save'}
        </button>
      </div>
    </SettingRow>
    {#if contactNotice}
      <p class="set-pad said" class:bad={contactNotice.bad} role="status">{contactNotice.text}</p>
    {/if}
  </form>
</SettingsSection>

{#if removingPrices}
  <ConfirmDialog
    title="Remove the prices key?"
    detail="Stocks stay, at the last price they had, until a key is set again."
    confirmLabel="Remove key"
    onconfirm={() => void removePrices()}
    oncancel={() => (removingPrices = false)}
  />
{/if}

{#if confirming}
  <ConfirmDialog
    title="Remove the Plaid keys?"
    detail="Connected banks stop syncing until keys are set again. Nothing already synced is deleted."
    confirmLabel="Remove keys"
    onconfirm={() => void remove()}
    oncancel={() => (confirming = false)}
  />
{/if}

<style>
  .said {
    flex: 1;
    min-width: 0;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .said.bad {
    color: var(--danger);
  }
</style>
