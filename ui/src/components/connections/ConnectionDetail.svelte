<script lang="ts">
  // One connection: how it is doing, who may use it, where it points, how it
  // signs in, and what the assistant may do with each of its tools.
  //
  // Two kinds of change live here, and they are kept apart on purpose. The
  // switches and each tool's policy are choices about *use*, and apply the
  // moment they are made, from what is saved -- a switch must not carry along
  // a half-typed URL. The name, address and credentials are a draft with a
  // Save, like Models', because saving can drop the live client and a
  // keystroke must not. The draft is copied once, when this opens, and never
  // re-seeded from the store while it is being edited; saving seeds it again.

  import { onMount, untrack } from 'svelte'
  import { connections } from '../../lib/connections/connections.svelte'
  import { cleanPatch, statusLabel, usesOAuth } from '../../lib/connections/connections'
  import { relativeTime } from '../../lib/format'
  import type { McpConnection, ConnectionSecretsPatch } from '../../lib/types'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import ConnectionFields from './ConnectionFields.svelte'
  import ConnectionTools from './ConnectionTools.svelte'
  import Icon from '../ui/Icon.svelte'
  import SignInLink from '../accounts/SignInLink.svelte'
  import PasteSignInAddress from '../accounts/PasteSignInAddress.svelte'
  import ActionRow from '../settings/ActionRow.svelte'
  import Advanced from '../settings/Advanced.svelte'
  import SettingsSection from '../settings/SettingsSection.svelte'
  import SwitchRow from '../settings/SwitchRow.svelte'
  import TextRow from '../settings/TextRow.svelte'
  import RemoteNote from '../settings/parts/RemoteNote.svelte'
  import { app } from '../../lib/state.svelte'

  let {
    id,
    fresh = false,
    onclose,
  }: {
    id: string
    /** Just added: try it once, so its tools are there to look at. */
    fresh?: boolean
    onclose: () => void
  } = $props()

  const view = $derived(connections.find(id))
  const busy = $derived(connections.busy[id])
  const pending = $derived(connections.pending?.id === id ? connections.pending : null)
  const oauth = $derived(view ? usesOAuth(view) : false)
  const label = $derived(view ? statusLabel(view.status) : '')

  // ── The draft ───────────────────────────────────────────────────────

  function copyOf(c: McpConnection): McpConnection {
    return structuredClone($state.snapshot(c))
  }

  let draft = $state<McpConnection | null>(untrack(() => (view ? copyOf(view.connection) : null)))
  let secrets = $state<ConnectionSecretsPatch>({})
  /** Bumped when the draft is seeded again, so the fields start afresh. */
  let epoch = $state(0)
  let saving = $state(false)
  let saved = $state(false)
  let savedTimer: ReturnType<typeof setTimeout> | null = null

  const dirty = $derived.by(() => {
    if (!view || !draft) return false
    const c = view.connection
    return (
      draft.name !== c.name ||
      JSON.stringify($state.snapshot(draft.transport)) !== JSON.stringify(c.transport) ||
      JSON.stringify($state.snapshot(draft.auth)) !== JSON.stringify(c.auth) ||
      Object.keys(cleanPatch($state.snapshot(secrets))).length > 0
    )
  })
  const nameProblem = $derived(
    draft && draft.name.trim() === '' ? 'A connection needs a name.' : null,
  )

  function reseed() {
    if (!view) return
    draft = copyOf(view.connection)
    secrets = {}
    epoch++
  }

  async function save() {
    if (!view || !draft || nameProblem || saving) return
    saving = true
    saved = false
    try {
      // What is saved, with only the draft's three fields laid over it: the
      // switches and policies may have moved since this was opened.
      const next: McpConnection = {
        ...copyOf(view.connection),
        name: draft.name.trim(),
        transport: structuredClone($state.snapshot(draft.transport)),
        auth: structuredClone($state.snapshot(draft.auth)),
      }
      const patch = cleanPatch($state.snapshot(secrets))
      if (!(await connections.update(next))) return
      if (Object.keys(patch).length > 0 && !(await connections.setSecrets(id, patch))) return
      reseed()
      saved = true
      if (savedTimer) clearTimeout(savedTimer)
      savedTimer = setTimeout(() => (saved = false), 3000)
    } finally {
      saving = false
    }
  }

  function discard() {
    reseed()
  }

  // ── Use ─────────────────────────────────────────────────────────────

  function setSwitch(change: Partial<Pick<McpConnection, 'enabled' | 'unattended'>>) {
    if (!view) return
    void connections.update({ ...copyOf(view.connection), ...change })
  }

  async function removeSecret(patch: ConnectionSecretsPatch) {
    await connections.setSecrets(id, patch)
  }

  // ── Checking and signing in ─────────────────────────────────────────

  async function check() {
    await connections.check(id)
  }

  async function signIn() {
    const ok = await connections.signIn(id)
    // A fresh sign-in is the first time its tools can be listed.
    if (ok && (connections.find(id)?.state.tools.length ?? 0) === 0) await connections.check(id)
  }

  async function signOut() {
    await connections.signOut(id)
  }

  onMount(() => {
    // A connection that signs in with a browser waits for the person to
    // press Sign in, which is the next thing on screen; any other can be
    // tried at once.
    if (fresh && view && !usesOAuth(view)) void connections.check(id)
    return () => {
      if (savedTimer) clearTimeout(savedTimer)
    }
  })

  // ── Removing ────────────────────────────────────────────────────────

  let confirmingRemove = $state(false)

  async function remove() {
    confirmingRemove = false
    if (await connections.remove(id)) onclose()
  }

  function when(iso: string | null | undefined): string {
    return iso ? relativeTime(iso) : ''
  }
