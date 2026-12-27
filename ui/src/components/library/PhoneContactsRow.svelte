<script lang="ts">
  // The contacts on this phone: how they stand and the one thing to do about
  // it. The same everywhere they are offered -- setup, the welcome after
  // pairing, an empty Contacts shelf, and Settings, where it is a switch.
  // Draws nothing where there are none to offer. See
  // docs/plans/phone-contacts.md.

  import { api, mobileShell } from '../../lib/api'
  import { plural, relativeTime } from '../../lib/format'
  import { phoneContacts } from '../../lib/phone/phone-contacts.svelte'
  import { phoneSync } from '../../lib/phone/phonesync.svelte'
  import { handheld } from '../../lib/platform'
  import SwitchRow from '../settings/SwitchRow.svelte'
  import ChoiceDialog from '../ui/ChoiceDialog.svelte'

  let {
    setting = false,
    bare = false,
  }: {
    /** A row of a Settings card, which can also turn it off. */
    setting?: boolean
    /** Without the box and its heading, where what is around it has said it. */
    bare?: boolean
  } = $props()

  if (mobileShell) {
    void phoneContacts.load()
    void phoneSync.load()
  }

  const status = $derived(phoneContacts.status)
  const iphone = $derived(phoneSync.status?.platform === 'ios')
  const device = handheld()
  const problem = $derived(phoneContacts.error ?? status?.lastError ?? null)
  /** Turning it off is waiting to hear what happens to the cards. */
  let stopping = $state(false)

  async function toggle(on: boolean) {
    if (on) await phoneContacts.turnOn()
    else if ((status?.count ?? 0) > 0) stopping = true
    else await phoneContacts.turnOff(false)
  }

  function stop(remove: boolean) {
    stopping = false
    void phoneContacts.turnOff(remove)
  }

  const people = (n: number) => plural(n, 'person', 'people')
</script>

{#snippet standing()}
  {#if status?.access === 'denied'}
    <p>
      This {device} isn’t sharing its contacts with Jatayu. To change that, open {iphone
        ? `the ${device}’s settings and allow Contacts.`
        : 'the phone’s settings, then Permissions, then Contacts, and choose Allow.'}
    </p>
    <button type="button" class="btn btn-outline" onclick={() => void api.openAppSettings()}>
      Open {device} settings
    </button>
  {:else if status?.on}
    {#if status.access === 'limited'}
      <p>{people(status.count)} added. This {device} shares only some.</p>
      <button type="button" class="btn btn-outline" onclick={() => void api.openAppSettings()}>
        Choose more people
      </button>
    {:else if status.count > 0}
      <p>{people(status.count)} added.</p>
    {:else if !problem}
      <p>
        {status.lastAt
          ? `There are no contacts on this ${device}.`
          : 'Your contacts will be added at the next sync.'}
      </p>
    {/if}
    {#if phoneContacts.turnedOnLibrary}
      <p>Contacts is in Library, which is now on.</p>
    {/if}
    {#if setting && status.lastAt}
      <p class="quiet">Last checked {relativeTime(status.lastAt)}.</p>
    {/if}
  {/if}
{/snippet}

{#snippet trouble()}
  {#if problem}
    <p class="problem" role="alert">{problem}</p>
    <button
      type="button"
      class="btn btn-outline"
      disabled={phoneContacts.busy}
      onclick={() => void phoneContacts.retry()}>Try again</button
    >
  {/if}
{/snippet}

{#if phoneContacts.available}
  {#if setting}
    <SwitchRow
      label="Contacts"
      hint="Kept in your vault. Nothing is written back to the phone."
      checked={status?.on ?? false}
      disabled={phoneContacts.busy}
      onchange={toggle}
    />
    {#if status?.on || status?.access === 'denied' || problem}
      <div class="set-pad contacts setting">
        {@render standing()}
        {@render trouble()}
      </div>
    {/if}
  {:else}
    <div class="contacts" class:boxed={!bare}>
      {#if !bare}
        <p class="title">Contacts on this {device}</p>
        <p>Birthdays, who to catch up with, and addresses when you write.</p>
      {/if}
      {@render standing()}
      {#if status && !status.on && status.access !== 'denied'}
        <p class="quiet">Kept in your vault. Nothing is written back to the phone.</p>
        <button
          type="button"
          class="btn btn-outline"
          disabled={phoneContacts.busy}
          onclick={() => void phoneContacts.turnOn()}
        >
          {#if phoneContacts.adding}<span class="spinner"></span>{/if}
          {phoneContacts.adding ? 'Adding…' : 'Add contacts'}
        </button>
      {/if}
      {@render trouble()}
    </div>
  {/if}
{:else if !status && phoneContacts.error}
  <div class="contacts" class:set-pad={setting}>{@render trouble()}</div>
{/if}

{#if stopping}
  <ChoiceDialog
    title="Stop adding contacts from this phone?"
    detail="Removing takes out only the ones you haven’t touched. They go to Recently deleted."
    options={[
      { label: 'Keep them', run: () => stop(false) },
      { label: 'Remove them', danger: true, run: () => stop(true) },
    ]}
    oncancel={() => (stopping = false)}
  />
{/if}

<style>
  .contacts {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-2);
    text-align: center;
  }
  .boxed {
    align-items: flex-start;
    padding: var(--sp-4);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--card);
    text-align: left;
  }
  .setting {
    align-items: flex-start;
    text-align: left;
  }
  p {
    margin: 0;
  }
  .title {
    font-weight: 600;
  }
  .quiet {
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .problem {
    color: var(--danger);
  }
  :global([data-phone]) .contacts .btn {
    min-height: 44px;
  }
</style>
