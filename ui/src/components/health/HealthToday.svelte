<script lang="ts">
  // Health at a glance, for one day, as a page of cards somebody arranges
  // themselves, as the Overview is: what is due, how the body moved and
  // slept, the latest readings, what was eaten, and what needs a look. The
  // cards are `HealthPanel`'s; the page of them is `healthBoard`'s, kept in
  // the vault.
  //
  // Every card hides when it has nothing, so a day with only a night's sleep
  // is a page with only a night's sleep on it, and not a grid of empty
  // boxes -- except while the page is being arranged, when every card shows
  // so there is something to take hold of.
  //
  // Doses due come first because they are the one thing here somebody has
  // to *do*: Taken and Skip log the dose against the time it was due, so
  // the schedule and the history agree about which dose it answers.

  import { healthBoard } from '../../lib/boards/board.svelte'
  import { boards } from '../../lib/boards/boards.svelte'
  import type { Widget } from '../../lib/boards/dashboard'
  import { health } from '../../lib/health/health.svelte'
  import { heardAt, sumNutrients } from '../../lib/health/health'
  import {
    DAY_PANELS,
    hasFood,
    healthPanelHasContent,
    type HealthPanelType,
  } from '../../lib/health/healthpanels'
  import { panels } from '../../lib/ui/panels.svelte'
  import { relativeTime } from '../../lib/format'
  import { pageTurn } from '../../lib/health/healthbar'
  import { swipeBetween } from '../../lib/ui/swipe-between'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import type { HealthSource, Metric } from '../../lib/types'
  import BoardGrid from '../boards/BoardGrid.svelte'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'

  // `HealthView` owns the "Add a card" button in its bar and opens the
  // catalogue through this.
  let { adding = $bindable(false) }: { adding?: boolean } = $props()

  const day = $derived(health.today)
  const dashboard = $derived(health.dashboard)
  const stale = $derived(day?.staleSources ?? [])

  const eatenKcal = $derived(
    day ? sumNutrients([day.nutrition.logged, day.nutrition.imported]).kcal : 0,
  )
  const groupOf = (m: Metric) => health.metricInfo(m)?.group

  /** Whether a card has anything to say about this day. */
  const hasContent = (w: Widget) =>
    healthPanelHasContent(w.type as HealthPanelType, day, dashboard, eatenKcal, groupOf)

  /** Whether a card says something was recorded. The food card is there on an
   *  empty today, to log from, so for it the food is what is asked. */
  const records = (w: Widget) => (w.type === 'healthFood' ? hasFood(day, eatenKcal) : hasContent(w))

  /** No card that is about the day itself has anything: the strip and the body
   *  are always there, so they do not count. */
  const quietDay = $derived(
    !healthBoard.shownWidgets.some(
      (w) => DAY_PANELS.includes(w.type as HealthPanelType) && records(w),
    ) && !(dashboard?.trends.length || dashboard?.insights.length),
  )

  function heard(s: HealthSource): string {
    const at = heardAt(s)
    return at ? `last heard from ${relativeTime(at)}` : 'never heard from'
  }

  function openSettings() {
    panels.openSettings('health')
  }
</script>

<div class="today scroll" use:pullToRefresh={{ refresh: () => health.refreshNow() }}>
  <div class="page page-column" use:swipeBetween={{ ...pageTurn(), disabled: healthBoard.editing }}>
    {#if !day}
      <Loading centred />
    {:else}
      {#if stale.length > 0}
        <p class="stale" role="status">
          <Icon name="info" size={15} />
          <span>
            Nothing new from {stale.map((s) => `${s.name} (${heard(s)})`).join(', ')}.
            <button class="link" onclick={openSettings}>Open Health settings</button>
          </span>
        </p>
      {/if}

      <BoardGrid board={healthBoard} bind:adding visible={hasContent} />

      {#if boards.ready && quietDay && !healthBoard.editing}
        <p class="quiet">Nothing is recorded for this day.</p>
      {/if}
    {/if}
  </div>
</div>

<style>
  .today {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }

  .quiet {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }

  .link {
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .link:hover {
    text-decoration: underline;
  }

  /* A quiet line, not an alarm: nothing is wrong with the person, only with
     the pipe that brings their data. */
  .stale {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
    margin: 0;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-sunken);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }
  .stale :global(svg) {
    flex: none;
    margin-top: 2px;
  }

  :global([data-phone]) .page {
    gap: var(--sp-3);
  }
  :global([data-phone]) .link {
    display: inline-flex;
    align-items: center;
    justify-content: flex-end;
    min-height: 40px;
    min-width: 40px;
    margin-block: -10px;
  }
</style>
