<script lang="ts">
  // Server → Sign-in: the household's own registrations with Google and
  // Microsoft, so that people can connect their mail and calendar without
  // each making a registration of their own.
  //
  // A "Desktop app" (Google) or "Mobile and desktop applications" (Microsoft)
  // client accepts a return address on this device's own loopback with any
  // port, so one registration serves every phone and computer. The secret is
  // sealed in the server's own vault and never shown back: the page says only
  // that one is kept.

  import { admin } from '../../lib/admin/admin.svelte'
  import type { SignInProvider } from '../../lib/admin/admin'
  import Loading from '../ui/Loading.svelte'

  const PROVIDERS: { id: SignInProvider; title: string; kind: string; secret: string }[] = [
    {
      id: 'google',
      title: 'Google',
      kind: 'Desktop app',
      secret: 'Client secret',
    },
    {
      id: 'microsoft',
      title: 'Microsoft',
      kind: 'Mobile and desktop applications',
      secret: 'Client secret (optional)',
    },
  ]

  const view = $derived(admin.registrations)

  let ids = $state<Record<SignInProvider, string>>({ google: '', microsoft: '' })
  let secrets = $state<Record<SignInProvider, string>>({ google: '', microsoft: '' })
  let saved = $state<Record<SignInProvider, string | null>>({ google: null, microsoft: null })

  $effect(() => {
    const v = view
    if (!v) return
    ids = { google: v.google?.clientId ?? '', microsoft: v.microsoft?.clientId ?? '' }
    secrets = { google: '', microsoft: '' }
  })

  function held(p: SignInProvider) {
    return view?.[p] ?? null
  }

  function canSave(p: SignInProvider): boolean {
    const was = held(p)
    const id = ids[p].trim()
    if (id === '') return false
    if (p === 'google' && !was?.hasSecret && secrets[p].trim() === '') return false
    return id !== (was?.clientId ?? '') || secrets[p].trim() !== ''
  }

  async function save(p: SignInProvider) {
    saved[p] = null
    if (await admin.setRegistration(p, ids[p], secrets[p])) saved[p] = 'Saved.'
  }

  async function remove(p: SignInProvider) {
    saved[p] = null
    if (await admin.clearRegistration(p)) saved[p] = 'Removed.'
  }
</script>

<div class="registrations">
  <p class="hint">
    Register one client with each provider and everyone on this server can connect their accounts
    with it. Choose “Desktop app” for Google and “Mobile and desktop applications” for Microsoft:
    these accept a return address on the device itself, on any port, so one registration serves
    every phone and computer. People may still bring their own.
  </p>

  {#if admin.systemLocked}
    <div class="banner" role="alert">
      The server’s own vault is locked, so the registrations cannot be read or changed. Run
      <code>jatayu admin unlock</code> on the server.
    </div>
  {/if}

  {#if !view}
    {#if !admin.systemLocked}<Loading label="Reading the registrations…" />{/if}
  {:else}
    {#each PROVIDERS as p (p.id)}
      {@const was = held(p.id)}
      <section class="card" aria-labelledby="reg-{p.id}">
        <div class="head">
          <span class="eyebrow" id="reg-{p.id}">{p.title}</span>
          {#if was}<span class="pill">Registered</span>{/if}
        </div>
        <p class="hint">Application type: {p.kind}.</p>

        <label class="field-label" for="reg-{p.id}-id">Client id</label>
        <input
          id="reg-{p.id}-id"
          class="field"
          bind:value={ids[p.id]}
          autocomplete="off"
          spellcheck="false"
        />

        <label class="field-label" for="reg-{p.id}-secret">
          {was?.hasSecret ? 'Replace the secret' : p.secret}
        </label>
        <input
          id="reg-{p.id}-secret"
          class="field"
          type="password"
          autocomplete="off"
          placeholder={was?.hasSecret ? 'A secret is kept' : ''}
          bind:value={secrets[p.id]}
        />

        <div class="row">
          <span class="notice" role="status">{saved[p.id] ?? ''}</span>
          {#if was}
            <button
              class="btn btn-sm btn-ghost-danger"
              disabled={admin.busy}
              onclick={() => void remove(p.id)}
            >
              Remove
            </button>
          {/if}
          <button
            class="btn btn-outline btn-sm"
            disabled={!canSave(p.id) || admin.busy}
            onclick={() => void save(p.id)}
          >
            Save
          </button>
        </div>
      </section>
    {/each}
    {#if admin.error}<p class="error" role="alert">{admin.error}</p>{/if}
  {/if}
</div>

<style>
  .registrations {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    min-width: 0;
  }
  p {
    margin: 0;
  }
  .banner {
    padding: var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-sunken);
    font-size: var(--text-sm);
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
  .head,
  .row {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }
  .head {
    justify-content: space-between;
  }
  .row {
    justify-content: flex-end;
  }
  .row .notice {
    margin-right: auto;
  }
  /* A status is a word, not a chip. */
  .pill {
    font-size: var(--text-xs);
    font-weight: 500;
    color: var(--fg-muted);
  }
  code {
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--bg-sunken);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    user-select: text;
  }
</style>
