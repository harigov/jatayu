<script lang="ts">
  // First run: the server has no vault of its own yet.
  //
  // Three things on one page: the setup code the server printed (so that only
  // whoever can read its log can set it up), the administrator's passphrase,
  // and the address people will reach the server by.

  import { untrack } from 'svelte'
  import { codeOf } from '../lib/admin/admin'
  import type { SiteState } from '../lib/admin/admin'
  import { siteSetup, suggestedPublicAddress } from '../lib/admin/admin-site'
  import { errorMessage } from '../lib/errors'

  const MIN = 12

  let { site, done }: { site: SiteState; done: (s: SiteState) => void | Promise<void> } = $props()

  let code = $state('')
  let passphrase = $state('')
  let again = $state('')
  // Where the page was opened is the first guess; the person may change it.
  let address = $state(untrack(() => site.publicAddress) ?? suggestedPublicAddress())
  let busy = $state(false)
  let error = $state<string | null>(null)

  const short = $derived(passphrase !== '' && passphrase.length < MIN)
  const differs = $derived(again !== '' && again !== passphrase)
  const ready = $derived(
    code.trim() !== '' && passphrase.length >= MIN && again === passphrase && address.trim() !== '',
  )

  async function submit(e: SubmitEvent) {
    e.preventDefault()
    if (busy || !ready) return
    busy = true
    error = null
    try {
      const next = await siteSetup(code, passphrase, address)
      passphrase = again = ''
      await done(next)
    } catch (err) {
      error =
        codeOf(err) === 'unauthorized' ? 'That setup code was not accepted.' : errorMessage(err)
    } finally {
      busy = false
    }
  }
</script>

<form class="narrow" onsubmit={submit}>
  <h1>Set up this server</h1>

  <section>
    <h2>1. The setup code</h2>
    <p class="hint">
      The server printed a one-time code when it started. Read it with
      <code>docker compose logs jatayu</code>.
    </p>
    <input
      class="field"
      aria-label="Setup code"
      autocomplete="off"
      spellcheck="false"
      bind:value={code}
    />
  </section>

  <section>
    <h2>2. The administrator’s passphrase</h2>
    <p class="hint">
      At least {MIN} characters. It opens the server’s own vault, where the shared models, backups and
      sign-in registrations are kept, and it cannot be recovered: if it is lost, so is everything in that
      vault.
    </p>
    <input
      class="field"
      type="password"
      aria-label="Passphrase"
      autocomplete="new-password"
      bind:value={passphrase}
    />
    <input
      class="field"
      type="password"
      aria-label="Passphrase again"
      placeholder="Again"
      autocomplete="new-password"
      bind:value={again}
    />
    {#if short}<p class="error">Use at least {MIN} characters.</p>{/if}
    {#if differs}<p class="error">The two do not match.</p>{/if}
  </section>

  <section>
    <h2>3. The public address</h2>
    <p class="hint">
      The address people’s phones and computers reach this server by. Invitation links use it.
    </p>
    <input
      class="field"
      aria-label="Public address"
      autocomplete="off"
      spellcheck="false"
      bind:value={address}
    />
  </section>

  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <button class="btn btn-primary" type="submit" disabled={busy || !ready}>Set up the server</button>
</form>

<style>
  .narrow {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    max-width: 480px;
    margin: 6vh auto 0;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  h1 {
    margin: 0;
    font-size: var(--text-lg);
  }
  h2 {
    margin: 0;
    font-size: var(--text-base, 1rem);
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
