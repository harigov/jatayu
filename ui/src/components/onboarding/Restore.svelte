<script lang="ts">
  // Bringing a vault back from a backup: where the backups are, which copy and
  // what opens it, and then the wait.
  //
  // One full screen for both days it happens on: a new computer or phone being
  // set up, and Settings → Backup on one that has a vault. Nothing here is
  // changed until the copy is whole -- it goes in a folder of its own -- so
  // Stop and Back are safe at every step. The restore itself is
  // `settings/restore.svelte.ts`'s, and goes on without this screen. See
  // docs/plans/restore-in-app.md.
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
  import { restores, type RestoreFrom } from '../../lib/settings/restore.svelte'
  import { appLock } from '../../lib/phone/applock.svelte'
  import { closesOnBack } from '../../lib/phone/phone.svelte'
  import { app } from '../../lib/state.svelte'
  import { focusOnMount, trapFocus } from '../../lib/ui/focus'
  import { notify } from '../../lib/ui/notify.svelte'
  import { VaultError, type BackupLook, type BroughtBack, type Destination } from '../../lib/types'
  import RecoveryCodeField from '../shell/RecoveryCodeField.svelte'
  import DestinationFields from '../settings/parts/DestinationFields.svelte'
  import LeftOut from '../settings/parts/LeftOut.svelte'
  import Meter from '../ui/Meter.svelte'
  import Stage from './Stage.svelte'

  let {
    from = null,
    replacing = false,
    onback,
  }: {
    /** Start at a copy at this place, rather than at "where are they?". */
    from?: RestoreFrom
    /** There is a vault open here already, which this takes the place of. */
    replacing?: boolean
    onback: () => void
  } = $props()

  type Step = 'where' | 'copy' | 'working'
  let step = $state<Step>(untrack(() => (from ? 'copy' : 'where')))
  /** What to show: this screen's own step, or, when it has come back to a
   *  restore that went on without it, where that is. */
  const shown = $derived(restores.running ? 'working' : restores.ready ? 'ready' : step)
  let error = $state<string | null>(untrack(() => restores.failed))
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
  /** Where that was found: the fields can be typed in while it is looked at. */
  let found: { destination: Destination; accessKey: typeof accessKey } | null = null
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
    const at = { destination: normalizeDestination($state.snapshot(destination)), accessKey }
    try {
      const seen = await api.lookAtBackup(at.destination, at.accessKey)
      found = at
      look = seen
      const wanted = from?.snapshot
      snapshot = seen.copies.some((c) => c.name === wanted) ? wanted! : seen.copies[0]!.name
      // Another place, so nothing said or typed about the last one holds.
      sure = forgot = false
      password = code = fresh = again = ''
      step = 'copy'
    } catch (e) {
      error = sentence(errorMessage(e))
    } finally {
      busy = false
    }
  }
  // Not over a restore this screen has come back to; and why the last one
  // failed is still worth saying once the copies are listed again.
  if (untrack(() => from && shown === 'copy')) {
    const before = untrack(() => error)
    void find().then(() => (error ??= before))
  }

  // ── Restoring ───────────────────────────────────────────────────────

  /** What opens the copy just restored, kept while this screen says what
   *  could not be put back as it was. */
  let opener: { typed: string | null; recovery: { code: string; next: string } | null } | null =
    null
  const result = $derived(restores.ready?.report)
  const leftOut = $derived(result?.skipped ?? [])
  const renamed = $derived(result?.renamed ?? [])

  const progress = $derived(restores.progress)
  /** This screen is still up: the window can lock itself in the meantime. */
  let here = true
  onDestroy(() => (here = false))

  async function restore() {
    if (busy || !ready || !found || !look) return
    busy = true
    error = null
    step = 'working'
    const locked = look.encrypted
    const recovery = locked && forgot ? { code: code.trim(), next: fresh } : null
    const typed = locked && !forgot ? password : null
    let back: BroughtBack
    try {
      back = await restores.run({
        ...found,
        // The newest is asked for as "the newest", so that one which turns out
        // not to open is passed over for the one before it.
        snapshot: snapshot === look.copies[0]!.name ? null : snapshot,
        password: typed,
        recoveryCode: recovery?.code ?? null,
        allowUnencrypted: !locked,
      })
    } catch (e) {
      step = 'copy'
      busy = false
      if (restores.stopping) return
      if (!here) return restores.failedUnseen(e)
      const refused = e instanceof VaultError && e.code === 'bad_password'
      error = refused
        ? forgot
          ? 'That recovery code didn’t work. Check it and try again.'
          : 'That password didn’t work. Try the one your vault had when it was last backed up.'
        : `Couldn’t restore it. ${sentence(errorMessage(e))}`
      return
    }
    // The newest was asked for, and an older one is what there is.
    const { snapshot: got, passedOver } = back.report
    const made = look.copies.find((c) => c.name === got)?.created
    const changed = back.report.skipped.length > 0 || back.report.renamed.length > 0
    if (changed) opener = { typed, recovery }
    // Nobody is looking, or it was stopped too late to stop: the vault that is
    // open is not swapped for this one until somebody says so. Nor is one that
    // could not be put back as it was, until that has been read.
    if (!here) restores.finishedUnseen(back)
    else if (restores.stopping || changed) restores.ready = back
    else await open(back, typed, recovery)
    if (passedOver.length)
      notify.warn('An older copy was restored', {
        body: `${plural(passedOver.length, 'newer copy', 'newer copies')} couldn’t be opened.${made ? ` This one is from ${whenLabel(made)}.` : ''}`,
      })
  }

  /** Open it, with what opened the backup if that is still at hand: without,
   *  it opens at its lock screen. */
  async function open(
    back: BroughtBack,
    typed: string | null = null,
    recovery: { code: string; next: string } | null = null,
  ) {
    // Not "ready" again behind the vault it has become.
    step = 'working'
    restores.ready = null
    await app.openRestored({ path: back.path, password: typed, recovery })
    restores.close()
    // A phone keeps its vault's key, so its own lock stands in front of it,
    // as for a vault made here.
    if (mobileShell && !replacing) void appLock.turnOnForNewVault()
  }

  /** Open the restored vault from the screen that says what was left out,
   *  and let its backups go on if that was asked for. */
  async function openReady(carryOn = false) {
    const waiting = restores.ready
    if (!waiting) return
    await open(waiting, opener?.typed ?? null, opener?.recovery ?? null)
    if (!carryOn) return
    try {
      // Only the vault just restored: one left at its lock screen, or not
      // opened at all, keeps waiting.
      if (app.status?.unlocked && app.status.path === waiting.path) {
        await api.carryOnBackups()
        return
      }
    } catch {
      // Said below, with where to try again.
    }
    notify.warn('Backups are still waiting', {
      body: 'Choose Carry on backing up in Settings → Backup.',
    })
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
    if (shown === 'copy' && !from) step = 'where'
    else onback()
  }
  // A phone's back button, where the screen has no Back of its own. A restore
  // going on is only put out of sight.
  closesOnBack(
    () => replacing && (shown === 'working' || shown === 'ready'),
    () => onback(),
  )
