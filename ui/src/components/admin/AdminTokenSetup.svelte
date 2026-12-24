<script lang="ts">
  // Holding an administrator's token for the server this window is on.
  //
  // Drawn on Settings → Devices when this window serves nothing of its own --
  // where somebody already looks for things about serving -- and again on the Server page when the
  // server stops accepting the token it was given. The token is made on the
  // server (`jatayu admin token`), pasted here once, and checked with the
  // server before it is kept; it is kept by the desktop shell, in the
  // keychain, and never comes back up into this page. The box is cleared the
  // moment it is submitted, win or lose.
  //
  // Not drawn at all unless the shell says this connection can be
  // administered -- a personal server, a browser and a phone never see it.

  import { admin } from '../../lib/admin/admin.svelte'
  import { tokenProblem } from '../../lib/admin/admin'
  import { isWeb, mobileShell } from '../../lib/api'
  import { app } from '../../lib/state.svelte'
  import ActionRow from '../settings/ActionRow.svelte'
  import SettingsSection from '../settings/SettingsSection.svelte'

  let {
    /** Say the token was refused, for the Server page's "paste a new one". */
    refused = false,
  }: { refused?: boolean } = $props()

  let token = $state('')
  const problem = $derived(tokenProblem(token))
  const shown = $derived(app.onSharedServer && !isWeb && !mobileShell && admin.supported)

  async function submit(e: SubmitEvent) {
    e.preventDefault()
    const sent = token
    token = ''
    if (tokenProblem(sent) || sent.trim() === '') return
    await admin.setToken(sent)
  }
</script>

{#if shown}
  <SettingsSection title="Administer this server">
    {#if admin.held && !refused}
      <ActionRow
        label="This computer administers this server"
        hint="Its token is saved in your system’s password store. Removing it here doesn’t revoke it."
        button="Remove token"
        onclick={() => admin.forget()}
      />
    {:else}
      <div class="set-pad stack">
        <p>
          {#if refused}
            The server no longer accepts the token this computer holds. Paste a new one.
          {:else}
            To manage people here, paste an administrator token. Make one on the server with <code
              >jatayu admin token</code
            >.
          {/if}
        </p>
        <form class="set-inline" onsubmit={submit}>
          <input
            class="field"
            type="password"
            autocomplete="off"
            spellcheck="false"
            placeholder="Administrator token"
            aria-label="Administrator token"
            bind:value={token}
            disabled={admin.busy}
          />
          <button
            class="btn btn-primary"
            type="submit"
            disabled={admin.busy || token.trim() === '' || problem !== null}
          >
            Use this token
          </button>
        </form>
        {#if problem}<p class="error">{problem}</p>{/if}
        {#if admin.tokenError}<p class="error" role="alert">{admin.tokenError}</p>{/if}
      </div>
    {/if}
  </SettingsSection>
{/if}

<style>
  .stack {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  p {
    margin: 0;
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
