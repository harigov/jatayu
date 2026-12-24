<script lang="ts">
  // Doses, steps and last night's sleep, as three figures side by side.

  import { plural } from '../../lib/format'
  import { overview } from '../../lib/overview/overview.svelte'
  import { app } from '../../lib/state.svelte'
  import { durationText } from '../../lib/health/health'
  import Figure from '../ui/Figure.svelte'
  import Loading from '../ui/Loading.svelte'
</script>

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
  <div class="health" data-fill>
    <dl class="facts">
      <div>
        <dt>Doses due</dt>
        <dd>
          <Figure text={day.dosesDue.length === 0 ? 'None' : plural(day.dosesDue.length, 'dose')} />
        </dd>
        {#if late > 0}<dd class="late">{late} overdue</dd>{/if}
      </div>
      <div>
        <dt>Steps</dt>
        <dd><Figure text={day.activity.steps.toLocaleString()} /></dd>
      </div>
      <div>
        <dt>Last night</dt>
        {#if day.sleep}
          <dd><Figure text={durationText(day.sleep.asleepMin)} /></dd>
        {:else}
          <dd class="missing">Not recorded</dd>
        {/if}
      </div>
    </dl>
    <button class="card-link foot" onclick={() => void app.goTo('health')}>Open Health</button>
  </div>
{/if}

<style>
  .health {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    min-width: 0;
    container-type: inline-size;
  }

  /* The sleep is two numbers and their units, so it has the widest column. */
  .facts {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) minmax(0, 1.35fr);
    gap: var(--sp-3);
    margin: auto 0;
  }
  .facts > div {
    min-width: 0;
  }
  .facts > div + div {
    padding-left: var(--sp-3);
    border-left: 1px solid var(--border);
  }
  dt {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  dd {
    margin: 0;
    color: var(--fg);
    font-size: var(--text-2xl);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    line-height: var(--leading-tight);
    letter-spacing: -0.015em;
  }
  dd.missing {
    color: var(--fg-muted);
    font-size: var(--text-md);
    letter-spacing: 0;
  }
  dd.late {
    color: var(--danger);
    font-size: var(--text-sm);
    letter-spacing: 0;
  }

  /* The link stands on the card's foot: what it opens, in the accent. */
  .card-link.foot {
    align-self: flex-start;
  }
  :global([data-phone]) .card-link.foot {
    min-height: 40px;
  }

  @container (max-width: 340px) {
    dd {
      font-size: var(--text-xl);
    }
    .facts {
      gap: var(--sp-2);
    }
    .facts > div + div {
      padding-left: var(--sp-2);
    }
  }

  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
</style>
