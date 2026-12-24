<script lang="ts">
  // Settings → Security, on a shared server: "When the server restarts".
  //
  // After a restart a person's vault is shut until one of their devices opens
  // it again, and a phone with the app closed is told nothing. If the
  // administrator has set up ntfy or email on the server, this is where a
  // person says how to reach them. What is sent is fixed -- that the server
  // restarted -- and never anything from their vault, which is why the server
  // can send it while the vault is shut.
  //
  // Hidden whenever there is nothing to set: nothing on the server is
  // switched on, the build has no such command (a phone's), or the server is
  // older. A failure to read is not worth a banner for a setting nobody asked
  // to see.

  import { onMount } from 'svelte'
  import { api } from '../../../lib/api'
  import { errorMessage } from '../../../lib/errors'
  import {
    plausibleEmail,
    testSentence,
    wakeOffered,
    type WakeChange,
    type WakeContact,
    type WakeTest,
  } from '../../../lib/settings/wake'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  let contact = $state<WakeContact | null>(null)
  let busy = $state(false)
  let problem = $state<string | null>(null)
  let tested = $state<WakeTest | null>(null)
  let copied = $state(false)
  let email = $state('')

  onMount(() => {
    void api
      .wakeContact()
      .then((c) => {
        contact = c
        email = c.email ?? ''
      })
      .catch(() => {})
  })

  async function apply(run: () => Promise<WakeContact>) {
    busy = true
    problem = null
    tested = null
    try {
      contact = await run()
      email = contact.email ?? ''
    } catch (e) {
      problem = errorMessage(e)
    } finally {
      busy = false
    }
  }

  const change = (c: WakeChange) => apply(() => api.setWakeContact(c))

  async function test() {
    busy = true
    problem = null
    try {
      tested = await api.testWakeContact()
    } catch (e) {
      problem = errorMessage(e)
    } finally {
      busy = false
    }
  }

  async function copyTopic() {
    if (!contact?.ntfyTopic) return
    await navigator.clipboard.writeText(contact.ntfyTopic)
    copied = true
    setTimeout(() => (copied = false), 2000)
  }

  const emailChanged = $derived(email.trim() !== (contact?.email ?? ''))
  const emailOk = $derived(email.trim() === '' || plausibleEmail(email))
  const anyOn = $derived(!!contact?.ntfyTopic || !!contact?.email)
</script>

{#if contact && wakeOffered(contact)}
  <SettingsSection
    title="When the server restarts"
    note="Jatayu can tell you if {contact.serverName} restarts and your vault stays locked."
  >
    {#if contact.ntfyAvailable}
      <SwitchRow
        label="Notify me with ntfy"
        hint="A message on your phone through the ntfy app, even when Jatayu is closed."
        checked={!!contact.ntfyTopic}
        disabled={busy}
        onchange={(ntfy: boolean) => change({ ntfy })}
      />
      {#if contact.ntfyTopic}
        <div class="set-pad topic">
          <div class="set-buttons">
            <code>{contact.ntfyTopic}</code>
            <button type="button" class="btn btn-sm btn-outline" onclick={copyTopic}>
              {copied ? 'Copied' : 'Copy'}
            </button>
            <button
              type="button"
              class="btn btn-sm btn-outline"
              disabled={busy}
              onclick={() => void apply(() => api.rotateWakeTopic())}
            >
              New topic
            </button>
          </div>
          <p>
            Open the ntfy app, {contact.ntfyServer
              ? `add the server ${contact.ntfyServer}`
              : 'add the server your administrator named'}, and subscribe to this topic. Keep it to
            yourself: anyone who knows it can read these messages. A new topic ends the old one.
          </p>
        </div>
      {/if}
    {/if}

    {#if contact.emailAvailable}
      <SettingRow label="Email me at" for="wake-email" stack>
        <form
          class="set-inline"
          onsubmit={(e) => {
            e.preventDefault()
            if (emailOk && emailChanged) void change({ email: email.trim() })
          }}
        >
          <input
            id="wake-email"
            class="field"
            type="email"
            autocomplete="email"
            placeholder="you@example.com"
            bind:value={email}
            disabled={busy}
          />
          <button
            class="btn btn-outline"
            type="submit"
            disabled={busy || !emailChanged || !emailOk}
          >
            {email.trim() === '' && contact.email ? 'Clear' : 'Save'}
          </button>
        </form>
      </SettingRow>
      {#if !emailOk}
        <p class="set-pad set-problem">That does not look like an email address.</p>
      {/if}
    {/if}

    <SettingRow label="Test message">
      <button
        type="button"
        class="btn btn-outline"
        disabled={busy || !anyOn}
        onclick={() => void test()}
      >
        Send a test
      </button>
    </SettingRow>
    {#if tested}<p class="set-pad" role="status">{testSentence(tested.outcomes)}</p>{/if}
    {#if problem}<p class="set-pad set-problem" role="alert">{problem}</p>{/if}
    <p class="set-pad">
      These messages say only that the server restarted. They never contain anything from your
      vault.
    </p>
  </SettingsSection>
{/if}

<style>
  .topic {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  p {
    margin: 0;
  }
  code {
    padding: var(--sp-1) var(--sp-2);
    border-radius: 4px;
    background: var(--bg-sunken);
    color: var(--fg-muted);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    overflow-wrap: anywhere;
    user-select: text;
  }
</style>
