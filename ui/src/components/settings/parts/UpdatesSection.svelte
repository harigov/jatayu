<script lang="ts">
  // Settings → General: which version this is, whether there is a newer one,
  // and becoming it. Only where the app can look for one: the desktop app, in
  // a build that has the key releases are signed with.
  //
  // Drawn in two places on the page. An offer goes above everything, since the
  // top bar's "Update" opens General for it; the rest are rows of About.

  import { relativeTime } from '../../../lib/format'
  import { updates } from '../../../lib/shell/updates.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SwitchRow from '../SwitchRow.svelte'
  import UpdateOffer from '../../shell/UpdateOffer.svelte'

  let { part }: { part: 'offer' | 'rows' } = $props()

  updates.start()

  const status = $derived(updates.status)
  const offer = $derived(status?.available ?? null)
  const progress = $derived(status?.progress ?? null)
  const error = $derived(updates.error ?? status?.error ?? null)
</script>

{#if status?.supported}
  {#if part === 'offer'}
    {#if offer}
      <div class="set-card set-notice">
        <div class="set-pad">
          <UpdateOffer />
          {#if error}<p class="set-problem" role="alert">{error}</p>{/if}
        </div>
      </div>
    {/if}
  {:else}
    {#if !progress}
      <SettingRow label="Version">
        <span class="set-value" role="status">
          {#if offer}
            {#if status.checkedAt}Checked {relativeTime(status.checkedAt)}.{/if}
          {:else if status.checkedAt}
            Jatayu {status.current} is the newest version. Checked {relativeTime(status.checkedAt)}.
          {:else}
            You have Jatayu {status.current}.
          {/if}
        </span>
        <button
          type="button"
          class="btn btn-outline"
          disabled={updates.checking}
          onclick={() => void updates.check()}
        >
          {updates.checking ? 'Checking…' : 'Check for updates'}
        </button>
      </SettingRow>
    {/if}
    {#if error && !offer}
      <p class="set-pad set-problem" role="alert">{error}</p>
    {/if}
    <SwitchRow
      label="Look for new versions"
      hint="Asks GitHub once a day. Nothing about you or your vault is sent."
      info="Jatayu tells you once if there is a new one. Nothing is downloaded until you say so."
      checked={status.check}
      onchange={(on: boolean) => updates.setCheck(on)}
    />
  {/if}
{/if}
