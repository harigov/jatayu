<script lang="ts">
  // Your own paired devices, from a window on a vault another computer serves
  // or from a browser: what can reach it in your name, and Remove beside each.
  // The computer that serves the vault lists them in `SharePanel`.

  import { api } from '../../../lib/api'
  import { errorMessage } from '../../../lib/errors'
  import { lastUsed } from '../../../lib/settings/devices'
  import { app } from '../../../lib/state.svelte'
  import { notify } from '../../../lib/ui/notify.svelte'
  import type { MyDevice, MyDeviceKind } from '../../../lib/types'
  import Icon from '../../ui/Icon.svelte'
  import SettingsSection from '../SettingsSection.svelte'

  const KINDS: Record<MyDeviceKind, string> = {
    computer: 'Computer',
    device: 'Phone or computer',
    keyboard: 'Phone keyboard',
    tool: 'AI tool',
    collector: 'Extension',
  }

  let devices = $state<MyDevice[] | null>(null)
  let failure = $state<string | null>(null)
  let busy = $state(false)

  async function load() {
    try {
      devices = await api.myDevices()
      failure = null
    } catch (e) {
      failure = errorMessage(e)
    }
  }
  void load()

  async function remove(device: MyDevice) {
    busy = true
    try {
      await api.removeMyDevice(device.id)
      // The one asking: nothing it holds opens anything now, so it is
      // forgotten here too and the window goes back to its own vault.
      if (device.current && app.remote) await app.forgetRemote(app.remote.id)
      else await load()
    } catch (e) {
      notify.error(errorMessage(e))
    } finally {
      busy = false
    }
  }
</script>

{#if devices || failure}
  <SettingsSection title="Connected devices">
    {#if failure}
      <p class="set-pad" role="status">{failure}</p>
    {:else if devices && devices.length === 0}
      <p class="set-pad">No phones or computers are connected.</p>
    {:else if devices}
      <ul class="set-list" aria-label="Connected devices">
        {#each devices as device (device.id)}
          <li class:stale={device.expired}>
            <Icon name="monitor" />
            <span class="set-item">
              <b>{device.name}</b>
              {#if device.current}<span class="this-one">This one</span>{/if}
              <small>{KINDS[device.kind] ?? 'Device'} · {lastUsed(device)}</small>
            </span>
            <button
              class="btn btn-sm btn-ghost-danger"
              disabled={busy}
              aria-label={device.current ? 'Sign out' : `Remove ${device.name}`}
              onclick={() => remove(device)}
            >
              {device.current ? 'Sign out' : 'Remove'}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </SettingsSection>
{/if}

<style>
  p {
    margin: 0;
  }
  .this-one {
    margin-left: var(--sp-2);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  small {
    display: block;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .stale .set-item {
    color: var(--fg-subtle);
  }
</style>
