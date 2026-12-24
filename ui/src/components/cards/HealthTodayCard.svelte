<script lang="ts">
  // Doses, steps and last night's sleep.

  import { plural } from '../../lib/format'
  import { overview } from '../../lib/overview/overview.svelte'
  import { app } from '../../lib/state.svelte'
  import { durationText } from '../../lib/health/health'
  import Loading from '../ui/Loading.svelte'
</script>

<!-- ── Health today ──────────────────────────────────────────────── -->
{#if !app.supportsHealth}
  <p class="dim">Health isn’t available on this device.</p>
{:else if !overview.healthDay}
  {#if overview.loading}
    <Loading label="Reading today…" />
  {:else}
    <p class="dim">Nothing to show for today yet.</p>
  {/if}
{:else}
  {@const day = overview.healthDay}
  {@const late = day.dosesDue.filter((d) => d.overdue).length}
  <dl class="facts">
    <div>
      <dt>Doses due</dt>
      <dd>
        {day.dosesDue.length === 0 ? 'None' : plural(day.dosesDue.length, 'dose')}
        {#if late > 0}<span class="late">· {late} overdue</span>{/if}
      </dd>
    </div>
    <div>
      <dt>Steps</dt>
      <dd>{day.activity.steps.toLocaleString()}</dd>
    </div>
    <div>
      <dt>Last night</dt>
      <dd>{day.sleep ? durationText(day.sleep.asleepMin) : 'Not recorded'}</dd>
    </div>
  </dl>
  <button class="card-link foot" onclick={() => void app.goTo('health')}>Open Health</button>
{/if}

<style>
  /* The link under a card's figure: what it opens, in the accent. */
  .card-link.foot {
    align-self: flex-start;
    margin-top: var(--sp-2);
  }

  /* Health today: a label and its figure per line, the figures lined up. */
  .facts {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--sp-2) var(--sp-4);
    margin: 0;
  }
  .facts > div {
    display: contents;
  }
  .facts dt {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .facts dd {
    margin: 0;
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  .facts + .card-link.foot {
    margin-top: var(--sp-3);
  }

  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
  .late {
    flex: none;
    color: var(--danger);
    font-size: var(--text-sm);
  }
</style>
