<script lang="ts">
  const HOME_EXAMPLE = ['192.168.1.20', '192.168.1.0/24', 'nas.local'].join('\n')
  // Server → Server: the address people reach this server by, the home
  // network it may talk to for everyone, and what database holds the vaults.
  //
  // The address goes into every invitation and pairing link. The home network
  // is a short list of things on the same network as the server -- a model
  // server, a NAS -- that the server's own web access would otherwise refuse
  // to touch; it is the same list for everybody on the server, which the page
  // says. The database is shown, not changed: it is chosen when the server is
  // started.

  import { admin } from '../../lib/admin/admin.svelte'
  import type { ServerSettings } from '../../lib/admin/admin'
  import Loading from '../ui/Loading.svelte'

  const MAX = 64

  const view = $derived(admin.settings)

  let address = $state('')
  let home = $state('')
  let elsewhere = $state(false)
  let saved = $state<string | null>(null)

  // A fresh copy whenever the server's answer is a new one; the timer does not
  // read this, so typing is never replaced.
  $effect(() => {
    const v = view
    if (!v) return
    address = v.settings.publicAddress ?? ''
    home = v.settings.homeNetwork.join('\n')
    elsewhere = v.settings.databaseBackedUpElsewhere
  })

  const lines = $derived(
    home
      .split('\n')
      .map((l) => l.trim())
      .filter((l) => l !== ''),
  )
  const proposed = $derived<ServerSettings>({
    publicAddress: address.trim() === '' ? null : address.trim(),
    homeNetwork: lines,
    databaseBackedUpElsewhere: elsewhere,
  })
  const dirty = $derived(
    !!view && JSON.stringify(proposed) !== JSON.stringify($state.snapshot(view.settings)),
  )
  const tooMany = $derived(lines.length > MAX)

  async function save() {
    saved = null
    if (await admin.saveSettings(proposed)) saved = 'Saved.'
  }
</script>

<div class="settings">
  {#if !view}
    <Loading label="Reading the server’s settings…" />
  {:else}
    <section class="card" aria-labelledby="srv-address">
      <span class="eyebrow" id="srv-address">Public address</span>
      <input
        class="field"
        placeholder="jatayu.example.com:7397"
        aria-label="Public address"
        autocomplete="off"
        spellcheck="false"
        bind:value={address}
      />
      <p class="hint">
        The address people’s phones and computers reach this server by. Invitation and pairing links
        use it.
      </p>
    </section>

    <section class="card" aria-labelledby="srv-home">
      <span class="eyebrow" id="srv-home">Home network</span>
      <textarea
        class="field"
        rows="4"
        aria-label="Home network"
        placeholder={HOME_EXAMPLE}
        autocomplete="off"
        spellcheck="false"
        bind:value={home}
      ></textarea>
      <p class="hint">
        One address, range or host name per line, up to {MAX}: a computer running Ollama, a NAS.
        Everything listed is reachable by everyone on this server, so list only what all of them may
        use.
      </p>
      {#if tooMany}<p class="error" role="alert">That is more than {MAX} lines.</p>{/if}
    </section>

    <section class="card" aria-labelledby="srv-db">
      <span class="eyebrow" id="srv-db">Database</span>
      <div class="facts">
        <div>
          <span>Kept in</span><b
            >{view.database.backend === 'postgres' ? 'Postgres' : 'SQLite files'}</b
          >
        </div>
        {#if view.database.host}<div><span>Host</span><b>{view.database.host}</b></div>{/if}
      </div>
      {#if view.database.backend === 'postgres'}
        <label class="check-row">
          <input type="checkbox" bind:checked={elsewhere} />
          <span>This database is backed up elsewhere</span>
        </label>
        <p class="hint">
          When it is, the database’s dump is left out of people’s backups, so the copies stay small.
          Turn it on only if something else really keeps that database safe.
        </p>
        {#if !view.database.dumpAvailable && !elsewhere}
          <p class="warn" role="status">
            This server cannot make a dump of its database, so backups would be missing it. Back the
            database up elsewhere and tick the box, or install the Postgres client on the server.
          </p>
        {/if}
      {:else}
        <p class="hint">Each person’s vault is a file on the server and is part of their backup.</p>
      {/if}
    </section>

    {#if admin.error}<p class="error" role="alert">{admin.error}</p>{/if}

    <div class="save-row">
      <span class="notice" role="status">{saved ?? ''}</span>
      <button
        class="btn btn-primary"
        disabled={!dirty || tooMany || admin.busy}
        onclick={() => void save()}
      >
        Save
      </button>
    </div>
  {/if}
</div>

<style>
  .settings {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    min-width: 0;
  }
  p {
    margin: 0;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-4);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    min-width: 0;
  }
  textarea.field {
    font-family: var(--font-mono);
    resize: vertical;
  }
  .facts {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    font-size: var(--text-sm);
  }
  .facts div {
    display: flex;
    gap: var(--sp-3);
  }
  .facts span {
    min-width: 80px;
    color: var(--fg-subtle);
  }
  .warn {
    padding: var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-sunken);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
</style>
