<script lang="ts">
  // Bringing a vault back from a backup: where the backups are, which copy and
  // what opens it, and then the wait.
  //
  // One full screen for both days it happens on: a new computer or phone being
  // set up, and Settings → Backup on one that has a vault. Nothing here is
  // changed until the copy is whole -- it goes in a folder of its own -- so
  // Stop and Back are safe at every step. See docs/plans/restore-in-app.md.
  import { onDestroy, untrack } from 'svelte'
  import { api, mobileShell } from '../../lib/api'
  import { errorMessage } from '../../lib/errors'
  import { plural } from '../../lib/format'
  import {
    normalizeDestination,
    progressValue,
    restoreNote,
    sentence,
    usesStoredKey,
    whenLabel,
  } from '../../lib/settings/backup'
  import { appLock } from '../../lib/phone/applock.svelte'
  import { app } from '../../lib/state.svelte'
  import { focusOnMount, trapFocus } from '../../lib/ui/focus'
  import { notify } from '../../lib/ui/notify.svelte'
  import {
    VaultError,
    type BackupLook,
    type BackupProgress,
    type Destination,
  } from '../../lib/types'
  import RecoveryCodeField from '../shell/RecoveryCodeField.svelte'
  import DestinationFields from '../settings/parts/DestinationFields.svelte'
  import Meter from '../ui/Meter.svelte'
  import Stage from './Stage.svelte'

  let {
    from = null,
    replacing = false,
    onback,
  }: {
    /** Start at a copy at this place, rather than at "where are they?". */
    from?: { destination: Destination; snapshot: string | null } | null
    /** There is a vault open here already, which this takes the place of. */
    replacing?: boolean
    onback: () => void
  } = $props()

  type Step = 'where' | 'copy' | 'working'
  let step = $state<Step>(untrack(() => (from ? 'copy' : 'where')))
  let error = $state<string | null>(null)
  let busy = $state(false)

  // ── Where they are ──────────────────────────────────────────────────

  let destination = $state<Destination | null>(untrack(() => from?.destination ?? null))
  let accessKeyId = $state('')
  let secretAccessKey = $state('')
  const accessKey = $derived(
    usesStoredKey(destination) && accessKeyId.trim() && secretAccessKey.trim()
      ? { accessKeyId: accessKeyId.trim(), secretAccessKey: secretAccessKey.trim() }
      : null,
  )
  /** Enough is filled in to go and look. */
  const placed = $derived.by(() => {
    const d = destination
    if (!d) return false
    if (d.type === 'folder') return d.path.trim() !== ''
    if (d.type === 'phoneFolder') return d.uri !== ''
    return d.bucket.trim() !== '' && (!usesStoredKey(d) || !!accessKey || !!from)
  })

  // ── Which copy, and what opens it ───────────────────────────────────

  let look = $state<BackupLook | null>(null)
  /** The copy's name; the newest is chosen until another is. */
  let snapshot = $state('')
  let password = $state('')
  let forgot = $state(false)
  let code = $state('')
  let fresh = $state('')
  let again = $state('')
  /** Said yes to a copy that has no password. */
  let sure = $state(false)

  const freshProblem = $derived(
    fresh && fresh.length < 8
      ? 'Use at least 8 characters.'
      : again && fresh !== again
        ? 'The two passwords don’t match.'
        : null,
  )
  const ready = $derived(
    !!look &&
      (!look.encrypted
        ? sure
        : forgot
          ? code.trim() !== '' && fresh.length >= 8 && fresh === again
          : password !== ''),
  )

  async function find() {
    if (busy || !destination) return
    busy = true
    error = null
    try {
      const found = await api.lookAtBackup(
        normalizeDestination($state.snapshot(destination)),
        accessKey,
      )
      look = found
      const wanted = from?.snapshot
      snapshot = found.copies.some((c) => c.name === wanted) ? wanted! : found.copies[0]!.name
      step = 'copy'
    } catch (e) {
      error = sentence(errorMessage(e))
    } finally {
      busy = false
    }
  }
  if (untrack(() => from)) void find()

  // ── Restoring ───────────────────────────────────────────────────────

  let progress = $state<BackupProgress | null>(null)
  let stopping = $state(false)
  /** This screen is still up: the window can lock itself in the meantime. */
  let here = true
  onDestroy(() => (here = false))

  async function restore() {
    if (busy || !ready || !destination || !look) return
    busy = true
    error = null
    stopping = false
    progress = null
    step = 'working'
    const locked = look.encrypted
    const recovery = locked && forgot ? { code: code.trim(), next: fresh } : null
    const poll = setInterval(() => {
      api.restoreProgress().then(
        (p) => (progress = p ?? progress),
        () => {},
      )
    }, 500)
    try {
      const back = await api.restoreBackup({
        destination: normalizeDestination($state.snapshot(destination)),
        accessKey,
        // The newest is asked for as "the newest", so that one which turns out
        // not to open is passed over for the one before it.
        snapshot: snapshot === look.copies[0]!.name ? null : snapshot,
        password: locked && !forgot ? password : null,
        recoveryCode: recovery?.code ?? null,
        allowUnencrypted: !locked,
      })
      // Left alone until this window locked itself: the vault opens, but it
      // is for the lock screen to ask who is there.
      const mayUnlock = here
      await app.openRestored({
        path: back.path,
        filesFolder: back.report.filesFolder,
        password: mayUnlock && locked && !forgot ? password : null,
        recovery: mayUnlock ? recovery : null,
      })
      // The newest was asked for, and an older one is what there is.
      const { snapshot: got, passedOver } = back.report
      if (passedOver.length) {
        const made = look.copies.find((c) => c.name === got)?.created
        notify.warn('An older copy was restored', {
          body: `${plural(passedOver.length, 'newer copy', 'newer copies')} couldn’t be opened.${made ? ` This one is from ${whenLabel(made)}.` : ''}`,
        })
      }
      // A phone keeps its vault's key, so its own lock stands in front of it,
      // as for a vault made here.
      if (mobileShell && !replacing) void appLock.turnOnForNewVault()
    } catch (e) {
      step = 'copy'
      const refused = e instanceof VaultError && e.code === 'bad_password'
      if (!stopping)
        error = refused
          ? forgot
            ? 'That recovery code didn’t work. Check it and try again.'
            : 'That password didn’t work. Try the one your vault had when it was last backed up.'
          : `Couldn’t restore it. ${sentence(errorMessage(e))}`
    } finally {
      clearInterval(poll)
      busy = false
    }
  }

  function stop() {
    stopping = true
    void api.cancelRestore()
  }

  function useCode(yes: boolean) {
    forgot = yes
    error = null
  }

  /** Over a window that is still there behind it, this is a dialog; before
   *  there is a vault it is the page. */
  function modal(node: HTMLElement) {
    if (replacing) return trapFocus(node)
  }

  function back() {
    error = null
    if (step === 'copy' && !from) step = 'where'
    else onback()
  }
