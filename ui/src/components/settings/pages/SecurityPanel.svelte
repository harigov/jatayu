<script lang="ts">
  // Settings → Security: how the vault is kept shut.
  //
  // A phone has its own app lock. The rest is an encrypted vault's: the idle
  // locks, what opens it without a password, the password and the recovery
  // code. A vault with no password has nothing to lock, and says so.

  import { onDestroy } from 'svelte'
  import { api, isWeb, mobileShell, webAsksName } from '../../../lib/api'
  import { appLock, methodName } from '../../../lib/phone/applock.svelte'
  import { focusOnMount } from '../../../lib/ui/focus'
  import { keysLabel } from '../../../lib/ui/keys'
  import { userAgentMac } from '../../../lib/platform'
  import { app } from '../../../lib/state.svelte'
  import ActivityKeptSection from '../parts/ActivityKeptSection.svelte'
  import AppLockCard from '../parts/AppLockCard.svelte'
  import RecoveryCode from '../../shell/RecoveryCode.svelte'
  import ActionRow from '../ActionRow.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'
  import RemoteNote from '../parts/RemoteNote.svelte'
  import WakeContactPanel from '../parts/WakeContactPanel.svelte'

  const status = $derived(app.status)

  // ── Locking ────────────────────────────────────────────────────────────

  // The same binding `shortcuts.svelte.ts` has `mod+l` doing, spelled out from
  // the one place that knows the platform's own glyph for it.
  const LOCK_SHORTCUT = keysLabel('mod+l', userAgentMac)

  const LOCK_CHOICES = [
    { label: 'Never', value: 0 },
    { label: '1 min', value: 60 },
    { label: '5 min', value: 300 },
    { label: '15 min', value: 900 },
    { label: '1 hour', value: 3600 },
  ]

  // Longer than the screen's, and starting at never, because these are the
  // hours a vault is asleep rather than the minutes a window is idle.
  const KEY_CHOICES = [
    { label: 'Never', value: 0 },
    { label: '1 hour', value: 3600 },
    { label: '8 hours', value: 28_800 },
    { label: '24 hours', value: 86_400 },
  ]

  async function setAutoLock(seconds: number) {
    await api.setAutoLock(seconds)
    app.status = await api.status()
  }

  async function setForgetKey(seconds: number) {
    await api.setForgetKey(seconds)
    app.status = await api.status()
  }

  // ── Opening ────────────────────────────────────────────────────────────

  /** What happened to the switch in this section, said under it. */
  let notice = $state<string | null>(null)
  let keyPassword = $state('')

  let opensItself = $state(app.opensItself)
  let askingForKey = $state(false)

  /**
   * Turning it on asks for the password; turning it off does not.
   *
   * The asymmetry is the point. This is the one switch whose whole effect is
   * that the password stops being needed, so switching it *on* should cost the
   * password once, from somebody who knows it. Switching it off only ever
   * makes things stricter, and should not be gated behind a thing somebody may
   * have turned this on precisely because they cannot remember.
   */
  async function setOpensItself(on: boolean) {
    notice = null
    if (on) {
      askingForKey = true
      return
    }
    try {
      opensItself = await api.setOpensItself(false, null)
      app.noteOpensItself(opensItself)
      notice = 'Jatayu will ask for your password again.'
    } catch (err) {
      notice = err instanceof Error ? err.message : String(err)
    }
  }

  async function confirmOpensItself(e: Event) {
    e.preventDefault()
    try {
      opensItself = await api.setOpensItself(true, keyPassword)
      app.noteOpensItself(opensItself)
      notice = 'This computer now keeps the key.'
    } catch (err) {
      notice = err instanceof Error ? err.message : String(err)
    } finally {
      keyPassword = ''
      askingForKey = false
    }
  }

  function cancelKey() {
    keyPassword = ''
    askingForKey = false
    askingRemoteKey = false
    askingTrust = false
  }

  // The same choice for a window on a vault on another computer that keeps no
  // half of its key: signing in here is the lock (`set_trusts_login`). On
  // asks for the password and off does not, for the reason `setOpensItself`
  // gives.
  let trustsLogin = $state(app.trustsLogin)
  let askingTrust = $state(false)

  async function setTrustsLogin(on: boolean) {
    notice = null
    if (on) {
      askingTrust = true
      return
    }
    try {
      trustsLogin = await api.setTrustsLogin(false, null)
      app.noteTrustsLogin(trustsLogin)
      notice = 'This window will lock itself again when left alone.'
    } catch (err) {
      notice = err instanceof Error ? err.message : String(err)
    }
  }

  async function confirmTrustsLogin(e: Event) {
    e.preventDefault()
    try {
      trustsLogin = await api.setTrustsLogin(true, keyPassword)
      app.noteTrustsLogin(trustsLogin)
      notice = 'This window stays open while you’re signed in to this computer.'
    } catch (err) {
      notice = err instanceof Error ? err.message : String(err)
    } finally {
      keyPassword = ''
      askingTrust = false
    }
  }

  // The same switch for somebody's vault on a shared server: this device
  // holds half the key (`enable_remote_unlock`). Turning it on asks for the
  // password and off does not, for the reason `setOpensItself` gives.
  let remoteUnlock = $state(app.opensItself)
  let askingRemoteKey = $state(false)

  async function setRemoteUnlock(on: boolean) {
    notice = null
    if (on) {
      askingRemoteKey = true
      return
    }
    try {
      remoteUnlock = await api.disableRemoteUnlock()
      app.noteOpensItself(remoteUnlock)
      notice = 'Jatayu will ask for your password again after the server restarts.'
    } catch (err) {
      notice = err instanceof Error ? err.message : String(err)
    }
  }

  async function confirmRemoteUnlock(e: Event) {
    e.preventDefault()
    try {
      remoteUnlock = await api.enableRemoteUnlock(keyPassword)
      app.noteOpensItself(remoteUnlock)
      notice = 'This device now helps open your vault.'
    } catch (err) {
      notice = err instanceof Error ? err.message : String(err)
    } finally {
      keyPassword = ''
      askingRemoteKey = false
    }
  }

  // ── Password ───────────────────────────────────────────────────────────

  let changing = $state(false)
  let current = $state('')
  let next = $state('')
  let repeat = $state('')
  /** What happened to the password change, said in its own section. */
  let passwordNotice = $state<string | null>(null)
  // A vault on another computer has other devices signed in to it. Signing
  // them out is offered off on your own computer, and on where several people
  // share one. This computer's own window has nothing to offer.
  const hasOthers = $derived(!!app.remote || isWeb)
  let signOutChosen = $state<boolean | null>(null)
  const signOutOthers = $derived(signOutChosen ?? (app.onSharedServer || webAsksName()))

  async function changePassword(e: Event) {
    e.preventDefault()
    passwordNotice = null
    try {
      await api.changePassword(current, next)
      // Said of the password first: signing the others out is its own step,
      // and says so itself if it fails.
      passwordNotice = 'Password changed.'
      if (hasOthers && signOutOthers) await app.signOutOtherDevices()
      current = ''
      next = ''
      repeat = ''
      changing = false
    } catch (err) {
      // Left open, with what was typed, so a wrong current password is a
      // retry and not a start over.
      passwordNotice = err instanceof Error ? err.message : String(err)
    }
  }

  // ── Recovery code ──────────────────────────────────────────────────────
  //
  // A second way in for somebody who forgets their password. Asking for a
  // code asks the password; the code is shown once.

  let recoveryAsk = $state<'make' | 'remove' | null>(null)
  let recoveryPassword = $state('')
  let recoveryShown = $state<string | null>(null)
  let recoveryNotice = $state<string | null>(null)

  const showsRecovery = $derived(!!status?.encrypted)

  // Making a code ends the old one, and the new one is shown only here. Leaving
  // the page, by the rail or a phone's back, must not lose it, whether it is on
  // screen or still being made: it goes to the window's own recovery page.
  let gone = false
  function hold(code: string) {
    app.showRecovery(code, async () => {
      app.screen = app.status?.unlocked ? 'main' : 'locked'
    })
  }
  onDestroy(() => {
    gone = true
    const code = recoveryShown
    // Not when the whole window has gone elsewhere, as it does on locking.
    if (code && app.screen === 'main') queueMicrotask(() => hold(code))
  })

  async function confirmRecovery(e: Event) {
    e.preventDefault()
    const asked = recoveryAsk
    recoveryNotice = null
    try {
      if (asked === 'make') {
        const { code } = await api.setRecoveryCode(recoveryPassword)
        if (gone) hold(code)
        else recoveryShown = code
      } else if (asked === 'remove') {
        await api.clearRecoveryCode(recoveryPassword)
        recoveryNotice = 'Recovery code removed.'
      }
      app.status = await api.status()
      recoveryAsk = null
    } catch (err) {
      // Left open, so a wrong password is a retry.
      recoveryNotice = err instanceof Error ? err.message : String(err)
    } finally {
      recoveryPassword = ''
    }
  }
