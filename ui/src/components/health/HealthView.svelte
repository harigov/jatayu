<script lang="ts">
  // Health's main pane: a heading, the stretch of time it is looking at, and
  // whichever of the nine panes the sidebar has chosen.
  //
  // The heading is drawn here once for every pane, so moving between them
  // never moves the title. What sits beside it follows the pane: Today steps
  // a day at a time; Activity, Sleep, Vitals and Nutrition share one window
  // -- a week, a month, three months, a year -- that is stepped and resized
  // here and read by all four; Medications, Conditions and Records are not
  // about a stretch of time and show nothing. An open workout is a place of
  // its own and hides the window too.
  //
  // Until nothing at all has arrived -- no source, no reading -- the panes
  // that would only be empty say how to start instead. Everything else
  // (medications, conditions, records) stays reachable: a care plan can be
  // written before the first sample comes in.

  import {
    HEALTH_RANGES,
    HEALTH_RANGE_VIEWS,
    health,
    type HealthView as Pane,
  } from '../../lib/health/health.svelte'
  import { healthBoard } from '../../lib/boards/board.svelte'
  import { boardActions } from '../../lib/boards/boardbar'
  import { app } from '../../lib/state.svelte'
  import { panels } from '../../lib/ui/panels.svelte'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import { phoneSync } from '../../lib/phone/phonesync.svelte'
  import { longDate } from '../../lib/format'
  import { todayIso } from '../../lib/time'
  import { inTopBar, topbar } from '../../lib/ui/topbar.svelte'
  import { RANGE_LABELS, timeBar } from '../../lib/health/healthbar'
  import { labPage } from '../../lib/health/lab-page.svelte'
  import { logMeal } from '../../lib/health/log-meal'
  import { fromTopBar, toTopBar, type ListBarSpec } from '../../lib/ui/list-bar'
  import type { MenuItem } from '../../lib/ui/menu'
  import ListBar from '../ui/ListBar.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import HealthActivity from './HealthActivity.svelte'
  import HealthConditions from './HealthConditions.svelte'
  import HealthMedications from './HealthMedications.svelte'
  import HealthMind from './HealthMind.svelte'
  import HealthNutrition from './HealthNutrition.svelte'
  import HealthCheckinDialog from './HealthCheckinDialog.svelte'
  import HealthReadingDialog from './HealthReadingDialog.svelte'
  import HealthRecords from './HealthRecords.svelte'
  import HealthSleep from './HealthSleep.svelte'
  import HealthToday from './HealthToday.svelte'
  import HealthTraining from './HealthTraining.svelte'
  import HealthVitals from './HealthVitals.svelte'
  import IconButton from '../ui/IconButton.svelte'

  // Loaded when the view appears, so a vault whose owner never opens Health
  // never reads a sample.
  void health.start()

  const view = $derived(health.view)

  /** The catalogue of cards is open, asked for from the bar and drawn by the
   *  Dashboard's grid. */
  let adding = $state(false)

  const TITLES: Record<Pane, string> = {
    today: 'Overview',
    activity: 'Activity',
    training: 'Training',
    sleep: 'Sleep',
    mind: 'Mind',
    vitals: 'Vitals',
    nutrition: 'Nutrition',
    medications: 'Medications',
    conditions: 'Conditions',
    records: 'Records',
  }

  const day = $derived(health.date || todayIso())

  /** The panes that look at the shared window. An open workout hides it.
   *  Nutrition has a day stepper of its own for its meals, so its window's
   *  chips and stepper sit in its chart's card instead: two steppers side by
   *  side asked which one moved what. */
  const ranged = $derived(
    HEALTH_RANGE_VIEWS.includes(view) &&
      view !== 'nutrition' &&
      !(view === 'activity' && health.workoutId),
  )

  const sub = $derived(view === 'today' ? longDate(day) : '')

  /** Nothing has ever arrived: the panes that are only charts say how to start. */
  const hasData = $derived(
    health.latest.length > 0 ||
      (health.today?.latest.length ?? 0) > 0 ||
      (health.today?.activity.steps ?? 0) > 0 ||
      // A meal is data too: the first one logged has to show on the Overview.
      (health.today?.nutrition.meals ?? 0) > 0 ||
      health.activity.some((d) => d.activeKcal > 0 || d.steps > 0 || d.exerciseMin > 0) ||
      health.sleep.some((n) => n.asleepMin > 0),
  )
  const blank = $derived(
    health.loaded &&
      health.sources.length === 0 &&
      !hasData &&
      (view === 'today' || view === 'activity' || view === 'sleep' || view === 'vitals'),
  )

  function openSettings() {
    panels.openSettings('health')
  }

  /** What can be written down from the Overview. A meal goes on the day being
   *  looked at. */
  function addItems(): MenuItem[] {
    return [
      { label: 'Log a meal', icon: 'meal', run: () => logMeal({ day: health.date }) },
      { label: 'Add a reading', icon: 'heart-pulse', run: () => (health.readingOpen = true) },
    ]
  }

  // ── On a phone ───────────────────────────────────────────────────────
  //
  // The heading and the stretch of time are the top bar's: the pane's name
  // with the day or the period under it, the window's sizes behind the name,
  // and the arrows beside it. Medications, Nutrition, Conditions and Records
  // have an add button and say their own. A workout, a condition or a
  // document opened from its pane is a page of its own with a way back in the
  // bar, and Android's back button closes it as that does. Which of the three
  // is open is the store's -- a link from another app opens one too -- so
  // back is keyed off that, as the Calendar's is, rather than off a flag of
  // its own.

  /** The one bar over the pane: its name, the stretch of time with the window's
   *  sizes as views, and the way to move. The panes that are not about time
   *  have only the name. */
  const listSpec = $derived.by((): ListBarSpec => {
    const title = TITLES[view]
    // Nutrition, Medications, Conditions and Records say what is in their bar
    // for a phone's; beside a pointer it is this one.
    const own = phone.on ? null : topbar.spec
    if (own && !own.back && own.title === title) return fromTopBar(own)
    if (!app.supportsHealth || blank || !(view === 'today' || ranged)) return { title }
    const isDay = view === 'today'
    const bar = timeBar(isDay)
    return {
      title,
      detail: isDay ? sub : undefined,
      views: isDay
        ? undefined
        : HEALTH_RANGES.map((r) => ({
            id: r,
            label: RANGE_LABELS[r],
            on: health.range === r,
            run: () => health.setRange(r),
          })),
      viewsLabel: 'How much time to show',
      // Not "add": "Add a card" has that id.
      main: isDay ? { id: 'record', label: 'Add', icon: 'plus', menu: addItems } : undefined,
      // The dashboard is a page of cards: put one on it, or move them about.
      actions: isDay ? boardActions(healthBoard, () => (adding = true)) : undefined,
      step: {
        prev: bar.step!.prev,
        next: bar.step!.next,
        today: { label: 'Today', run: () => health.goToday(), disabled: health.atPresent },
        // For a day the line under the title already says which, and "Today"
        // beside the Today button said it twice.
        label: isDay ? undefined : health.rangeLabel,
      },
    }
  })

  inTopBar(() => {
    // Beside a pointer `listSpec` reads what the panes put here, so it says
    // nothing here itself.
    if (!phone.on) return null
    const bar = toTopBar(listSpec)
    // A phone says the stretch under the name, as it always has.
    return listSpec.step ? { ...bar, detail: timeBar(view === 'today').detail } : bar
  })

  /** Something opened from this pane's list is showing in its place. Its
   *  action pane is then the page's one row, with its way back and its name. */
  const opened = $derived(
    (view === 'activity' && health.workoutId !== null) ||
      (view === 'conditions' && health.conditionId !== null) ||
      (view === 'records' && (health.documentId !== null || labPage.open)),
  )
  // A lab test closes itself (`HealthLabTrends`).
  closesOnBack(
    () => phone.on && opened && !(view === 'records' && health.documentId === null),
    () => {
      if (view === 'activity') health.openWorkout(null)
      else if (view === 'conditions') health.openCondition(null)
      else if (view === 'records') health.openDocument(null)
    },
  )
