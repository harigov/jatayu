<script lang="ts">
  // Where backups are: a folder, a folder on a phone, or a bucket, and how to
  // sign in to it. Two forms ask: Settings → Backup, for where copies go, and
  // restoring one, for where they were put. What is done with the answer --
  // trying it, saving it, looking in it -- is theirs.
  import { untrack, type Snippet } from 'svelte'
  import { api, mobileShell } from '../../../lib/api'
  import {
    DESTINATION_KINDS,
    blankDestination,
    sentence,
    type DestinationKind,
  } from '../../../lib/settings/backup'
  import { errorMessage } from '../../../lib/errors'
  import { backupFolderExample, isIOS, userAgentAndroid } from '../../../lib/platform'
  import { app } from '../../../lib/state.svelte'
  import type { Destination } from '../../../lib/types'
  import Advanced from '../Advanced.svelte'
  import PickRow from '../PickRow.svelte'
  import SecretRow from '../SecretRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import TextRow from '../TextRow.svelte'

  let {
    destination = $bindable(null),
    accessKeyId = $bindable(''),
    secretAccessKey = $bindable(''),
    label,
    restoring = false,
    hasKeys = false,
    onremovekeys,
    children,
  }: {
    destination?: Destination | null
    /** The two halves of an S3 access key, typed and kept nowhere here. */
    accessKeyId?: string
    secretAccessKey?: string
    /** What the choice is, for a screen reader. */
    label: string
    /** Looking for copies rather than choosing where they go. */
    restoring?: boolean
    /** The vault keeps an access key already. */
    hasKeys?: boolean
    onremovekeys?: () => unknown
    /** Under the fields, before the advanced ones: Test. */
    children?: Snippet
  } = $props()

  /** This phone holds its vault itself, or is about to: what means "this
   *  computer" (a path, its Google or AWS sign-in) is not on offer. */
  const onPhone = $derived((mobileShell && restoring) || app.vaultOnThisPhone)
  /** Android's document tree is the one way to a folder on a phone. */
  const canPickPhoneFolder = $derived(onPhone && userAgentAndroid)
  // The platform's folder picker, where there is one and it belongs to the
  // right machine. A browser on web access has no shell to ask; a desktop
  // looking at another computer's vault has one, but its picker would offer
  // this computer's folders for a backup that runs on that one. Both get the
  // text field alone. The mock answers with a made-up disk.
  const canPick = $derived(app.vaultHere)

  const kind = $derived(destination?.type ?? null)
  const kinds = $derived.by((): { value: DestinationKind; label: string }[] => {
    const all = onPhone ? DESTINATION_KINDS.filter((k) => k.value === 's3') : [...DESTINATION_KINDS]
    return canPickPhoneFolder
      ? [{ value: 'phoneFolder', label: 'A folder on this phone' }, ...all]
      : all
  })
  /** What each kind is, said beside its dot. */
  const KIND_HINTS: Record<DestinationKind, string> = {
    folder: 'Another disk, a network share or a folder that syncs.',
    s3: 'Amazon S3 or a service that works like it.',
    gcs: 'Storage at Google Cloud.',
    phoneFolder: 'Google Drive, a USB stick or the phone’s own storage.',
  }

  /**
   * What each kind was last filled in as, so clicking from S3 to a folder and
   * back finds the bucket where it was left. Not drawn, so not reactive.
   */
  const stash: Partial<Record<DestinationKind, Destination>> = {}

  function pickKind(next: DestinationKind) {
    const current = destination ? $state.snapshot(destination) : null
    if (current?.type === next) return
    if (current) stash[current.type] = current
    const kept = stash[next]
    if (kept) {
      destination = structuredClone(kept)
      return
    }
    const blank = blankDestination(next, current)
    // A phone has no AWS profile of its own to sign in with: a pasted key is
    // the only way.
    if (onPhone && blank.type === 's3') blank.credentials = 'stored'
    destination = blank
  }

  let picking = $state(false)
  let pickProblem = $state<string | null>(null)
  /** Open from the start when there is an address in it, and the person's to
   *  open and close after that. */
  const endpointOpen = untrack(() => destination?.type === 's3' && !!destination.endpoint)

  async function choose() {
    pickProblem = null
    picking = true
    try {
      if (destination?.type === 'phoneFolder') {
        const picked = await api.pickPhoneFolder()
        if (picked.uri && destination?.type === 'phoneFolder') {
          destination.uri = picked.uri
          destination.label = picked.label || 'A folder on this phone'
        }
      } else {
        const path = await api.pickFolder(
          restoring ? 'Where are your backups?' : 'Where should backups go?',
        )
        if (path && destination?.type === 'folder') destination.path = path
      }
    } catch (e) {
      pickProblem = sentence(errorMessage(e))
    } finally {
      picking = false
    }
  }
