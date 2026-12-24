<script lang="ts">
  // Settings → Files → Folder → "On this computer": a copy of the person's files on
  // this computer, kept in step with the server.
  //
  // Shown only for a connection to a server, and off until the switch is
  // turned on -- it is this computer's choice, per connection, and nothing
  // about it is set on the server. The engine is the desktop shell's; this
  // draws its status and saves what is changed as it is changed.
  //
  // The honest sentence is always on the switch's own row: on a server a person's files
  // are sealed, but the copy here is ordinary files, readable by anyone who
  // can open this account on this computer. Files removed on the server wait
  // in a trash folder inside the copy for thirty days, and a pass that would
  // remove a great many at once holds them back and asks.

  import { onMount } from 'svelte'
  import { humanBytes, plural } from '../../../lib/format'
  import {
    FEED_FOLDER,
    conflictSentence,
    folderKept,
    heldBackSentence,
    mirrorState,
    sizeCapChoices,
    statusLine,
    toggleFolder,
  } from '../../../lib/files/mirror'
  import { mirror } from '../../../lib/files/mirror.svelte'
  import Icon from '../../ui/Icon.svelte'
  import Loading from '../../ui/Loading.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import FactRow from '../FactRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  onMount(() => mirror.watch())

  const status = $derived(mirror.status)
  const settings = $derived(status?.settings ?? null)
  const pass = $derived(mirrorState(status?.state))
  const folders = $derived(status?.topFolders ?? [])
  /** Every top folder but the Feed's, which has a switch of its own. */
  const kept = $derived(folders.filter((f) => f.name !== FEED_FOLDER))
  const report = $derived(status?.report ?? null)
  /** "Leave" on the held-back banner: put away until the next pass reports it again. */
  let leftHeld = $state(false)

  async function choose() {
    const root = await mirror.pickRoot()
    if (root) await mirror.change({ root })
  }

  function tick(name: string, on: boolean) {
    if (!settings) return
    const all = folders.map((f) => f.name)
    void mirror.change(toggleFolder(settings, all, name, on))
  }
</script>

