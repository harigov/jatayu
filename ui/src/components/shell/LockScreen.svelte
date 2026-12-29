<script lang="ts">
  // The first thing seen every day: the sky at this hour, a greeting, and one
  // field. Once it opens, the sky fades off the app already drawn behind it.
  import { app } from '../../lib/state.svelte'
  import { onMount } from 'svelte'
  import { fade } from 'svelte/transition'
  import { api, isMock, isWeb, webAsksName } from '../../lib/api'
  import { errorMessage } from '../../lib/errors'
  import { otherVaultNote } from '../../lib/settings/backup'
  import { VaultError, type OtherVault } from '../../lib/types'
  import { skyAt } from '../../lib/boards/scenes'
  import { pinned } from '../../lib/shell/appwindow'
  import { greetingAt, windowSky } from '../../lib/shell/window-sky.svelte'
  import Icon from '../ui/Icon.svelte'
  import Logo from '../ui/Logo.svelte'
  import RecoveryCodeField from './RecoveryCodeField.svelte'
  import VersionGap from './VersionGap.svelte'

  let password = $state('')
  // A browser on a server of several people says whose vault to open -- but
  // not to its own screen lock, which proves the person already signed in.
  const asksName = $derived(webAsksName() && !app.screenOnly)
  let name = $state('')
  // What to say about the last try. A wrong password and a backend that
  // could not be reached are different news and must not read alike.
  let failure = $state<string | null>(null)
  let busy = $state(false)
  let shake = $state(false)
  let field = $state<HTMLInputElement>()

  const hour = new Date().getHours()
  const sky = skyAt(hour)
  $effect(() => windowSky.raise(sky))

  /** A wrong password is felt as well as read. */
  function nudge() {
    shake = true
    setTimeout(() => (shake = false), 420)
  }

  // Whose vault it is, on a server holding several people's: the name they
  // signed in with. A personal computer's vault has no name but its own.
  const whose = $derived(app.remote?.user ?? null)

  // "Forgot your password?": the recovery code and a new password. Where the
  // vault has a code; on a server of several people, always, since it says
  // nothing about a vault before knowing whose.
  const canReset = $derived(!!whose || webAsksName() || app.status?.recoverySet === true)
  let forgot = $state(false)
  let code = $state('')
  let fresh = $state('')
  let again = $state('')
  // A vault on another computer has other devices signed in to it, and this
  // is the moment to start them again. Offered off on your own computer, and
  // on where several people share one.
  const hasOthers = $derived(!!app.remote || isWeb)
  let signOutChosen = $state<boolean | null>(null)
  const signOutOthers = $derived(signOutChosen ?? (app.onSharedServer || webAsksName()))
  const resetProblem = $derived(
    fresh && fresh.length < 8
      ? 'Use at least 8 characters.'
      : again && fresh !== again
        ? 'The passwords don’t match.'
        : null,
  )
  // Asked even behind the screen lock: the reset signs in afresh, and has to
  // say whose vault.
  const resetReady = $derived(
    (!webAsksName() || name.trim().length > 0) &&
      code.trim().length > 0 &&
      fresh.length >= 8 &&
      fresh === again,
  )

  // The other vaults on this computer: a restore leaves one behind, and the
  // way back must not be only in Settings, behind a password somebody may not
  // have. Each still asks for its own.
  // None of this in a window of one app: opening or leaving a vault is the main
  // window's, and the shell refuses it from any other.
  let others = $state<OtherVault[]>([])
  let listed = $state(false)
  onMount(async () => {
    if (!pinned && !isWeb && !app.remote && !app.screenOnly)
      others = await api.otherVaults().catch(() => [])
  })

  async function reset(e: Event) {
    e.preventDefault()
    if (!resetReady || busy) return
    busy = true
    failure = null
    try {
      // On success the app moves on to the new recovery code page, and this
      // screen goes with it.
      await app.resetWithRecovery(
        code.trim(),
        fresh,
        hasOthers && signOutOthers,
        webAsksName() ? name.trim() : undefined,
      )
      code = fresh = again = ''
    } catch (err) {
      failure =
        err instanceof VaultError && (err.code === 'bad_password' || err.code === 'bad_code')
          ? 'That recovery code didn’t work. Check it and try again.'
          : `Couldn’t set the new password. ${errorMessage(err)}`
      nudge()
    } finally {
      fresh = again = ''
      busy = false
    }
  }

  /** Back to this computer's own vault, or to choosing another: the way out
   *  when the password of the computer being used is not to hand. */
  async function leave() {
    busy = true
    failure = null
    try {
      await app.disconnectRemote()
    } catch (err) {
      failure = `Couldn’t stop using it. ${errorMessage(err)}`
    } finally {
      busy = false
    }
  }

  async function submit(e: Event) {
    e.preventDefault()
    if (!password || busy || (asksName && !name.trim())) return
    busy = true
    failure = null
    try {
      await app.unlock(password, asksName ? name.trim() : undefined)
      password = ''
    } catch (err) {
      // The raw message is in `app.error`; the screen words it for a person.
      failure =
        err instanceof VaultError && err.code === 'bad_password'
          ? 'That’s not the password.'
          : `Couldn’t unlock. ${errorMessage(err)}`
      nudge()
      // Selected rather than cleared: typing starts it again, and a slip at
      // the end of a long one can still be put right.
      queueMicrotask(() => field?.select())
    } finally {
      busy = false
    }
  }
