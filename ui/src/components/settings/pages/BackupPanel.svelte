<script lang="ts">
  // Settings → Backup: sealed copies of this vault, to a folder or a bucket,
  // on a schedule, and how the last one went.
  //
  // A platform setting rather than any app's: a copy is the whole vault, every
  // app's records and attachments at once, sealed under the vault's own key.
  // Data, beside it, is the other way out -- the same records unsealed, in
  // formats anything can read -- and the two are different on purpose.
  //
  // The last backup and Back up now are first, since that is what somebody
  // comes here for on an ordinary day. Under them three tabs, in the order
  // the decisions get made: where, then when, then the copies kept and how to
  // get one back. Where and When are a draft with a Save, the way Models is,
  // because a half-typed bucket name must not be where tonight's backup goes;
  // the Save is pinned under both, and saves what was changed on either,
  // since the draft is this component's. What happened is read live from the
  // vault and never drafted.
  //
  // Restoring opens its own full screen, `onboarding/Restore.svelte`, the same
  // one a new computer is set up with. The vault open now is kept, and the
  // last section offers it again afterwards.

  import { onDestroy, onMount, untrack } from 'svelte'
  import { api, isWeb } from '../../../lib/api'
  import { backup } from '../../../lib/settings/backup.svelte'
  import {
    ANOTHER_WRITER,
    FREQUENCY_CHOICES,
    MAX_KEEP,
    destinationUrl,
    nextDueLabel,
    normalizeDestination,
    normalizeSettings,
    otherVaultNote,
    phaseLabel,
    progressNote,
    progressValue,
    reachesBackTo,
    reportDetail,
    reportSummary,
    sameSettings,
    sentence,
    usesStoredKey,
    whenLabel,
  } from '../../../lib/settings/backup'
  import { errorMessage } from '../../../lib/errors'
  import { plural, pluralWord, relativeTime } from '../../../lib/format'
  import { app } from '../../../lib/state.svelte'
  import type { BackupSettings, Destination, OtherVault, SnapshotInfo } from '../../../lib/types'
  import { restores } from '../../../lib/settings/restore.svelte'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { shownTab } from '../../../lib/ui/subtabs'
  import Meter from '../../ui/Meter.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
  import ConfirmDialog from '../../ui/ConfirmDialog.svelte'
  import Loading from '../../ui/Loading.svelte'
  import DestinationFields from '../parts/DestinationFields.svelte'
  import RemoteNote from '../parts/RemoteNote.svelte'
  import RestoreHeld from '../parts/RestoreHeld.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import FactRow from '../FactRow.svelte'
  import PickRow from '../PickRow.svelte'
  import SaveBar from '../SaveBar.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  // ── The draft ───────────────────────────────────────────────────────

  let draft = $state<BackupSettings | null>(null)
  /** The two halves of an S3 access key, typed and not yet stored. */
  let accessKeyId = $state('')
  let secretAccessKey = $state('')
  let notice = $state<string | null>(null)
  /** Why the last save, or removing the keys, did not happen. */
  let problem = $state<string | null>(null)
  let saving = $state(false)
  const tabs = settingsParts('backup')
  let picked = $state('where')
  takesPart(
    tabs.map((p) => p.id),
    (id) => (picked = id),
  )
  const sub = $derived(shownTab(tabs, picked))
  /** Goes up with each seed, so the fields start again from what was saved. */
  let seeded = $state(0)

  function seed(from: BackupSettings) {
    draft = structuredClone($state.snapshot(from))
    seeded += 1
    // No AWS profile on a phone: only a stored key can sign in.
    if (phoneVault && draft.destination?.type === 's3') draft.destination.credentials = 'stored'
  }

  // Fresh every time the tab opens, and the draft seeded from that read: a
  // draft seeded from a copy loaded earlier would save over whatever another
  // window has changed since.
  void backup.refresh().then((ok) => {
    if (ok && backup.settings) seed(backup.settings)
  })
  // Polling while a backup runs, and listening for one finishing, last as
  // long as this pane does. `onMount` rather than an effect: the store's own
  // state must not become something this re-subscribes on.
  onMount(() => backup.watch())

  let noticeTimer: ReturnType<typeof setTimeout> | null = null
  onDestroy(() => {
    if (noticeTimer) clearTimeout(noticeTimer)
  })

  /** Clears "Saved." after a moment, and only that -- see `ModelsPanel`. */
  function announce(message: string) {
    notice = message
    if (noticeTimer) clearTimeout(noticeTimer)
    noticeTimer = setTimeout(() => {
      noticeTimer = null
      notice = null
    }, 4000)
  }
  function clearNotice() {
    if (noticeTimer) clearTimeout(noticeTimer)
    noticeTimer = null
    notice = null
    problem = null
  }

  const view = $derived(backup.view)
  const saved = $derived(backup.settings)
  const savedDestination = $derived(saved?.destination ?? null)
  const status = $derived(view?.status ?? null)
  const running = $derived(backup.running)
  const report = $derived(status?.lastReport ?? null)

  const keyTyped = $derived(accessKeyId.trim() !== '' || secretAccessKey.trim() !== '')
  /** Whether the key fields mean anything to the destination being drafted. */
  const keyApplies = $derived(usesStoredKey(draft?.destination))
  const dirty = $derived(
    !!draft && !!saved && (!sameSettings(draft, saved) || (keyApplies && keyTyped)),
  )

  /** The phone holds this vault itself: the destinations that mean "this
   *  computer" (a path on it, its Google sign-in, its AWS profile) are not
   *  on offer, because there is no such computer. */
  const phoneVault = $derived(app.vaultOnThisPhone)
  /** Where a destination is, as a person would say it. */
  function placeName(d: Destination): string {
    return d.type === 'phoneFolder' ? d.label || 'A folder on this phone' : destinationUrl(d)
  }

  // ── Trying a destination before saving it ──────────────────────────

  let checking = $state(false)
  /** The last answer, and the destination it was about. */
  let checked = $state<{ for: string; ok: boolean; message: string } | null>(null)
  const draftKey = $derived(
    draft?.destination ? JSON.stringify(normalizeDestination(draft.destination)) : '',
  )
  // Shown only while the fields still say what was tried: "Works" under a
  // bucket name edited since is a claim about somewhere else.
  const shownCheck = $derived(checked && checked.for === draftKey ? checked : null)

  async function test() {
    const d = draft?.destination
    if (!d) return
    const tried = normalizeDestination($state.snapshot(d))
    const key = JSON.stringify(tried)
    checking = true
    try {
      checked = { for: key, ...(await backup.check(tried)) }
    } catch (e) {
      checked = { for: key, ok: false, message: errorMessage(e) }
    } finally {
      checking = false
    }
  }

  // ── Saving ──────────────────────────────────────────────────────────

  async function save() {
    if (!draft) return
    clearNotice()
    const settings = normalizeSettings($state.snapshot(draft))
    const id = accessKeyId.trim()
    const secret = secretAccessKey.trim()
    const withKey = usesStoredKey(settings.destination) && (id !== '' || secret !== '')
    if (withKey && (!id || !secret)) {
      problem = 'Paste both the access key ID and the secret access key.'
      return
    }
    saving = true
    try {
      // The key before the settings: saving can make a backup due at once,
      // and one that starts before the key it signs with is stored fails for
      // nothing.
      if (withKey) {
        await backup.setKeys(id, secret)
        accessKeyId = ''
        secretAccessKey = ''
      }
      await backup.save(settings)
      if (backup.settings) seed(backup.settings)
      announce('Saved.')
    } catch (e) {
      problem = sentence(errorMessage(e))
    } finally {
      saving = false
    }
  }

  async function removeKeys() {
    clearNotice()
    try {
      await backup.clearKeys()
    } catch (e) {
      problem = sentence(errorMessage(e))
    }
  }

  // ── Backing up now ──────────────────────────────────────────────────

  let starting = $state(false)
  let statusNotice = $state<string | null>(null)

  async function runNow() {
    statusNotice = null
    starting = true
    try {
      await backup.run()
    } catch (e) {
      statusNotice = sentence(errorMessage(e))
    } finally {
      starting = false
    }
  }

  async function takeOver() {
    statusNotice = null
    starting = true
    try {
      await backup.takeOver()
    } catch (e) {
      statusNotice = sentence(errorMessage(e))
    } finally {
      starting = false
    }
  }

  async function stop() {
    statusNotice = null
    try {
      await backup.cancel()
    } catch (e) {
      statusNotice = sentence(errorMessage(e))
    }
  }

  // ── The copies kept, and getting one back ───────────────────────────

  const savedKey = $derived(
    savedDestination ? JSON.stringify(normalizeDestination(savedDestination)) : '',
  )
  let listing = $state(false)
  let listed = $state<{ for: string; copies: SnapshotInfo[] | null; error: string | null } | null>(
    null,
  )
  // A list read from the destination saved before is not this one's.
  const shownList = $derived(listed && listed.for === savedKey ? listed : null)
  /** The copy to restore; `null` is the newest. */
  let chosen = $state<string | null>(null)

  async function loadCopies() {
    const key = savedKey
    listing = true
    try {
      const copies = [...(await backup.snapshots())].sort(
        (a, b) => new Date(b.created).getTime() - new Date(a.created).getTime(),
      )
      listed = { for: key, copies, error: null }
      if (chosen && !copies.slice(1).some((c) => c.name === chosen)) chosen = null
    } catch (e) {
      listed = { for: key, copies: null, error: errorMessage(e) }
    } finally {
      listing = false
    }
  }

  // A backup finishing while the list is open adds a copy to it, and may let
  // go of the oldest; read it again rather than leave it a copy behind.
  let wasRunning = false
  $effect(() => {
    const now = running != null
    if (wasRunning && !now && untrack(() => shownList?.copies)) void loadCopies()
    wasRunning = now
  })

  // Only while the list it was chosen from is the one on screen: a copy
  // picked at the destination saved before is not at this one.
  const chosenCopy = $derived(shownList?.copies ? chosen : null)

  /** Only the app holding the vault can put another in its place: not a
   *  browser, nor a window on another computer's. */
  const canRestoreHere = $derived(!isWeb && !app.remote)
  /** The vaults here that are not this one. */
  let others = $state<OtherVault[]>([])
  let opening = $state<OtherVault | null>(null)
  onMount(async () => {
    if (canRestoreHere) others = await api.otherVaults().catch(() => [])
  })
