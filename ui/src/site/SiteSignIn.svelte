<script lang="ts">
  // The admin site's sign-in: the passphrase that opens the server's own vault.

  import type { SiteState } from '../lib/admin/admin'
  import { siteSignIn } from '../lib/admin/admin-site'
  import { codeOf } from '../lib/admin/admin'
  import { errorMessage } from '../lib/errors'

  let { site, done }: { site: SiteState; done: (s: SiteState) => void | Promise<void> } = $props()

  let passphrase = $state('')
  let busy = $state(false)
  let error = $state<string | null>(null)

  async function submit(e: SubmitEvent) {
    e.preventDefault()
    if (busy || passphrase === '') return
    busy = true
    error = null
    try {
      const next = await siteSignIn(passphrase)
      passphrase = ''
      await done(next)
    } catch (err) {
      error =
        codeOf(err) === 'unauthorized'
          ? 'That passphrase didn’t work. Check it and try again.'
          : errorMessage(err)
    } finally {
      busy = false
    }
  }
</script>

<form class="narrow" onsubmit={submit}>
  <h1>{site.server || 'Jatayu server'}</h1>
  <p class="hint">Sign in with the administrator passphrase.</p>
  <label class="field-label" for="site-passphrase">Passphrase</label>
  <!-- svelte-ignore a11y_autofocus -->
  <input
    id="site-passphrase"
    class="field"
    type="password"
    autocomplete="current-password"
    autofocus
    bind:value={passphrase}
  />
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <button class="btn btn-primary" type="submit" disabled={busy || passphrase === ''}>
    Sign in
  </button>
  <p class="hint">
    Your browser may warn about this server’s certificate the first time. A certificate from a
    trusted provider stops the warning.
  </p>
</form>

<style>
  .narrow {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    max-width: 440px;
    margin: 10vh auto 0;
  }
  h1 {
    margin: 0;
    font-size: var(--text-lg);
  }
  p {
    margin: 0;
  }
</style>