</script>

<div
  class="restore"
  class:over={replacing}
  role={replacing ? 'dialog' : undefined}
  aria-modal={replacing ? 'true' : undefined}
  aria-label={replacing ? 'Restore from a backup' : undefined}
  use:modal
>
  {#if step === 'where'}
    <Stage
      mark="wing"
      title="Restore from a backup"
      line="Where are your backups? It’s the place you chose in Settings → Backup."
      onback={back}
      {error}
      next={{ label: busy ? 'Looking…' : 'Continue', run: find, busy, disabled: !placed }}
    >
      <div class="set-card">
        <DestinationFields
          label="Where your backups are"
          restoring
          bind:destination
          bind:accessKeyId
          bind:secretAccessKey
        />
      </div>
    </Stage>
  {:else if step === 'copy'}
    <Stage
      mark="wing"
      title={look ? `Restore “${look.name}”` : 'Restore a copy'}
      line={look
        ? replacing
          ? 'It opens in place of the vault you have now, which is kept. You can go back to it in Settings → Backup.'
          : `Found ${plural(look.copies.length, 'copy', 'copies')}. Everything in the one you choose comes back.`
        : busy
          ? 'Looking at your backups…'
          : null}
      onback={back}
      {error}
      next={look
        ? { label: 'Restore', run: restore, disabled: !ready, busy }
        : { label: busy ? 'Looking…' : 'Try again', run: find, busy }}
    >
      {#if look}
        <label class="field-label" for="rs-copy">Copy</label>
        <select id="rs-copy" class="field" bind:value={snapshot}>
          {#each look.copies as c, i (c.name)}
            <option value={c.name}>{whenLabel(c.created)}{i === 0 ? ' (newest)' : ''}</option>
          {/each}
        </select>

        {#if !look.encrypted}
          <label class="check-row second">
            <input type="checkbox" bind:checked={sure} />
            <span>
              <b>These are my backups</b>
              <small>They have no password, so Jatayu can’t check who made them.</small>
            </span>
          </label>
        {:else if forgot}
          <div class="second"><RecoveryCodeField bind:value={code} /></div>
          <label class="field-label second" for="rs-new">New password</label>
          <input
            id="rs-new"
            class="field"
            type="password"
            autocomplete="new-password"
            placeholder="At least 8 characters"
            bind:value={fresh}
          />
          <label class="field-label second" for="rs-again">New password again</label>
          <input
            id="rs-again"
            class="field"
            type="password"
            autocomplete="new-password"
            bind:value={again}
          />
          {#if freshProblem}<p class="hint">{freshProblem}</p>{/if}
          <button type="button" class="btn btn-sm way" onclick={() => useCode(false)}
            >Use the password instead</button
          >
        {:else}
          <label class="field-label second" for="rs-pw">Its password</label>
          <input
            id="rs-pw"
            class="field"
            data-first
            type="password"
            autocomplete="current-password"
            bind:value={password}
            use:focusOnMount
          />
          <p class="hint">The password the vault had when it was last backed up.</p>
          {#if look.recoveryCode}
            <button type="button" class="btn btn-sm way" onclick={() => useCode(true)}
              >Use your recovery code instead</button
            >
          {/if}
        {/if}
      {/if}
    </Stage>
  {:else}
    <Stage
      mark="wing"
      title="Restoring your vault"
      line="Keep Jatayu open{mobileShell
        ? ' and this screen on'
        : ''}. A large vault can take a while."
      later={{ label: stopping ? 'Stopping…' : 'Stop', run: stop }}
    >
      <Meter
        label={progress && progress.filesTotal > 0 ? 'Copying' : 'Getting ready'}
        value={progress ? progressValue(progress) : 0}
        note={progress ? restoreNote(progress) : undefined}
      />
    </Stage>
  {/if}
</div>

<style>
  .restore {
    height: 100%;
  }
  /* From Settings: over the window, as the recovery code is. */
  .over {
    position: fixed;
    inset: 0;
    z-index: 1000;
    background: var(--stage);
  }
  .second {
    margin-top: var(--sp-4);
  }
  .way {
    margin-top: var(--sp-3);
  }
  .hint {
    margin-top: var(--sp-2);
  }
  .check-row small {
    display: block;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
</style>
