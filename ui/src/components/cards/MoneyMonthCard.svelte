<script lang="ts">
  // What is left over this month.

  import { overview } from '../../lib/overview/overview.svelte'
  import { app } from '../../lib/state.svelte'
  import { formatMoney } from '../../lib/money/money'
  import StatTile from '../ui/StatTile.svelte'
  import Loading from '../ui/Loading.svelte'
</script>

<!-- ── Notes you touched last ────────────────────────────────────── -->
<!-- ── Money this month ──────────────────────────────────────────── -->
{#if !app.supportsMoney}
  <p class="dim">Money isn’t available on this device.</p>
{:else if !overview.moneyMonth}
  {#if overview.loading}
    <Loading label="Adding up the month…" />
  {:else}
    <p class="dim">Nothing to show for this month yet.</p>
  {/if}
{:else}
  {@const m = overview.moneyMonth}
  <StatTile
    label="Left over"
    value={formatMoney(m.net, m.currency)}
    note={m.income === 0 && m.spending === 0
      ? 'Nothing recorded this month yet.'
      : `${formatMoney(m.income, m.currency)} in · ${formatMoney(m.spending, m.currency)} out`}
    warn={m.net < 0}
  >
    <button class="card-link foot" onclick={() => void app.goTo('money')}>Open Money</button>
  </StatTile>
{/if}

<style>
  /* The link under a card's figure: what it opens, in the accent. */
  .card-link.foot {
    align-self: flex-start;
    margin-top: var(--sp-2);
  }

  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
</style>
