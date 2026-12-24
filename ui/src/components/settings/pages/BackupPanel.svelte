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
  // Restoring is the command line's for now -- see `jatayu restore` -- so
  // the last section is the exact command for the destination saved here,
  // rather than instructions to assemble one on the worst day to be doing it.

  import { onDestroy, onMount, untrack } from 'svelte'
  import { api, isWeb, mobileShell } from '../../../lib/api'
  import { backup } from '../../../lib/settings/backup.svelte'
  import {
    DESTINATION_KINDS,
    FREQUENCY_CHOICES,
    MAX_KEEP,
    RESTORE_INTO,
    blankDestination,
    destinationUrl,
    nextDueLabel,
    normalizeDestination,
    normalizeSettings,
    phaseLabel,
    progressNote,
    progressValue,
    reportDetail,
    reportSummary,
    restoreCommand,
    sameSettings,
    sentence,
    usesStoredKey,
    whenLabel,
    type DestinationKind,
  } from '../../../lib/settings/backup'
  import { errorMessage } from '../../../lib/errors'
  import { userAgentAndroid } from '../../../lib/platform'
  import { plural, pluralWord, relativeTime } from '../../../lib/format'
  import { app } from '../../../lib/state.svelte'
  import type { BackupSettings, Destination, SnapshotInfo } from '../../../lib/types'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { shownTab } from '../../../lib/ui/subtabs'
  import Meter from '../../ui/Meter.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
  import Loading from '../../ui/Loading.svelte'
  import RemoteNote from '../parts/RemoteNote.svelte'
  import Advanced from '../Advanced.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import FactRow from '../FactRow.svelte'
  import PickRow from '../PickRow.svelte'
  import SaveBar from '../SaveBar.svelte'
  import SecretRow from '../SecretRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'
  import TextRow from '../TextRow.svelte'

  // ── The draft ───────────────────────────────────────────────────────

  let draft = $state<BackupSettings | null>(null)
  /** The two halves of an S3 access key, typed and not yet stored. */
  let accessKeyId = $state('')
  let secretAccessKey = $state('')
  let notice = $state<string | null>(null)
  /** Why the last save, or removing the keys, did not happen. */
  let problem = $state<string | null>(null)
  let saving = $state(false)
  /** "Another S3-compatible service", open when one is already set. */
  let endpointOpen = $state(false)
  const tabs = settingsParts('backup')
  let picked = $state('where')
  takesPart(
    tabs.map((p) => p.id),
    (id) => (picked = id),
  )
  const sub = $derived(shownTab(tabs, picked))
  /**
   * What each kind of destination was last filled in as, so clicking from
   * S3 to a folder and back finds the bucket where it was left. Not drawn,
   * so not reactive.
   */
  let stash: Partial<Record<DestinationKind, Destination>> = {}

  function seed(from: BackupSettings) {
    draft = structuredClone($state.snapshot(from))
    endpointOpen = from.destination?.type === 's3' && !!from.destination.endpoint
    stash = {}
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
  let copiedTimer: ReturnType<typeof setTimeout> | null = null
  onDestroy(() => {
    if (noticeTimer) clearTimeout(noticeTimer)
    if (copiedTimer) clearTimeout(copiedTimer)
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

  const kind = $derived(draft?.destination?.type ?? null)
  const keyTyped = $derived(accessKeyId.trim() !== '' || secretAccessKey.trim() !== '')
  /** Whether the key fields mean anything to the destination being drafted. */
  const keyApplies = $derived(usesStoredKey(draft?.destination))
  const dirty = $derived(
    !!draft && !!saved && (!sameSettings(draft, saved) || (keyApplies && keyTyped)),
  )

  // The platform's folder picker, where there is one and it belongs to the
  // right machine. A browser on web access has no shell to ask; a desktop
  // looking at another computer's vault has one, but its picker would offer
  // this computer's folders for a backup that runs on that one. Both get the
  // text field alone, with a line saying whose paths it takes. The mock answers with a made-up disk.
  const canPick = $derived(!isWeb && !app.remote)
  /** The phone holds this vault itself: the destinations that mean "this
   *  computer" (a path on it, its Google sign-in, its AWS profile) are not
   *  on offer, because there is no such computer. */
  const phoneVault = $derived(mobileShell && !!app.boot?.local)
  /** Android's document tree is the one way to a folder on a phone. */
  const canPickPhoneFolder = $derived(phoneVault && userAgentAndroid)
  /** What each kind of destination is, said beside its dot. */
  const KIND_HINTS: Record<DestinationKind, string> = {
    folder: 'Another disk, a network share or a folder that syncs.',
    s3: 'A bucket at Amazon, or at any service that speaks S3.',
    gcs: 'A bucket at Google.',
    phoneFolder: 'Google Drive, a USB stick or the phone’s own storage.',
  }

  /** The choice under "Where", for this machine. The phone's own folder is
   *  not in `DESTINATION_KINDS` (it is not a kind every machine has). */
  const kinds = $derived.by((): { value: DestinationKind; label: string }[] => {
    const all = phoneVault
      ? DESTINATION_KINDS.filter((k) => k.value === 's3')
      : [...DESTINATION_KINDS]
    return canPickPhoneFolder
      ? [{ value: 'phoneFolder', label: 'A folder on this phone' }, ...all]
      : all
  })
  /** Restoring is a command typed where the vault is: not on a phone, nor in
   *  a browser, nor on a computer looking at another's vault. */
  const canRestoreHere = $derived(!isWeb && !app.remote && !mobileShell)

  function pickKind(next: DestinationKind) {
    if (!draft) return
    const current = draft.destination ? $state.snapshot(draft.destination) : null
    if (current?.type === next) return
    if (current) stash[current.type] = current
    const kept = stash[next]
    if (kept) {
      draft.destination = structuredClone(kept)
    } else if (next === 'phoneFolder') {
      draft.destination = { type: 'phoneFolder', uri: '', label: '' }
    } else {
      const blank = blankDestination(next, current?.type === 'phoneFolder' ? null : current)
      // A phone has no AWS profile of its own to sign in with: the key
      // pasted into Settings is the only way.
      if (phoneVault && blank.type === 's3') blank.credentials = 'stored'
      draft.destination = blank
    }
  }

  /** Where a destination is, as a person would say it. */
  function placeName(d: Destination): string {
    return d.type === 'phoneFolder' ? d.label || 'A folder on this phone' : destinationUrl(d)
  }

  async function choosePhoneFolder() {
    pickProblem = null
    picking = true
    try {
      const picked = await api.pickPhoneFolder()
      if (picked.uri && draft?.destination?.type === 'phoneFolder') {
        draft.destination.uri = picked.uri
        draft.destination.label = picked.label || 'A folder on this phone'
      }
    } catch (e) {
      pickProblem = sentence(errorMessage(e))
    } finally {
      picking = false
    }
  }

  let picking = $state(false)
  let pickProblem = $state<string | null>(null)

  async function chooseFolder() {
    pickProblem = null
    picking = true
    try {
      const path = await api.pickFolder('Where should backups go?')
      if (path && draft?.destination?.type === 'folder') draft.destination.path = path
    } catch (e) {
      pickProblem = sentence(errorMessage(e))
    } finally {
      picking = false
    }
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
      problem = 'An access key comes in two halves: paste both the key ID and its secret.'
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
  /** The copy the restore command names; `null` is the newest. */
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
  const command = $derived(
    savedDestination && savedDestination.type !== 'phoneFolder'
      ? restoreCommand(savedDestination, { snapshot: chosenCopy })
      : '',
  )
  let copied = $state(false)

  async function copyCommand() {
    try {
      await navigator.clipboard.writeText(command)
    } catch {
      // A webview that refuses the clipboard still shows the command, and it
      // can be selected by hand.
      return
    }
    copied = true
    if (copiedTimer) clearTimeout(copiedTimer)
    copiedTimer = setTimeout(() => {
      copiedTimer = null
      copied = false
    }, 2000)
  }
</script>

{#if !view && backup.error}
  <p class="hint">Backups could not be read: {backup.error}</p>
{:else if !view || !draft}
  <Loading label="Loading backups…" centred />
{:else if !view.supported}
  <p class="hint">
    This vault’s database is on a server, so it is backed up where that server is, by whoever runs
    it, with Postgres’s own backups or Supabase’s. There is nothing for Jatayu to copy from here.
  </p>
{:else}
  {@const d = draft.destination}
  <SettingsSection title="Last backup">
    {#if !savedDestination || !status}
      <SettingRow
        label="None yet"
        hint="Choose where copies go under Where and save. Back up now makes the first one."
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
      {#if report}
        <FactRow label="Sent" value="{reportSummary(report)} · {reportDetail(report)}" />
      {/if}
      <FactRow label="Next">
        {#if running}
          Now
        {:else if view.nextDue}
          <span title={whenLabel(view.nextDue)}>{nextDueLabel(view.nextDue)}</span>
        {:else}
          When you ask (automatic backups are off)
        {/if}
      </FactRow>

      {#if report && report.skipped.length > 0}
        <p class="set-pad">
          {plural(report.skipped.length, 'file')} went away while that copy was being made (an attachment
          tidied up, mail repacked) and {report.skipped.length === 1 ? 'is' : 'are'} not in it.
        </p>
      {/if}

      {#if status.lastError}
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
        <p class="set-pad">
          Stopping keeps what was sent, and the next backup starts from there. A scheduled one waits
          until its next turn rather than starting again.
        </p>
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
            <span>To where it was last saved, not the changes under Where and When.</span>
          {/if}
        </div>
      {/if}
    {/if}
    {#if statusNotice}<p class="set-pad set-problem">{statusNotice}</p>{/if}
  </SettingsSection>

  <div class="strip">
    <SubTabs {tabs} bind:value={picked} label="Backup" />
  </div>

  {#if sub === 'where'}
    <SettingsSection
      title="Where"
      note="Sealed copies that open with this vault’s password, and nothing else."
      info="Date-stamped copies of this vault and this computer’s settings, made on a schedule. Each is complete on its own, and they share what did not change, so a week of them costs little more than one."
    >
      {#if !view.encrypted}
        <p class="set-pad warning" role="note">
          This vault has no password, so its backups are no more private than it is: anybody who can
          read the folder or the bucket they go to can read everything in them.
        </p>
      {/if}

      {#if app.onSharedServer}
        <!-- One destination for the whole server, with a prefix for each
             person, copies still sealed under each person's own key: the
             administrator chooses where, and nobody else is shown a folder
             or a credential of theirs. -->
        <p class="set-pad">
          Set by the server's administrator. Your copies go to the server's backup place, sealed
          under your own key, so the administrator can restore them but cannot read them.
        </p>
      {:else}
        <div class="set-rows" role="radiogroup" aria-label="Where copies go">
          {#each kinds as k (k.value)}
            <PickRow
              group="backup-kind"
              label={k.label}
              hint={KIND_HINTS[k.value]}
              picked={kind === k.value}
              onpick={() => pickKind(k.value)}
            />
          {/each}
        </div>

        {#if !d}
          <p class="set-pad set-empty">Nowhere yet.</p>
        {:else if d.type === 'phoneFolder'}
          <SettingRow
            label="Folder"
            hint={d.uri ? d.label || 'A folder on this phone' : 'None chosen yet'}
            info="Sealed copies are written into the folder you choose. If Android takes the folder’s permission back, choose it again here."
          >
            <button
              type="button"
              class="btn btn-outline"
              disabled={picking}
              onclick={() => void choosePhoneFolder()}
            >
              {d.uri ? 'Choose another folder' : 'Choose a folder'}
            </button>
          </SettingRow>
          {#if pickProblem}<p class="set-pad set-problem">{pickProblem}</p>{/if}
        {:else if d.type === 'folder'}
          <SettingRow
            label="Folder"
            for="backup-folder"
            hint={app.remote
              ? 'A path as the server sees it: the backup runs there, not on this computer.'
              : null}
            info="A disk that is sometimes unplugged is fine: nothing is written while it is away, backups try again every half hour, and you are told if it stays away longer than the schedule allows."
            stack
          >
            <div class="set-inline">
              <input
                id="backup-folder"
                class="field"
                bind:value={d.path}
                placeholder="/media/you/Backup Disk/Jatayu"
                spellcheck="false"
                autocomplete="off"
              />
              {#if canPick}
                <button
                  type="button"
                  class="btn btn-outline"
                  disabled={picking}
                  onclick={() => void chooseFolder()}
                >
                  Choose…
                </button>
              {/if}
            </div>
          </SettingRow>
          {#if pickProblem}<p class="set-pad set-problem">{pickProblem}</p>{/if}
        {:else}
          <TextRow
            label="Bucket"
            value={d.bucket}
            placeholder="my-backups"
            oninput={(v: string) => (d.bucket = v)}
          />
          <TextRow
            label="Folder inside the bucket"
            value={d.prefix}
            placeholder="jatayu"
            oninput={(v: string) => (d.prefix = v)}
          />
          {#if d.type === 's3'}
            <TextRow
              label="Region"
              value={d.region ?? ''}
              placeholder="From your AWS profile"
              oninput={(v: string) => (d.region = v)}
            />

            <!-- `group` rather than `radiogroup`: the profile and the key
                 fields sit between the two choices they belong to. -->
            <div class="set-rows" role="group" aria-labelledby="backup-s3-credentials">
              <div class="set-group" id="backup-s3-credentials">Signed in with</div>
              {#if !phoneVault}
                <PickRow
                  group="backup-s3-credentials"
                  label="From this computer"
                  hint="Your AWS profile or variables. Nothing is stored in the vault."
                  info="The AWS_* variables, a profile in ~/.aws, or whatever the AWS CLI can export for it, SSO and assumed roles included."
                  picked={d.credentials === 'thisComputer'}
                  onpick={() => (d.credentials = 'thisComputer')}
                />
                {#if d.credentials === 'thisComputer'}
                  <TextRow
                    label="Profile"
                    value={d.profile ?? ''}
                    placeholder="default"
                    oninput={(v: string) => (d.profile = v)}
                    child
                  />
                {/if}
              {/if}
              <PickRow
                group="backup-s3-credentials"
                label="An access key"
                hint="Sealed in the vault. It cannot be shown again, only replaced."
                info="For a service whose keys are not kept in ~/.aws."
                picked={d.credentials === 'stored'}
                onpick={() => (d.credentials = 'stored')}
              />
              {#if d.credentials === 'stored'}
                {#if view.hasKeys}
                  <SettingRow label="An access key is stored." child>
                    <button
                      type="button"
                      class="btn btn-sm btn-outline btn-ghost-danger"
                      onclick={() => void removeKeys()}>Remove</button
                    >
                  </SettingRow>
                {/if}
                <TextRow
                  label={view.hasKeys ? 'New access key ID' : 'Access key ID'}
                  value={accessKeyId}
                  placeholder="AKIA…"
                  oninput={(v: string) => (accessKeyId = v)}
                  child
                />
                <SecretRow
                  label="Secret access key"
                  value={secretAccessKey}
                  oninput={(v: string) => (secretAccessKey = v)}
                  child
                />
              {/if}
            </div>
          {:else}
            <TextRow
              label="Key file"
              hint="Optional. Left empty, this computer’s Google account signs in."
              info="Run gcloud auth application-default login once. Or name a service account’s JSON key file to sign in with that instead."
              value={d.credentialsFile ?? ''}
              placeholder="Optional"
              oninput={(v: string) => (d.credentialsFile = v)}
            />
          {/if}
        {/if}

        {#if d}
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
              <p>Writes a small file there, reads it back and deletes it. Nothing is saved.</p>
            {/if}
          </div>
          {#if keyApplies && keyTyped}
            <p class="set-pad">
              A test signs with the key already stored. Save to try the one typed above.
            </p>
          {/if}
          {#if d.type === 's3'}
            <Advanced label="Another S3-compatible service" open={endpointOpen}>
              <TextRow
                label="Endpoint"
                hint="Leave empty for Amazon. It must be https:// unless on this computer."
                info="The service’s address: Cloudflare R2, Backblaze B2, MinIO, Wasabi, or Google Cloud Storage with HMAC keys."
                value={d.endpoint ?? ''}
                placeholder="https://<account>.r2.cloudflarestorage.com"
                oninput={(v: string) => (d.endpoint = v)}
              />
            </Advanced>
          {/if}
        {/if}
      {/if}
    </SettingsSection>
  {:else if sub === 'when'}
    <SettingsSection title="When">
      <SwitchRow
        label="Back up automatically"
        hint={d ? 'While the vault is open here.' : 'Choose where copies go first.'}
        info={d
          ? 'One that comes due while this computer is asleep or the vault is locked is made as soon as it can be.'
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
        info="When a new copy is made, the oldest beyond that is let go of, and only what no other copy shares goes with it."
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
        label="Include this computer’s settings"
        hint="Paired devices, the server’s certificate and the MCP token, sealed like the rest."
        info="Everything in {view.configDir}. Downloaded models and the mail search index are never copied: they are downloaded or rebuilt instead."
        checked={draft.includeConfig}
        onchange={(on: boolean) => {
          if (draft) draft.includeConfig = on
        }}
      />
    </SettingsSection>
  {:else}
    <SettingsSection title="Copies kept">
      {#if !savedDestination}
        <p class="set-pad set-empty">
          None yet. Choose where copies go under Where, and save, first.
        </p>
      {:else if !shownList?.copies}
        <div class="set-pad">
          <button
            type="button"
            class="btn btn-outline"
            disabled={listing}
            onclick={() => void loadCopies()}
          >
            {listing ? 'Looking…' : 'Show the copies kept'}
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

    {#if savedDestination}
      <SettingsSection
        title="Restore"
        info="Add --snapshot and a copy’s name for an older one (choosing one above does that), and --config to bring this computer’s settings back too, never over a file already there."
      >
        {#if phoneVault}
          <!-- The vault is on this phone, so there is no other computer
               holding it; but restoring is a command, and a phone has no
               terminal to type it in. -->
          <p class="set-pad">
            Restoring a copy is done on a computer. Open Jatayu there, point Settings → Backup at
            the same place, and it shows the command that lays the copy down as a vault.
          </p>
        {:else if !canRestoreHere}
          <!-- The command has to be typed on the computer that holds the
               vault, which a phone or a browser is not. -->
          <div class="set-pad"><RemoteNote what="Restoring a copy" /></div>
        {:else}
          <p class="set-pad">
            <b>Run this in a terminal on the computer that holds your vault.</b> It lays
            {chosenCopy ? 'the copy chosen above' : 'the newest copy'} down as a vault in a new folder,
            which opens in Jatayu with this vault’s password.
          </p>
          <div class="set-pad command">
            <code>{command}</code>
            <button type="button" class="btn btn-sm btn-outline" onclick={() => void copyCommand()}>
              {copied ? 'Copied' : 'Copy'}
            </button>
          </div>
          <p class="set-pad">
            The folder has to be empty or not there yet; change <code>{RESTORE_INTO}</code> to wherever
            it should go.
          </p>
          {#if usesStoredKey(savedDestination)}
            <p class="set-pad">
              The access key is kept in the vault, and the vault is what is being restored: on that
              computer, set <code>AWS_ACCESS_KEY_ID</code> and
              <code>AWS_SECRET_ACCESS_KEY</code> first.
            </p>
          {/if}
        {/if}
      </SettingsSection>
    {/if}
  {/if}

  {#if sub !== 'copies'}
    <SaveBar {dirty} {saving} {notice} {problem} onsave={save} />
  {/if}
{/if}

<style>
  .strip {
    margin-top: var(--sp-8);
    min-width: 0;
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

  /* The command, as it is to be pasted: monospaced, selectable, wrapped
     anywhere rather than scrolled, with its Copy beside it. */
  .command {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
    min-width: 0;
  }
  .command code {
    flex: 1;
    min-width: 0;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius-sm);
    background: var(--bg-sunken);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    overflow-wrap: anywhere;
    user-select: text;
  }
  code {
    font-size: 0.92em;
  }
</style>
