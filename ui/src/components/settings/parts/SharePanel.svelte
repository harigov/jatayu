<script module lang="ts">
  import { friendlyDate } from '../../../lib/format'
  import { isoDate } from '../../../lib/time'
  import type { DeviceInfo } from '../../../lib/types'

  /** The name `jatayu_server::mcp` gives every token it issues. It is what
   *  tells an agent's token from a paired device in the one list. */
  export const MCP_DEVICE_NAME = 'MCP client'

  /**
   * What a paired device's row says under its name.
   *
   * `lastSeen` is an instant and `friendlyDate` wants a day: given the instant
   * it drew an invalid date and threw, which took the whole panel -- the
   * switch and "Add a phone or computer" with it -- off the page of anybody who had
   * paired anything.
   */
  export function lastUsed(device: Pick<DeviceInfo, 'expired' | 'lastSeen'>): string {
    return device.expired
      ? 'Not used for a month — it must pair again'
      : `Last used ${friendlyDate(isoDate(new Date(device.lastSeen)))}`
  }
</script>

<script lang="ts">
  // Serving this vault to other computers.
  //
  // The switch, the link somebody carries to the other machine, and the list of
  // what has been let in. It is in Settings → Devices and in onboarding's
  // devices step, which only draw it on a computer that can serve the vault.
  // It is a property of the vault and not of this desktop: another machine
  // opening the same Postgres vault has its own answer to all of it.
  //
  // Tokens issued to other agents are rows in the same paired list. They are
  // listed and revoked under Connections → Other agents (`McpPanel`), so they
  // are left out here -- unless this build has no such tab, when this is the
  // only place left to revoke one.
  //
  // The trade is stated on screen, not in a document. A hosted Postgres vault
  // sees ciphertext; a server sees plaintext, because it is the thing holding
  // the key. Somebody turning this on should be told that by the switch.
  import { api } from '../../../lib/api'
  import { app } from '../../../lib/state.svelte'
  import { notify } from '../../../lib/ui/notify.svelte'
  import type { ShareStatus } from '../../../lib/types'
  import Icon from '../../ui/Icon.svelte'
  import Advanced from '../Advanced.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import FactRow from '../FactRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  let share = $state<ShareStatus | null>(null)
  let busy = $state(false)
  let address = $state('')
  let copied = $state(false)

  async function load() {
    try {
      share = await api.shareStatus()
      // Every network unless somebody picks one. Defaulting to the first
      // address bound sharing to the home network's alone, out of reach of
      // the tailnet, without anybody having chosen that.
      address = ''
    } catch {
      // Sharing is unavailable on this build or this window is remote. The
      // panel simply does not draw; there is nothing useful to say about it.
      share = null
    }
  }
  void load()

  async function run(work: () => Promise<ShareStatus>) {
    busy = true
    try {
      share = await work()
    } catch (e) {
      notify.error(e instanceof Error ? e.message : String(e))
    } finally {
      busy = false
    }
  }

  const toggle = () =>
    run(() =>
      share?.sharing
        ? api.shareStop()
        : api.shareStart({ address: address || null, port: share?.port ?? null }),
    )

  async function copyLink() {
    const url = share?.invitation?.url
    if (!url) return
    await navigator.clipboard.writeText(url)
    copied = true
    setTimeout(() => (copied = false), 2000)
  }

  /** Whether Connections has its Other agents tab; `ConnectionsPanel` asks the same. */
  let agentsElsewhere = $state(true)
  api.mcpStatus().catch(() => (agentsElsewhere = false))
  const paired = $derived(
    (share?.devices ?? []).filter((d) => !agentsElsewhere || d.name !== MCP_DEVICE_NAME),
  )
</script>

