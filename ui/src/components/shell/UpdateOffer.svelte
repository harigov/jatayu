<script lang="ts">
  // The new version on offer, how far becoming it has got, and the button
  // that does it. In Settings → General (`UpdatesSection.svelte`), and where
  // this copy turned out to be too old for the computer holding the vault
  // (`VersionGap.svelte`) -- which is inside the lock screen's form, so every
  // button here says it is not that form's own.

  import { formatSize } from '../../lib/files/files'
  import { openExternal } from '../../lib/shell/open-external'
  import { panels } from '../../lib/ui/panels.svelte'
  import type { UpdateStep } from '../../lib/types'
  import { updates } from '../../lib/shell/updates.svelte'
  import Meter from '../ui/Meter.svelte'

  /** `needed`: nothing works until it is installed, so it cannot be skipped,
   *  and Settings cannot be opened from here. */
  let { needed = false }: { needed?: boolean } = $props()

  const status = $derived(updates.status)
  const offer = $derived(status?.available ?? null)
  const progress = $derived(status?.progress ?? null)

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

{#if offer && status}
  <div class="offer" class:needed>
    <p>
      <b>Jatayu {offer.version} is out.</b> You have {status.current}.
      <button class="link" type="button" onclick={() => void openExternal(offer.page)}>
        What changed
      </button>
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
          A new version can change {needed ? 'the vault on this computer' : 'your vault'} so that an older
          one no longer opens it, and
          {status.backup === 'locked'
            ? 'the vault has to be unlocked to be backed up first.'
            : 'backups are not set up, so there will be no copy from before.'}
          {#if status.backup === 'notSetUp' && !needed}
            <button class="link" type="button" onclick={() => panels.openSettings('backup')}>
              Set up backups
            </button>
          {/if}
        </p>
      {/if}
      <div class="row">
        {#if offer.installs}
          <button class="btn btn-primary" type="button" onclick={() => void updates.install()}>
            Update and restart
          </button>
          {#if offer.size}<small>{formatSize(offer.size)} to download</small>{/if}
        {:else}
          <button
            class="btn btn-primary"
            type="button"
            onclick={() => void openExternal(offer.page)}
          >
            Download
          </button>
          <small>This copy was not put here by an installer, so it cannot update itself.</small>
        {/if}
        {#if !needed}
          <button class="btn" type="button" onclick={() => void updates.skip(!offer.skipped)}>
            {offer.skipped ? 'Remind me about it' : 'Skip this version'}
          </button>
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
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
  .needed .row {
    justify-content: center;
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
</style>
