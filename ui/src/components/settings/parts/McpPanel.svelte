<script lang="ts">
  // Letting another program use this vault's tools, over MCP.
  //
  // The switch, the endpoint to paste into a client, the token minted for one,
  // and the tokens already out. It sits under Connections → Other agents,
  // which `ConnectionsPanel` only draws on a computer that can serve the
  // vault; the trade belongs on this screen rather than in a document
  // somebody has to go looking for.
  //
  // An issued token is a row in the same paired-device list a computer that
  // shared this vault appears in. `SharePanel` leaves those rows out and they
  // are revoked here, with the same command.
  //
  // What connected agents did with mail is on Activity, with the assistant's.
  import { api } from '../../../lib/api'
  import { friendlyDate } from '../../../lib/format'
  import { isoDate } from '../../../lib/time'
  import { app } from '../../../lib/state.svelte'
  import { notify } from '../../../lib/ui/notify.svelte'
  import type { DeviceInfo, McpStatus } from '../../../lib/types'
  import Icon from '../../ui/Icon.svelte'
  import { MCP_DEVICE_NAME } from './SharePanel.svelte'
  import Advanced from '../Advanced.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import FactRow from '../FactRow.svelte'
  import NumberRow from '../NumberRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  // The domains a token can be narrowed to, in `jatayu_service::domains::
  // meta::scope_of`'s order, labelled for what each one *grants* rather than
  // with the raw scope string a settings pane has no business showing.
  // `all`, `admin` and `any` are not here on purpose: `all` is what ticking
  // every box below already means, and the other two are never something a
  // token is issued.
  //
  // Most read as the app bar's own names, and one deliberately does not.
  // `purpose` was labelled "Overview" when the Overview owned areas and
  // goals; it does not any more -- areas are defined in Settings and goals
  // live in the todo app, and the Overview is a page of cards drawn from
  // every domain at once. Ticking a box named after that page would be
  // granting an agent something quite different from what the page shows, so
  // this one is named for the records.
  const DOMAIN_SCOPES: { scope: string; label: string }[] = [
    { scope: 'journals', label: 'Journal' },
    { scope: 'notes', label: 'Notes' },
    { scope: 'tasks', label: 'Tasks' },
    { scope: 'calendars', label: 'Calendar' },
    { scope: 'library', label: 'Library' },
    { scope: 'trackers', label: 'Tracking' },
    { scope: 'purpose', label: 'Areas and goals' },
    { scope: 'agent', label: 'Assistant' },
  ]

  let mcp = $state<McpStatus | null>(null)
  let busy = $state(false)
  let address = $state('')
  let port = $state('')
  // What the next token issued may reach. Every box ticked to start with --
  // that is what issuing a token has always done, and narrowing it is a
  // choice somebody makes on purpose, not the default they have to notice
  // and opt out of.
  let scopes = $state<Set<string>>(new Set(DOMAIN_SCOPES.map((d) => d.scope)))
  // Money is apart from the boxes above, and off until ticked: an agent
  // reaches it only through a token that names it, never through `all`
  // (see `jatayu-server`'s `mcp.rs`, "Money needs asking for by name").
  // Every bank transaction is not something to hand over by default.
  let money = $state(false)
  const allScopesTicked = $derived(scopes.size === DOMAIN_SCOPES.length)
  const noScopesTicked = $derived(scopes.size === 0 && !money)

  function toggleScope(scope: string, checked: boolean) {
    const next = new Set(scopes)
    if (checked) next.add(scope)
    else next.delete(scope)
    scopes = next
  }

  // The plaintext token, held only in this component's memory for as long as
  // this window stays open. It came back from one call, is shown once, and
  // is never asked for again -- reloading this pane loses it, which is the
  // point.
  let token = $state('')
  let copiedToken = $state(false)
  let copiedUrl = $state(false)

  async function load() {
    try {
      mcp = await api.mcpStatus()
      port = String(mcp.port)
    } catch {
      // MCP is unavailable on this build, or this window is looking at
      // another computer's vault. The panel simply does not draw; there is
      // nothing useful to say about it.
      mcp = null
    }
  }
  void load()

  /** The tokens already issued, out of the one paired list. */
  let tokens = $state<DeviceInfo[]>([])

  async function loadTokens() {
    try {
      const share = await api.shareStatus()
      tokens = share.devices.filter((d) => d.name === MCP_DEVICE_NAME)
    } catch {
      // As above: nothing to list on this build or from a remote window.
      tokens = []
    }
  }
  void loadTokens()

  /** `lastSeen` is an instant and `friendlyDate` wants a day. */
  const used = (device: DeviceInfo) =>
    device.expired
      ? 'Not used for a month. Issue a new one.'
      : `Last used ${friendlyDate(isoDate(new Date(device.lastSeen)))}`

  async function revoke(id: string) {
    busy = true
    try {
      const share = await api.revokeDevice(id)
      tokens = share.devices.filter((d) => d.name === MCP_DEVICE_NAME)
    } catch (e) {
      notify.error(e instanceof Error ? e.message : String(e))
    } finally {
      busy = false
    }
  }

  async function run(work: () => Promise<McpStatus>) {
    busy = true
    try {
      mcp = await work()
    } catch (e) {
      notify.error(e instanceof Error ? e.message : String(e))
    } finally {
      busy = false
    }
  }

  const toggle = () =>
    run(() =>
      mcp?.running
        ? api.mcpStop()
        : api.mcpStart({ address: address || null, port: port ? Number(port) : null }),
    )

  const endpoint = $derived(mcp?.running && mcp.address ? `http://${mcp.address}/mcp` : '')

  async function copyEndpoint() {
    if (!endpoint) return
    await navigator.clipboard.writeText(endpoint)
    copiedUrl = true
    setTimeout(() => (copiedUrl = false), 2000)
  }

  async function issueToken() {
    if (noScopesTicked) return
    busy = true
    try {
      // `all` when every box is ticked, rather than the same eight scopes
      // spelt out -- that is the grant a token has always been issued, and
      // leaving every box ticked should read as "everything", not as a list
      // that happens to cover everything today. Otherwise exactly what is
      // ticked: `mcp_issue_token` never widens a narrower list back to
      // `all` on its own.
      const domains = allScopesTicked ? ['all'] : Array.from(scopes)
      token = await api.mcpIssueToken(money ? [...domains, 'money'] : domains)
      mcp = await api.mcpStatus()
      await loadTokens()
    } catch (e) {
      notify.error(e instanceof Error ? e.message : String(e))
    } finally {
      busy = false
    }
  }

  async function copyToken() {
    if (!token) return
    await navigator.clipboard.writeText(token)
    copiedToken = true
    setTimeout(() => (copiedToken = false), 2000)
  }