{#if share && !app.remote}
  <SettingsSection title="Share on your network">
    <SwitchRow
      label="Let other computers use this vault"
      hint="This computer holds the key, so it can read the vault. Nothing is copied to others."
      info="Jatayu on another machine connects to this one instead of opening a vault of its own. A Postgres server only ever sees ciphertext. Traffic is encrypted with a certificate the other computer pins when it pairs."
      checked={share.sharing}
      disabled={busy}
      onchange={toggle}
    />

    {#if share.sharing}
      <FactRow label="Answering on">
        <code>{share.address}</code>
        {#if share.listeners > 0}
          · {share.listeners}
          {share.listeners === 1 ? 'computer is' : 'computers are'} connected
        {/if}
      </FactRow>

      {#if share.invitation}
        <div class="set-pad invite">
          <!-- eslint-disable-next-line svelte/no-at-html-tags -->
          <div class="qr">{@html share.invitation.qrSvg}</div>
          <div class="invite-what">
            <p>
              Paste this into Jatayu on the other computer, or scan it, and enter this vault's
              password there. It works once, for five minutes.
            </p>
            <code class="address">{share.invitation.url}</code>
            <div class="set-buttons">
              <button class="btn btn-sm btn-outline" onclick={copyLink}>
                {copied ? 'Copied' : 'Copy link'}
              </button>
              <button class="btn btn-sm" disabled={busy} onclick={() => run(api.cancelPairing)}>
                Cancel
              </button>
            </div>
          </div>
        </div>
      {:else}
        <div class="set-pad pair">
          <div class="set-buttons">
            <button class="btn btn-outline" disabled={busy} onclick={() => run(api.newPairingCode)}>
              <Icon name="share" /> Add a phone or computer…
            </button>
            <button
              class="btn btn-outline"
              disabled={busy}
              onclick={() => run(api.shareInviteDesktop)}
            >
              <Icon name="monitor" /> Pair another desktop…
            </button>
          </div>
          <p>
            A desktop paired this way becomes a desk of yours: the assistant can use its screen and
            keys while you sit at it.
          </p>
        </div>
      {/if}

      <SwitchRow
        label="Let a connected computer unlock this vault"
        hint="Off, the password has to be typed on this machine."
        info="Turn it off for a laptop you leave at home and unlock in the morning."
        checked={share.allowRemoteUnlock}
        disabled={busy}
        onchange={(on: boolean) => run(() => api.setRemoteUnlock(on))}
      />
    {:else if share.addresses.length > 0}
      <Advanced>
        <ChoiceRow
          label="Answer on"
          value={address}
          options={[
            { value: '', label: 'Every network on this computer' },
            ...share.addresses.map((a) => ({ value: a, label: a })),
          ]}
          disabled={busy}
          onchange={(a: string) => (address = a)}
        />
      </Advanced>
    {/if}
  </SettingsSection>

  {#if paired.length > 0}
    <SettingsSection title="Paired devices">
      <ul class="set-list" aria-label="Paired devices">
        {#each paired as device (device.id)}
          <li class:stale={device.expired}>
            <Icon name="monitor" />
            <span class="set-item">
              <b>{device.name}</b>
              {#if device.desktop}<span class="desk-tag">desk</span>{/if}
              <small>{lastUsed(device)}</small>
            </span>
            <button
              class="btn btn-sm btn-ghost-danger"
              disabled={busy}
              aria-label="Revoke {device.name}"
              onclick={() => run(() => api.revokeDevice(device.id))}
            >
              Revoke
            </button>
          </li>
        {/each}
      </ul>
    </SettingsSection>
  {/if}
{/if}

<style>
  .desk-tag {
    margin-left: 0.4rem;
    padding: 0 0.4rem;
    border-radius: 999px;
    border: 1px solid var(--border);
    font-size: var(--text-xs);
    color: var(--fg-muted);
  }

  p {
    margin: 0;
  }

  .invite {
    display: flex;
    gap: var(--sp-4);
    align-items: flex-start;
  }

  .qr {
    flex: none;
    width: 132px;
    height: 132px;
    border-radius: 6px;
    overflow: hidden;
  }

  .qr :global(svg) {
    width: 100%;
    height: 100%;
    display: block;
  }

  .invite-what,
  .pair {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }

  .address {
    display: block;
    overflow-wrap: anywhere;
    font-size: var(--text-xs);
    background: var(--bg-sunken);
    padding: 0.35rem 0.45rem;
    border-radius: 4px;
    user-select: text;
  }

  small {
    display: block;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }

  .stale .set-item {
    opacity: 0.65;
  }

  /* Onboarding pulls the panel's sections up under its own heading; the
     second still needs to stand clear of the first. */
  :global(section.set-section + section.set-section[data-section='Paired devices']) {
    margin-top: var(--sp-8);
  }

  :global([data-phone]) .invite {
    flex-direction: column;
    align-items: stretch;
  }
  :global([data-phone]) .qr {
    align-self: center;
    width: min(220px, 100%);
    height: auto;
    aspect-ratio: 1;
  }
</style>
