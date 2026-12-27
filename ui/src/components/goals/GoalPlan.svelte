<script lang="ts">
  // A goal's plan: what was agreed, the numbers it keeps current, the limits
  // it keeps to, and the sessions it has written.
  //
  // The plan is written with the assistant and read here as ordinary text.
  // It can be edited by hand too; every change to the words needs a reason,
  // so the history says why a plan became what it is. Facts -- "squat: 140
  // kg" -- are the assistant's to keep current, so they are listed here and
  // not edited. Without a plan the tab says how to get one, and nothing
  // more: no empty form to fill in.

  import { agent } from '../../lib/assistant/agent.svelte'
  import { app } from '../../lib/state.svelte'
  import { purpose } from '../../lib/goals/purpose.svelte'
  import { friendlyDate, plural } from '../../lib/format'
  import { renderMarkdown } from '../../lib/editor/markdown'
  import { planNeedsRefresh, sessionSummary, upcomingSessions } from '../../lib/goals/goal-plan'
  import { todayIso } from '../../lib/time'
  import { taskStart } from '../../lib/todo/start'
  import { isOpen, type Goal, type PlanEdit, type Task } from '../../lib/types'
  import { planMessage, reviseMessage, sessionsFrom, talkAbout } from './goalpage.svelte'
  import Icon from '../ui/Icon.svelte'
  import VideoLinks from '../video/VideoLinks.svelte'

  let { goal }: { goal: Goal } = $props()

  const plan = $derived(goal.plan ?? null)
  const writable = $derived(app.status?.writable !== false)
  const attention = $derived(goal.attention ?? 'quiet')
  const today = $derived(todayIso())
  const hasPlan = $derived(
    !!plan &&
      (plan.prose.trim() !== '' ||
        (plan.facts?.length ?? 0) > 0 ||
        (plan.guardrails ?? '').trim() !== ''),
  )

  // ── editing the words ────────────────────────────────────────────────

  let editing = $state(false)
  let prose = $state('')
  let guardrails = $state('')
  let reason = $state('')
  let saving = $state(false)

  function startEditing() {
    prose = plan?.prose ?? ''
    guardrails = plan?.guardrails ?? ''
    reason = hasPlan ? '' : 'First draft'
    editing = true
  }

  $effect(() => {
    void goal.id
    editing = false
  })

  const changed = $derived(prose !== (plan?.prose ?? '') || guardrails !== (plan?.guardrails ?? ''))
  const canSave = $derived(changed && reason.trim() !== '' && !saving)

  async function save() {
    if (!canSave) return
    const edit: PlanEdit = { reason: reason.trim() }
    if (prose !== (plan?.prose ?? '')) edit.prose = prose
    if (guardrails !== (plan?.guardrails ?? '')) edit.guardrails = guardrails
    saving = true
    try {
      if (await purpose.savePlan(goal.id, edit)) editing = false
    } finally {
      saving = false
    }
  }

  // ── facts ────────────────────────────────────────────────────────────

  let factsOpen = $state(false)
  const facts = $derived(plan?.facts ?? [])
  /** The latest changes first, and not every one ever made. */
  const factLog = $derived([...(plan?.factLog ?? [])].reverse().slice(0, 30))

  function changeLine(c: { from?: string | null; to?: string | null }): string {
    if (c.from && c.to) return `${c.from} → ${c.to}`
    if (c.to) return `set to ${c.to}`
    if (c.from) return `removed (was ${c.from})`
    return ''
  }

  // ── earlier versions ─────────────────────────────────────────────────

  let versionsOpen = $state(false)
  let readVersion = $state<number | null>(null)
  const versions = $derived([...(plan?.versions ?? [])].map((v, i) => ({ v, i })).reverse())

  // ── what has been written ahead ──────────────────────────────────────

  let sessions = $state<Task[]>([])
  let seq = 0

  $effect(() => {
    const id = goal.id
    void plan?.plannedThrough
    void attention
    const mine = ++seq
    if (!plan) {
      sessions = []
      return
    }
    void sessionsFrom(id, today)
      .then((found) => {
        if (mine === seq) sessions = upcomingSessions(found, id, today)
      })
      .catch(() => {
        if (mine === seq) sessions = []
      })
  })

  const through = $derived(plan?.plannedThrough ?? null)
  const stale = $derived(attention !== 'quiet' && !!plan && planNeedsRefresh(plan, today))
</script>

