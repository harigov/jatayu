<script lang="ts">
  import { app } from '../../lib/state.svelte'
  import { mobileShell } from '../../lib/api'
  import Icon from '../ui/Icon.svelte'
  import VersionGap from './VersionGap.svelte'

  let retrying = $state(false)
  /** The vault is on a computer this phone reaches, not on the phone itself.
   *  A phone always answers `bootstrap` about itself first (`local`), with or
   *  without a vault of its own, so what says the vault is here is a vault
   *  existing here as well. */
  const reachesComputer = $derived(mobileShell && !(app.vaultOnThisPhone && app.boot?.vaultExists))

  const heading = $derived(
    app.gap === 'here'
      ? 'Jatayu needs an update'
      : app.gap === 'there'
        ? 'Your other computer needs an update'
        : app.gap === 'page'
          ? 'This page is out of date'
          : reachesComputer
            ? 'Can’t reach your computer'
            : 'Jatayu couldn’t start',
  )

  /** A desktop that could not connect to another computer. What starting over
   *  gives it is its own vault, or the setup screen: not another try. */
  const awayFrom = $derived(mobileShell ? null : app.failedRemote)

  async function retry(work = () => app.retry()) {
    retrying = true
    try {
      await work()
    } finally {
      retrying = false
    }
  }
</script>

<div class="wrap">
  <div class="card">
    <div class="mark"><Icon name="alert" size={28} weight={1.7} /></div>
    <h1>{heading}</h1>

    {#if app.gap}
      <VersionGap gap={app.gap} />
    {/if}

    {#if app.gap}
      <p class="reassure">Your vault is safe.</p>
    {:else if reachesComputer}
      <!-- A phone that keeps no vault of its own: what failed is the way to
           the computer that holds it. -->
      <p class="reassure">
        Nothing has changed. Check that your computer is on, Jatayu is running there with Share on
        your network turned on, and both are on the same network or Tailscale.
      </p>
    {:else}
      <p class="reassure">
        Your vault is safe. Nothing was changed or deleted. Jatayu couldn’t open the place where
        it’s kept.
      </p>
    {/if}

    {#if !app.gap && app.error}
      <p class="detail">{app.error}</p>
    {/if}

    <button
      class="btn wide"
      class:btn-primary={app.gap !== 'here' && app.gap !== 'page'}
      class:btn-outline={app.gap === 'here' || app.gap === 'page'}
      onclick={() => retry()}
      disabled={retrying}
    >
      {#if awayFrom && !awayFrom.id}
        Go back
      {:else}
        {retrying ? 'Trying again…' : 'Try again'}
      {/if}
    </button>
    {#if awayFrom?.id}
      <button class="btn wide other" onclick={() => retry(() => app.goBack())} disabled={retrying}>
        Go back
      </button>
    {/if}
    {#if mobileShell}
      <button class="btn wide other" onclick={() => app.chooseComputer()} disabled={retrying}>
        Use another computer
      </button>
    {/if}
    {#if app.boot?.ownVaultAside}
      <button
        class="btn wide other"
        onclick={() => retry(() => app.disconnectRemote())}
        disabled={retrying}
      >
        Go back to this phone’s own vault
      </button>
    {/if}

    {#if app.boot?.defaultPath && !app.gap}
      <p class="hint">Jatayu looked for your vault at <code>{app.boot.defaultPath}</code></p>
    {/if}
  </div>
</div>

<style>
  .other {
    margin-top: var(--sp-2);
  }
  .wrap {
    display: flex;
    height: 100%;
    overflow-y: auto;
    padding: var(--sp-6);
  }

  .card {
    width: min(400px, 100%);
    margin: auto;
    padding: var(--sp-8) var(--sp-6) var(--sp-6);
    text-align: center;
  }

  .mark {
    display: flex;
    justify-content: center;
    color: var(--danger);
    margin-bottom: var(--sp-4);
  }

  h1 {
    font-size: var(--text-2xl);
    font-weight: 600;
    letter-spacing: var(--track-title);
  }

  .detail {
    margin-top: var(--sp-4);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    user-select: text;
  }

  .reassure {
    margin-top: var(--sp-4);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .wide {
    width: 100%;
    height: var(--ctl-lg);
    margin-top: var(--sp-5);
  }

  .hint {
    margin-top: var(--sp-4);
  }
  .hint code {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    user-select: text;
  }

  /* A phone: clear of the status bar and the gesture bar, and scrolling to
     the buttons if the explanation is taller than what is left. */
  :global([data-phone]) .wrap {
    padding: calc(var(--safe-top) + var(--sp-4)) calc(var(--safe-right) + var(--sp-4))
      calc(var(--safe-bottom) + var(--sp-4)) calc(var(--safe-left) + var(--sp-4));
  }
  :global([data-phone]) .card {
    padding: var(--sp-6) var(--sp-5) var(--sp-5);
  }
  :global([data-phone]) .wide {
    height: 44px;
  }
  :global([data-phone]) .detail,
  :global([data-phone]) .hint code {
    overflow-wrap: anywhere;
  }
</style>
