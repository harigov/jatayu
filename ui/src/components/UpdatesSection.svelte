<script lang="ts">
  // Settings → General → Updates: which version this is, whether there is a
  // newer one, and becoming it. Only where the app can look for one: the
  // desktop app, in a build that has the key releases are signed with.

  import { formatSize } from '../lib/files'
  import { relativeTime } from '../lib/format'
  import { openExternal } from '../lib/open-external'
  import { panels } from '../lib/panels.svelte'
  import type { UpdateStep } from '../lib/types'
  import { updates } from '../lib/updates.svelte'
  import ConfirmDialog from './ConfirmDialog.svelte'
  import Meter from './Meter.svelte'

  updates.start()

  const status = $derived(updates.status)
  const offer = $derived(status?.available ?? null)
  const progress = $derived(status?.progress ?? null)
  const error = $derived(updates.error ?? status?.error ?? null)

  const STEPS: Record<UpdateStep, string> = {
    downloading: 'Downloading the new version',
    backingUp: 'Backing up your vault',
    installing: 'Installing',
    waiting: 'Installed. Jatayu starts again when your meeting or conversation is over',
    restarting: 'Starting again',
  }

  /** What pressing the button does to the vault, and to whoever is here. */
  const before = $derived.by(() => {
    if (!offer?.installs || !status) return null
    const password = offer.asksPassword
      ? ' Your computer will ask for your password to install it.'
      : ''
    return `Jatayu closes and opens again as the new version.${password}`
  })
</script>

{#if status?.supported}
  <section>
    <h3 class="eyebrow">Updates</h3>

    {#if offer}
      <div class="offer">
        <p>
          <b>Jatayu {offer.version} is out.</b> You have {status.current}.
          <button class="link" onclick={() => void openExternal(offer.page)}>What changed</button>
        </p>

        {#if progress}
          {#if progress.step === 'downloading' && progress.total > 0}
            <Meter
              label={STEPS.downloading}
              value={progress.done / progress.total}
              note="{formatSize(progress.done)} of {formatSize(progress.total)}"
            />
          {:else}
            <p class="hint" role="status">{STEPS[progress.step]}…</p>
          {/if}
          {#if progress.step === 'installing' && offer.asksPassword}
            <p class="hint">Your computer is asking for your password.</p>
          {/if}
        {:else}
          {#if before}<p class="hint">{before}</p>{/if}
          {#if offer.installs && status.backup === 'made'}
            <p class="hint">Your vault is backed up first.</p>
          {:else if offer.installs && (status.backup === 'notSetUp' || status.backup === 'locked')}
            <p class="hint">
              A new version can change your vault so that an older one no longer opens it, and
              {status.backup === 'locked'
                ? 'the vault has to be unlocked to be backed up first.'
                : 'backups are not set up, so there will be no copy from before.'}
              {#if status.backup === 'notSetUp'}
                <button class="link" onclick={() => panels.openSettings('backup')}>
                  Set up backups
                </button>
              {/if}
            </p>
          {/if}
          <div class="row">
            {#if offer.installs}
              <button class="btn btn-primary" onclick={() => void updates.install()}>
                Update and restart
              </button>
              {#if offer.size}<small>{formatSize(offer.size)} to download</small>{/if}
            {:else}
              <button class="btn btn-primary" onclick={() => void openExternal(offer.page)}>
                Download
              </button>
              <small>This copy was not put here by an installer, so it cannot update itself.</small>
            {/if}
            <button class="btn" onclick={() => void updates.skip(!offer.skipped)}>
              {offer.skipped ? 'Remind me about it' : 'Skip this version'}
            </button>
          </div>
        {/if}
      </div>
    {/if}

    {#if !progress}
      <div class="row">
        <button
          class="btn btn-outline"
          disabled={updates.checking}
          onclick={() => void updates.check()}
        >
          {updates.checking ? 'Checking…' : 'Check for updates'}
        </button>
        <small role="status">
          {#if offer}
            {#if status.checkedAt}Checked {relativeTime(status.checkedAt)}.{/if}
          {:else if status.checkedAt}
            Jatayu {status.current} is the newest version. Checked {relativeTime(status.checkedAt)}.
          {:else}
            You have Jatayu {status.current}.
          {/if}
        </small>
      </div>
    {/if}

    {#if error}<p class="notice" role="alert">{error}</p>{/if}

    <label class="check-row">
      <input
        type="checkbox"
        checked={status.check}
        onchange={(e) => void updates.setCheck(e.currentTarget.checked)}
      />
      <span>
        <b>Look for new versions</b>
        <small>
          Once a day, Jatayu asks GitHub for the newest release and tells you once if there is a new
          one. Nothing about you or your vault is sent, and nothing is downloaded until you say so.
        </small>
      </span>
    </label>
  </section>
{/if}

{#if updates.noBackup}
  <ConfirmDialog
    title="Update without a backup?"
    detail="{updates.noBackup} If the new version changes your vault, there will be no copy from just before it."
    confirmLabel="Update anyway"
    onconfirm={() => void updates.install(true)}
    oncancel={() => (updates.noBackup = null)}
  />
{/if}

<style>
  /* The rhythm of the General tab's own sections; see `PanelSettingsSection`.
     First on the page, so the space is below. */
  section {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
    margin: 0 0 var(--sp-6);
  }
  .offer {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2) var(--sp-3);
  }
  small {
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }
  .link {
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .notice {
    font-size: var(--text-sm);
    color: var(--danger);
  }
</style>
