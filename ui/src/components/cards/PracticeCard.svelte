<script lang="ts">
  // Today's cards to go over, and the cases left open.

  import { overview } from '../../lib/overview/overview.svelte'
  import { app } from '../../lib/state.svelte'
  import { rowLine, sessionLine } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import Loading from '../ui/Loading.svelte'

  /** The same Start as the Practice page's own, on the page it starts. */
  async function startPractice() {
    if (await app.goTo('practice')) await practice.startSession(null)
  }
</script>

<!-- ── Practice ──────────────────────────────────────────────────── -->
{#if !app.supportsPractice}
  <p class="dim">Practice isn’t available on this device.</p>
{:else if !app.canShow('practice')}
  <p class="dim">Practice is turned off.</p>
{:else if !overview.practiceHome}
  {#if overview.loading}
    <Loading label="Looking at what is due…" />
  {:else}
    <p class="dim">Nothing to show for today yet.</p>
  {/if}
{:else}
  {@const home = overview.practiceHome}
  {@const cases = home.open.filter((row) => row.kind === 'case').slice(0, 2)}
  <p class="words">{sessionLine(home.session)}</p>
  {#if cases.length > 0}
    <ul class="plain cases">
      {#each cases as row (row.id)}
        <li>
          <button class="case" onclick={() => void practice.reveal(row.id)}>
            <span class="case-title">{row.title}</span>
            <span class="case-line">{rowLine(row)}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  {#if home.session.cards > 0}
    <button class="btn btn-sm btn-primary action start" onclick={() => void startPractice()}>
      Start
    </button>
  {:else}
    <button class="card-link foot" onclick={() => void app.goTo('practice')}>Open Practice</button>
  {/if}
{/if}

<style>
  .words {
    margin: 0;
    color: var(--fg);
    font-size: var(--text-base);
    line-height: var(--leading-normal);
  }

  /* The link under a card's figure: what it opens, in the accent. */
  .card-link.foot {
    align-self: flex-start;
    margin-top: var(--sp-2);
  }

  /* Practice: a case left open, its name over where it has got to. */
  .cases {
    margin-top: var(--sp-2);
  }
  .case {
    display: flex;
    flex-direction: column;
    width: 100%;
    padding: var(--sp-1) 0;
    text-align: left;
    overflow-wrap: anywhere;
  }
  .case-title {
    color: var(--fg);
    font-size: var(--text-base);
    font-weight: 500;
  }
  .case:hover .case-title {
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .case-line {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .start {
    align-self: flex-start;
  }

  /* A phone: what a card lists is a thing to press, and a pointer's target is
     not a fingertip's. */
  :global([data-phone]) .case {
    min-height: 44px;
    justify-content: center;
  }

  /* A card's one action, as a button: a faint footnote link is for the
     second thing on a card, not the only thing on it. */
  .action {
    margin-top: var(--sp-2);
  }

  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .plain {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }
</style>
