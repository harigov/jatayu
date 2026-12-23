<script lang="ts">
  // Every experiment, across every goal: what is being tried now and what was
  // found. A row opens its goal on the Experiments tab, where the numbers and
  // the Keep / Drop decision are. Starting one happens on a goal, because an
  // experiment is always asked on behalf of something the person wants.

  import { onMount } from 'svelte'
  import { friendlyDate, plural } from '../../lib/format'
  import { experimentStatusLabel, outcomeLabel } from '../../lib/goals/goal-plan'
  import { purpose } from '../../lib/goals/purpose.svelte'
  import { tracking } from '../../lib/trackers/tracking.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import type { ExperimentRow } from '../../lib/types'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'
  import { openGoalPage } from './goalpage.svelte'

  let rows = $state<ExperimentRow[]>([])
  let loading = $state(true)

  async function load() {
    await Promise.all([purpose.load(), tracking.load()])
    rows = await purpose.experiments()
    loading = false
  }

  onMount(() => {
    void load()
  })

  // The goals change when an experiment does: a verdict arrives, a decision is made.
  $effect(() => {
    void purpose.goals
    if (!loading) void purpose.experiments().then((r) => (rows = r))
  })

  const now = $derived(
    rows.filter((r) => r.experiment.status === 'collecting' || r.experiment.status === 'running'),
  )
  const before = $derived(
    rows
      .filter((r) => r.experiment.status === 'concluded' || r.experiment.status === 'abandoned')
      .sort((a, b) => b.experiment.created.localeCompare(a.experiment.created)),
  )

  /** The measure it is decided by, where one was named among several. */
  function decidedBy(r: ExperimentRow): string {
    const x = r.experiment
    const name = x.deciding ? tracking.tracker(x.deciding)?.name : undefined
    return name && (x.measures?.length ?? 0) > 1 ? ` · decided by ${name}` : ''
  }

  inTopBar(() => ({
    title: 'Experiments',
    detail: plural(now.length, 'under way', 'under way'),
  }))

  /** A finished one in a few words: what it found, and what was decided. */
  function found(r: ExperimentRow): string {
    const x = r.experiment
    if (x.status === 'abandoned') return 'Stopped'
    const outcome = x.verdict ? outcomeLabel(x.verdict.outcome) : 'No verdict yet'
    if (x.decision) return `${outcome} · ${x.decision === 'keep' ? 'Kept' : 'Dropped'}`
    return x.verdict ? `${outcome} · Keep or drop?` : outcome
  }
</script>

<div class="pane">
  <header class="top desktop-only">
    <div class="pane-titles">
      <h1 class="pane-title"><Icon name="chart" size={15} /> Experiments</h1>
      <span class="pane-sub">{plural(now.length, 'under way', 'under way')}</span>
    </div>
  </header>

  <div class="scroll list">
    {#if loading}
      <Loading />
    {:else if rows.length === 0}
      <EmptyState lead="Nothing tried yet">
        {#snippet icon()}<Icon name="chart" size={28} />{/snippet}
        {#snippet note()}
          An experiment finds out whether a change helps: magnesium and sleep, a later bedtime and
          your mood. Open a goal and choose Experiments to try something.
        {/snippet}
      </EmptyState>
    {:else}
      {#if now.length > 0}
        <section class="shelf">
          <h2>Under way</h2>
          <ul class="plain">
            {#each now as r (r.experiment.id)}
              <li>
                <button class="rowbtn" onclick={() => void openGoalPage(r.goalId, 'experiments')}>
                  <span class="q">{r.experiment.question}</span>
                  <span class="goal">{r.goalTitle}{decidedBy(r)}</span>
                  <span class="pill">{experimentStatusLabel(r.experiment.status)}</span>
                  <span class="by">Look again {friendlyDate(r.experiment.checkBy)}</span>
                </button>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
      {#if before.length > 0}
        <section class="shelf">
          <h2>Finished</h2>
          <ul class="plain">
            {#each before as r (r.experiment.id)}
              <li>
                <button class="rowbtn" onclick={() => void openGoalPage(r.goalId, 'experiments')}>
                  <span class="q">{r.experiment.question}</span>
                  <span class="goal">{r.goalTitle}</span>
                  <span class="by">{found(r)}</span>
                </button>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
    {/if}
  </div>
</div>

<style>
  .pane {
    display: flex;
    flex: 1;
    min-width: 0;
    flex-direction: column;
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    flex: none;
    height: var(--header-h);
    padding: 0 var(--sp-4);
  }
  .list {
    flex: 1;
    min-width: 0;
    padding: var(--sp-4);
  }
  .shelf {
    max-width: var(--page-w);
    margin-bottom: var(--sp-8);
  }
  h2 {
    margin: 0 0 var(--sp-2);
    font-size: var(--text-lg);
    font-weight: 650;
  }
  .plain {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .rowbtn {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--sp-1) var(--sp-3);
    width: 100%;
    min-height: var(--row-h);
    padding: var(--sp-2);
    border-radius: var(--radius-sm);
    color: var(--fg-muted);
    text-align: left;
    font-size: var(--text-base);
  }
  .rowbtn:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .q {
    flex: 1 1 14rem;
    min-width: 0;
    color: var(--fg);
    overflow-wrap: anywhere;
  }
  .goal,
  .by {
    color: var(--fg-faint);
    font-size: var(--text-sm);
  }
  .pill {
    padding: 1px var(--sp-2);
    border-radius: var(--radius-pill);
    background: color-mix(in oklab, var(--accent) 16%, var(--bg-hover));
    color: var(--fg);
    font-size: var(--text-xs);
    font-weight: 600;
  }

  :global([data-phone]) .list {
    padding: var(--sp-2) var(--sp-3) var(--fab-clear);
  }
  :global([data-phone]) .rowbtn {
    min-height: 48px;
  }
</style>