</script>

<div class="set-rows" role="radiogroup" aria-label={label}>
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

<!-- Said where somebody is looking for copies, so that theirs not being
     offered is not taken for their being lost. -->
{#if restoring && onPhone}
  <p class="set-pad">
    A copy in Google Cloud Storage opens on a computer.
    {isIOS() ? 'So does a copy in a folder.' : ''}
  </p>
{/if}

{#if destination}
  {@const d = destination}
  {#if d.type === 'phoneFolder'}
    <SettingRow
      label="Folder"
      hint={d.uri ? d.label || 'A folder on this phone' : 'None chosen yet'}
      info={restoring
        ? 'The folder your backups were saved to.'
        : 'Encrypted copies go into this folder. If Android loses access, choose it again.'}
    >
      <button
        type="button"
        class="btn btn-outline"
        disabled={picking}
        onclick={() => void choose()}
      >
        {d.uri ? 'Choose another folder' : 'Choose a folder'}
      </button>
    </SettingRow>
    {#if pickProblem}<p class="set-pad set-problem">{pickProblem}</p>{/if}
  {:else if d.type === 'folder'}
    <SettingRow
      label="Folder"
      for="backup-folder"
      hint={app.remote ? 'A folder on the server, since the backup runs there.' : null}
      info={restoring
        ? 'The folder your backups were saved to. It has a file called vault-header.json in it.'
        : 'An unplugged disk is fine. Jatayu tries again every half hour, and tells you if it’s gone too long.'}
      stack
    >
      <div class="set-inline">
        <input
          id="backup-folder"
          class="field"
          bind:value={d.path}
          placeholder={app.vaultHere ? backupFolderExample : 'A folder on that computer'}
          spellcheck="false"
          autocomplete="off"
        />
        {#if canPick}
          <button
            type="button"
            class="btn btn-outline"
            disabled={picking}
            onclick={() => void choose()}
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
        placeholder={onPhone ? 'us-east-1' : 'From your AWS profile'}
        oninput={(v: string) => (d.region = v)}
      />

      <!-- `group` rather than `radiogroup`: the profile and the key fields sit
           between the two choices they belong to. -->
      <div class="set-rows" role="group" aria-labelledby="backup-s3-credentials">
        <div class="set-group" id="backup-s3-credentials">Signed in with</div>
        {#if !onPhone}
          <PickRow
            group="backup-s3-credentials"
            label="From {app.vaultPlaceShort}"
            hint="Uses the AWS sign-in already on {app.vaultPlaceShort}."
            info="Uses your AWS command line setup, including single sign-on."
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
          hint={restoring
            ? 'Used now to read your backups.'
            : 'Saved encrypted. It can’t be shown again, only replaced.'}
          info="For services whose keys aren’t in ~/.aws."
          picked={d.credentials === 'stored'}
          onpick={() => (d.credentials = 'stored')}
        />
        {#if d.credentials === 'stored'}
          {#if hasKeys}
            <SettingRow label="An access key is saved." child>
              <button
                type="button"
                class="btn btn-sm btn-outline btn-ghost-danger"
                onclick={() => void onremovekeys?.()}>Remove</button
              >
            </SettingRow>
          {/if}
          <TextRow
            label={hasKeys ? 'New access key ID' : 'Access key ID'}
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
        hint="Optional. If empty, {app.vaultPlaceShort}’s Google sign-in is used."
        info="Run gcloud auth application-default login once, or choose a service account’s JSON key file."
        value={d.credentialsFile ?? ''}
        placeholder="Optional"
        oninput={(v: string) => (d.credentialsFile = v)}
      />
    {/if}
  {/if}

  {@render children?.()}

  {#if d.type === 's3'}
    <Advanced label="Another S3-compatible service" open={endpointOpen}>
      <TextRow
        label="Service address"
        hint="Leave empty for Amazon. Use https:// unless it’s on {app.vaultPlaceShort}."
        info="For Cloudflare R2, Backblaze B2, MinIO, Wasabi or Google Cloud Storage with HMAC keys."
        value={d.endpoint ?? ''}
        placeholder="https://<account>.r2.cloudflarestorage.com"
        oninput={(v: string) => (d.endpoint = v)}
      />
    </Advanced>
  {/if}
{/if}
