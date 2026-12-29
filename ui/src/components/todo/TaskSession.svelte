<script lang="ts">
  // A task that is one session of a goal's plan: what to do in it, whether it
  // is a test, the workout it was matched to, and -- once it is done -- how it
  // went.
  //
  // A session is written by the plan and moved by the assistant, so this card
  // is mostly a reading: the items are the plan's. The two things the owner
  // does here are the ones only they can know. Whether the workout the app
  // matched really was this session (Unlink says it was not, and the session
  // opens again), and "How did it go?", which is a number from 1 to 10 and a
  // few words, kept on the session and given to the workout too.

  import { app } from '../../lib/state.svelte'
  import { health } from '../../lib/health/health.svelte'
  import { purpose } from '../../lib/goals/purpose.svelte'
  import { todo } from '../../lib/todo/todo.svelte'
  import { hasSteps, taskStart } from '../../lib/todo/start'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import { activityName } from '../../lib/health/health'
  import { isOpen, type Task } from '../../lib/types'
  import { openGoalPage } from '../goals/goalpage.svelte'
  import Icon from '../ui/Icon.svelte'
  import { handedOver } from '../../lib/shell/handed-over'

  let { task }: { task: Task } = $props()

  const session = $derived(task.session)
  const goal = $derived(session ? purpose.goal(session.goalId) : undefined)
  const items = $derived(session?.items ?? [])
  const done = $derived(task.status === 'done')
  const start = $derived(
    isOpen(task.status) && (sessions.forTask(task.id) || hasSteps(task, false))
      ? taskStart(task)
      : null,
  )
  const linked = $derived(!!session?.workoutId && !session.unlinked)
  const recorded = $derived(session?.effort != null || !!session?.felt)

  $effect(() => {
    void purpose.load()
  })

  // The answer being written, until it is saved.
  let effort = $state<number | null>(null)
  let felt = $state('')
  let changing = $state(false)
  let busy = $state(false)

  $effect(() => {
    void task.id
    effort = session?.effort ?? null
    felt = session?.felt ?? ''
    changing = false
  })

  async function save() {
    if (busy || (effort == null && felt.trim() === '')) return
    busy = true
    try {
      if (await todo.recordSession(task.id, effort, felt.trim())) changing = false
    } finally {
      busy = false
    }
  }

  async function unlink() {
    if (busy) return
    busy = true
    try {
      await todo.unlinkSession(task.id)
    } finally {
      busy = false
    }
  }

  async function openWorkout() {
    const id = session?.workoutId
    if (!id) return
    if (handedOver('health', `workout:${id}`)) return
    if (await app.goTo('health')) health.openWorkout(id)
  }
</script>

{#if session}
  <section class="card" aria-label="This session">
    <header class="head">
      <span class="eyebrow">Session</span>
      {#if session.test}<span class="badge">Test</span>{/if}
      {#if session.placeholder}
        <span class="badge" title="Copied from last week until your next plan">
          From last week
        </span>
      {/if}
      {#if session.activity}<span class="badge">{activityName(session.activity)}</span>{/if}
    </header>

    {#if goal}
      <p class="for">
        For <button class="link" onclick={() => void openGoalPage(goal.id, 'plan')}
          >{goal.title}</button
        >
      </p>
    {/if}

    {#if items.length > 0}
      <ul class="items">
        {#each items as item, i (i)}
          <li>
            <span class="what">{item.what}</span>
            {#if item.target}<span class="target">{item.target}</span>{/if}
          </li>
        {/each}
      </ul>
    {:else if session.placeholder}
      <p class="hint">Nothing planned yet. Jatayu fills this in with your next plan.</p>
    {/if}

    {#if start}
      <div class="foot">
        <button class="btn btn-sm btn-primary" onclick={start.run}>
          <Icon name="play" size={12} />
          {start.label}
        </button>
      </div>
    {/if}

    {#if linked}
      <p class="linked">
        <Icon name="check" size={12} weight={1.8} />
        Matched to a workout from Health.
        <button class="link" onclick={() => void openWorkout()}>Open workout</button>
        <button class="link" disabled={busy} onclick={() => void unlink()}>Unlink</button>
      </p>
    {/if}

    {#if done}
      {#if recorded && !changing}
        <p class="said">
          {#if session.effort != null}<b>Felt {session.effort} out of 10.</b>{/if}
          {#if session.felt}{session.felt}{/if}
          <button class="link" onclick={() => (changing = true)}>Change</button>
        </p>
      {:else}
        <span class="eyebrow ask" id="how-{task.id}">How did it go?</span>
        <div class="chips" role="radiogroup" aria-labelledby="how-{task.id}">
          {#each Array.from({ length: 10 }, (_, i) => i + 1) as n (n)}
            <button
              class="chip"
              class:on={effort === n}
              role="radio"
              aria-checked={effort === n}
              aria-label="{n} out of 10"
              onclick={() => (effort = effort === n ? null : n)}
            >
              {n}
            </button>
          {/each}
        </div>
        <p class="scale"><span>Easy</span><span>All out</span></p>
        <textarea
          class="field-quiet"
          rows="2"
          aria-label="How it felt"
          placeholder="A few words, if you like."
          bind:value={felt}
        ></textarea>
        <div class="foot">
          <button
            class="btn btn-sm btn-primary"
            disabled={busy || (effort == null && felt.trim() === '')}
            onclick={() => void save()}>Save</button
          >
          {#if changing}
            <button class="btn btn-sm" onclick={() => (changing = false)}>Cancel</button>
          {/if}
        </div>
      {/if}
    {/if}
  </section>
{/if}

<style>
  /* A part of the task's own page, set off by space and a heading. */
  .card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin-top: var(--sp-5);
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--sp-2);
  }
  .badge {
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 500;
  }
  .for {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .items {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--text-sm);
  }
  .items li {
    display: flex;
    justify-content: space-between;
    gap: var(--sp-3);
  }
  .what {
    color: var(--fg);
    font-weight: 500;
  }
  .target {
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .hint,
  .linked,
  .said {
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
  .linked {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1) var(--sp-2);
    color: var(--fg-subtle);
  }
  .link {
    color: var(--fg-muted);
    font: inherit;
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .link:hover {
    color: var(--fg);
  }
  .ask {
    margin-top: var(--sp-2);
  }
  .chips {
    display: grid;
    grid-template-columns: repeat(10, 1fr);
    gap: 3px;
  }
  .chip {
    min-height: var(--ctl-sm);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .chip:hover {
    color: var(--fg);
  }
  .chip.on {
    background: var(--bg-active);
    color: var(--fg);
    font-weight: 600;
  }
  .scale {
    display: flex;
    justify-content: space-between;
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  textarea {
    resize: vertical;
  }
  .foot {
    display: flex;
    gap: var(--sp-2);
  }

  :global([data-phone]) .chip {
    min-height: 40px;
  }
  :global([data-phone]) textarea {
    font-size: var(--text-md);
  }
  :global([data-phone]) .foot .btn {
    height: 40px;
    font-size: var(--text-base);
  }
  :global([data-phone]) .link {
    display: inline-block;
    padding: var(--sp-2) 0;
  }
</style>