</script>

<div class="stack">
  <!-- A phone has the way back in its top bar: `ConnectionsPanel`. -->
  <div class="top desktop-only">
    <button class="back" onclick={onclose}>
      <span class="turn"><Icon name="chevron" size={13} /></span> All connections
    </button>
  </div>

  {#if !view || !draft}
    <p class="hint">This connection was removed.</p>
  {:else}
    {@const st = view.state}
    <div class="titleline">
      <span class="pane-title">{view.connection.name}</span>
      <span class="status tone-{view.status}">
        <span class="dot"></span>{label}
      </span>
      {#if busy}<span class="spinner" role="status" aria-label="Working"></span>{/if}
    </div>

    {#if connections.error}<p class="error" role="alert">{connections.error}</p>{/if}

    <!-- How it is doing -->
    <div class="set-card">
      <div class="set-pad block">
        {#if st.lastError}
          <p class="problem" role="status">{st.lastError}</p>
        {/if}
        {#if st.server}
          <p>
            {st.server.name}
            {st.server.version}{#if st.lastOk}. Last connected {when(st.lastOk)}{/if}.
          </p>
        {:else if !st.lastError}
          <p>Not connected yet.</p>
        {/if}
        <div class="set-buttons">
          <button
            class="btn btn-sm btn-outline"
            disabled={!!busy || dirty}
            onclick={() => void check()}
          >
            {busy === 'checking' ? 'Checking…' : 'Check connection'}
          </button>
          {#if dirty}<span>Save your changes first.</span>{/if}
        </div>
      </div>
    </div>

    <div class="sections">
      <!-- Sign-in, for a service that has a browser to sign in with -->
      {#if oauth}
        <SettingsSection title="Sign in">
          <div class="set-pad block">
            {#if pending}
              <p>Waiting for you to finish signing in, in your browser…</p>
              {#if pending.showUrl}
                <p>Can’t open the browser from here. Open this address yourself:</p>
                <SignInLink url={pending.url} />
              {/if}
              {#if pending.canPaste}
                <PasteSignInAddress url={pending.url} />
              {/if}
              <div class="set-buttons">
                <button class="btn" onclick={() => void connections.cancelSignIn()}>Cancel</button>
              </div>
            {:else if view.secrets.signedIn}
              <p>Signed in.</p>
              <div class="set-buttons">
                <button
                  class="btn btn-outline"
                  disabled={!!busy || dirty}
                  onclick={() => void signIn()}
                >
                  Sign in again
                </button>
                <button
                  class="btn btn-ghost-danger"
                  disabled={!!busy}
                  onclick={() => void signOut()}
                >
                  Sign out
                </button>
              </div>
            {:else}
              <p>
                {st.needsSignIn ? 'Sign in again to use this.' : 'Not signed in yet.'}
              </p>
              <div class="set-buttons">
                <button
                  class="btn btn-outline"
                  disabled={!!busy || dirty}
                  onclick={() => void signIn()}
                >
                  Sign in
                </button>
                {#if dirty}<span>Save your changes first.</span>{/if}
              </div>
            {/if}
          </div>
        </SettingsSection>
      {/if}

      <!-- Who may use it -->
      <SettingsSection title="Access">
        <SwitchRow
          label="Let Jatayu use it"
          hint="Off: Jatayu can’t see or use it."
          checked={view.connection.enabled}
          onchange={(enabled: boolean) => setSwitch({ enabled })}
        />
        {#if view.connection.enabled}
          <SwitchRow
            child
            label="Let routines and background work use it"
            hint="It acts as you, even on text strangers wrote. Tools set to Ask are blocked."
            info="A routine with “Ask me when it needs me” can ask on your phone. Otherwise Ask tools are blocked, because nobody is there to approve."
            checked={view.connection.unattended}
            onchange={(unattended: boolean) => setSwitch({ unattended })}
          />
        {/if}
      </SettingsSection>

      <!-- Where it points and how it signs in -->
      <SettingsSection title="Settings">
        <TextRow
          label="Name"
          hint="Jatayu calls it by this name."
          value={draft.name}
          oninput={(name: string) => {
            if (draft) draft.name = name
          }}
        />
        {#if !app.mayChangeDestinations}
          <div class="set-pad">
            <RemoteNote say={app.destinationNote('Where it connects')} />
          </div>
        {/if}
        {#key epoch}
          <ConnectionFields
            bind:transport={draft.transport}
            bind:auth={draft.auth}
            bind:secrets
            set={view.secrets}
            fixedAddress={!app.mayChangeDestinations}
            onremovesecret={(patch: ConnectionSecretsPatch) => void removeSecret(patch)}
          />
        {/key}
        <div class="set-pad block">
          {#if nameProblem}<p class="problem">{nameProblem}</p>{/if}
          <div class="set-buttons">
            <button
              class="btn btn-primary"
              disabled={!dirty || !!nameProblem || saving}
              onclick={() => void save()}
            >
              {saving ? 'Saving…' : 'Save'}
            </button>
            {#if dirty}<button class="btn" disabled={saving} onclick={discard}>
                Discard changes
              </button>{/if}
            {#if saved}<span role="status">Saved.</span>{/if}
          </div>
        </div>
      </SettingsSection>

      <!-- What it may do -->
      <SettingsSection
        title="Tools"
        note="Allow runs a tool. Ask checks with you first. Off blocks it."
        info="By default, tools that only read run freely and the rest ask."
      >
        <ConnectionTools {view} />
        {#if st.server?.instructions}
          <Advanced label="About this service">
            <p class="instructions">{st.server.instructions}</p>
          </Advanced>
        {/if}
      </SettingsSection>
    </div>

    <div class="set-card">
      <ActionRow
        label="Remove this connection"
        hint="Its sign-in and keys are deleted from your vault."
        button="Remove…"
        danger
        onclick={() => (confirmingRemove = true)}
      />
    </div>
  {/if}
</div>

{#if confirmingRemove && view}
  <ConfirmDialog
    title={'Remove ' + view.connection.name + '?'}
    detail="Its sign-in and keys are deleted from your vault. Nothing changes in the service itself."
    confirmLabel="Remove connection"
    onconfirm={() => void remove()}
    oncancel={() => (confirmingRemove = false)}
  />
{/if}

<style>
  .stack {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
    min-width: 0;
  }
  /* A column of their own, so that the sections' own spacing is the only one. */
  .sections {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  p {
    margin: 0;
  }

  .top {
    display: flex;
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--fg-muted);
  }
  .back:hover {
    color: var(--fg);
  }
  .back .turn {
    display: grid;
    rotate: 180deg;
  }

  .titleline {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-width: 0;
  }

  .instructions {
    padding: var(--sp-3) var(--set-inset, var(--sp-4));
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }

  /* A phone: the way back to the list is a finger tall. */
  :global([data-phone]) .back {
    min-height: 44px;
    padding-right: var(--sp-3);
  }
</style>
