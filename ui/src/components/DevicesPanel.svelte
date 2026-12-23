<script lang="ts">
  // Settings → Devices: the ways into this vault from somewhere other than
  // this window -- other computers and phones, a browser -- and, the other
  // direction, this window looking at a vault on another computer.

  import { isWeb, mobileShell } from '../lib/api'
  import { app } from '../lib/state.svelte'
  import AdminTokenSetup from './AdminTokenSetup.svelte'
  import Connect from './Connect.svelte'
  import RemoteNote from './RemoteNote.svelte'
  import SharePanel from './SharePanel.svelte'
  import SettingsSection from './settings/SettingsSection.svelte'
  import WebAccessPanel from './WebAccessPanel.svelte'

  /** A window onto somebody else's vault serves none itself: a phone, a
   *  browser, or a desktop connected to another computer. */
  const servesNothing = $derived(isWeb || app.remote || !app.can('serveOthers'))
</script>

{#if servesNothing}
  <!-- The page stays, and says why it is empty: sharing used to vanish, and
       somebody looking for web access on a phone found no trace of it. -->
  <SettingsSection title="Share on your network">
    <div class="set-pad">
      {#if app.boot?.local && !app.can('serveOthers')}
        This phone keeps your vault itself. It does not share it with other devices, browsers or
        agents.
      {:else}
        <RemoteNote what="Access for other devices, browsers and agents" />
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
{/if}
