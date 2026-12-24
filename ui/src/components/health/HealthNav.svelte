<script lang="ts">
  // Health's half of the sidebar: its nine panes, the conditions being
  // managed under Conditions, and the way to Health's settings.
  //
  // Each condition is a row of its own under Conditions that opens straight
  // to it -- somebody managing diabetes opens the sidebar to get to
  // diabetes, not to the list that happens to hold it. The one count in the
  // sidebar is on Medications: doses that are due and have not been logged,
  // which is the thing in here that wants doing today.
  //
  // The icons are filled and two-tone like every other sidebar's: the
  // `health-*` symbols in `symbols.ts`.

  import { HEALTH_VIEWS, health, type HealthView } from '../../lib/health/health.svelte'
  import { panels } from '../../lib/ui/panels.svelte'
  import { details } from '../../lib/phone/phone.svelte'
  import SideRow from '../ui/sidebar/SideRow.svelte'

  const LABELS: Record<HealthView, string> = {
    today: 'Dashboard',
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

  /** Doses that were due and have not been taken or skipped. */
  const overdue = $derived(health.dosesDue.filter((d) => !d.dose && d.overdue).length)

  function go(view: HealthView) {
    // Choosing a pane that has a thing open goes back to the pane itself.
    if (view === 'activity' && health.workoutId) health.openWorkout(null)
    if (view === 'conditions' && health.conditionId) health.openCondition(null)
    if (view === 'records' && health.documentId) health.openDocument(null)
    // ...and Vitals again, from its measurement, to its list (a phone's).
    if (view === 'vitals') details.close('health')
    health.setView(view)
  }

  function openSettings() {
    panels.openSettings('health')
  }
</script>

<nav class="scroll side-nav" aria-label="Health">
  {#each HEALTH_VIEWS as view (view)}
    <SideRow
      label={LABELS[view]}
      icon={`health-${view}`}
      selected={health.view === view && !(view === 'conditions' && health.conditionId)}
      current={health.view === view && !(view === 'conditions' && health.conditionId)}
      onclick={() => go(view)}
    >
      {#if view === 'medications' && overdue > 0}
        <span class="side-count strong" title="Doses to log"
          >{overdue}<span class="sr-only"> {overdue === 1 ? 'dose' : 'doses'} to log</span></span
        >
      {/if}
    </SideRow>

    {#if view === 'conditions'}
      {#each health.conditions as condition (condition.id)}
        {@const open = health.view === 'conditions' && health.conditionId === condition.id}
        <SideRow
          label={condition.name}
          class="sub"
          selected={open}
          current={open}
          title={condition.name}
          onclick={() => health.openCondition(condition.id)}
        >
          {#snippet leading()}
            <span class="side-dot"></span>
          {/snippet}
          {#if condition.status !== 'active'}
            <span class="side-count"
              >{condition.status === 'remission' ? 'in remission' : 'resolved'}</span
            >
          {/if}
        </SideRow>
      {/each}
    {/if}
  {/each}

  <SideRow
    label="Health settings"
    icon="settings"
    size={16}
    class="settings"
    onclick={openSettings}
  />
</nav>

<style>
  /* The rows, headings and counts are the shared sidebar's -- see app.css's
     "Sidebars". What is Health's own: the condition rows
     tucked under Conditions, and the settings row kept apart at the foot. */

  /* A condition, a step in from its parent: the dot sits under the parent's
     icon and the name is the quieter of the two. */
  .side-nav :global(.sub) {
    padding-left: calc(var(--sp-3) + 6px);
    font-size: var(--text-sm);
  }

  :global([data-phone]) .side-nav :global(.sub) {
    font-size: var(--text-base);
  }

  .side-nav :global(.settings) {
    margin-top: var(--sp-4);
    color: var(--fg-subtle);
  }
</style>