{#if !hasPlan && !editing}
  <!-- Nothing written yet. Not a form: a plan is made by talking it over. -->
  <section class="empty" aria-labelledby="plan-empty">
    <h3 id="plan-empty">No plan yet</h3>
    <p class="about">
      A plan is how you’ll get there. Jatayu writes it with you and adds the sessions to your
      calendar.
    </p>
    {#if agent.supported}
      <button
        class="btn btn-sm btn-outline ask"
        disabled={!writable}
        onclick={() => void talkAbout(planMessage(goal))}
      >
        <Icon name="sparkle" size={13} /> Plan it with Jatayu
      </button>
    {/if}
    <button class="btn btn-sm" disabled={!writable} onclick={startEditing}>
      Or write one yourself
    </button>
  </section>
{:else if editing}
  <section class="editor" aria-label="Edit the plan">
    <label class="eyebrow lab" for="plan-prose">The plan</label>
    <textarea
      id="plan-prose"
      class="field"
      rows="12"
      bind:value={prose}
      placeholder="What you’ll do, how often, and why."
    ></textarea>
    <label class="eyebrow lab" for="plan-limits">Never more than</label>
    <textarea
      id="plan-limits"
      class="field"
      rows="2"
      bind:value={guardrails}
      placeholder="A limit Jatayu keeps to, like no more than 3 runs a week."
    ></textarea>
    <label class="eyebrow lab" for="plan-reason">Why this change</label>
    <input
      id="plan-reason"
      class="field"
      bind:value={reason}
      placeholder="Knee is sore, so fewer runs for now."
      onkeydown={(e) => {
        if (e.key === 'Enter') void save()
      }}
    />
    <div class="foot">
      <button class="btn btn-sm btn-primary" disabled={!canSave} onclick={() => void save()}
        >Save</button
      >
      <button class="btn btn-sm" onclick={() => (editing = false)}>Cancel</button>
    </div>
  </section>
{:else if plan}
  <section class="read" aria-label="The plan">
    <div class="bar">
      <button class="mini" disabled={!writable} onclick={startEditing}>
        <Icon name="pencil" size={12} /> Edit
      </button>
      {#if agent.supported}
        <button class="mini" onclick={() => void talkAbout(reviseMessage(goal))}>
          <Icon name="sparkle" size={12} /> Talk about it
        </button>
      {/if}
    </div>
    {#if plan.prose.trim()}
      <!-- Safe by construction, and checked: `renderMarkdown` escapes the
           text before it converts any of it, so every angle bracket that
           comes back was written by that module. -->
      <!-- eslint-disable-next-line svelte/no-at-html-tags -->
      <div class="prose">{@html renderMarkdown(plan.prose, { linkHosts: true })}</div>
      <VideoLinks text={plan.prose} />
    {/if}

    {#if (plan.guardrails ?? '').trim()}
      <h3 class="eyebrow">Never more than</h3>
      <p class="about">{plan.guardrails}</p>
    {/if}

    {#if facts.length > 0}
      <h3 class="eyebrow">Where things stand</h3>
      <dl class="facts">
        {#each facts as f (f.key)}
          <dt>{f.key}</dt>
          <dd>
            {f.value}
            <span class="when">{friendlyDate(f.on)}</span>
          </dd>
        {/each}
      </dl>
      {#if factLog.length > 0}
        <button class="linkbtn" aria-expanded={factsOpen} onclick={() => (factsOpen = !factsOpen)}>
          {factsOpen ? 'Hide what changed' : 'What changed'}
        </button>
        {#if factsOpen}
          <ol class="log">
            {#each factLog as c, i (i)}
              <li>
                <span class="when">{friendlyDate(c.on)}</span>
                <b>{c.key}</b>
                {changeLine(c)}
                {#if c.reason}<span class="why">{c.reason}</span>{/if}
              </li>
            {/each}
          </ol>
        {/if}
      {/if}
    {/if}

    {#if versions.length > 0}
      <h3 class="eyebrow">Earlier versions</h3>
      <button
        class="linkbtn"
        aria-expanded={versionsOpen}
        onclick={() => (versionsOpen = !versionsOpen)}
      >
        {versionsOpen ? 'Hide them' : plural(versions.length, 'earlier version')}
      </button>
      {#if versionsOpen}
        <ol class="log">
          {#each versions as { v, i } (i)}
            <li>
              <button
                class="verbtn"
                aria-expanded={readVersion === i}
                onclick={() => (readVersion = readVersion === i ? null : i)}
              >
                <span class="when">{friendlyDate(v.on)}</span>
                {v.reason || 'No reason written'}
              </button>
              {#if readVersion === i}
                <!-- eslint-disable-next-line svelte/no-at-html-tags -->
                <div class="prose old">{@html renderMarkdown(v.prose, { linkHosts: true })}</div>
                {#if v.guardrails.trim()}
                  <p class="about"><b>Never more than:</b> {v.guardrails}</p>
                {/if}
              {/if}
            </li>
          {/each}
        </ol>
      {/if}
    {/if}
  </section>

  <h3 class="eyebrow">Coming up</h3>
  {#if sessions.length === 0}
    <p class="about">
      {#if attention === 'quiet'}
        No sessions yet. On this goal’s Overview, set Jatayu’s help to Nudge and it adds them to
        your calendar.
      {:else}
        No sessions yet. Jatayu adds them from this plan.
      {/if}
    </p>
  {:else}
    <p class="small dim">Sessions are the tasks Jatayu schedules from this plan.</p>
    <ul class="sessions">
      {#each sessions.slice(0, 8) as s (s.id)}
        <li>
          <span class="when">{s.dueDate ? friendlyDate(s.dueDate) : ''}</span>
          <span class="sum">{sessionSummary(s)}</span>
          {#if s.dueDate === today && isOpen(s.status)}
            {@const start = taskStart(s)}
            <button class="btn btn-sm start" onclick={start.run}>
              <Icon name="play" size={12} />
              {start.label}
            </button>
          {/if}
        </li>
      {/each}
    </ul>
    {#if sessions.length > 8}
      <p class="small dim">and {sessions.length - 8} more</p>
    {/if}
  {/if}
  {#if through}
    <p class="small dim">Planned through {friendlyDate(through)}.</p>
  {/if}
  {#if stale}
    <p class="refresh" role="status">
      This plan runs out soon.
      {#if agent.supported}
        <button class="linkbtn" onclick={() => void talkAbout(reviseMessage(goal))}>
          Talk about it
        </button>
      {/if}
    </p>
  {/if}
{/if}

<style>
  h3 {
    margin: var(--sp-5) 0 var(--sp-2);
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-3);
    margin-top: var(--sp-4);
  }
  .empty h3 {
    margin: 0;
    font-size: var(--text-base);
  }
  .ask {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    height: auto;
    min-height: var(--ctl-sm);
    white-space: normal;
    text-align: left;
  }
  .about {
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
  .small {
    margin: var(--sp-1) 0 0;
    font-size: var(--text-xs);
  }
  .dim {
    color: var(--fg-subtle);
  }
  .bar {
    display: flex;
    gap: var(--sp-1);
    margin-bottom: var(--sp-2);
  }
  .mini {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: var(--ctl-sm);
    padding: 0 var(--sp-2);
    border-radius: var(--radius-pill);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .mini:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .prose {
    font-family: var(--font-read);
    font-size: var(--text-base);
    line-height: var(--leading-normal);
    overflow-wrap: anywhere;
  }
  .prose :global(p) {
    margin: 0;
  }
  .prose :global(p + p) {
    margin-top: var(--sp-2);
  }
  .prose :global(h1),
  .prose :global(h2),
  .prose :global(h3),
  .prose :global(h4) {
    margin: var(--sp-3) 0 var(--sp-1);
    font-size: var(--text-base);
    font-weight: 600;
  }
  .prose :global(ul),
  .prose :global(ol) {
    margin: var(--sp-1) 0 var(--sp-1) var(--sp-4);
  }
  .prose.old {
    margin-top: var(--sp-1);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .facts {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 2px var(--sp-3);
    margin: 0 0 var(--sp-2);
    font-size: var(--text-sm);
  }
  .facts dt {
    color: var(--fg-subtle);
  }
  .facts dd {
    margin: 0;
    color: var(--fg);
    font-weight: 500;
  }
  .when {
    margin-left: var(--sp-1);
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-weight: 400;
  }
  .log {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin: var(--sp-2) 0 0;
    padding: 0;
    list-style: none;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .log .when {
    margin-left: 0;
    margin-right: var(--sp-1);
  }
  .why {
    display: block;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .verbtn {
    text-align: left;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .verbtn:hover {
    color: var(--fg);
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
  .sessions {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--text-sm);
  }
  .sessions li {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
  }
  .start {
    flex: none;
    margin-left: auto;
    white-space: nowrap;
  }
  .sessions .when {
    flex: none;
    min-width: 5.5rem;
    margin: 0;
  }
  .sum {
    min-width: 0;
    color: var(--fg-muted);
  }
  .refresh {
    margin: var(--sp-2) 0 0;
    color: var(--warning);
    font-size: var(--text-sm);
  }
  .editor {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .lab {
    display: block;
    margin: var(--sp-2) 0 0;
  }
  textarea {
    resize: vertical;
    line-height: var(--leading-normal);
  }
  .foot {
    display: flex;
    gap: var(--sp-2);
    margin-top: var(--sp-3);
  }

  :global([data-phone]) textarea,
  :global([data-phone]) input {
    min-height: 44px;
    font-size: var(--text-md);
  }
  :global([data-phone]) .small,
  :global([data-phone]) .why,
  :global([data-phone]) .when {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .foot .btn {
    height: 40px;
    font-size: var(--text-base);
  }
  :global([data-phone]) .mini,
  :global([data-phone]) .linkbtn,
  :global([data-phone]) .verbtn {
    min-height: 44px;
    display: inline-flex;
    align-items: center;
  }
</style>
