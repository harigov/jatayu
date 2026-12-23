<script lang="ts">
  // Settings → Connections → Browser: connecting the Jatayu browser extension
  // to this computer, what a new connection may do, and the browsers already
  // sending.
  //
  // What a browser sends is counted in Screen time, but connecting one is not
  // screen time's business alone: the extension also saves links and pages,
  // and has the assistant beside them.
  //
  // A browser's connection code is shown once, in this component's own
  // state, and gone when the tab closes: it carries a token that can add
  // screen time to this vault, and there is no asking for it again -- only
  // connecting the browser afresh.

  import { onDestroy } from 'svelte'
  import { relativeTime } from '../lib/format'
  import { screentime } from '../lib/screentime.svelte'
  import type { BrowserConnection } from '../lib/types'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'
  import ActionRow from './settings/ActionRow.svelte'
  import ChoiceRow from './settings/ChoiceRow.svelte'
  import FactRow from './settings/FactRow.svelte'
  import SettingsSection from './settings/SettingsSection.svelte'
  import SwitchRow from './settings/SwitchRow.svelte'

  // Where this computer stands, asked whenever the tab opens.
  void screentime.refreshStatus()

  const status = $derived(screentime.status)
  /** The GNOME Shell extension reports here too, and is not a browser. */
  const clients = $derived(status?.clients.filter((c) => c.collector !== 'gnome') ?? [])

  const BROWSERS = [
    { value: 'chrome', label: 'Chrome' },
    { value: 'firefox', label: 'Firefox' },
    { value: 'edge', label: 'Edge' },
    { value: 'brave', label: 'Brave' },
    { value: 'other', label: 'Other' },
  ]

  let browser = $state('chrome')
  let clip = $state(true)
  let ask = $state(false)
  let connecting = $state(false)
  let connection = $state<BrowserConnection | null>(null)
  let copied = $state(false)
  let copiedTimer: ReturnType<typeof setTimeout> | null = null

  async function connect() {
    connecting = true
    try {
      connection = await screentime.connectBrowser(browser, { clip, ask })
      copied = false
    } finally {
      connecting = false
    }
  }

  async function copyCode() {
    if (!connection) return
    await navigator.clipboard.writeText(connection.code)
    copied = true
    if (copiedTimer) clearTimeout(copiedTimer)
    copiedTimer = setTimeout(() => (copied = false), 2000)
  }

  onDestroy(() => {
    if (copiedTimer) clearTimeout(copiedTimer)
    connection = null
  })
</script>

{#if !status}
  <SettingsSection title="Browser extension">
    <div class="set-pad">
      {#if screentime.statusError}
        <!-- The ask failed: there is nothing here for a browser to send to,
             which is an answer, not a wait. -->
        This device can’t connect a browser. Connect one on the computer that holds your vault.
      {:else}
        <Loading label="Asking this computer…" />
      {/if}
    </div>
  </SettingsSection>
{:else}
  <SettingsSection
    title="Browser extension"
    note="Saves pages to Jatayu and counts time on each website."
    info="Each website is counted as its own app in Screen time, but only for the tab in front, in the browser window in front. The two switches set what the next browser you connect may do."
  >
    <FactRow label="This computer">
      {#if status.listening}
        Listening for extensions on <code>{status.listening}</code>
      {:else}
        Not listening for extensions just now.
      {/if}
    </FactRow>
    <ChoiceRow
      label="Browser"
      value={browser}
      options={BROWSERS}
      disabled={connecting}
      onchange={(b: string) => (browser = b)}
    />
    <SwitchRow
      label="Save links and pages to Jatayu"
      hint="The extension can add a link to your Library or a page to your notes."
      checked={clip}
      disabled={connecting}
      onchange={(on: boolean) => (clip = on)}
    />
    <SwitchRow
      label="Ask the assistant about pages"
      hint="Reads notes and mail, and can act in pages. Anyone on that browser profile can ask."
      info="A chat beside the page. It reads notes, tasks, calendar and mail, never money, health, files or screen time. When asked, it clicks, types and opens pages, asking before anything sends, buys or deletes. Never types passwords or card numbers, or changes Jatayu."
      checked={ask}
      disabled={connecting}
      onchange={(on: boolean) => (ask = on)}
    />
    <ActionRow
      label="Connection code"
      hint="You paste it into the extension."
      button={connecting ? 'Connecting…' : 'Connect a browser'}
      busy={connecting}
      primary
      onclick={connect}
    />

    {#if connection}
      <div class="set-pad code">
        <p>
          Add the Jatayu browser extension to your browser — it is in the <code
            >extensions/browser</code
          >
          folder of the app — then open its options and paste this code. You will only see the code once.
        </p>
        <div class="set-inline">
          <input
            class="field code-text"
            readonly
            value={connection.code}
            aria-label="Connection code"
            onfocus={(e) => e.currentTarget.select()}
          />
          <button class="btn btn-outline" onclick={() => void copyCode()}>
            <Icon name="copy" size={14} />
            {copied ? 'Copied' : 'Copy'}
          </button>
        </div>
        <p class="small">
          It sends to <code>{connection.endpoint}</code> as {connection.device}.
        </p>
      </div>
    {/if}
  </SettingsSection>

  <SettingsSection title="Connected browsers">
    {#if clients.length > 0}
      <ul class="set-list" aria-label="Connected browsers">
        {#each clients as c (c.collector)}
          <li>
            <Icon name="globe" size={14} />
            <span class="set-item name">{c.collector}</span>
            <span class="seen">heard from {relativeTime(c.lastSeen)}</span>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="set-pad set-empty">None connected yet.</p>
    {/if}
  </SettingsSection>
{/if}

<style>
  p {
    margin: 0;
  }
  code {
    font-size: var(--text-xs);
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--bg-sunken);
    overflow-wrap: anywhere;
    user-select: text;
  }
  .code {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .code-text {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
  }
  .small,
  .seen {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .name {
    font-weight: 550;
    text-transform: capitalize;
  }
</style>
