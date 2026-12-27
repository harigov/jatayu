<script lang="ts">
  // Settings → Devices: the ways into this vault from somewhere other than
  // this window -- other computers and phones, a browser -- and, the other
  // direction, this window looking at a vault on another computer.

  import { hasShell, isMock, isWeb, mobileShell } from '../../../lib/api'
  import { LEND_HINT, LEND_NOT_HERE, lendAsk, lendable } from '../../../lib/settings/lending'
  import { servesNothing } from '../../../lib/settings/settings-shown'
  import { app } from '../../../lib/state.svelte'
  import AdminTokenSetup from '../../admin/AdminTokenSetup.svelte'
  import Connect from '../../onboarding/Connect.svelte'
  import HouseholdGuide from '../parts/HouseholdGuide.svelte'
  import MyDevices from '../parts/MyDevices.svelte'
  import RemoteNote from '../parts/RemoteNote.svelte'
  import SharePanel from '../parts/SharePanel.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'
  import WebAccessPanel from '../parts/WebAccessPanel.svelte'

  /** The connection this window is on, where this is a computer that can be
   *  used from there. */
  const lending = $derived((hasShell && !mobileShell) || isMock ? app.remote : null)
  let cannot = $state(false)
  $effect(() => {
    if (lending?.id) void lendable().then((yes) => (cannot = yes === false))
  })
</script>

{#if lending}
  <SettingsSection title="This computer">
    <SwitchRow
      label="Let Jatayu on {lending.name} use this computer"
      hint={cannot
        ? LEND_NOT_HERE
        : lending.lendsDesk === undefined
          ? lendAsk(lending.name)
          : 'Open apps, see the screen, use the mouse and keyboard.'}
      info={LEND_HINT}
      disabled={cannot && lending.lendsDesk !== true}
      checked={lending.lendsDesk === true}
      onchange={(on: boolean) => app.setLendsDesk(lending.id, on)}
    />
  </SettingsSection>
{/if}

{#if servesNothing()}
  <!-- A window on a vault served elsewhere, or a browser, is one of the
       devices connected to it, and can see and remove them. -->
  {#if app.remote || isWeb}<MyDevices />{/if}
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
