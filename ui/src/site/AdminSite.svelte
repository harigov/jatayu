<script lang="ts">
  // The admin site's one page: first-run setup, sign-in, or the Server page.
  //
  // The server says which (`siteState`, no session needed). A session the
  // server stops accepting -- a restart, a sign-out elsewhere -- sends the
  // page back to sign-in. Operations the server confirms ask for the
  // passphrase again through a small box that names what is about to happen.

  import { onMount } from 'svelte'
  import { admin } from '../lib/admin/admin.svelte'
  import type { AdminOp, SiteState } from '../lib/admin/admin'
  import {
    onSessionEnded,
    setPassphraseAsker,
    siteSignOut,
    siteState,
  } from '../lib/admin/admin-site'
  import { errorMessage } from '../lib/errors'
  import ServerPanel from '../components/admin/ServerPanel.svelte'
  import FirstRun from './FirstRun.svelte'
  import PassphrasePrompt from './PassphrasePrompt.svelte'
  import SiteSignIn from './SiteSignIn.svelte'

  let site = $state<SiteState | null>(null)
  let failure = $state<string | null>(null)
  /** Shown after first-run setup, until put away. */
  let firstSteps = $state(false)

  let asking = $state<{
    op: AdminOp
    wrong: boolean
    answer: (passphrase: string | null) => void
  } | null>(null)

  async function read() {
    try {
      site = await siteState()
      failure = null
    } catch (e) {
      failure = errorMessage(e)
    }
    await admin.refresh()
  }

  async function entered(next: SiteState, fresh = false) {
    site = next
    if (fresh) firstSteps = true
    await admin.refresh()
  }

  async function signOut() {
    try {
      await siteSignOut()
    } catch {
      // The session is gone either way.
    }
    admin.reset()
    firstSteps = false
    await read()
  }

  onMount(() => {
    setPassphraseAsker(
      (op, wrong = false) =>
        new Promise<string | null>((resolve) => {
          asking = {
            op,
            wrong,
            answer: (p) => {
              asking = null
              resolve(p)
            },
          }
        }),
    )
    onSessionEnded(() => {
      admin.reset()
      void read()
    })
    void read()
    return () => {
      setPassphraseAsker(null)
      onSessionEnded(null)
    }
  })
</script>

<main class="site">
  {#if failure && !site}
    <div class="narrow">
      <h1>Jatayu server</h1>
      <p class="error" role="alert">{failure}</p>
      <button class="btn" onclick={() => void read()}>Try again</button>
    </div>
  {:else if !site}
    <div class="narrow"><p class="hint">Reading the server…</p></div>
  {:else if site.needsSetup}
    <FirstRun {site} done={(s: SiteState) => entered(s, true)} />
  {:else if !site.signedIn}
    <SiteSignIn {site} done={(s: SiteState) => entered(s)} />
  {:else}
    <header class="bar">
      <b>{site.server || 'Jatayu server'}</b>
      <button class="btn btn-sm" onclick={() => void signOut()}>Sign out</button>
    </header>
    {#if firstSteps}
      <div class="next" role="status">
        <p>
          <b>The server is set up.</b> Two things to do now: make the backup key (Backups tab), and invite
          the first person (People tab).
        </p>
        <button class="btn btn-sm" onclick={() => (firstSteps = false)}>Got it</button>
      </div>
    {/if}
    <div class="body"><ServerPanel /></div>
  {/if}
</main>

{#if asking}
  <PassphrasePrompt op={asking.op} wrong={asking.wrong} answer={asking.answer} />
{/if}

<style>
  .site {
    max-width: 960px;
    margin: 0 auto;
    padding: var(--sp-5, 24px) var(--sp-4);
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    color: var(--fg);
  }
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
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    padding-bottom: var(--sp-3);
    border-bottom: 1px solid var(--border);
  }
  .next {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    padding: var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-sunken);
    font-size: var(--text-sm);
  }
</style>
