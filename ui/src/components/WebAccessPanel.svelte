<script lang="ts">
  // Opening this vault in a browser on the tailnet.
  //
  // The switch, the address to open, and what is in the way when something
  // is. It sits in the Vault tab beside SharePanel and McpPanel because it is
  // the same kind of thing: a way into this vault from somewhere other than
  // this window. See `docs/plans/web-access.md`.
  //
  // Not a device list: a browser signs in with the vault password and is
  // signed out when the vault locks, so there is nothing to revoke. Locking
  // the vault is how every browser is sent away at once.
  import { api } from '../lib/api'
  import { app } from '../lib/state.svelte'
  import { notify } from '../lib/notify.svelte'
  import { panels } from '../lib/panels.svelte'
  import type { WebStatus } from '../lib/types'
  import RemoteNote from './RemoteNote.svelte'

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

{#if app.remote || !app.can('serveOthers')}
  <!-- A phone or a browser is a window onto the vault; the switch is on the
       computer that holds it, and saying so beats a section that is simply gone.
       A phone that keeps its own vault serves no web page. -->
  <section>
    <span class="eyebrow">Open in a browser</span>
    {#if app.remote}
      <RemoteNote what="Web access" />
    {:else}
      <p class="hint">A phone does not serve its vault to a browser.</p>
    {/if}
  </section>
{:else if web}
  <section>
    <span class="eyebrow">Open in a browser</span>

    <label class="check-row">
      <input
        type="checkbox"
        checked={web.running}
        disabled={busy || (!web.running && !encrypted)}
        onchange={toggle}
      />
      <span>
        <b>Open this vault in a browser on your tailnet</b>
        <small>
          Your phone or another computer signed in to Tailscale as you can open this vault in a web
          browser, with the vault password. Nothing outside your tailnet can reach it, and every
          browser is signed out when the vault locks.
        </small>
      </span>
    </label>

    {#if !encrypted}
      <p class="hint">
        This vault has no password, so a browser would have nothing to sign in with. Give it one
        below first.
      </p>
    {/if}

    {#if !web.running}
      <label class="field-row">
        <span>Port</span>
        <input
          class="field port"
          type="number"
          min="1"
          max="65535"
          bind:value={port}
          disabled={busy}
        />
      </label>
      <p class="hint">
        Needs Tailscale on this computer with MagicDNS and HTTPS certificates turned on for your
        tailnet, and permission for this app to ask for a certificate: run
        <code>sudo tailscale set --operator=$USER</code> once.
      </p>
    {:else}
      {#if web.problem}
        <p class="problem">{web.problem}</p>
        <p class="hint">It tries again every minute.</p>
      {/if}

      {#if url}
        <div class="address">
          {#if web.qrSvg}
            <!-- Drawn by the backend from `url` (jatayu_server::pairing::qr_svg),
                 never from anything a page or a peer sent. -->
            <!-- eslint-disable-next-line svelte/no-at-html-tags -->
            <div class="qr" aria-hidden="true">{@html web.qrSvg}</div>
          {/if}
          <div class="address-what">
            {#if web.qrSvg}
              <p class="hint">Scan this with your phone's camera to open it there.</p>
            {/if}
            <div class="row">
              <code class="link">{url}</code>
              <button class="btn" onclick={copy}>{copied ? 'Copied' : 'Copy'}</button>
            </div>
          </div>
        </div>
        <p class="hint">
          {#if web.sessions === 0}
            No browser is signed in.
          {:else if web.sessions === 1}
            One browser is signed in.
          {:else}
            {web.sessions} browsers are signed in.
          {/if}
          Lock the vault to sign them all out.
        </p>
      {/if}
    {/if}

    <p class="hint">
      Talking to the assistant from your phone through Matrix is set up under
      <button class="inline-link" onclick={() => panels.openSettings('chat')}>Chat</button>.
    </p>
  </section>
{/if}

<style>
  /* See McpPanel's identical rule: a child component's section is not a
     literal sibling of SettingsView's, so it brings its own gap. */
  section {
    margin-top: var(--sp-6);
    /* And SettingsView's own column, which its scoped `section` rule does
       not reach into a child component to give. Without it the eyebrow ran
       on into the switch beside it. */
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }

  .field-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: var(--text-sm);
  }

  .field-row .port {
    flex: 1;
    padding: 0.35rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
    color: inherit;
    font: inherit;
  }

  .link {
    display: block;
    flex: 1;
    overflow-wrap: anywhere;
    font-size: var(--text-xs);
    color: var(--fg-muted);
    background: var(--bg-sunken);
    padding: 0.35rem 0.45rem;
    border-radius: 4px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  /* The code beside the address, as Share on the network draws its link. */
  .address {
    display: flex;
    gap: 0.9rem;
    align-items: flex-start;
  }

  .address-what {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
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
    font-size: var(--text-sm);
    color: var(--danger);
  }

  .inline-link {
    color: var(--accent);
    font: inherit;
    font-weight: 550;
  }
  .inline-link:hover {
    text-decoration: underline;
  }

  .hint {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
    overflow-wrap: anywhere;
  }
</style>
