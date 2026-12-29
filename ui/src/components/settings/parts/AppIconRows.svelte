<script lang="ts">
  // The apps with an icon of their own on this computer, in Settings → General
  // → This computer. A Mac has no such icons, and says where to look instead.

  import { APP_ORDER, APPS, BAR_ORDER, type Section } from '../../../lib/apps'
  import { userAgentMac } from '../../../lib/platform'
  import { iconName } from '../../../lib/shell/app-icons'
  import { appIcons } from '../../../lib/shell/app-icons.svelte'
  import type { MenuItem } from '../../../lib/ui/menu'
  import { menu } from '../../../lib/ui/menu.svelte'
  import SettingRow from '../SettingRow.svelte'

  // Asked each time the page opens: another window may have added one.
  void appIcons.load(true)

  /** The apps as the app bar has them, then what is not in the bar. */
  const apps: Section[] = [
    ...BAR_ORDER,
    ...APP_ORDER.filter((s) => !(BAR_ORDER as readonly Section[]).includes(s)),
  ]

  // An app switched off since keeps its icon, so it is listed all the same.
  const added = $derived(apps.filter((s) => appIcons.has(s)))
  const rest = $derived(apps.filter((s) => appIcons.offered(s) && !appIcons.has(s)))

  function choices(): MenuItem[] {
    return rest.map((s) => ({
      label: APPS[s].label,
      icon: APPS[s].icon,
      run: () => void appIcons.set(s, true),
    }))
  }
</script>

{#if appIcons.place !== null}
  <SettingRow
    label="Apps with their own icon"
    hint="Open one like any other application. You can also right-click an app in the app bar."
  >
    <button
      type="button"
      class="btn btn-outline"
      aria-haspopup="menu"
      disabled={rest.length === 0}
      onclick={(e) => menu.show(e, choices())}
    >
      Add an app
    </button>
  </SettingRow>
  {#each added as s (s)}
    <SettingRow child label={iconName(APPS[s].label)} symbol={APPS[s].symbol} tint="var(--app-{s})">
      <button
        type="button"
        class="btn btn-outline"
        aria-label="Remove {iconName(APPS[s].label)}"
        onclick={() => void appIcons.set(s, false)}
      >
        Remove
      </button>
    </SettingRow>
  {/each}
  {#if appIcons.problem}<p class="set-pad set-problem" role="alert">{appIcons.problem}</p>{/if}
{:else if appIcons.loaded && userAgentMac}
  <p class="set-pad set-hint">On a Mac, open an app from Jatayu’s Dock menu.</p>
{/if}
