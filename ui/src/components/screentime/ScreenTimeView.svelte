<script lang="ts">
  // Screen time's main pane: a heading, the stretch of time it is looking
  // at, and whichever of the four panes the sidebar has chosen.
  //
  // The heading is drawn here once for every pane, so moving between them
  // never moves the title. The arrows beside it step what the pane is about:
  // the summary's day, week or month, or the timeline's one day. The apps
  // and categories are not about a stretch of time and show none.
  //
  // Until anything at all has been recorded -- no device has ever reported
  // -- the summary and the timeline say how to start instead of drawing
  // empty charts: this computer records once somebody says so, GNOME needs
  // its extension, and websites need a browser connected. While this computer
  // isn't recording, the page offers to; the rest are buttons to Settings →
  // Screen time, where each is done.

  import { screentimeBoard } from '../../lib/boards/board.svelte'
  import { boardActions } from '../../lib/boards/boardbar'
  import { formatDuration, type RangeKind } from '../../lib/screentime/screentime'
  import { screentime, type ScreenView as Pane } from '../../lib/screentime/screentime.svelte'
  import { panels } from '../../lib/ui/panels.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { phoneSync } from '../../lib/phone/phonesync.svelte'
  import { handheld } from '../../lib/platform'
  import { app } from '../../lib/state.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { toTopBar, type ListBarSpec } from '../../lib/ui/list-bar'
  import type { MenuItem } from '../../lib/ui/menu'
  import { friendlyDate, plural } from '../../lib/format'
  import { addDays, todayIso } from '../../lib/time'
  import EmptyState from '../ui/EmptyState.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import ScreenTimeApps from './ScreenTimeApps.svelte'
  import ScreenTimeCategories from './ScreenTimeCategories.svelte'
  import ScreenTimeSummary from './ScreenTimeSummary.svelte'
  import ScreenTimeTimeline from './ScreenTimeTimeline.svelte'

  // Loaded when the view appears, so a vault whose owner never opens Screen
  // time never reads a report. `ready` is the view's own: "nothing recorded
  // yet" for the length of one read is a flash of the wrong sentence.
  let ready = $state(false)
  void screentime.start().finally(() => (ready = true))

  // On a phone, what this phone itself sends; asks nothing anywhere else.
  void phoneSync.load()
  const phoneUsage = $derived(phoneSync.status?.usage)
  /** An iPhone holding its own vault, which Apple doesn't let us count yet. */
  const uncounted = $derived(
    app.vaultOnThisPhone && phoneSync.status?.platform === 'ios' && !phoneUsage?.available,
  )

  /** The catalogue of cards for the summary, opened from the bar. */
  let adding = $state(false)

  const view = $derived(screentime.view)
  const nothing = $derived(ready && screentime.knownDevices.length === 0)
  const blank = $derived(nothing && (view === 'summary' || view === 'timeline'))
  const status = $derived(screentime.status)
  // Where the status question got no answer, this device records nothing and
  // Settings has nothing to set up: say where recording is turned on instead
  // of offering buttons that go nowhere. A window on a server's vault is not
  // that case: this computer's collector reports to the server.
  const elsewhere = $derived(!status && !!screentime.statusError)
  // Offered wherever this computer could record and doesn't.
  const offer = $derived(status?.tracking === false && status.backend !== 'unsupported')
  const kept = $derived(
    screentime.settings?.keepTitles === false
      ? 'Jatayu keeps which apps you use and for how long, in your vault.'
      : 'Jatayu keeps which apps you use, their window titles and for how long, in your vault.',
  )
  const gnomeWaiting = $derived(
    status?.backend === 'gnome' && !!status.extension && !status.extension.active,
  )

  const RANGES: { id: RangeKind; label: string }[] = [
    { id: 'day', label: 'Day' },
    { id: 'week', label: 'Week' },
    { id: 'month', label: 'Month' },
  ]

  const TITLES: Record<Pane, string> = {
    summary: 'Summary',
    timeline: 'Timeline',
    apps: 'Apps & sites',
    categories: 'Categories',
  }

  const timelineDate = $derived(screentime.timelineDate || todayIso())
  const dated = $derived(view === 'summary' || view === 'timeline')
  const atPresent = $derived(
    view === 'timeline' ? timelineDate >= todayIso() : screentime.atPresent,
  )
  const stretch = $derived(view === 'timeline' ? friendlyDate(timelineDate) : screentime.rangeLabel)

  // A phone's title row has little room, and unfiltered is what goes without
  // saying.
  const deviceWords = $derived(
    screentime.devices.length === 0
      ? phone.on
        ? ''
        : 'All devices'
      : screentime.devices.length === 1
        ? screentime.devices[0]
        : plural(screentime.devices.length, 'device'),
  )

  const sub = $derived.by(() => {
    switch (view) {
      case 'summary': {
        const filter = screentime.categoryOf(screentime.category)
        return [deviceWords, filter?.name].filter(Boolean).join(' · ')
      }
      case 'timeline': {
        const runs = screentime.timeline?.runs ?? []
        const secs = runs.reduce(
          (sum, r) => sum + Math.max(0, (Date.parse(r.end) - Date.parse(r.start)) / 1000),
          0,
        )
        return [deviceWords, secs > 0 && formatDuration(secs)].filter(Boolean).join(' · ')
      }
      case 'apps': {
        const n = screentime.apps.length
        return n > 0 ? `${plural(n, 'app or site', 'apps and sites')} · the last 30 days` : ''
      }
      case 'categories': {
        const n = screentime.categories.length
        return n > 0 ? plural(n, 'category', 'categories') : ''
      }
      default:
        return ''
    }
  })

  // ── A phone's top bar ────────────────────────────────────────────────
  //
  // The heading, the stretch of time with its arrows and the chips for how
  // long the summary covers are the top bar's on a phone. A pane with a
  // control of its own (the apps' filter) adds it with `alsoInTopBar`. The
  // devices are in the sidebar's drawer too.

  const deviceItems = (): MenuItem[] => [
    {
      label: 'All devices',
      checked: screentime.devices.length === 0,
      run: () => screentime.setDevices([]),
    },
    ...screentime.knownDevices.map((d) => ({
      label: d.device,
      checked: screentime.devices.includes(d.device),
      run: () => screentime.setDevices([d.device]),
    })),
  ]

  /** The one bar over the pane. The apps and sites have a list of their own,
   *  with its own bar (`ScreenTimeApps`). */
  const listSpec = $derived.by((): ListBarSpec => {
    const title = TITLES[view]
    if (blank) return { title }
    const devices = dated &&
      screentime.knownDevices.length > 0 && {
        id: 'devices',
        label: 'Devices',
        icon: 'monitor' as const,
        on: screentime.devices.length > 0,
        menu: deviceItems,
      }
    const page = view === 'summary' ? boardActions(screentimeBoard, () => (adding = true)) : []
    return {
      title,
      detail: sub,
      views:
        view === 'summary'
          ? RANGES.map((r) => ({
              id: r.id,
              label: r.label,
              on: screentime.range === r.id,
              run: () => screentime.setRange(r.id),
            }))
          : undefined,
      viewsLabel: 'How long the summary covers',
      step: dated
        ? {
            prev: {
              label: view === 'timeline' ? 'Previous day' : 'Previous',
              run: () => step(-1),
            },
            next: {
              label: view === 'timeline' ? 'Next day' : 'Next',
              run: () => step(1),
              disabled: atPresent,
            },
            today: { label: 'Today', run: goToday, disabled: atPresent },
            label: stretch,
          }
        : undefined,
      // The bar has room for two. Beside the sidebar, which lists the devices
      // too, those are the page's; on a phone, where it is a drawer, the devices'
      // button comes first.
      actions: phone.on ? [devices, ...page] : [...page, devices],
    }
  })

  inTopBar(() => {
    const bar = toTopBar(listSpec)
    // A phone says the stretch of time with the devices under the name.
    return blank ? bar : { ...bar, detail: [dated ? stretch : '', sub].filter(Boolean).join(' · ') }
  })

  function step(delta: -1 | 1) {
    if (view === 'timeline') screentime.openTimeline(addDays(timelineDate, delta))
    else screentime.step(delta)
  }

  function goToday() {
    if (view === 'timeline') screentime.openTimeline(todayIso())
    else screentime.goToday()
  }

  function openSettings() {
    panels.openSettings('screentime')
  }

  function record() {
    void screentime.setTracking(true)
  }
