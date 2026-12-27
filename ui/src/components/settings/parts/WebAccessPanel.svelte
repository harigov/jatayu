<script lang="ts">
  // Opening this vault in a browser on the tailnet.
  //
  // The switch, the address to open, and what is in the way when something
  // is. It sits in Settings → Devices beside SharePanel because it is the same
  // kind of thing: a way into this vault from somewhere other than this
  // window. `DevicesPanel` only draws it on a computer that can serve the
  // vault. See `docs/plans/web-access.md`.
  //
  // Not a device list: a browser signs in with the vault password and is
  // signed out when the vault locks, so there is nothing to revoke. Locking
  // the vault is how every browser is sent away at once.
  import { api } from '../../../lib/api'
  import { userAgentMac } from '../../../lib/platform'
  import { app } from '../../../lib/state.svelte'
  import { notify } from '../../../lib/ui/notify.svelte'
  import type { WebStatus } from '../../../lib/types'
  import Advanced from '../Advanced.svelte'
  import NumberRow from '../NumberRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  let web = $state<WebStatus | null>(null)
  let busy = $state(false)
  let port = $state('')
  let copied = $state(false)

  async function load() {
    try {
      web = await api.webStatus()
      port = String(web.port)
    } catch {
      // Unavailable on this build, or this window is looking at another
      // computer's vault. The panel does not draw.
      web = null
    }
  }
  void load()

  // While it is on, look again now and then: Tailscale coming up, a
  // certificate arriving and browsers signing in all change what this shows
  // without anybody touching it.
  $effect(() => {
    if (!web?.running) return
    const timer = setInterval(() => void load(), 5000)
    return () => clearInterval(timer)
  })

  async function toggle() {
    busy = true
    try {
      web = web?.running
        ? await api.webStop()
        : await api.webStart({ port: port ? Number(port) : null })
    } catch (e) {
      notify.error(e instanceof Error ? e.message : String(e))
    } finally {
      busy = false
    }
  }

  const url = $derived(web?.urls[0] ?? '')

  async function copy() {
    if (!url) return
    await navigator.clipboard.writeText(url)
    copied = true
    setTimeout(() => (copied = false), 2000)
  }

  const encrypted = $derived(app.status?.encrypted !== false)
</script>

{#if web?.supported === false}
  <SettingsSection title="Open in a browser">
    <p class="set-pad">Opening Jatayu in a browser doesn’t work on Windows yet.</p>
  </SettingsSection>
{:else if web}
  <SettingsSection title="Open in a browser">
    <SwitchRow
      label="Open in a browser through Tailscale"
      hint="Devices signed in to your Tailscale can open it with your password."
      info="Tailscale is a private network between your devices. Nothing outside it can reach your vault. Locking signs browsers out."
      checked={web.running}
      disabled={busy || (!web.running && !encrypted)}
      onchange={toggle}
    />

    {#if !encrypted}
      <p class="set-pad">
        This vault has no password, so a browser would have nothing to sign in with.
      </p>
    {/if}

    {#if !web.running}
      <div class="set-pad">
        Needs Tailscale on this computer, with MagicDNS and HTTPS certificates turned on.
        {#if !userAgentMac}
          Run <code>sudo tailscale set --operator=$USER</code> once, too.
        {/if}
      </div>
      <Advanced>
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
    {:else}
      {#if web.problem}
        <div class="set-pad">
          <p class="problem">{web.problem}</p>
          <p>Jatayu tries again every minute.</p>
        </div>
      {/if}

      {#if url}
        <div class="set-pad address">
          {#if web.qrSvg}
            <!-- Drawn by the backend from `url` (jatayu_server::pairing::qr_svg),
                 never from anything a page or a peer sent. -->
            <!-- eslint-disable-next-line svelte/no-at-html-tags -->
            <div class="qr" aria-hidden="true">{@html web.qrSvg}</div>
          {/if}
          <div class="address-what">
            {#if web.qrSvg}
              <p>Scan this with your phone’s camera to open it there.</p>
            {/if}
            <div class="row">
              <code class="link">{url}</code>
              <button class="btn btn-sm btn-outline" onclick={copy}>
                {copied ? 'Copied' : 'Copy'}
              </button>
            </div>
          </div>
        </div>
        <div class="set-pad">
          {#if web.sessions === 0}
            No browser is signed in.
          {:else if web.sessions === 1}
            One browser is signed in.
          {:else}
            {web.sessions} browsers are signed in.
          {/if}
          Lock the vault to sign them all out.
        </div>
      {/if}
    {/if}
  </SettingsSection>
{/if}

<style>
  p {
    margin: 0;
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

  /* The code beside the address, as Share on your network draws its link. */
  .address {
    display: flex;
    gap: var(--sp-4);
    align-items: flex-start;
  }

  .address-what {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    flex: 1;
    min-width: 0;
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

  :global([data-phone]) .address {
    flex-direction: column;
    align-items: stretch;
  }
  :global([data-phone]) .qr {
    align-self: center;
    width: min(220px, 100%);
    height: auto;
    aspect-ratio: 1;
  }

  .problem {
    color: var(--danger);
  }
</style>
