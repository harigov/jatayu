<script lang="ts">
  // How this week is going for a goal, and what the assistant last said about
  // it: sessions done of those planned, tasks, the weeks left, and the latest
  // review with what changes next.
  //
  // The numbers are the vault's, asked for again when the goal, its reviews
  // or its plan change -- the assistant writes a review while this is open.
  // Drawn only when there is something to say: a quiet goal with nothing
  // planned has no week.

  import { purpose } from '../../lib/goals/purpose.svelte'
  import { formatMinutes, friendlyDate, plural } from '../../lib/format'
  import { FORECAST_LABELS } from '../../lib/goals/goal-plan'
  import type { Goal, GoalProgress } from '../../lib/types'
  import Loading from '../ui/Loading.svelte'

  let { goal }: { goal: Goal } = $props()

  let progress = $state<GoalProgress | null>(null)
  let loading = $state(false)
  let failed = $state(false)
  let seq = 0

  $effect(() => {
    const id = goal.id
    void goal.reviews?.length
    void goal.plan?.versions?.length
    void goal.attention
    const mine = ++seq
    loading = true
    failed = false
    void purpose
      .progress(id)
      .then((p) => {
        if (mine === seq) progress = p
        if (mine === seq && !p) failed = true
      })
      .catch(() => {
        if (mine === seq) failed = true
      })
      .finally(() => {
        if (mine === seq) loading = false
      })
  })

  let allReviews = $state(false)
  const reviews = $derived([...(goal.reviews ?? [])].reverse())
  const latest = $derived(reviews[0] ?? null)
  const earlier = $derived(reviews.slice(1))

  function week(p: GoalProgress): string[] {
    const out: string[] = []
    if (p.sessionsPlanned > 0) {
      out.push(`${p.sessionsDone} of ${plural(p.sessionsPlanned, 'session')}`)
      out.push(`${formatMinutes(p.minutesDone)} of ${formatMinutes(p.minutesPlanned)}`)
    } else {
      out.push('No sessions this week')
    }
    out.push(`${plural(p.tasksDoneThisWeek, 'task')} finished, ${p.openTasks} open`)
    return out
  }

  function left(weeks: number): string {
    if (weeks < 0) return 'Past its date'
    if (weeks === 0) return 'Under a week left'
    return `${plural(weeks, 'week')} left`
  }

  /** Worth a section: there are sessions this week, or somebody has reviewed it. */
  const worth = $derived(
    !!latest ||
      (progress?.sessionsPlanned ?? 0) > 0 ||
      ((goal.attention ?? 'quiet') !== 'quiet' && !!goal.plan),
  )
</script>

{#if worth}
  <h3 class="eyebrow">This week</h3>
  {#if loading && !progress}
    <Loading />
  {:else if failed && !progress}
    <p class="small dim" role="status">Can’t work out this week. Try again later.</p>
  {:else if progress}
    <ul class="week">
      {#each week(progress) as line (line)}<li>{line}</li>{/each}
      {#if progress.weeksLeft != null}<li>{left(progress.weeksLeft)}</li>{/if}
    </ul>
  {/if}

  {#if latest}
    <h3 class="eyebrow">
      Last review · {friendlyDate(latest.on)}
      <span class="pill {latest.forecast}">{FORECAST_LABELS[latest.forecast]}</span>
    </h3>
    <p class="review">{latest.summary}</p>
    {#if latest.next}
      <p class="review next"><b>Next week:</b> {latest.next}</p>
    {/if}
    {#if earlier.length > 0}
      <button class="linkbtn" aria-expanded={allReviews} onclick={() => (allReviews = !allReviews)}>
        {allReviews ? 'Hide earlier reviews' : `Earlier reviews (${earlier.length})`}
      </button>
      {#if allReviews}
        <ol class="earlier">
          {#each earlier as r (r.on)}
            <li>
              <span class="when">{friendlyDate(r.on)}</span>
              <span class="pill {r.forecast}">{FORECAST_LABELS[r.forecast]}</span>
              <p class="review">{r.summary}</p>
              {#if r.next}<p class="review next"><b>Then:</b> {r.next}</p>{/if}
            </li>
          {/each}
        </ol>
      {/if}
    {/if}
  {/if}
{/if}

<style>
  h3 {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin: var(--sp-5) 0 var(--sp-2);
  }
  .small {
    margin: 0;
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
  }
  .dim {
    color: var(--fg-subtle);
  }
  .week {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    margin: 0;
    padding: 0;
    list-style: none;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .review {
    margin: 0 0 var(--sp-1);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
  .review.next {
    color: var(--fg);
  }
  /* The review's verdict, in words after a dot of its colour. */
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 500;
    white-space: nowrap;
  }
  .pill::before {
    content: '';
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--fg-faint);
  }
  .pill.onTrack::before {
    background: var(--success);
  }
  .pill.atRisk::before {
    background: var(--warning);
  }
  .pill.offTrack::before {
    background: var(--danger);
  }
  .linkbtn {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .linkbtn:hover {
    color: var(--fg);
  }
  .earlier {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    margin: var(--sp-2) 0 0;
    padding: 0;
    list-style: none;
  }
  .earlier .when {
    margin-right: var(--sp-2);
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }

  :global([data-phone]) .small,
  :global([data-phone]) .pill,
  :global([data-phone]) .earlier .when {
    font-size: var(--text-sm);
  }
</style>