</script>

{#if mcp}
  <SettingsSection title="Other agents">
    <SwitchRow
      label="Let an AI agent use this vault"
      hint="What it reads goes into that program, which is somebody else's."
      info="Claude Code, Claude Desktop or anything else that speaks the Model Context Protocol can read a day, add a task or write a note. A locked vault offers it nothing; a listening client gets the tools once you unlock, with no restart."
      checked={mcp.running}
      disabled={busy}
      onchange={toggle}
    />

    {#if mcp.running}
      <FactRow label="Answering on"><code>{mcp.address}</code></FactRow>

      <div class="set-pad row">
        <code class="link">{endpoint}</code>
        <button class="btn btn-sm btn-outline" onclick={copyEndpoint}>
          {copiedUrl ? 'Copied' : 'Copy'}
        </button>
      </div>

      {#if token}
        <div class="set-pad stack">
          <p>
            This is shown once. Paste it into the client's configuration now. It will not be shown
            again, and there is no way to ask for it a second time except issuing a new one.
          </p>
          <code class="link">{token}</code>
          <div>
            <button class="btn btn-sm btn-outline" onclick={copyToken}>
              {copiedToken ? 'Copied' : 'Copy token'}
            </button>
          </div>
        </div>
      {:else}
        <div role="group" aria-label="What it can reach">
          <div class="set-group">What it can reach</div>
          <div class="set-ticks">
            {#each DOMAIN_SCOPES as d (d.scope)}
              <label>
                <input
                  type="checkbox"
                  checked={scopes.has(d.scope)}
                  disabled={busy}
                  onchange={(e) => toggleScope(d.scope, e.currentTarget.checked)}
                />
                {d.label}
              </label>
            {/each}
            {#if app.supportsMoney}
              <label>
                <input
                  type="checkbox"
                  checked={money}
                  disabled={busy}
                  onchange={(e) => (money = e.currentTarget.checked)}
                />
                Money
              </label>
            {/if}
          </div>
          <div class="set-pad stack issue">
            {#if app.supportsMoney}
              <p>
                Money is never included unless ticked here: a token for everything else still cannot
                read your accounts or transactions.
              </p>
            {/if}
            <div>
              <button
                class="btn btn-outline"
                disabled={busy || noScopesTicked}
                onclick={issueToken}
              >
                <span class="spark"><Icon name="sparkle" /></span> Issue a token…
              </button>
            </div>
            {#if noScopesTicked}
              <p>
                Tick at least one app. A token has to reach something, and an empty list is refused
                rather than quietly handed the whole vault.
              </p>
            {/if}
            {#if mcp.hasToken}
              <p>
                A token has already been issued for this vault. Issuing another adds a second one
                rather than replacing it.
              </p>
            {/if}
          </div>
        </div>
      {/if}

      <SwitchRow
        label="Let the agent delete things"
        hint="Deletes are then approved in the client's own app, not here."
        info="Off by default, and then a tool that removes something is left out of the list rather than offered and refused. Claude Code and Claude Desktop both ask before running one."
        checked={mcp.allowDestructive}
        disabled={busy}
        onchange={(on: boolean) => run(() => api.mcpSetDestructive(on))}
      />
    {:else}
      <Advanced>
        <ChoiceRow
          label="Answer on"
          hint="An address other than this computer lets other machines reach it."
          value={address}
          options={[
            { value: '', label: 'This computer only' },
            ...mcp.addresses.map((a) => ({ value: a, label: a })),
          ]}
          disabled={busy}
          onchange={(a: string) => (address = a)}
        />
        <NumberRow
          label="Port"
          value={port ? Number(port) : null}
          min={1}
          max={65535}
          clearable
          disabled={busy}
          onchange={(n: number | null) => (port = n === null ? '' : String(n))}
        />
      </Advanced>
    {/if}
  </SettingsSection>
{/if}

{#if tokens.length > 0}
  <SettingsSection title="Tokens">
    <ul class="set-list" aria-label="Tokens">
      {#each tokens as device (device.id)}
        <li>
          <span class="set-item">
            {device.name}
            <small>{used(device)}</small>
          </span>
          <button
            class="btn btn-sm btn-ghost-danger"
            disabled={busy}
            aria-label="Revoke {device.name}"
            onclick={() => void revoke(device.id)}
          >
            Revoke
          </button>
        </li>
      {/each}
    </ul>
  </SettingsSection>
{/if}

<style>
  p {
    margin: 0;
  }

  .spark {
    display: inline-flex;
    color: var(--wing-ink);
  }

  code {
    overflow-wrap: anywhere;
    user-select: text;
  }

  .link {
    display: block;
    flex: 1;
    min-width: 0;
    font-size: var(--text-xs);
    background: var(--bg-sunken);
    padding: 0.35rem 0.45rem;
    border-radius: 4px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }

  .stack {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .issue {
    padding-top: 0;
  }

  small {
    display: block;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
</style>