</script>

<!-- Going, it lets presses through: the app under it is ready. -->
<div
  class="lock"
  data-scene="sky"
  data-sky={sky}
  out:fade|global={{ duration: 260 }}
  onoutrostart={(e: Event) => (e.currentTarget as HTMLElement).classList.add('going')}
>
  <form class="card" class:shake aria-label="Jatayu is locked" onsubmit={forgot ? reset : submit}>
    <div class="mark"><Logo size={60} tile /></div>
    <h1>{forgot ? 'Choose a new password' : `${greetingAt(hour)}.`}</h1>
    {#if forgot}
      <p class="sub">Enter the recovery code you saved, then a new password.</p>
    {/if}
    {#if whose}<p class="whose">Signed in as <b>{whose}</b></p>{/if}

    {#if forgot}
      {#if webAsksName()}
        <input
          class="field pw whom"
          type="text"
          placeholder="Your name"
          aria-label="Your name"
          bind:value={name}
          autocomplete="username"
          autocapitalize="none"
          spellcheck="false"
          disabled={busy}
        />
      {/if}
      <RecoveryCodeField bind:value={code} disabled={busy} />
      <input
        class="field pw gap"
        type="password"
        placeholder="New password"
        aria-label="New password"
        bind:value={fresh}
        autocomplete="new-password"
        disabled={busy}
      />
      <input
        class="field pw gap"
        type="password"
        placeholder="New password again"
        aria-label="New password again"
        bind:value={again}
        autocomplete="new-password"
        disabled={busy}
      />
      {#if resetProblem}<p class="hint">{resetProblem}</p>{/if}
      {#if hasOthers}
        <label class="check-row others-out">
          <input
            type="checkbox"
            checked={signOutOthers}
            onchange={(e) => (signOutChosen = e.currentTarget.checked)}
            disabled={busy}
          />
          <span>
            <b>Sign out other devices</b>
            <small>Every other phone, computer and browser of yours has to connect again.</small>
          </span>
        </label>
      {/if}
      {#if app.gap}<VersionGap gap={app.gap} />{:else if failure}<p class="error" role="alert">
          {failure}
        </p>{/if}
      <button class="btn btn-primary wide" type="submit" disabled={busy || !resetReady}>
        {busy ? 'Setting it…' : 'Set password'}
      </button>
      <button
        class="btn wide plain"
        type="button"
        onclick={() => {
          forgot = false
          failure = null
        }}>Back</button
      >
    {:else}
      {#if asksName}
        <!-- svelte-ignore a11y_autofocus -->
        <input
          class="field pw"
          type="text"
          placeholder="Your name"
          aria-label="Your name"
          bind:value={name}
          autofocus
          autocomplete="username"
          autocapitalize="none"
          spellcheck="false"
          disabled={busy}
        />
      {/if}
      <div class="open" class:gap={asksName}>
        <!-- svelte-ignore a11y_autofocus -->
        <input
          class="field pw"
          type="password"
          placeholder="Password"
          aria-label="Password"
          bind:value={password}
          bind:this={field}
          autofocus={!asksName}
          autocomplete="current-password"
          readonly={busy}
        />
        <button
          class="go"
          class:busy
          type="submit"
          aria-label={busy ? 'Unlocking…' : 'Unlock'}
          disabled={busy || !password || (asksName && !name.trim())}
        >
          <Icon name={busy ? 'refresh' : 'arrow-up'} size={16} weight={2} />
        </button>
      </div>

      {#if app.gap}<VersionGap gap={app.gap} />{:else if failure ?? app.error}<p
          class="error"
          role="alert"
        >
          {failure ?? app.error}
        </p>{/if}

      {#if canReset}
        <button
          class="forgot"
          type="button"
          onclick={() => {
            forgot = true
            failure = null
            password = ''
          }}>Forgot your password?</button
        >
      {/if}
      {#if !pinned && ((app.remote && !isWeb) || app.boot?.ownVaultAside)}
        <button class="forgot" type="button" disabled={busy} onclick={() => void leave()}
          >{app.boot?.ownVaultAside
            ? 'Go back to this phone’s own vault'
            : 'Stop using the other computer'}</button
        >
      {/if}
      {#if listed}
        <p class="hint others">Open another vault</p>
        {#each others as v (v.path)}
          <button
            class="btn btn-outline wide other"
            type="button"
            disabled={busy}
            onclick={() => void app.openOtherVault(v.path)}>{otherVaultNote(v)}</button
          >
        {/each}
      {:else if others.length}
        <button class="forgot" type="button" onclick={() => (listed = true)}
          >Open another vault</button
        >
      {/if}
    {/if}

    {#if isMock}
      <p class="hint demo">This is a demo. The password is <code>jatayu</code></p>
    {/if}
  </form>
</div>

<style>
  /* Over the window rather than in it, so that the app can be drawn under it
     while it fades. */
  .lock {
    position: fixed;
    inset: 0;
    z-index: 39;
    display: flex;
    overflow-y: auto;
    background: var(--scene);
  }
  .lock:global(.going) {
    pointer-events: none;
  }

  /* In the middle while it fits and scrolled to when it does not: an update
     offered on it makes it taller than a small window. */
  .card {
    width: min(328px, 100%);
    margin: auto;
    padding: var(--sp-8) var(--sp-6) 9vh;
    text-align: center;
  }

  /* The mark is an SVG block now, so it centres by layout, not by text. */
  .mark {
    display: flex;
    justify-content: center;
    margin-bottom: var(--sp-4);
  }

  h1 {
    margin-bottom: var(--sp-6);
    font-size: var(--text-2xl);
    font-weight: 600;
    letter-spacing: var(--track-title);
  }
  h1:has(+ .sub) {
    margin-bottom: 0;
  }
  .sub {
    margin-top: var(--sp-1);
    margin-bottom: var(--sp-6);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }

  .whose {
    margin: calc(-1 * var(--sp-5)) 0 var(--sp-5);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }

  .gap {
    margin-top: var(--sp-2);
  }

  .whom {
    margin-bottom: var(--sp-2);
  }

  .plain {
    margin-top: var(--sp-2);
  }

  .forgot {
    margin-top: var(--sp-3);
    padding: 0;
    border: none;
    background: none;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    cursor: pointer;
  }
  .forgot:hover {
    text-decoration: underline;
  }

  /* One under the other, whichever of the two there are. */
  .forgot + .forgot {
    display: block;
    margin-inline: auto;
  }
  .others {
    margin-top: var(--sp-5);
  }
  .others-out {
    margin-top: var(--sp-4);
    text-align: left;
  }
  :global([data-phone]) .others-out {
    min-height: 44px;
  }
  .other {
    height: auto;
    min-height: var(--ctl-lg);
    margin-top: var(--sp-2);
    font-size: var(--text-sm);
    white-space: normal;
  }

  /* Glass on the sky: the rim and the fill are the light through it. */
  .lock :global(.field) {
    height: 40px;
    border: 1px solid rgb(255 255 255 / 0.2);
    background: rgb(255 255 255 / 0.14);
    color: #fff;
  }
  .lock :global(.field::placeholder) {
    color: rgb(255 255 255 / 0.72);
  }
  .lock :global(.field:focus) {
    border-color: rgb(255 255 255 / 0.5);
    background: rgb(255 255 255 / 0.18);
    box-shadow: none;
  }
  .open {
    position: relative;
  }
  .open .pw {
    padding-right: 44px;
  }
  .go {
    position: absolute;
    top: 6px;
    right: 6px;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: var(--radius-sm);
    background: #fff;
    color: var(--deep);
    transition:
      opacity var(--fast) var(--ease),
      background var(--fast) var(--ease);
  }
  .go:disabled:not(.busy) {
    background: rgb(255 255 255 / 0.16);
    color: rgb(255 255 255 / 0.7);
  }
  .go:not(.busy) :global(svg) {
    rotate: 90deg;
  }
  .go.busy :global(svg) {
    animation: ky-spin 0.9s linear infinite;
  }

  .error {
    margin-top: var(--sp-3);
    color: #fff;
    font-weight: 500;
  }
  .wide {
    width: 100%;
    height: var(--ctl-lg);
    margin-top: var(--sp-4);
  }

  .demo {
    margin-top: var(--sp-4);
  }
  .demo code {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    background: rgb(255 255 255 / 0.14);
    padding: 1px 5px;
    border-radius: 4px;
  }

  /* A phone: the card in the middle of what is left above the keyboard --
     the page shrinks to that on Android -- and the page scrolls to it when
     there is no room to be in the middle of, rather than the card's top
     going off the screen. `margin: auto` centres when it fits and is
     top-aligned when it does not, which `place-items: center` is not. */
  :global([data-phone]) .lock {
    padding: calc(var(--safe-top) + var(--sp-4)) calc(var(--safe-right) + var(--sp-4))
      calc(var(--safe-bottom) + var(--sp-4)) calc(var(--safe-left) + var(--sp-4));
  }
  :global([data-phone]) .card {
    padding: var(--sp-6) var(--sp-5) var(--sp-5);
  }
  :global([data-phone]) .wide {
    height: 44px;
  }
  :global([data-phone]) .lock :global(.field) {
    height: 48px;
  }
  :global([data-phone]) .go {
    top: 6px;
    right: 6px;
    width: 36px;
    height: 36px;
  }
  :global([data-phone]) .forgot {
    min-height: 44px;
  }

  /* The nudge is a motion; the message under it says the same thing, so
     somebody who asked for less of it loses nothing. */
  @media (prefers-reduced-motion: no-preference) {
    .shake {
      animation: shake 0.4s var(--ease);
    }
  }
  @keyframes shake {
    10%,
    90% {
      transform: translateX(-2px);
    }
    20%,
    80% {
      transform: translateX(4px);
    }
    30%,
    50%,
    70% {
      transform: translateX(-7px);
    }
    40%,
    60% {
      transform: translateX(7px);
    }
  }
</style>
