<script lang="ts">
  // The passphrase asked for again before the server does something that
  // changes who can reach it, where prompts go, or where copies are kept.
  // Names the operation, so the person knows what they are agreeing to.

  import type { AdminOp } from '../lib/admin/admin'

  let {
    op,
    wrong = false,
    answer,
  }: { op: AdminOp; wrong?: boolean; answer: (passphrase: string | null) => void } = $props()

  const WHAT: Record<string, string> = {
    invite: 'invite somebody',
    reinvite: 'give somebody a new invitation',
    enable: 'let somebody back in',
    disable: 'turn somebody’s access off',
    remove: 'remove somebody',
    revokeDevice: 'sign a device out',
    revokeToken: 'revoke an administrator’s key',
    saveModels: 'change the shared models',
    setModelKey: 'save an API key',
    clearModelKey: 'remove an API key',
    saveServerSettings: 'change the server’s settings',
    setBackupKey: 'save the backup key',
    saveBackups: 'change where backups go',
    setRegistration: 'save a sign-in registration',
    clearRegistration: 'remove a sign-in registration',
  }

  let passphrase = $state('')
  const what = $derived(WHAT[op.op] ?? 'do this')

  function submit(e: SubmitEvent) {
    e.preventDefault()
    if (passphrase !== '') answer(passphrase)
  }
</script>

<div class="scrim" role="dialog" aria-modal="true" aria-labelledby="pp-title">
  <form class="box" onsubmit={submit}>
    <h2 id="pp-title">Your passphrase, to {what}</h2>
    <p class="hint">The server asks for it again before it does this.</p>
    <!-- svelte-ignore a11y_autofocus -->
    <input
      class="field"
      type="password"
      aria-label="Passphrase"
      autocomplete="current-password"
      autofocus
      bind:value={passphrase}
    />
    {#if wrong}<p class="error" role="alert">
        That passphrase didn’t work. Check it and try again.
      </p>{/if}
    <div class="row">
      <button class="btn" type="button" onclick={() => answer(null)}>Cancel</button>
      <button class="btn btn-primary" type="submit" disabled={passphrase === ''}>Continue</button>
    </div>
  </form>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 100;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.4);
  }
  .box {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    width: min(420px, calc(100vw - 32px));
    padding: var(--sp-4);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--float);
  }
  h2 {
    margin: 0;
    font-size: var(--text-base, 1rem);
  }
  p {
    margin: 0;
  }
  .row {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
</style>