</script>

{#if view?.held}
  <div class="held"><RestoreHeld files={view.held} /></div>
{/if}

{#if !view && backup.error}
  <p class="hint">Can’t load backups. {backup.error}</p>
{:else if !view || !draft}
  <Loading label="Loading backups…" centred />
{:else if !view.supported}
  <p class="hint">
    This vault is kept on a database server. Back it up there; Jatayu has nothing to copy here.
  </p>
{:else}
  {@const d = draft.destination}
  <SubTabs {tabs} bind:value={picked} label="Backup" />

  {#if sub === 'where'}
    <SettingsSection title="Last backup">
      {#if !savedDestination || !status}
        <SettingRow
          label="None yet"
          hint="Choose a place under Where and save, then press Back up now."
        >
          <button type="button" class="btn btn-outline" disabled>Back up now</button>
        </SettingRow>
      {:else}
        <FactRow label="To">
          <span class="mono">{status.destination ?? placeName(savedDestination)}</span>
        </FactRow>
        <FactRow label="Made">
          {#if status.lastSuccess}
            <span title={whenLabel(status.lastSuccess)}>{relativeTime(status.lastSuccess)}</span>
          {:else}
            Not yet
          {/if}
        </FactRow>
        {#if report?.oldest}
          <FactRow label="Copies go back to" value={reachesBackTo(report.oldest)} />
        {/if}
        {#if report}
          <FactRow label="Uploaded" value="{reportSummary(report)} · {reportDetail(report)}" />
        {/if}
        <FactRow label="Next">
          {#if running}
            Now
          {:else if view.nextDue}
            <span title={whenLabel(view.nextDue)}>{nextDueLabel(view.nextDue)}</span>
          {:else}
            Only when you choose. Automatic backup is off.
          {/if}
        </FactRow>

        {#if report && report.skipped.length > 0}
          <p class="set-pad">
            {plural(report.skipped.length, 'file')} changed during the backup and {report.skipped
              .length === 1
              ? 'is'
              : 'are'} not in it.
          </p>
        {/if}

        {#if status.lastError === ANOTHER_WRITER}
          <!-- Nothing is sent until somebody says which of the two goes on. -->
          <div class="set-pad">
            <div class="error failing" role="alert">
              <b>Another computer is backing up to this place</b>
              <span>
                {app.mayChangeDestinations
                  ? 'Backups from here are paused. If this is the vault you use now, take them over; the other computer is then the one that stops.'
                  : `Backups from here are paused. ${app.destinationNote('Which copy backs up here')}`}
              </span>
            </div>
          </div>
          {#if app.mayChangeDestinations}
            <div class="set-pad set-buttons">
              <button
                type="button"
                class="btn btn-primary"
                disabled={starting || !!running}
                onclick={() => void takeOver()}
              >
                Take over these backups
              </button>
            </div>
          {/if}
        {:else if status.lastError}
          <div class="set-pad">
            <div class="error failing" role="alert">
              <b>
                {status.failingSince
                  ? `Failing since ${whenLabel(status.failingSince)}`
                  : 'The last backup failed'}
              </b>
              <span>{sentence(status.lastError)}</span>
            </div>
          </div>
        {/if}

        {#if running}
          <div class="set-pad progress">
            <Meter
              label={running.manual
                ? phaseLabel(running.phase)
                : `${phaseLabel(running.phase)} · on schedule`}
              value={progressValue(running)}
              note={progressNote(running)}
            />
            <button type="button" class="btn btn-outline" onclick={() => void stop()}>Stop</button>
          </div>
          <p class="set-pad">If you stop, the next backup continues where this one left off.</p>
        {:else}
          <div class="set-pad set-buttons">
            <button
              type="button"
              class="btn btn-outline"
              disabled={starting}
              onclick={() => void runNow()}
            >
              {starting ? 'Starting…' : 'Back up now'}
            </button>
            {#if dirty}
              <span>Uses your saved settings, not unsaved changes.</span>
            {/if}
          </div>
        {/if}
      {/if}
      {#if statusNotice}<p class="set-pad set-problem">{statusNotice}</p>{/if}
    </SettingsSection>

    <SettingsSection
      title="Where"
      note="Encrypted copies that open with this vault’s password."
      info="Dated copies of your vault and {app.vaultPlaceShort}’s settings, made on a schedule. Each restores on its own, and only changes take new space."
    >
      {#if !view.encrypted}
        <p class="set-pad warning" role="note">
          This vault has no password, so anyone who can open where its backups are kept can read
          them.
        </p>
      {/if}

      {#if app.onSharedServer}
        <!-- One destination for the whole server, with a prefix for each
             person, copies still sealed under each person's own key: the
             administrator chooses where, and nobody else is shown a folder
             or a credential of theirs. -->
        <p class="set-pad">
          Your server’s administrator chose where backups go. Copies are encrypted with your key:
          they can restore them but not read them.
        </p>
      {:else if !app.mayChangeDestinations}
        <SettingRow
          label="Where copies go"
          hint={savedDestination ? placeName(savedDestination) : 'Nowhere yet'}
        />
        <div class="set-pad">
          <RemoteNote say={app.destinationNote('Where backups go')} />
        </div>
      {:else}
        {#key seeded}
          <DestinationFields
            label="Where copies go"
            bind:destination={draft.destination}
            bind:accessKeyId
            bind:secretAccessKey
            hasKeys={view.hasKeys}
            onremovekeys={removeKeys}
          >
            <div class="set-pad test">
              <button
                type="button"
                class="btn btn-outline"
                disabled={checking}
                onclick={() => void test()}
              >
                {checking ? 'Trying…' : 'Test'}
              </button>
              {#if shownCheck}
                <p class="check" class:ok={shownCheck.ok} class:bad={!shownCheck.ok} role="status">
                  {sentence(shownCheck.message)}
                </p>
              {:else}
                <p>Writes, reads and deletes a small file. Your settings aren’t saved.</p>
              {/if}
            </div>
            {#if keyApplies && keyTyped}
              <p class="set-pad">Test uses the saved key. Save first to test a new one.</p>
            {/if}
          </DestinationFields>
        {/key}
        {#if !d}
          <p class="set-pad set-empty">Nowhere yet.</p>
        {/if}
      {/if}
    </SettingsSection>
  {:else if sub === 'when'}
    <SettingsSection title="When">
      <SwitchRow
        label="Back up automatically"
        hint={!d
          ? 'Choose where copies go first.'
          : phoneVault
            ? 'While Jatayu runs on this phone.'
            : `While the vault is open on ${app.vaultPlaceShort}.`}
        info={d
          ? `A missed backup runs once ${phoneVault ? 'Jatayu next runs' : `${app.vaultPlaceShort} is awake`} and your vault is unlocked.`
          : undefined}
        checked={draft.enabled}
        disabled={!d}
        onchange={(on: boolean) => {
          if (draft) draft.enabled = on
        }}
      />
      <ChoiceRow
        label="How often"
        value={draft.everyHours}
        options={FREQUENCY_CHOICES}
        onchange={(hours: number) => {
          if (draft) draft.everyHours = hours
        }}
      />
      <!-- A bound box rather than a `NumberRow`: the unit beside it follows
           what is typed, in bounds or not. -->
      <SettingRow
        label="Keep the last"
        for="backup-keep"
        info="Older copies are deleted, and data that newer copies still use is kept. Pressing Back up now never removes the newest copy from any of the last seven days."
      >
        <input
          id="backup-keep"
          class="field set-number"
          type="number"
          min="1"
          max={MAX_KEEP}
          step="1"
          bind:value={draft.keep}
        />
        <span class="set-unit">{pluralWord(draft.keep, 'copy', 'copies')}</span>
      </SettingRow>
      <SwitchRow
        label="Include {app.vaultPlaceShort}’s settings"
        hint="Connected devices, the server’s certificate and app access keys, encrypted like the rest."
        info="Everything in {view.configDir}. Downloaded models and the mail search index aren’t copied, because they can be rebuilt."
        checked={draft.includeConfig}
        onchange={(on: boolean) => {
          if (draft) draft.includeConfig = on
        }}
      />
    </SettingsSection>
  {:else}
    <SettingsSection title="Copies kept">
      {#if !savedDestination}
        <p class="set-pad set-empty">None yet. Choose a place under Where and save first.</p>
      {:else if !shownList?.copies}
        <div class="set-pad">
          <button
            type="button"
            class="btn btn-outline"
            disabled={listing}
            onclick={() => void loadCopies()}
          >
            {listing ? 'Looking…' : 'Show saved copies'}
          </button>
        </div>
      {:else}
        {#if shownList.copies.length === 0}
          <p class="set-pad set-empty">None yet.</p>
        {:else}
          <div class="set-rows" role="radiogroup" aria-label="Copies kept, newest first">
            {#each shownList.copies as c, i (c.name)}
              <PickRow
                group="backup-copy"
                label={whenLabel(c.created)}
                hint={i === 0 ? `Newest · ${c.name}` : c.name}
                picked={i === 0 ? chosen === null : chosen === c.name}
                onpick={() => (chosen = i === 0 ? null : c.name)}
              />
            {/each}
          </div>
        {/if}
        <div class="set-pad">
          <button
            type="button"
            class="set-textlink"
            disabled={listing}
            onclick={() => void loadCopies()}
          >
            {listing ? 'Looking…' : 'Look again'}
          </button>
        </div>
      {/if}
      {#if savedDestination && shownList?.error}
        <p class="set-pad set-problem">{sentence(shownList.error)}</p>
      {/if}
    </SettingsSection>

    <SettingsSection
      title="Restore"
      info="A restored copy opens in place of this vault. This one is kept, so you can go back to it."
    >
      {#if !canRestoreHere}
        <div class="set-pad"><RemoteNote what="Restoring a copy" /></div>
      {:else if restores.running}
        <SettingRow label="Restoring a copy" hint="Keep Jatayu open until it’s done.">
          <button type="button" class="btn btn-outline" onclick={() => restores.show(null)}
            >Show</button
          >
        </SettingRow>
      {:else}
        {#if savedDestination}
          <SettingRow
            label={chosenCopy ? 'The copy chosen above' : 'The newest copy'}
            hint="Asks for your password, then opens it here."
          >
            <button
              type="button"
              class="btn btn-outline"
              onclick={() =>
                restores.show({
                  destination: $state.snapshot(savedDestination),
                  snapshot: chosenCopy,
                })}>Restore…</button
            >
          </SettingRow>
        {/if}
        <SettingRow
          label="From somewhere else"
          hint="Backups kept in another place, or made on another computer."
        >
          <button type="button" class="btn btn-outline" onclick={() => restores.show(null)}
            >Choose…</button
          >
        </SettingRow>
        {#each others as v (v.path)}
          <SettingRow
            label={v.until ? 'The vault you had before' : 'A vault you restored'}
            hint="{otherVaultNote(v)}."
          >
            <button type="button" class="btn btn-outline" onclick={() => (opening = v)}
              >{v.until ? 'Go back to it…' : 'Open it…'}</button
            >
          </SettingRow>
        {/each}
      {/if}
    </SettingsSection>
  {/if}

  {#if sub !== 'copies'}
    <SaveBar {dirty} {saving} {notice} {problem} onsave={save} />
  {/if}
{/if}

{#if opening}
  {@const v = opening}
  <ConfirmDialog
    title={v.until ? 'Go back to the vault you had before?' : 'Open the vault you restored?'}
    detail="It opens in place of this one, with its own password. This one is kept, and you can come back to it here."
    confirmLabel={v.until ? 'Go back' : 'Open'}
    danger={false}
    onconfirm={() => {
      const { path } = v
      opening = null
      void app.openOtherVault(path)
    }}
    oncancel={() => (opening = null)}
  />
{/if}

<style>
  .held {
    margin-bottom: var(--sp-8);
  }
  .mono {
    font-family: var(--font-mono);
  }
  .failing {
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow-wrap: anywhere;
  }
  .progress {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }
  .progress .btn {
    flex: none;
  }

  /* A vault with no password: said in the theme's own caution colour rather
     than the danger one, because nothing is wrong yet -- it is a fact about
     where the copies can be read. */
  .warning {
    background: color-mix(in oklab, var(--warning) 12%, transparent);
    color: color-mix(in oklab, var(--warning) 80%, var(--fg));
  }

  .test {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-width: 0;
  }
  .test .btn {
    flex: none;
  }
  .check {
    overflow-wrap: anywhere;
  }
  .check.ok {
    color: color-mix(in oklab, var(--success) 80%, var(--fg));
  }
  .check.bad {
    color: var(--danger);
  }
</style>
