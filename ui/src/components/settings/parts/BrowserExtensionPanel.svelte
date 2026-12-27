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
  //
  // Chromium browsers load the extension from a folder the app keeps up to
  // date (docs/plans/extension-updates.md). Firefox is updated by hand.

  import { onDestroy } from 'svelte'
  import { relativeTime } from '../../../lib/format'
  import { userAgentMac } from '../../../lib/platform'
  import { screentime } from '../../../lib/screentime/screentime.svelte'
  import { app } from '../../../lib/state.svelte'
  import type { BrowserConnection } from '../../../lib/types'
  import Icon from '../../ui/Icon.svelte'
  import Loading from '../../ui/Loading.svelte'
  import ActionRow from '../ActionRow.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import FactRow from '../FactRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  // Where this computer stands, asked whenever the tab opens.
  void screentime.refreshStatus()
  void screentime.loadExtensionFolder()

  const status = $derived(screentime.status)
  /** The GNOME Shell extension reports here too, and is not a browser. */
  const clients = $derived(status?.clients.filter((c) => c.collector !== 'gnome') ?? [])

  const BROWSERS = [
    { value: 'chrome', label: 'Chrome' },
    { value: 'firefox', label: 'Firefox' },
    { value: 'edge', label: 'Edge' },
    { value: 'brave', label: 'Brave' },
    ...(userAgentMac ? [{ value: 'safari', label: 'Safari' }] : []),
    { value: 'other', label: 'Other' },
  ]

  let browser = $state('chrome')
  let clip = $state(true)
  let ask = $state(false)
  let connecting = $state(false)
  let connection = $state<BrowserConnection | null>(null)
  let copied = $state(false)
  let copiedTimer: ReturnType<typeof setTimeout> | null = null

  const folder = $derived(screentime.extensionFolder)
  /** The folder's own name, which is what a browser's file picker shows. */
  const folderName = $derived(folder?.path.split(/[\\/]/).pop() ?? '')
  const inFolder = $derived(
    folder?.state === 'current' || folder?.state === 'older' || folder?.state === 'newer',
  )
  let installing = $state(false)
  /** The extension was put in the folder while this tab was open. */
  let fetched = $state(false)
  const steps = $derived(
    browser !== 'firefox' &&
      browser !== 'safari' &&
      inFolder &&
      (fetched || (folder?.state === 'current' && !clients.some((c) => c.collector === browser))),
  )
  const extensionsPage = $derived(
    `${browser === 'edge' || browser === 'brave' ? browser : 'chrome'}://extensions`,
  )

  /** Get the extension, or bring the folder up to date. */
  async function install() {
    const first = !inFolder
    installing = true
    try {
      if ((await screentime.installExtension()) && first) fetched = true
    } finally {
      installing = false
    }
  }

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
        Connect a browser on the computer that holds your vault.
      {:else}
        <Loading label="Asking this computer…" />
      {/if}
    </div>
  </SettingsSection>
{:else}
  <SettingsSection
    title="Browser extension"
    note="Saves pages to Jatayu and counts time on each website."
    info="Screen time counts only the active tab of the active window. The switches below apply to the next browser you connect."
  >
    <FactRow label="This computer">
      {#if status.listening}
        Ready to connect on <code>{status.listening}</code>
      {:else}
        Can’t connect right now. Restart Jatayu.
      {/if}
    </FactRow>
    <ChoiceRow
      label="Browser"
      value={browser}
      options={BROWSERS}
      disabled={connecting}
      onchange={(b: string) => (browser = b)}
    />
    {#if browser === 'firefox'}
      <SettingRow
        label="Extension"
        hint="Download it from the releases page. In Firefox, open about:debugging, This Firefox, Load Temporary Add-on. Firefox removes it when it quits."
      />
    {:else if browser === 'safari'}
      <SettingRow
        label="Extension"
        hint="Download Jatayu for Safari from the releases page and open it once. In Safari, choose Develop, Allow Unsigned Extensions (again each time Safari starts), then turn Jatayu on under Extensions."
      />
    {:else if folder?.state === 'none'}
      <ActionRow
        label="Extension"
        hint="Goes in a folder in your home folder, then updates itself with Jatayu."
        button="Get the extension"
        busy={installing}
        onclick={install}
      />
    {:else if folder?.state === 'taken'}
      <ActionRow
        label="Extension"
        hint="“{folderName}” in your home folder has other things in it. Move it."
        button="Try again"
        busy={installing}
        onclick={install}
      />
    {:else if folder}
      <SettingRow
        label="Extension"
        hint={!folder.version
          ? `Part of it is missing. Jatayu has version ${folder.offered}.`
          : folder.state === 'older'
            ? `Version ${folder.version}. Jatayu has ${folder.offered}.`
            : `Version ${folder.version}`}
        stack
      >
        <div class="folder">
          <code>{folder.path}</code>
          <div class="set-inline">
            {#if folder.state === 'older'}
              <button type="button" class="btn btn-outline" disabled={installing} onclick={install}>
                {#if installing}<span class="spinner"></span>{/if}
                Update
              </button>
            {/if}
            <button
              type="button"
              class="btn btn-outline"
              onclick={() => void screentime.revealExtensionFolder()}
            >
              Show folder
            </button>
          </div>
        </div>
      </SettingRow>
    {/if}
    {#if steps}
      <div class="set-pad">
        <ol aria-label="Add the extension to your browser">
          <li>Open <code>{extensionsPage}</code>, turn on Developer mode and leave it on.</li>
          <li>Choose Load unpacked and pick the folder “{folderName}”.</li>
          <li>Remove any older Jatayu extension.</li>
          <li>Connect it with a connection code, below.</li>
        </ol>
      </div>
    {/if}
    <SwitchRow
      label="Save links and pages to Jatayu"
      hint="The extension can add a link to your Library or a page to your notes."
      checked={clip}
      disabled={connecting}
      onchange={(on: boolean) => (clip = on)}
    />
    <SwitchRow
      label="Ask Jatayu about pages"
      hint={app.elsewhere
        ? 'The side panel can’t ask here, because your vault is on another computer. This still lets Jatayu read pages that refuse it.'
        : 'Can read your notes and mail and act on pages. Anyone using that browser can ask.'}
      info={app.elsewhere
        ? undefined
        : 'A panel beside the page. It reads notes, tasks, calendar and mail, never money, health, files or screen time. It asks before sending, buying or deleting, and never types passwords or card numbers.'}
      checked={ask}
      disabled={connecting}
      onchange={(on: boolean) => (ask = on)}
    />
    <ActionRow
      label="Connection code"
      hint="You paste it into the extension."
      button={connecting ? 'Connecting…' : 'Connect a browser'}
      busy={connecting}
      onclick={connect}
    />

    {#if connection}
      <div class="set-pad code">
        <p>Open the extension’s options and paste this code. The code is shown only once.</p>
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
          Connects to <code>{connection.endpoint}</code> as {connection.device}.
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
            <span class="seen">last seen {relativeTime(c.lastSeen)}</span>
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
  ol {
    margin: 0;
    padding-left: var(--sp-5);
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .folder {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-2);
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
    font-weight: 500;
    text-transform: capitalize;
  }
</style>
