<script lang="ts">
  // Screen time's half of the sidebar: its four panes, the devices it can be
  // narrowed to, and the way to this computer's settings.
  //
  // How long the summary covers is the list bar's (Day, Week, Month), not a
  // row here. Today's total sits where every other sidebar puts a count, on
  // the Summary row, while the summary is looking at today.
  //
  // Devices are one choice, not several: "All devices" or one machine. The
  // list comes from the vault, so a laptop that has not reported in a while
  // is still there to look back at. A phone -- one whose usage the phone app
  // sends, under the `android` or `ios` collector -- is drawn as one, so it
  // is not taken for another computer.

  import { SCREEN_VIEWS, screentime, type ScreenView } from '../../lib/screentime/screentime.svelte'
  import { formatDuration, isPhoneDevice } from '../../lib/screentime/screentime'
  import { panels } from '../../lib/ui/panels.svelte'
  import { relativeTime } from '../../lib/format'
  import type { IconName } from '../../lib/icons'
  import type { SymbolName } from '../../lib/symbols'
  import type { ScreenDevice } from '../../lib/types'
  import SideHead from '../ui/sidebar/SideHead.svelte'
  import SideRow from '../ui/sidebar/SideRow.svelte'

  const LABELS: Record<ScreenView, string> = {
    summary: 'Summary',
    timeline: 'Timeline',
    apps: 'Apps & sites',
    categories: 'Categories',
  }
  const ICONS: Record<ScreenView, IconName> = {
    summary: 'chart',
    timeline: 'clock',
    apps: 'grid',
    categories: 'tag',
  }
  /** Today's total, when the summary on screen is today. */
  const today = $derived(
    screentime.range === 'day' && screentime.atPresent && screentime.report
      ? screentime.report.totalSecs
      : null,
  )

  const picked = $derived(screentime.devices.length === 1 ? screentime.devices[0] : null)
  const notTracking = $derived(screentime.status?.tracking === false)

  /** The status question got no answer, so there is no collector to set up
   *  here. A window on a server's vault still has its own: this computer's
   *  heartbeats go to the server through the shell. */
  const elsewhere = $derived(!screentime.status && !!screentime.statusError)

  /** Devices narrow Summary and Timeline only; the other two panes count
   *  every device, so the block is dimmed there and says so. */
  const devicesApply = $derived(screentime.view === 'summary' || screentime.view === 'timeline')
  const devicesTitle = 'Applies to Summary and Timeline'

  /** A computer's row and a phone's. The phone's is the tall page: of the
   *  shapes the icon set has, the nearest to a phone held upright. */
  function deviceIcon(device: ScreenDevice): SymbolName {
    return isPhoneDevice(device) ? 'smartphone' : 'monitor'
  }

  function openSettings() {
    panels.openSettings('screentime')
  }
</script>

<nav class="scroll side-nav" aria-label="Screen time">
  {#each SCREEN_VIEWS as view (view)}
    <SideRow
      label={LABELS[view]}
      icon={ICONS[view]}
      selected={screentime.view === view}
      current={screentime.view === view}
      count={view === 'summary' && today !== null && today > 0 ? formatDuration(today) : null}
      countTitle="Today so far"
      onclick={() => screentime.setView(view)}
    />
  {/each}

  <SideHead label="Devices" title={devicesTitle} class={{ dim: !devicesApply }} />
  <SideRow
    label="All devices"
    icon="layers"
    size={16}
    selected={picked === null}
    also={{ dim: !devicesApply }}
    title={devicesTitle}
    aria-pressed={picked === null}
    onclick={() => screentime.setDevices([])}
  />
  {#each screentime.knownDevices as d (d.device)}
    <SideRow
      label={d.device}
      icon={deviceIcon(d)}
      size={16}
      selected={picked === d.device}
      also={{ dim: !devicesApply }}
      aria-pressed={picked === d.device}
      title="{d.device} — last heard from {relativeTime(d.lastSeen)}"
      onclick={() => screentime.setDevices(picked === d.device ? [] : [d.device])}
    >
      {#if screentime.status && d.device === screentime.status.device}
        <span class="side-count">this one</span>
      {/if}
    </SideRow>
  {/each}
  {#if screentime.knownDevices.length === 0}
    <p class="hint">None has reported yet.</p>
  {/if}

  <SideRow
    label={elsewhere ? 'Screen time settings…' : 'This computer…'}
    icon="settings"
    size={16}
    class="settings"
    onclick={openSettings}
  >
    {#if notTracking}
      <span class="side-count">off</span>
    {/if}
  </SideRow>
</nav>

<style>
  /* The rows, headings and counts are the shared sidebar's -- see app.css's
     "Sidebars". What is Screen time's own: the settings row kept apart at the foot. */

  /* Still clickable, only quieter: the choice is kept for when the summary or
     the timeline is back. */
  .side-nav :global(.dim) {
    color: var(--fg-subtle);
  }
  .side-nav :global(.dim .side-icon) {
    opacity: 0.55;
  }

  .hint {
    margin: 0;
    padding: var(--sp-1) var(--sp-3) var(--sp-2);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }

  .side-nav :global(.settings) {
    margin-top: var(--sp-4);
    color: var(--fg-subtle);
  }
</style>
