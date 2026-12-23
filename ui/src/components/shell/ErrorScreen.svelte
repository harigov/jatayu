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
  const reachesComputer = $derived(mobileShell && !(app.boot?.local && app.boot?.vaultExists))

  const heading = $derived(
    app.gap === 'here'
      ? 'Jatayu needs an update'
      : app.gap === 'there'
        ? 'Your other computer needs an update'
        : app.gap === 'page'
          ? 'This page is out of date'
          : reachesComputer
            ? 'Your computer could not be reached'
            : 'Jatayu could not start',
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
  <div class="card frost">
    <div class="mark"><Icon name="alert" size={28} weight={1.7} /></div>
    <h1>{heading}</h1>

    {#if app.gap}
      <VersionGap gap={app.gap} />
    {:else if app.error}
      <p class="detail">{app.error}</p>
    {/if}

    {#if app.gap}
      <p class="reassure">Your vault has not been changed.</p>
    {:else if reachesComputer}
      <!-- A phone that keeps no vault of its own: what failed is the way to
           the computer that holds it. -->
      <p class="reassure">
        Nothing has changed on this phone or on your computer. Check that the computer is on, that
        Jatayu is running there with Share on your network switched on, and that both are on the
        same network or tailnet.
      </p>
    {:else}
      <p class="reassure">
        Your vault has not been changed. Nothing was written and nothing was deleted; this is a
        problem reaching where it is stored.
      </p>
    {/if}

    <button
      class="btn wide"
      class:btn-primary={app.gap !== 'here' && app.gap !== 'page'}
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

    {#if app.boot?.defaultPath && !app.gap}
      <p class="hint">Your vault should be at <code>{app.boot.defaultPath}</code></p>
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
    border: 1px solid var(--border);
    border-radius: var(--radius-xl);
    box-shadow: var(--shadow-lg);
    /* Frosted over the window's backdrop (`.frost`), which needs it placed
       and stacked. */
    position: relative;
    z-index: 0;
  }

  .mark {
    display: flex;
    justify-content: center;
    color: var(--danger);
    margin-bottom: var(--sp-4);
  }

  h1 {
    font-family: var(--font-read);
    font-size: var(--text-xl);
    font-weight: 650;
    letter-spacing: -0.015em;
  }

  .detail {
    margin-top: var(--sp-4);
    padding: var(--sp-3);
    border-radius: var(--radius);
    background: color-mix(in oklab, var(--danger) 10%, transparent);
    color: var(--danger);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    user-select: text;
  }

  .reassure {
    margin-top: var(--sp-4);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }

  .wide {
    width: 100%;
    height: 36px;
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
    height: 48px;
  }
  :global([data-phone]) .detail,
  :global([data-phone]) .hint code {
    overflow-wrap: anywhere;
  }
</style>
