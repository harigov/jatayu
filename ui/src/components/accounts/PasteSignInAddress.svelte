<script lang="ts">
  // The way out when the browser did not come back to the app: paste the
  // address the browser ended up on (it holds the sign-in code), and the
  // server finishes the sign-in from it. Shown beneath a waiting sign-in
  // wherever the app is not a desktop on its own vault.

  import { api } from '../../lib/api'
  import { errorMessage } from '../../lib/errors'
  import { parsePastedAddress, returnsToLoopback } from '../../lib/accounts/oauth-catch'
  import { app } from '../../lib/state.svelte'

  let {
    url,
    ondelivered,
  }: {
    /** The sign-in page's address. */
    url: string
    ondelivered?: () => void
  } = $props()

  // A browser (the vault elsewhere, with no connection of an app's own) sent
  // back to the server's loopback is left on a page it can't reach.
  const stranded = $derived(!app.vaultHere && !app.remote && returnsToLoopback(url))

  let text = $state('')
  let error = $state<string | null>(null)
  let busy = $state(false)

  async function submit() {
    const parsed = parsePastedAddress(text)
    if ('error' in parsed) {
      error = parsed.error
      return
    }
    busy = true
    error = null
    try {
      const { delivered } = await api.deliverOauthCode(parsed.state, parsed.code, parsed.iss)
      if (!delivered) error = 'That sign-in expired. Start again.'
      else ondelivered?.()
    } catch (e) {
      error = errorMessage(e)
    } finally {
      busy = false
    }
  }
</script>

<div class="paste">
  <p class="hint">
    {stranded
      ? 'After signing in, your browser shows a page it can’t reach. Copy its address and paste it here.'
      : 'Didn’t come back to the app? Paste the address your browser ended up on.'}
  </p>
  <div class="row">
    <input
      class="field grow"
      spellcheck="false"
      autocomplete="off"
      placeholder="http://127.0.0.1:…/…?code=…"
      aria-label="Address your browser ended up on"
      bind:value={text}
      onkeydown={(e) => e.key === 'Enter' && void submit()}
    />
    <button class="btn btn-outline" disabled={busy || !text.trim()} onclick={() => void submit()}>
      Continue
    </button>
  </div>
  {#if error}<p class="error">{error}</p>{/if}
</div>

<style>
  .paste {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 8px;
  }
  .row {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
</style>