</script>

<main
  class="screentime column-page"
  class:card-page={view === 'summary' || view === 'timeline'}
  style:--tint="var(--app-screentime)"
>
  <!-- A phone has these in its top bar: `inTopBar`, above. -->
  {#if !phone.on && view !== 'apps'}
    <ListBar spec={listSpec} />
  {/if}

  {#if offer && !blank}
    <p class="note" role="status">
      This computer isn’t recording screen time. {kept}
      <button class="inline" onclick={record}>Record this computer’s screen time</button>
    </p>
  {/if}

  {#if blank}
    <EmptyState lead="No screen time recorded yet.">
      {#snippet note()}
        {#if phoneUsage?.available && !phoneUsage.enabled}
          See which apps take your time on this phone. Turn on recording in Settings → Screen time.
        {:else if phoneUsage?.available}
          Nothing has been sent from this phone yet. Check Settings → Screen time.
        {:else if uncounted}
          An {handheld()} can’t be counted yet: Apple has to allow it first.
        {:else if elsewhere}
          Turn on recording on your computer, in Settings → Screen time.
        {:else if offer}
          {kept} Connect a browser to count websites.
        {:else if status?.tracking === false}
          See which apps and sites take your time. Turn on recording in Settings → Screen time to
          start.
        {:else if gnomeWaiting}
          To see which app you’re using, GNOME needs a small extension. Install it, then log out and
          back in. Connect a browser to count websites.
        {:else}
          Jatayu records the app you’re using while it’s open, and skips time you’re away. Connect a
          browser to count websites.
        {/if}
      {/snippet}
      {#snippet action()}
        {#if phoneUsage?.available}
          <button class="btn btn-primary" onclick={openSettings}>Set up this phone</button>
        {:else if !elsewhere && !uncounted}
          <div class="actions">
            {#if offer}
              <button class="btn btn-primary" onclick={record}>
                Record this computer’s screen time
              </button>
            {:else}
              <button class="btn btn-primary" onclick={openSettings}>
                {gnomeWaiting ? 'Install the GNOME extension' : 'Set up this computer'}
              </button>
            {/if}
            <button class="btn" onclick={() => panels.openSettings('connections', 'browser')}
              >Connect a browser</button
            >
          </div>
        {/if}
      {/snippet}
    </EmptyState>
  {:else if view === 'summary'}
    <ScreenTimeSummary bind:adding />
  {:else if view === 'timeline'}
    <ScreenTimeTimeline />
  {:else if view === 'apps'}
    <ScreenTimeApps />
  {:else if view === 'categories'}
    <ScreenTimeCategories />
  {/if}
</main>

<style>
  .screentime {
    /* As tall as the stage by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .note {
    flex: none;
    margin: 0 var(--page-pad) var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .inline {
    color: var(--accent);
    font-size: inherit;
    font-weight: 500;
  }
  .inline:hover {
    text-decoration: underline;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--sp-2);
  }

  /* ── A phone ──────────────────────────────────────────────────────── */
  :global([data-phone]) .screentime {
    padding-top: var(--sp-2);
  }
  :global([data-phone]) .note {
    margin-inline: var(--sp-3);
  }
</style>
