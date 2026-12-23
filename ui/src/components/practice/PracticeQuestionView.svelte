<script lang="ts">
  // One question, answered and graded: a card in a session, or a question of
  // a round. The question is there at once. The answer comes after somebody
  // has had their go -- compared by a model, or simply shown -- and the grade
  // is theirs to settle either way.

  import { untrack, type Snippet } from 'svelte'
  import { focusOnMount } from '../../lib/ui/focus'
  import { GRADES, gradeLabel } from '../../lib/practice/practice'
  import { practice, type Answering } from '../../lib/practice/practice.svelte'
  import type { PracticeGrade, PracticeQuestion, PracticeSource } from '../../lib/types'
  import PracticeAnswerBox from './PracticeAnswerBox.svelte'
  import PracticeContentView from './PracticeContentView.svelte'
  import PracticeSourceLink from './PracticeSourceLink.svelte'
  import PracticeTurns from './PracticeTurns.svelte'

  let {
    question,
    answering,
    source = null,
    passage = '',
    nextLabel = 'Next',
    oncheck,
    onshow,
    onsettle,
    onask,
    actions,
  }: {
    question: PracticeQuestion
    /** What the person has done with it so far, kept by the store. */
    answering: Answering
    /** Where the card is from. */
    source?: PracticeSource | null
    /** The words the card was kept from. */
    passage?: string
    nextLabel?: string
    oncheck: () => unknown
    onshow: () => unknown
    /** Keep the chosen grade and go on. */
    onsettle: () => unknown
    /** Ask about the answer. Left out where nothing can be asked. */
    onask?: () => unknown
    /** What else can be done with the card. */
    actions?: Snippet
  } = $props()

  const told = $derived(answering.stage === 'told')
  const checking = $derived(answering.stage === 'checking')
  // A card nobody has prepared already has its passage inside its answer.
  const keptFrom = $derived(
    passage.trim() && !question.answer.text.includes(passage.trim().split('\n')[0]!)
      ? passage.trim()
      : '',
  )

  const announced = $derived.by(() => {
    if (checking) return 'Checking your answer.'
    if (!told) return ''
    if (answering.problem) return 'The answer is shown. Yours could not be checked.'
    const { check } = answering
    if (!check) return 'The answer is shown.'
    return `The answer is shown. Proposed grade: ${gradeLabel(check.grade)}. ${check.missing}`
  })

  /** "Ask about this" was pressed, now or before going to another page. What is
   *  typed there is the store's. */
  let opened = $state(false)
  $effect.pre(() => {
    void answering
    opened = untrack(() => !!answering.asked)
  })
  const asking = $derived(opened || answering.asking || answering.turns.length > 0)

  function check() {
    if (answering.said.trim()) void oncheck()
  }

  function ask() {
    if (answering.asked.trim() && !answering.asking) void onask?.()
  }

  /** The arrows move through the three, as in any group of radios. */
  function arrows(e: KeyboardEvent) {
    const by = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key]
    if (!by) return
    e.preventDefault()
    const at = GRADES.findIndex((g) => g.grade === answering.grade)
    const next = at < 0 ? 0 : (at + by + GRADES.length) % GRADES.length
    choose(GRADES[next]!.grade)
    const group = e.currentTarget as HTMLElement
    group.querySelectorAll('button')[next]?.focus()
  }

  function choose(grade: PracticeGrade) {
    answering.grade = grade
  }
</script>

