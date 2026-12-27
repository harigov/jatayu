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
  // The accounts and the kept currency, for the picker below.
  void money.start()

  /** The currencies the accounts use, and the one in force. */
  const currencies = $derived(
    [...new Set([money.mainCurrency, ...money.visibleAccounts.map((a) => a.currency)])]
      .sort()
      .map((code) => ({ value: code, label: code })),
  )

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
        say('Saved. Connect a bank in Money.')
      } else {
        // The store has already said why, without the secret in it.
        say('The keys weren’t saved.', true)
      }
    } catch {
      say('The keys couldn’t be saved. Try again.', true)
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
      : { text: stocks.error ?? 'The key wasn’t saved. Try again.', bad: true }
    // Taken or not, the key does not stay in the box.
    return true
  }

  async function removePrices() {
    removingPrices = false
    const ok = await stocks.clearKey()
    pricesNotice = ok
      ? { text: 'Key removed.', bad: false }
      : { text: 'The key couldn’t be removed. Try again.', bad: true }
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
      contactNotice = {
        text: e instanceof Error ? e.message : 'That wasn’t saved. Try again.',
        bad: true,
      }
    } finally {
      savingContact = false
    }
  }
</script>

{#if money.accounts.length > 0}
  <SettingsSection title="Currency">
    <ChoiceRow
      label="Main currency"
      hint="Budgets and totals are in this currency. Changing it does not convert budgets you have set."
      value={money.mainCurrency}
      options={currencies}
      onchange={(next: string) => money.setCurrency(next)}
    />
  </SettingsSection>
{/if}

<SettingsSection
  title="Banks"
  note="Uses your own Plaid account, free for ten bank sign-ins."
  info="Plaid is the service that connects to your bank. Jatayu only reads your accounts and transactions: nothing here can move money."
>
  {#if setup === null}
    <div class="set-pad"><Loading /></div>
  {:else if setup.configured}
    <SettingRow
      label="Plaid keys"
      hint="Set for {setup.environment === 'sandbox'
        ? 'the sandbox'
        : 'production'}{setup.clientIdHint ? `, client ID …${setup.clientIdHint}` : ''}."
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
      No keys yet. Create a Plaid account, then copy the client ID and secret from Developers →
      Keys.
    </p>
  {/if}
  <div class="set-pad">
    <button type="button" class="set-textlink" onclick={() => void openExternal(DASHBOARD)}>
      Open Plaid’s dashboard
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
    <SettingRow label="Client ID" for="plaid-client" stack>
      <input
        id="plaid-client"
        class="field"
        bind:value={clientId}
        placeholder={setup?.configured ? 'Replace the client ID' : 'From Plaid’s dashboard'}
        spellcheck="false"
        autocomplete="off"
      />
    </SettingRow>
    <SettingRow
      label="Secret"
      for="plaid-secret"
      info="Encrypted in your vault. Sent only to Plaid, never to Jatayu’s AI or an export. Each bank’s sign-in is encrypted the same way."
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
        hint="Production is your real banks. Sandbox is Plaid’s pretend banks, for testing."
        info="Each has its own secret. Banks you already connected stay where they are."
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
  note="Tickers and searches go to Twelve Data. Company lookups go to the SEC."
  info="Twelve Data gets your tickers and searches, with your key. It never gets your shares, costs or price notifications."
>
  <SecretRow
    label="Twelve Data key"
    info="Encrypted in your vault. Sent only to Twelve Data, never to Jatayu’s AI or an export."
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
    <SettingRow label="Email sent to the SEC" hint={contact}>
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
      hint="Optional, but the SEC may refuse requests without it."
      info="The SEC is the US regulator that publishes company results. It asks who is requesting them."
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
    detail="Your stocks keep their last price until you add a key again."
    confirmLabel="Remove key"
    onconfirm={() => void removePrices()}
    oncancel={() => (removingPrices = false)}
  />
{/if}

{#if confirming}
  <ConfirmDialog
    title="Remove the Plaid keys?"
    detail="Banks stop syncing until you add keys again. Nothing is deleted."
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