</script>

<div
  class="restore"
  class:over={replacing}
  role={replacing ? 'dialog' : undefined}
  aria-modal={replacing ? 'true' : undefined}
  aria-label={replacing ? 'Restore from a backup' : undefined}
  use:modal
>
  {#if shown === 'where'}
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
  {:else if shown === 'copy'}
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
  {:else if shown === 'ready'}
    <Stage
      mark="wing"
      title="Your restored vault is ready"
      line={replacing
        ? 'It opens in place of the vault you have now, which is kept. To open it later, go to the Copies tab in Settings → Backup.'
        : null}
      later={replacing ? { label: 'Not now', run: onback } : null}
      next={{ label: 'Open it', run: () => void openReady() }}
    >
      {#if leftOut.length > 0 || renamed.length > 0}
        <LeftOut skipped={leftOut} {renamed} />
      {/if}
      {#if leftOut.length > 0}
        <p class="hint">
          New backups wait until you choose Carry on backing up, here (which also opens it) or in
          Settings → Backup: older copies that hold these files are deleted in time.
        </p>
        <button type="button" class="btn btn-sm way" onclick={() => void openReady(true)}
          >Carry on backing up</button
        >
      {/if}
    </Stage>
  {:else}
    <Stage
      mark="wing"
      title="Restoring your vault"
      line="Keep Jatayu open{mobileShell
        ? ' and this screen on'
        : ''}. A large vault can take a while."
      later={{ label: restores.stopping ? 'Stopping…' : 'Stop', run: () => restores.stop() }}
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
