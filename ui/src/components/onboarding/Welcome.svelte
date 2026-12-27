<script lang="ts">
  // Before there is a vault: hello, then either a password for a new one or
  // the way to one that exists already: on another computer, or in a backup.
  //
  // Making one asks for a password and nothing more. Where it is kept and
  // whether it has a password at all are behind "Storage options", since the
  // first answer to each is right for nearly everybody.
  import type { Storage } from '../../lib/onboarding/first-run'
  import { app } from '../../lib/state.svelte'
  import { mobileShell } from '../../lib/api'
  import { appLock } from '../../lib/phone/applock.svelte'
  import { focusOnMount } from '../../lib/ui/focus'
  import Connect from './Connect.svelte'
  import Restore from './Restore.svelte'
  import Icon from '../ui/Icon.svelte'
  import Stage from './Stage.svelte'
  import StorageOptions from './StorageOptions.svelte'

  type Showing = 'welcome' | 'phone' | 'password' | 'already' | 'connect' | 'restore'
  /** This phone has a vault of its own, closed while it uses a computer's:
   *  there is nothing to create here, only the way back to it. */
  const aside = !!app.boot?.ownVaultAside
  // A copy that has connected to another computer before is usually here to do
  // it again.
  let showing = $state<Showing>(aside || app.remotes.length > 0 ? 'connect' : 'welcome')

  let password = $state('')
  let again = $state('')
  let shown = $state(false)
  let options = $state(false)
  let storage = $state<Storage>({ backend: 'sqlite', settings: {}, open: false })
  let busy = $state(false)
  let tried = $state(false)

  /** A phone's vault always has a password: it opens the backup on a new one. */
  const open = $derived(!mobileShell && storage.open)
  const problem = $derived.by(() => {
    if (open) return null
    if (password.length < 8) return 'Use at least 8 characters.'
    if (password !== again) return 'The two passwords don’t match.'
    return null
  })
  /** Said once there is something to say it about. */
  const error = $derived(
    app.error ?? (tried || (again.length >= password.length && again !== '') ? problem : null),
  )

  function start() {
    app.error = null
    showing = 'password'
  }

  async function create() {
    tried = true
    if (busy || problem) return
    busy = true
    try {
      await app.createVault({
        path: app.boot?.defaultPath ?? '',
        name: 'My Vault',
        backend: mobileShell ? 'sqlite' : storage.backend,
        settings: mobileShell ? {} : $state.snapshot(storage.settings),
        password: open ? null : password,
      })
      // The key is kept on the phone from here on, so the phone's own lock is
      // what stands in front of it (`docs/plans/phone-own-vault.md`).
      if (mobileShell) void appLock.turnOnForNewVault()
      // Only once it worked: a mistyped server is put right in the form that
      // still holds everything else.
      storage.settings = {}
      password = ''
      again = ''
    } catch {
      // `app.error` has why, and is drawn below the fields.
    } finally {
      busy = false
    }
  }
</script>

