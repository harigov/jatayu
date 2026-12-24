<script lang="ts">
  // Settings → Devices: the ways into this vault from somewhere other than
  // this window -- other computers and phones, a browser -- and, the other
  // direction, this window looking at a vault on another computer.

  import { isWeb, mobileShell } from '../../../lib/api'
  import { servesNothing } from '../../../lib/settings/settings-shown'
  import { app } from '../../../lib/state.svelte'
  import AdminTokenSetup from '../../admin/AdminTokenSetup.svelte'
  import Connect from '../../onboarding/Connect.svelte'
  import HouseholdGuide from '../parts/HouseholdGuide.svelte'
  import RemoteNote from '../parts/RemoteNote.svelte'
  import SharePanel from '../parts/SharePanel.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import WebAccessPanel from '../parts/WebAccessPanel.svelte'
</script>

{#if servesNothing()}
  <!-- The page stays, and says why it is empty: sharing used to vanish, and
       somebody looking for web access on a phone found no trace of it. -->
  <SettingsSection title="Share on your network">
    <div class="set-pad">
      {#if app.boot?.local && !app.can('serveOthers')}
        Your vault lives on this phone only. Other devices and apps can’t reach it.
      {:else}
        <RemoteNote what="Sharing with other devices and apps" />
      {/if}
    </div>
  </SettingsSection>
  {#if app.onSharedServer && !isWeb && !mobileShell}
    <!-- Where somebody who runs this server pastes the administrator's token,
         which makes the Server page appear. -->
    <AdminTokenSetup />
  {/if}
{:else}
  <SharePanel />
  <WebAccessPanel />
  <!-- The setup screen offers this only to a computer with no vault yet, so
       this is where one that has a vault does it -- and where "Use a vault on
       another computer" in the palette lands. -->
  <Connect inSettings />
  {#if !app.onSharedServer && !isWeb}<HouseholdGuide />{/if}
{/if}