<div class="question">
  <span class="sr-only" role="status">{announced}</span>
  {#key answering}
    <div class="ask">
      <PracticeContentView content={question.ask} />
    </div>

    {#if !told}
      <PracticeAnswerBox
        bind:value={() => answering.said, (v: string) => (answering.said = v)}
        label="Your answer"
        placeholder="Your answer…"
        disabled={checking}
        autofocus
        sendOnEnter
        onsubmit={check}
      />
      <div class="row">
        <button
          type="button"
          class="btn btn-primary"
          disabled={checking || !answering.said.trim()}
          onclick={check}
        >
          Check
        </button>
        <button type="button" class="btn btn-outline" disabled={checking} onclick={() => onshow()}>
          Show answer
        </button>
        {#if checking}
          <span class="quiet">
            <span class="spinner" aria-hidden="true"></span>
            Checking what you wrote…
          </span>
        {/if}
      </div>
    {:else}
      <section class="answer" tabindex="-1" aria-label="The answer" use:focusOnMount>
        {#if answering.problem}
          <p class="hint">
            It could not be checked, so compare it yourself. {answering.problem}
          </p>
        {/if}
        {#if answering.said.trim()}
          <h3 class="eyebrow">You said</h3>
          <p class="said">{answering.said}</p>
        {/if}
        <h3 class="eyebrow">A strong answer</h3>
        <PracticeContentView content={question.answer} />
        {#if keptFrom}
          <details>
            <summary>The words it was kept from</summary>
            <p class="said">{keptFrom}</p>
          </details>
        {/if}
        {#if answering.check?.missing}
          <h3 class="eyebrow">What was missing</h3>
          <p class="said">{answering.check.missing}</p>
        {/if}
        {#if question.mistakes.length > 0}
          <h3 class="eyebrow">Common mistakes</h3>
          <ul class="mistakes">
            {#each question.mistakes as mistake, i (i)}
              <li>{mistake}</li>
            {/each}
          </ul>
        {/if}
        {#if source}
          <p class="from"><PracticeSourceLink {source} /></p>
        {/if}
      </section>

      <div class="settle">
        <!-- The radios inside take the focus. -->
        <!-- svelte-ignore a11y_interactive_supports_focus -->
        <div
          class="seg-group grades"
          role="radiogroup"
          aria-label="How did it go?"
          onkeydown={arrows}
        >
          {#each GRADES as { grade, label }, i (grade)}
            {@const on = answering.grade === grade}
            <button
              type="button"
              class="seg-opt"
              class:on
              role="radio"
              aria-checked={on}
              tabindex={on || (!answering.grade && i === 0) ? 0 : -1}
              onclick={() => choose(grade)}
            >
              {label}
            </button>
          {/each}
        </div>
        <button
          type="button"
          class="btn btn-primary"
          disabled={!answering.grade || answering.saving}
          onclick={() => onsettle()}
        >
          {nextLabel}
        </button>
      </div>
    {/if}

    {#if practice.problem}
      <p class="error" role="alert">{practice.problem}</p>
    {/if}

    {#if told && (onask || actions)}
      <div class="row">
        {#if onask && !asking}
          <button type="button" class="btn btn-sm btn-outline" onclick={() => (opened = true)}>
            Ask about this
          </button>
        {/if}
        {@render actions?.()}
      </div>
      {#if onask && asking}
        <PracticeTurns
          turns={answering.turns}
          them="Reply"
          pending={answering.asking ? answering.asked.trim() : null}
        />
        <PracticeAnswerBox
          bind:value={
            () => (answering.asking ? '' : answering.asked), (v: string) => (answering.asked = v)
          }
          label="Ask about this"
          placeholder="Ask about this…"
          rows={1}
          disabled={answering.asking}
          autofocus={opened && !answering.asked}
          sendOnEnter
          onsubmit={ask}
        />
        <div class="row">
          <button
            type="button"
            class="btn btn-sm btn-outline"
            disabled={answering.asking || !answering.asked.trim()}
            onclick={ask}
          >
            Ask
          </button>
        </div>
      {/if}
    {:else if actions}
      <div class="row">{@render actions()}</div>
    {/if}
  {/key}
</div>

<style>
  .question {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    min-width: 0;
  }
  .ask {
    font-size: var(--text-prose);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .quiet {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .answer {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
    padding-top: var(--sp-4);
    border-top: 1px solid var(--border);
  }
  /* Focus is moved here to be read from, not to be pressed. */
  .answer:focus {
    outline: none;
  }
  h3 {
    margin: var(--sp-2) 0 0;
  }
  p {
    margin: 0;
  }
  .said {
    max-width: var(--measure);
    line-height: var(--leading-normal);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }
  summary {
    cursor: pointer;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .mistakes {
    margin: 0;
    padding-left: 1.25em;
    line-height: var(--leading-normal);
  }
  .from {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .settle {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-3);
  }
  .grades {
    flex: 1;
    min-width: min(100%, 260px);
    max-width: 360px;
  }
  /* The chosen grade is also the heavier one: a shade is not enough to tell. */
  .grades .on {
    font-weight: 700;
    box-shadow: inset 0 0 0 2px var(--accent);
  }
  .settle > .btn {
    margin-left: auto;
  }
  :global([data-phone]) summary {
    /* Not a flex box, which would take its triangle away. */
    padding-block: 10px;
  }
</style>