{#if showing === 'welcome'}
  <Stage
    mark="bird"
    sky
    title="Welcome to Jatayu"
    line="Your mail, calendar, tasks and notes in one private place, with an assistant that works across all of them."
    next={mobileShell ? null : { label: 'Get started', run: start }}
    error={app.error}
  >
    {#if mobileShell}
      <div class="ways">
        <button type="button" class="way" onclick={() => (showing = 'connect')}>
          <Icon name="monitor" size={20} />
          <span>
            <b>Connect to my computer</b>
            <small>Everything from your computer, on this phone. Your computer has to be on.</small>
          </span>
        </button>
        <button type="button" class="way" onclick={() => (showing = 'phone')}>
          <Icon name="smartphone" size={20} />
          <span>
            <b>Start on this phone</b>
            <small>Use Jatayu on this phone alone.</small>
          </span>
        </button>
      </div>
      <p class="other after">
        <button type="button" class="btn" onclick={() => (showing = 'restore')}
          >Restore from a backup</button
        >
      </p>
    {:else}
      <p class="other">
        <button type="button" class="btn" onclick={() => (showing = 'already')}
          >I already use Jatayu</button
        >
      </p>
    {/if}
  </Stage>
{:else if showing === 'already'}
  <Stage
    mark="wing"
    title="Welcome back"
    line="Where is the Jatayu you already use?"
    onback={() => (showing = 'welcome')}
  >
    <div class="ways">
      <button type="button" class="way" onclick={() => (showing = 'connect')}>
        <Icon name="monitor" size={20} />
        <span>
          <b>On another computer</b>
          <small>Connect to it from here. It stays there, and that computer has to be on.</small>
        </span>
      </button>
      <button type="button" class="way" onclick={() => (showing = 'restore')}>
        <Icon name="archive" size={20} />
        <span>
          <b>In a backup</b>
          <small>Bring everything back to this computer. For a new or replaced computer.</small>
        </span>
      </button>
    </div>
  </Stage>
{:else if showing === 'restore'}
  <Restore onback={() => (showing = mobileShell ? 'welcome' : 'already')} />
{:else if showing === 'phone'}
  <Stage
    mark="wing"
    title="Keep everything on this phone?"
    line="This phone will have the only copy until you set up a backup. If you use a computer, start there, then connect this phone to it."
    onback={() => (showing = 'welcome')}
    next={{ label: 'Use only this phone', run: start }}
  />
{:else if showing === 'connect'}
  <Stage
    mark="wing"
    title={mobileShell ? 'Connect to your computer' : 'Connect to your Jatayu'}
    line={mobileShell
      ? 'On your computer, open Jatayu’s Settings → Devices and choose Add a phone or computer.'
      : 'On the computer that has it, open Settings → Devices and choose Add a phone or computer.'}
    onback={aside
      ? undefined
      : () => {
          app.error = null
          showing = mobileShell ? 'welcome' : 'already'
        }}
  >
    <Connect />
    {#if aside}
      <p class="other after">
        <button type="button" class="btn" onclick={() => void app.disconnectRemote()}
          >Go back to this phone’s own vault</button
        >
      </p>
    {/if}
  </Stage>
{:else}
  <Stage
    mark={{ app: 'lock', tint: 'var(--accent)' }}
    title="Create your password"
    line={open
      ? 'You’ve chosen to go without one, in Storage options.'
      : 'It unlocks Jatayu and encrypts everything in it. Nobody can reset it, so next you’ll get a recovery code.'}
    onback={() => {
      app.error = null
      showing = 'welcome'
    }}
    {error}
    next={{ label: busy ? 'Creating…' : 'Continue', run: create, busy }}
  >
    {#if !open}
      <label class="field-label" for="fr-pw">Password</label>
      <div class="with">
        <input
          id="fr-pw"
          class="field"
          data-first
          type={shown ? 'text' : 'password'}
          autocomplete="new-password"
          placeholder="At least 8 characters"
          bind:value={password}
          use:focusOnMount
        />
        <button type="button" class="btn btn-sm" onclick={() => (shown = !shown)}
          >{shown ? 'Hide' : 'Show'}</button
        >
      </div>
      <label class="field-label second" for="fr-pw2">Password again</label>
      <input
        id="fr-pw2"
        class="field"
        type={shown ? 'text' : 'password'}
        autocomplete="new-password"
        bind:value={again}
      />
    {/if}
    {#snippet under()}
      {#if !mobileShell}
        <button type="button" class="btn btn-sm" onclick={() => (options = true)}
          >Storage options…</button
        >
      {/if}
    {/snippet}
  </Stage>
{/if}

{#if options}
  <StorageOptions
    value={storage}
    onclose={() => (options = false)}
    onsave={(next: Storage) => {
      storage = next
      options = false
    }}
  />
{/if}

<style>
  .ways {
    display: grid;
    gap: var(--sp-3);
  }
  .way {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-4);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--card);
    text-align: left;
  }
  /* On the welcome's sky. */
  :global(.sky) .way {
    border-color: rgb(255 255 255 / 0.18);
    background: rgb(255 255 255 / 0.12);
  }
  :global(.sky) .way small {
    color: rgb(255 255 255 / 0.85);
  }
  .way b {
    display: block;
    font-weight: 600;
  }
  .way small {
    display: block;
    margin-top: 2px;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }
  .other {
    margin: 0;
    text-align: center;
  }
  .after {
    margin-top: var(--sp-5);
  }
  .with {
    position: relative;
  }
  .with .field {
    padding-right: 72px;
  }
  .with .btn {
    position: absolute;
    top: 50%;
    right: 4px;
    transform: translateY(-50%);
  }
  .second {
    margin-top: var(--sp-4);
  }
</style>
