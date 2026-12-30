<script lang="ts">
  // A round of questions: one at a time while it lasts, and afterwards each
  // part of the topic as solid, shaky or not reached. Which question comes
  // next and when a part is stopped are the core's rules; `nextGap` only
  // draws what they say.

  import { plural } from '../../lib/format'
  import { gapsOf, gradeLabel, nextGap } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import type { PracticeGapPart, PracticeItem } from '../../lib/types'
  import PracticeContentView from './PracticeContentView.svelte'
  import PracticeOffers from './PracticeOffers.svelte'
  import PracticeQuestionView from './PracticeQuestionView.svelte'

  let { item }: { item: PracticeItem } = $props()

  const gaps = $derived(gapsOf(item)!)
  const next = $derived(gaps.phase === 'done' ? null : nextGap(gaps))
  const answered = $derived(gaps.parts.flatMap((p) => p.questions).filter((q) => q.grade).length)

  let stopping = $state(false)

  async function stop() {
    stopping = true
    await practice.finishGaps(item.id)
    stopping = false
  }

  /** `GapPart::standing`: solid is nothing missed and at most one half right. */
  function standing({ questions }: PracticeGapPart): 'Solid' | 'Shaky' | 'Not reached' {
    const grades = questions.flatMap((q) => (q.grade ? [q.grade] : []))
    if (grades.length === 0) return 'Not reached'
    const partly = grades.filter((g) => g === 'partly').length
    return grades.includes('missed') || partly > 1 ? 'Shaky' : 'Solid'
  }
</script>

{#if next && practice.gap}
  <div class="round">
    <header>
      <h2 class="eyebrow">{gaps.parts[next.part]!.name}</h2>
      <span class="hint">{plural(answered, 'question')} answered</span>
    </header>
    <PracticeQuestionView
      question={next.asked}
      answering={practice.gap}
      oncheck={() => practice.checkGap()}
      onshow={() => practice.showGapAnswer()}
      onsettle={() => practice.settleGap()}
    />
    <div class="stop">
      <button type="button" class="btn btn-outline" disabled={stopping} onclick={stop}>
        Stop here
      </button>
    </div>
  </div>
{:else}
  <p class="hint" role="status">
    {plural(answered, 'question')} answered.
  </p>
  {#each gaps.parts as part, p (p)}
    <section class="page-card part" aria-label={part.name}>
      <header>
        <h2 class="eyebrow">{part.name}</h2>
        <span class="state">{standing(part)}</span>
      </header>
      {#each part.questions as asked, q (q)}
        <details>
          <summary>
            <span class="words">{asked.statement || asked.question.ask.text}</span>
            <span class="state">{asked.grade ? gradeLabel(asked.grade) : 'Not asked'}</span>
          </summary>
          <div class="opened">
            <h3 class="eyebrow">Question</h3>
            <PracticeContentView content={asked.question.ask} compact />
            {#if asked.said}
              <h3 class="eyebrow">You said</h3>
              <p class="said">{asked.said}</p>
            {/if}
            <h3 class="eyebrow">A strong answer</h3>
            <PracticeContentView content={asked.question.answer} compact />
          </div>
        </details>
      {/each}
    </section>
  {/each}
  <PracticeOffers {item} />
{/if}

<style>
  .round,
  .part {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .round {
    gap: var(--sp-4);
    /* As wide as a card in a session. */
    width: 100%;
    max-width: 40rem;
    margin-inline: auto;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
  }
  h2,
  h3,
  p {
    margin: 0;
  }
  .stop {
    display: flex;
    justify-content: flex-end;
  }
  details {
    border-top: 1px solid var(--border);
  }
  summary {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: 40px;
    padding: var(--sp-1) 0;
    cursor: pointer;
  }
  .words {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .state {
    flex: none;
    font-size: var(--text-xs);
    font-weight: 500;
    color: var(--fg-muted);
  }
  :global([data-phone]) .state {
    font-size: var(--text-sm);
  }
  .opened {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-2) 0 var(--sp-3);
  }
  .said {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }
</style>
