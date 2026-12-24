<script lang="ts">
  // This copy of Jatayu and the one on the computer holding the vault are too
  // far apart to work together: which of them is behind, and the update for it
  // right here when that is this one. On the lock screen and the error screen,
  // in place of the error itself.

  import { untrack } from 'svelte'
  import { isWeb, mobileShell } from '../../lib/api'
  import type { VersionGap } from '../../lib/errors'
  import { openExternal } from '../../lib/shell/open-external'
  import { isIOS } from '../../lib/platform'
  import { updates } from '../../lib/shell/updates.svelte'
  import UpdateOffer from './UpdateOffer.svelte'

  let { gap }: { gap: VersionGap } = $props()

  const RELEASES = 'https://github.com/harigov/jatayu/releases/latest'
  /** TestFlight, where the iPhone app comes from. */
  const TESTFLIGHT = 'itms-beta://'
  const GET_TESTFLIGHT = 'https://apps.apple.com/app/testflight/id899247664'

  const status = $derived(updates.status)
  const error = $derived(updates.error ?? status?.error ?? null)
  const installsHere = $derived(gap === 'here' && !mobileShell && !isWeb)

  // Asked now rather than waiting for the day's own check: what was known
  // yesterday is often the very version that turned out to be too old.
  $effect(() => {
    if (!installsHere) return
    untrack(() => void updates.look())
  })
</script>

<div class="gap" role="alert">
  {#if gap === 'page'}
    <p>Jatayu was updated since this page was opened.</p>
    <button class="btn btn-primary" type="button" onclick={() => location.reload()}>
      Reload the page
    </button>
  {:else if gap === 'there'}
    <p>
      The computer holding your vault has an older version of Jatayu than this one. Update it there,
      then try again.
    </p>
  {:else}
    <p>
      This copy of Jatayu is older than the one on the computer holding your vault. Update it to
      connect.
    </p>
    {#if mobileShell && isIOS()}
      <button class="btn btn-primary" type="button" onclick={() => void openExternal(TESTFLIGHT)}>
        Open TestFlight
      </button>
      <!-- The link says nothing when there is no TestFlight to open. -->
      <p class="hint">
        Update Jatayu there, then open it again. If nothing opened,
        <button class="link" type="button" onclick={() => void openExternal(GET_TESTFLIGHT)}>
          get TestFlight
        </button> first.
      </p>
    {:else if mobileShell}
      <p class="hint">Install the newest version on this phone, then open it again.</p>
    {:else if status?.available}
      <UpdateOffer needed />
    {:else if updates.checking || !status}
      <p class="hint" role="status">Looking for the new version…</p>
    {:else if !status.supported}
      <button class="btn btn-primary" type="button" onclick={() => void openExternal(RELEASES)}>
        Download the new version
      </button>
    {:else}
      {#if !error}
        <p class="hint">
          You have {status.current}, and nothing newer has been released yet. Try again in a little
          while.
        </p>
      {/if}
      <button class="btn btn-primary" type="button" onclick={() => void updates.check()}>
        Check for updates
      </button>
    {/if}
    {#if installsHere && error}<p class="failed">{error}</p>{/if}
  {/if}
</div>

<style>
  .gap {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-3);
    margin-top: var(--sp-4);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
  .link {
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .failed {
    color: var(--danger);
    overflow-wrap: anywhere;
  }
  :global([data-phone]) .gap .btn {
    height: 48px;
  }
</style>