</script>

<!-- The one password that stands between a switch and what it turns on. -->
{#snippet keyForm(submit: (e: Event) => Promise<void>, button: string)}
  <form class="set-pad form" onsubmit={(e) => void submit(e)}>
    <input
      class="field"
      type="password"
      placeholder="Your vault password"
      aria-label="Your vault password"
      bind:value={keyPassword}
      autocomplete="current-password"
      use:focusOnMount
    />
    <span class="set-buttons end">
      <button class="btn" type="button" onclick={cancelKey}>Cancel</button>
      <button class="btn btn-primary" type="submit" disabled={!keyPassword}>{button}</button>
    </span>
  </form>
{/snippet}

{#snippet said(text: string | null)}
  {#if text}<p class="set-pad" role="status">{text}</p>{/if}
{/snippet}

{#snippet risk()}
  <p class="set-pad risk">
    Your vault is then only as safe as this computer’s sign-in. Anyone signed in as you can read it.
  </p>
{/snippet}

{#if mobileShell}<AppLockCard />{/if}

{#if !status?.encrypted}
  {#if !mobileShell}
    <SettingsSection title="No password">
      <p class="set-pad">
        This vault isn’t encrypted, so it can’t be locked. Anyone with its files can read it.
      </p>
    </SettingsSection>
  {/if}
{:else}
  <SettingsSection title="Locking">
    <!-- Suspended rather than hidden while the key is in the keychain: the
         choice underneath is still there, waiting, for the day that switch
         goes off again. A window that trusts its login is not suspended: the
         choice is the vault's, and its other windows and devices follow it. -->
    <ChoiceRow
      label="Lock after"
      hint={opensItself
        ? `Off because this computer keeps the key. ${LOCK_SHORTCUT} locks it.`
        : trustsLogin
          ? 'Not on this computer, where signing in is the lock. Other devices still follow it.'
          : appLock.on
            ? `Left alone this long, Jatayu locks and asks for ${methodName(appLock.view?.method)}.`
            : 'After this long unused, Jatayu asks for your password.'}
      info={opensItself || trustsLogin || appLock.on
        ? null
        : 'Your vault stays open behind the locked window.'}
      value={status.autoLockSeconds}
      options={LOCK_CHOICES}
      disabled={opensItself}
      onchange={setAutoLock}
    />
    {#if app.vaultOnThisPhone}
      <p class="set-pad">This phone keeps the key so Jatayu can work in the background.</p>
    {:else}
      <ChoiceRow
        label="Forget the key after"
        hint={opensItself
          ? `Off because this computer keeps the key.`
          : 'Also stops phones, other windows and routines until you enter your password.'}
        info="While your vault is unlocked, {app.vaultPlaceShort} lets your other windows, devices and routines use it. Quitting forgets the key."
        value={status.forgetKeySeconds}
        options={KEY_CHOICES}
        disabled={opensItself}
        onchange={setForgetKey}
      />
    {/if}
  </SettingsSection>

  <!-- The keychain is the desktop's, so nothing a browser on web access can
       reach. Each switch is driven by its own state and answers nothing, so it
       goes straight back: turning one on only opens the password step, and a
       cancelled or refused attempt must not leave it saying the key is kept. -->
  {#if app.onSharedServer && !isWeb}
    <!-- Somebody's vault on a shared server: the key is split, one half on
         this device and one on the server, and neither opens anything alone. -->
    <SettingsSection title="Opening">
      <SwitchRow
        label="Open this vault when this device connects"
        hint="After a server restart it opens without a password. Removing this device stops that."
        info="This device and the server each keep half the key. Neither can open your vault alone."
        checked={remoteUnlock}
        onchange={() => void setRemoteUnlock(!remoteUnlock)}
      />
      {#if askingRemoteKey}{@render keyForm(confirmRemoteUnlock, 'Turn on')}{/if}
      {@render said(notice)}
    </SettingsSection>
    <!-- Beside it: how the server reaches this person after a restart, while
         the vault is still shut. -->
    <WakeContactPanel />
  {:else if app.onSharedServer}
    <RemoteNote
      say="To be told when the server restarts, set it up in the Jatayu app on a phone or computer."
    />
  {:else if app.remote && !isWeb && !mobileShell}
    <!-- A vault on another computer that holds one person's vault. Its key is
         that computer's; what is this computer's is this window's own lock,
         and the person may say their login here stands in for it. -->
    <SettingsSection title="Opening">
      <SwitchRow
        label="Stay open on this computer"
        hint="This window won’t lock itself while you’re signed in here."
        info="{LOCK_SHORTCUT} locks it. If the computer holding your vault restarts or forgets the key, this window asks for your password. To avoid that, turn on “Open without a password” there."
        checked={trustsLogin}
        onchange={() => void setTrustsLogin(!trustsLogin)}
      />
      {@render risk()}
      {#if askingTrust}{@render keyForm(confirmTrustsLogin, 'Stay open')}{/if}
      {@render said(notice)}
    </SettingsSection>
  {:else if !isWeb && !mobileShell}
    <SettingsSection title="Opening">
      <SwitchRow
        label="Open without a password when the app starts"
        hint="This computer keeps the key, and both auto-lock timers stop."
        info="Signing in to this computer unlocks your vault. {LOCK_SHORTCUT} still locks it. Routines such as your morning brief then run after a restart, if Jatayu starts when you sign in (Settings → General)."
        checked={opensItself}
        onchange={() => void setOpensItself(!opensItself)}
      />
      {@render risk()}
      {#if askingForKey}{@render keyForm(confirmOpensItself, 'Turn on')}{/if}
      {@render said(notice)}
    </SettingsSection>
  {/if}

  <SettingsSection title="Password">
    {#if changing}
      <form class="set-pad form" onsubmit={changePassword}>
        <input
          class="field"
          type="password"
          placeholder="Current password"
          aria-label="Current password"
          bind:value={current}
          autocomplete="current-password"
        />
        <input
          class="field"
          type="password"
          placeholder="New password"
          aria-label="New password"
          bind:value={next}
          autocomplete="new-password"
        />
        <input
          class="field"
          type="password"
          placeholder="Repeat new password"
          aria-label="Repeat new password"
          bind:value={repeat}
          autocomplete="new-password"
        />
        <p>
          At least 8 characters.
          {#if repeat && next !== repeat}The two new passwords don’t match.{/if}
        </p>
        <p>Older backups still open with your old password. If someone learned it, delete them.</p>
        {#if hasOthers}
          <label class="check-row others-out">
            <input
              type="checkbox"
              checked={signOutOthers}
              onchange={(e) => (signOutChosen = e.currentTarget.checked)}
            />
            <span>
              <b>Sign out other devices</b>
              <small
                >Every other phone, computer and browser of yours has to connect again. Left signed
                in, they need the new password after the computer holding your vault restarts.</small
              >
            </span>
          </label>
        {/if}
        <span class="set-buttons end">
          <button
            class="btn"
            type="button"
            onclick={() => {
              changing = false
              current = next = repeat = ''
            }}
          >
            Cancel
          </button>
          <button
            class="btn btn-primary"
            type="submit"
            disabled={next.length < 8 || next !== repeat}
          >
            Change
          </button>
        </span>
      </form>
    {:else}
      <ActionRow label="Change password" button="Change…" onclick={() => (changing = true)} />
    {/if}
    {@render said(passwordNotice)}
  </SettingsSection>

  {#if showsRecovery}
    <SettingsSection title="Recovery code">
      <SettingRow
        label={status.recoverySet ? 'A recovery code is set' : 'No recovery code is set'}
        hint={status.recoverySet
          ? 'The only way back in if you forget your password. Nobody can look it up.'
          : 'Without it, a forgotten password can’t be reset, even by the server’s owner.'}
      >
        {#if !recoveryAsk}
          <span class="set-buttons end">
            <button type="button" class="btn btn-outline" onclick={() => (recoveryAsk = 'make')}>
              {status.recoverySet ? 'Make a new recovery code…' : 'Set a recovery code…'}
            </button>
            {#if status.recoverySet}
              <button
                type="button"
                class="btn btn-outline"
                onclick={() => (recoveryAsk = 'remove')}
              >
                Remove
              </button>
            {/if}
          </span>
        {/if}
      </SettingRow>
      {#if recoveryAsk}
        <form class="set-pad form" onsubmit={confirmRecovery}>
          <input
            class="field"
            type="password"
            placeholder="Your vault password"
            aria-label="Your vault password"
            bind:value={recoveryPassword}
            autocomplete="current-password"
            use:focusOnMount
          />
          <span class="set-buttons end">
            <button
              class="btn"
              type="button"
              onclick={() => {
                recoveryAsk = null
                recoveryPassword = ''
              }}>Cancel</button
            >
            <button class="btn btn-primary" type="submit" disabled={!recoveryPassword}>
              {recoveryAsk === 'make' ? 'Make the code' : 'Remove the code'}
            </button>
          </span>
        </form>
      {/if}
      {@render said(recoveryNotice)}
    </SettingsSection>
  {/if}
{/if}

<ActivityKeptSection />

{#if recoveryShown}
  <RecoveryCode
    code={recoveryShown}
    heading="Your new recovery code"
    onDone={() => {
      recoveryShown = null
    }}
  />
{/if}

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  p {
    margin: 0;
  }
  :global([data-phone]) .others-out {
    min-height: 44px;
  }
  /* The one sentence that says what staying open risks, set off from the plain
     description above it. */
  .risk {
    color: color-mix(in oklab, var(--warning) 70%, var(--fg));
  }
</style>