</script>

<main
  class="health column-page"
  class:card-page={view !== 'records'}
  style:--tint="var(--app-health)"
>
  {#if !phone.on && !opened}
    <ListBar spec={listSpec} />
  {/if}

  {#if health.error}
    <div class="error problem" role="alert">
      <span>{health.error}</span>
      <IconButton icon="close" size="small" label="Dismiss" onclick={() => (health.error = null)} />
    </div>
  {/if}

  {#if !app.supportsHealth}
    <EmptyState lead="Health isn’t available here.">
      {#snippet note()}
        This vault can’t keep health data. Open a vault on your computer, or ask whoever runs this
        server to turn Health on.
      {/snippet}
    </EmptyState>
  {:else if blank}
    <EmptyState lead="No health data yet.">
      {#snippet note()}
        See your sleep, activity, medications and test results in one place. Connect your phone or
        import a file.
        {#if app.remote && !phoneSync.here}
          Sources are set up on your computer.
        {/if}
      {/snippet}
      {#snippet action()}
        <div class="actions">
          <button class="btn btn-primary" onclick={openSettings}>Set up Health</button>
          {#if view === 'today'}
            <button class="btn" onclick={() => logMeal({ day: health.date })}>Log a meal</button>
          {/if}
          <button class="btn" onclick={() => (health.readingOpen = true)}>Add a reading</button>
        </div>
      {/snippet}
    </EmptyState>
  {:else if view === 'today'}
    <HealthToday bind:adding />
  {:else if view === 'activity'}
    <HealthActivity />
  {:else if view === 'training'}
    <HealthTraining />
  {:else if view === 'sleep'}
    <HealthSleep />
  {:else if view === 'mind'}
    <HealthMind />
  {:else if view === 'vitals'}
    <HealthVitals />
  {:else if view === 'nutrition'}
    <HealthNutrition />
  {:else if view === 'medications'}
    <HealthMedications />
  {:else if view === 'conditions'}
    <HealthConditions />
  {:else if view === 'records'}
    <HealthRecords />
  {/if}
</main>

{#if app.supportsHealth && health.readingOpen}
  <HealthReadingDialog />
{/if}

{#if app.supportsHealth && health.checkinOpen}
  <HealthCheckinDialog />
{/if}

<style>
  .health {
    /* As tall as the stage by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .problem {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin: 0 var(--page-pad) var(--sp-2);
    overflow-wrap: anywhere;
  }
  .problem span {
    flex: 1;
    min-width: 0;
  }
  /* In the banner's own colour, as the words beside it are. */
  .problem :global(.icon-button) {
    color: inherit;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--sp-2);
  }

  /* Every pane's page is a column as wide as the screen, with a thumb's
     width less margin than a desktop's. */
  :global([data-phone] .health .scroll > .page) {
    padding-inline: var(--sp-3);
  }
  :global([data-phone]) .problem {
    margin-inline: var(--sp-3);
  }
</style>
