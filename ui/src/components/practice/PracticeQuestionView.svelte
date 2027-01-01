<script lang="ts">
  // One question, answered and graded: a card in a session, or a question of
  // a round. The question and, once it is time, the answer are on one card,
  // and what is pressed is under it. Answered in words, the answer comes after
  // somebody has had their go -- compared by a model, or shown -- and the
  // grade is theirs to settle. A card that is turned over is shown when asked
  // and graded in one press.

  import { untrack } from 'svelte'
  import { plural } from '../../lib/format'
  import { phone } from '../../lib/phone/phone.svelte'
  import { focusOnMount } from '../../lib/ui/focus'
  import { offer } from '../../lib/ui/offers'
  import { GRADES, cardOf, gradeLabel } from '../../lib/practice/practice'
  import type { SwipeAction } from '../../lib/ui/swipe'
  import { practice, type Answering } from '../../lib/practice/practice.svelte'
  import type {
    PracticeContent,
    PracticeGrade,
    PracticeItem,
    PracticeQuestion,
    PracticeSource,
  } from '../../lib/types'
  import PracticeAnswerBox from './PracticeAnswerBox.svelte'
  import PracticeContentView from './PracticeContentView.svelte'
  import PracticeRecheck from './PracticeRecheck.svelte'
  import PracticeSourceLink from './PracticeSourceLink.svelte'
  import PracticeTurns from './PracticeTurns.svelte'
  import Kbd from '../ui/Kbd.svelte'
  import Segmented from '../ui/Segmented.svelte'
  import SwipeRow from '../ui/SwipeRow.svelte'

  let {
    question,
    answering,
    item = null,
    flip = false,
    days = null,
    source = null,
    passage = '',
    nextLabel = 'Next',
    oncheck,
    onshow,
    onsettle,
    ongrade,
    onask,
  }: {
    question: PracticeQuestion
    /** What the person has done with it so far, kept by the store. */
    answering: Answering
    /** The card, where it is one: it has tags, and can be looked at again. */
    item?: PracticeItem | null
    /** Thought about and turned over, not answered in words. */
    flip?: boolean
    /** In how many days each grade would bring it back: missed, partly, got
     *  it. */
    days?: [number, number, number] | null
    /** Where the card is from. */
    source?: PracticeSource | null
    /** The words the card was kept from. */
    passage?: string
    nextLabel?: string
    oncheck: () => unknown
    onshow: () => unknown
    /** Keep the chosen grade and go on. */
    onsettle: () => unknown
    /** Grade a card that was turned over, which goes on by itself. */
    ongrade?: (grade: PracticeGrade) => unknown
    /** Ask about the answer. Left out where nothing can be asked. */
    onask?: () => unknown
  } = $props()

  const told = $derived(answering.stage === 'told')
  const checking = $derived(answering.stage === 'checking')
  const tags = $derived(cardOf(item)?.tags ?? [])
  // A card nobody has prepared already has its passage inside its answer.
  const keptFrom = $derived(
    passage.trim() && !question.answer.text.includes(passage.trim().split('\n')[0]!)
      ? passage.trim()
      : '',
  )

  const announced = $derived.by(() => {
    if (checking) return 'Checking your answer.'
    if (!told) return ''
    if (answering.problem) return 'The answer is shown. Yours couldn’t be checked.'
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

  function choose(grade: PracticeGrade) {
    answering.grade = grade
  }

  /** "4 days", "3 weeks", "5 months". */
  function backIn(n: number): string {
    if (n < 14) return plural(n, 'day')
    if (n < 60) return plural(Math.round(n / 7), 'week')
    if (n < 365) return plural(Math.round(n / 30.4), 'month')
    const years = Math.round(n / 36.5) / 10
    return years === 1 ? '1 year' : `${years} years`
  }

  const sounds = (content: PracticeContent) => !!content.media?.some((m) => m.kind === 'audio')
  const hasSound = $derived(sounds(question.ask) || (told && sounds(question.answer)))

  let askView = $state<{ play: () => void }>()
  let answerView = $state<{ play: () => void }>()

  /** The side last turned to that has any. */
  function replay() {
    if (told && sounds(question.answer)) answerView?.play()
    else askView?.play()
  }

  // ── A finger, on a card that is turned over ─────────────────────────
  //
  // A tap turns it; once turned, a swipe to the right is "Got it" and to the
  // left "Missed it", as the buttons under it. "Partly" has only its button.

  function tapCard(e: MouseEvent) {
    if (!phone.on || !flip || told) return
    if (document.getSelection()?.isCollapsed === false) return
    const on = e.target as Element
    if (on.closest('button, a, input, summary, audio, video, [role="button"]')) return
    void onshow()
  }

  /** A player's own controls keep the touch. */
  function keepTouch(e: PointerEvent) {
    if (phone.on && (e.target as Element).closest('audio, video')) e.stopPropagation()
  }

  function swiped(grade: PracticeGrade): SwipeAction[] {
    return [
      {
        label: gradeLabel(grade),
        icon: grade === 'gotIt' ? 'tick' : 'close',
        color: grade === 'gotIt' ? 'var(--success)' : 'var(--danger)',
        goes: true,
        run: () => ongrade?.(grade),
      },
    ]
  }

  // For P.
  $effect(() => {
    if (!hasSound) return
    return offer(() => [{ id: 'replay', label: 'Play the sound again', run: replay }])
  })
</script>

<div class="question">
  <span class="sr-only" role="status">{announced}</span>
  {#key answering}
    <SwipeRow
      toRight={() => swiped('gotIt')}
      toLeft={() => swiped('missed')}
      disabled={!flip || !told || !ongrade || answering.saving}
    >
      <!-- The button below does what a tap does, for a keyboard too. -->
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="page-card face" onclick={tapCard} onpointerdown={keepTouch}>
        <div class="ask">
          <PracticeContentView
            bind:this={askView}
            content={question.ask}
            autoplay={flip && !told}
          />
        </div>

        {#if told}
          <section class="answer" tabindex="-1" aria-label="The answer" use:focusOnMount>
            {#if answering.problem}
              <p class="hint">
                Couldn’t check it. Compare your answer yourself. {answering.problem}
              </p>
            {/if}
            {#if answering.said.trim()}
              <h3 class="eyebrow">You said</h3>
              <p class="said">{answering.said}</p>
            {/if}
            {#if !flip}
              <h3 class="eyebrow">A strong answer</h3>
            {/if}
            <PracticeContentView bind:this={answerView} content={question.answer} autoplay={flip} />
            {#if keptFrom}
              <details>
                <summary>Source text</summary>
                <p class="said">{keptFrom}</p>
              </details>
            {/if}
            {#if answering.check?.missing}
              <h3 class="eyebrow">What you missed</h3>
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
            {#if source || tags.length > 0}
              <p class="from">
                {#if source}<PracticeSourceLink {source} />{/if}
                {#each tags as tag (tag)}<span class="tag">{tag}</span>{/each}
              </p>
            {/if}
          </section>
        {/if}
      </div>
    </SwipeRow>

    <div class="under">
      {#if hasSound}
        <div class="row centred">
          <button type="button" class="btn btn-sm" data-shortcut="practice:replay" onclick={replay}>
            Play again
          </button>
        </div>
      {/if}

      {#if !told && flip}
        <button
          type="button"
          class="btn btn-primary show"
          data-shortcut="practice:show"
          use:focusOnMount={!phone.on}
          onclick={() => onshow()}
        >
          Show answer
        </button>
      {:else if !told}
        <PracticeAnswerBox
          bind:value={() => answering.said, (v: string) => (answering.said = v)}
          label="Your answer"
          placeholder="Your answer…"
          disabled={checking}
          autofocus={!phone.on}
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
          <button
            type="button"
            class="btn btn-outline"
            disabled={checking}
            onclick={() => onshow()}
          >
            Show answer
          </button>
          {#if checking}
            <span class="quiet">
              <span class="spinner" aria-hidden="true"></span>
              Checking your answer…
            </span>
          {/if}
        </div>
      {:else if flip}
        <div class="turned" role="group" aria-label="How did it go?">
          {#each GRADES as { grade, label }, i (grade)}
            <button
              type="button"
              class="btn btn-outline turned-grade {grade}"
              data-shortcut="practice:grade{i + 1}"
              aria-label={days ? `${label}, back in ${backIn(days[i]!)}` : label}
              disabled={answering.saving}
              onclick={() => ongrade?.(grade)}
            >
              <span>{label}</span>
              {#if days}<span class="when">{backIn(days[i]!)}</span>{/if}
              <Kbd keys={String(i + 1)} plain />
            </button>
          {/each}
        </div>
      {:else}
        <div class="settle">
          <div class="graded">
            <Segmented
              value={answering.grade}
              options={GRADES.map(({ grade, label }, i) => ({
                value: grade,
                label,
                name: days ? `${label}, back in ${backIn(days[i]!)}` : undefined,
              }))}
              onchange={(grade: PracticeGrade | null) => choose(grade!)}
              label="How did it go?"
              class="grades"
              type="button"
              keys="first"
            />
            {#if days}
              <div class="returns" aria-hidden="true">
                {#each days as n, i (i)}<span>{backIn(n)}</span>{/each}
              </div>
            {/if}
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

      {#if told && (onask || item)}
        <div class="row">
          {#if onask && !asking}
            <button type="button" class="btn btn-sm btn-outline" onclick={() => (opened = true)}>
              Ask about this
            </button>
          {/if}
          {#if item}
            <PracticeRecheck {item} />
          {/if}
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
      {/if}
    </div>
  {/key}
</div>

<style>
  .question,
  .under,
  .face {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    min-width: 0;
  }
  .question {
    flex: 1 0 auto;
  }
  .face {
    padding: var(--sp-6) var(--sp-5);
  }
  /* What is being studied is the largest thing on the page. */
  .ask {
    font-size: var(--text-xl);
  }
  :global([data-phone]) .ask {
    font-size: var(--text-lg);
  }
  /* At the foot of a phone, under the thumb. */
  :global([data-phone]) .under {
    margin-top: auto;
    padding-bottom: var(--sp-3);
  }
  .centred {
    justify-content: center;
  }
  .show {
    height: var(--ctl-lg);
  }
  .turned {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: var(--sp-2);
  }
  .turned-grade {
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    height: auto;
    min-height: 56px;
    padding: var(--sp-2);
    border-radius: var(--radius);
    white-space: normal;
  }
  /* The same colors as the words of the typed card’s grades. */
  .turned-grade.missed {
    color: color-mix(in oklab, var(--danger) 80%, var(--fg));
  }
  .turned-grade.partly {
    color: color-mix(in oklab, var(--warning) 60%, var(--fg));
  }
  .turned-grade.gotIt {
    color: color-mix(in oklab, var(--success) 70%, var(--fg));
  }
  .when,
  .returns {
    font-size: var(--text-sm);
    font-weight: 400;
    color: var(--fg-subtle);
  }
  .returns {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    padding-top: var(--sp-1);
    text-align: center;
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
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--sp-1) var(--sp-3);
    margin-top: var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .settle {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-3);
  }
  .graded {
    flex: 1;
    min-width: min(100%, 260px);
    max-width: 360px;
  }
  /* Coloured words in the order of `GRADES`: missed, partly, got it. */
  :global(.seg-group.grades .seg-opt:nth-child(1)) {
    color: color-mix(in oklab, var(--danger) 80%, var(--fg));
  }
  :global(.seg-group.grades .seg-opt:nth-child(2)) {
    color: color-mix(in oklab, var(--warning) 60%, var(--fg));
  }
  :global(.seg-group.grades .seg-opt:nth-child(3)) {
    color: color-mix(in oklab, var(--success) 70%, var(--fg));
  }
  /* The chosen grade is also the heavier, ringed one: a shade is not enough
     to tell. */
  :global(.seg-group.grades .seg-opt.on) {
    font-weight: 600;
    box-shadow: inset 0 0 0 1.5px var(--fg-muted);
  }
  .settle {
    align-items: flex-start;
  }
  .settle > .btn {
    margin-left: auto;
  }
  :global([data-phone]) .under :global(.btn) {
    min-height: 44px;
  }
  :global([data-phone]) summary {
    /* Not a flex box, which would take its triangle away. */
    padding-block: 10px;
  }
</style>
