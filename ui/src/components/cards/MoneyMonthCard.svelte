<script lang="ts">
  // What is left over this month, with what came in and went out under it and
  // how much of the one the other has used up.

  import { overview } from '../../lib/overview/overview.svelte'
  import { app } from '../../lib/state.svelte'
  import { formatMoney } from '../../lib/money/money'
  import StatTile from '../ui/StatTile.svelte'
  import Loading from '../ui/Loading.svelte'

  /** How much of what came in has gone out, `0..=1`. With nothing in,
   *  anything spent is all of it. */
  function gone(income: number, spending: number): number {
    if (income <= 0) return spending > 0 ? 1 : 0
    return Math.min(1, Math.max(0, spending / income))
  }
</script>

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
  {@const empty = m.income === 0 && m.spending === 0}
  {@const used = gone(m.income, m.spending)}
  {@const words =
    m.income > 0
      ? `${Math.round((m.spending / m.income) * 100)}% of what came in has gone out`
      : 'Nothing has come in this month'}
  <div class="month" data-fill>
    <StatTile
      label="Left over"
      value={formatMoney(m.net, m.currency)}
      note={empty ? 'Nothing recorded this month yet.' : undefined}
      hero
    />
    {#if !empty}
      <div class="flow">
        <p>
          <span class="sum">{formatMoney(m.income, m.currency)}</span>
          <span class="word">in</span>
        </p>
        <p class:over={m.net < 0}>
          <span class="sum">{formatMoney(m.spending, m.currency)}</span>
          <span class="word">out</span>
        </p>
      </div>
      <div class="used viz-track" role="img" aria-label={words}>
        {#if used > 0}
          <span
            class="viz-bar"
            style="width: {used * 100}%; --c: var({m.net < 0 ? '--danger' : '--app-money'})"
          ></span>
        {/if}
      </div>
    {/if}
    <button class="card-link foot" onclick={() => void app.goTo('money')}>Open Money</button>
  </div>
{/if}

<style>
  .month {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
    container-type: inline-size;
  }

  .flow {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .flow p {
    display: flex;
    flex-direction: column;
    min-width: 0;
    margin: 0;
  }
  .flow p + p {
    padding-left: var(--sp-4);
    border-left: 1px solid var(--border);
  }
  .sum {
    overflow: hidden;
    color: var(--fg);
    font-size: var(--text-lg);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .word {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  /* More went out than came in. */
  .over .word {
    color: var(--danger);
  }

  .used {
    height: 10px;
    border-radius: var(--radius-pill);
  }
  .used span {
    display: block;
    height: 100%;
    /* A little is a dot and not a sliver. */
    min-width: 10px;
    border-radius: var(--radius-pill);
  }

  /* The link stands on the card's foot: what it opens, in the accent. */
  .card-link.foot {
    align-self: flex-start;
    margin-top: auto;
  }
  :global([data-phone]) .card-link.foot {
    min-height: 40px;
  }

  /* A third of a narrow window: the figures give way before they are cut. */
  @container (max-width: 270px) {
    .month :global(.viz-hero) {
      font-size: var(--text-3xl);
    }
    .sum {
      font-size: var(--text-md);
    }
  }

  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
</style>
