<script lang="ts">
  // Settings → General → Updates: which version this is, whether there is a
  // newer one, and becoming it. Only where the app can look for one: the
  // desktop app, in a build that has the key releases are signed with.

  import { relativeTime } from '../lib/format'
  import { updates } from '../lib/updates.svelte'
  import UpdateOffer from './UpdateOffer.svelte'

  updates.start()

  const status = $derived(updates.status)
  const offer = $derived(status?.available ?? null)
  const progress = $derived(status?.progress ?? null)
  const error = $derived(updates.error ?? status?.error ?? null)
</script>

{#if status?.supported}
  <section>
    <h3 class="eyebrow">Updates</h3>

    <UpdateOffer />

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
  .notice {
    font-size: var(--text-sm);
    color: var(--danger);
  }
</style>