{#if mirror.tooOld}
  <SettingsSection title="On this computer">
    <p class="set-pad">
      This server is too old to keep a copy of your files here. Ask its administrator to update it.
    </p>
  </SettingsSection>
{:else if status && !status.available}
  <!-- Nothing to offer: not a connection that can be mirrored. -->
{:else}
  <SettingsSection title="On this computer">
    {#if !status || !settings}
      <div class="set-pad">
        {#if mirror.error}
          <p>{mirror.error}</p>
        {:else}
          <Loading label="Looking at the copy…" />
        {/if}
      </div>
    {:else}
      <SwitchRow
        label="Keep a copy of my files on this computer"
        hint={status.includesSealed
          ? 'Sealed on the server, but ordinary files here, readable by whoever uses this account.'
          : 'Ordinary files here, readable by anyone who can open this account on this computer.'}
        info="Files you add here go up, and the server’s come down into a folder you can see. Changes in both places are kept as two files. Files removed on the server wait in .jatayu/trash for 30 days."
        checked={settings.enabled}
        disabled={mirror.busy}
        onchange={(enabled: boolean) => mirror.change({ enabled })}
      />

      {#if mirror.adopting}
        <div class="set-pad" role="alert">
          <p>{mirror.adopting.message}</p>
          <div class="set-buttons gap">
            <button class="btn btn-sm btn-primary" onclick={() => void mirror.confirmAdopt()}>
              Upload them and use this folder
            </button>
            <button class="btn btn-sm" onclick={() => mirror.cancelAdopt()}>Cancel</button>
          </div>
        </div>
      {/if}

      {#if settings.enabled}
        <FactRow label="Where it is" value={status.root} />
        <div class="set-pad set-buttons">
          <button class="btn btn-sm btn-outline" disabled={mirror.busy} onclick={choose}>
            Choose…
          </button>
          <button class="btn btn-sm btn-outline" onclick={() => void mirror.reveal()}>
            <Icon name="folder" size={12} /> Open
          </button>
        </div>

        <div class="set-row">
          <div class="set-words">
            <span class="line" class:bad={pass.kind === 'error' || pass.kind === 'unavailable'}>
              {#if pass.kind === 'syncing'}<span class="spinner" aria-hidden="true"></span>{/if}
              {statusLine(status)}
            </span>
            {#if pass.kind === 'unavailable'}
              <span class="set-hint">
                Nothing is changed while the folder is away, so a drive that is not plugged in is
                never read as files that were deleted.
              </span>
            {/if}
          </div>
          <div class="set-control">
            <button
              class="btn btn-sm btn-outline"
              disabled={mirror.busy || pass.kind === 'syncing' || pass.kind === 'unavailable'}
              onclick={() => void mirror.syncNow()}
            >
              Sync now
            </button>
          </div>
        </div>

        {#if report?.heldBack && !leftHeld}
          <div class="set-pad" role="alert">
            <p>{heldBackSentence(report.heldBack)}</p>
            <div class="set-buttons gap">
              <button
                class="btn btn-sm btn-primary"
                disabled={mirror.busy}
                onclick={() => void mirror.confirmHeldBack()}
              >
                Apply
              </button>
              <button class="btn btn-sm" onclick={() => (leftHeld = true)}>Leave</button>
            </div>
          </div>
        {/if}

        {#if report?.conflicts && report.conflicts.length > 0}
          <div class="set-pad">
            <p>Kept both</p>
            <ul class="conflicts">
              {#each report.conflicts as c (c.conflictPath)}
                <li>{conflictSentence(c)}</li>
              {/each}
            </ul>
          </div>
        {/if}
        {#if report?.errors && report.errors.length > 0}
          <details class="set-pad">
            <summary>{plural(report.errors.length, 'file')} could not be synced</summary>
            <ul>
              {#each report.errors.slice(0, 20) as problem, i (i)}<li>{problem}</li>{/each}
            </ul>
          </details>
        {/if}

        {#if kept.length > 0}
          <div>
            <div class="set-group">Folders to keep</div>
            <p class="set-pad note">
              Untick a folder to leave it on the server only. Nothing is deleted.
            </p>
            <div class="set-ticks">
              {#each kept as f (f.name)}
                <label>
                  <input
                    type="checkbox"
                    checked={folderKept(f.name, settings)}
                    disabled={mirror.busy}
                    onchange={(e) => tick(f.name, e.currentTarget.checked)}
                  />
                  <span>
                    {f.name}
                    <small>{plural(f.count, 'file')}, {humanBytes(f.bytes)}</small>
                  </span>
                </label>
              {/each}
            </div>
          </div>
        {/if}

        <SwitchRow
          label="Podcasts and downloads ({FEED_FOLDER})"
          hint="Left out unless you ask: they can be very large."
          checked={folderKept(FEED_FOLDER, settings)}
          disabled={mirror.busy}
          onchange={(on: boolean) => tick(FEED_FOLDER, on)}
        />

        <ChoiceRow
          label="Skip files over"
          hint="Larger files stay on the server, and are not uploaded from here either."
          value={settings.maxMb ?? null}
          options={sizeCapChoices(settings.maxMb).map((c) => ({ value: c.mb, label: c.label }))}
          disabled={mirror.busy}
          onchange={(maxMb: number | null) => mirror.change({ maxMb })}
        />
      {/if}

      {#if mirror.error}<p class="set-pad set-problem">{mirror.error}</p>{/if}
    {/if}
  </SettingsSection>
{/if}

<style>
  .gap {
    margin-top: var(--sp-2);
  }
  .line {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .line.bad {
    color: var(--danger);
  }
  .note {
    padding-top: var(--sp-1);
    padding-bottom: 0;
    color: var(--fg-subtle);
  }
  .set-group {
    padding-bottom: 0;
  }
  small {
    display: block;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .conflicts {
    margin: var(--sp-1) 0 0;
    padding-left: var(--sp-4);
    overflow-wrap: anywhere;
  }
</style>
