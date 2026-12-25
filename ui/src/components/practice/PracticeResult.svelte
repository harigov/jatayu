<script lang="ts">
  // A marked case: how it went, each thing it was judged on with the person's
  // own words for it, what was there to be found, and what to keep. A mark is
  // the model's opinion, so it can be disagreed with; a case no model could
  // mark is marked here by the person, against the guide.

  import { caseOf, SHOWN_LABELS } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import type { PracticeItem, PracticeMarkShown } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import PracticeAnswerBox from './PracticeAnswerBox.svelte'
  import PracticeContentView from './PracticeContentView.svelte'
  import PracticeOffers from './PracticeOffers.svelte'
  import PracticeTurns from './PracticeTurns.svelte'
  import Segmented from '../ui/Segmented.svelte'

  let { item }: { item: PracticeItem } = $props()

  const scene = $derived(caseOf(item)!)
  const result = $derived(scene.result!)
  const decide = $derived(scene.mode === 'decide')
  const them = $derived(scene.counterpart?.name || (decide ? 'The case' : 'Them'))
  const facts = $derived(scene.facts ?? [])
  const unasked = $derived(decide ? facts.filter((f) => !f.revealed) : [])
  const after = $derived(result.after ?? [])
  const sending = $derived(practice.sending)

  const SHOWN = Object.entries(SHOWN_LABELS) as [PracticeMarkShown, string][]
  const ICONS = { shown: 'tick', notShown: 'close', notTested: 'more' } as const

  /** The mark being changed, and the one whose change did not take. */
  let changing = $state<number | null>(null)
  let failed = $state<number | 'ask' | null>(null)

  async function mark(at: number, change: { struck?: boolean; shown?: PracticeMarkShown }) {
    if (changing !== null) return
    changing = at
    failed = (await practice.setMark(item.id, at, change)) ? null : at
    changing = null
  }

  const key = $derived(`${item.id}:after`)
  const draft = $derived(practice.drafts[key] ?? '')

  async function ask() {
    const sent = key
    const text = draft.trim()
    if (!text || sending !== null) return
    failed = null
    if (await practice.askAboutCase(item.id, text)) delete practice.drafts[sent]
    else failed = 'ask'
  }
</script>

{#snippet guide()}
  {#if scene.guide.text || scene.guide.media?.length}
    <section class="page-card" aria-label="The guide">
      <h2 class="eyebrow">The guide</h2>
      <PracticeContentView content={scene.guide} />
    </section>
  {/if}
{/snippet}

{#if result.summary}
  <p class="summary">{result.summary}</p>
{/if}
{#if result.bySelf}
  <p class="summary">Read the guide, then rate yourself on each point.</p>
  {@render guide()}
{/if}

{#if result.marks.length > 0}
  <section class="page-card" aria-label="Marks">
    <h2 class="eyebrow">
      {scene.mode === 'teach' ? 'The points to make' : 'Feedback by skill'}
    </h2>
    <ul class="marks">
      {#each result.marks as entry, at (at)}
        <li class:struck={entry.struck}>
          <h3>{entry.on}</h3>
          {#if result.bySelf}
            <Segmented
              value={entry.shown}
              options={SHOWN.map(([value, label]) => ({
                value,
                label,
                disabled: changing !== null,
              }))}
              onchange={(shown: PracticeMarkShown) => mark(at, { shown })}
              label="How did this go? {entry.on}"
              type="button"
            />
          {:else}
            <div class="judged">
              <p class="verdict {entry.shown}">
                <Icon name={ICONS[entry.shown]} size={14} />
                {SHOWN_LABELS[entry.shown]}
              </p>
              <button
                type="button"
                class="btn btn-sm disagree"
                disabled={changing !== null}
                onclick={() => mark(at, { struck: !entry.struck })}
              >
                {entry.struck ? 'Undo' : 'I disagree'}
              </button>
            </div>
            {#if entry.quote}
              <p class="label">You said</p>
              <blockquote>{entry.quote}</blockquote>
            {/if}
            {#if entry.stronger}
              <p class="label">Stronger</p>
              <p class="words">{entry.stronger}</p>
            {/if}
            {#if entry.struck}
              <p class="hint" role="status">You disagree, so this won’t be noted as a weak spot.</p>
            {/if}
          {/if}
          {#if failed === at && practice.problem}
            <p class="error" role="alert">{practice.problem}</p>
          {/if}
        </li>
      {/each}
    </ul>
  </section>
{/if}

{#if result.counter}
  <section class="page-card" aria-label="The strongest counterargument">
    <h2 class="eyebrow">The strongest counterargument</h2>
    <PracticeContentView content={{ text: result.counter }} />
  </section>
{/if}

{#if result.lines?.length}
  <section class="page-card" aria-label="Lines you could have said">
    <h2 class="eyebrow">Lines you could have said</h2>
    <ul class="lines">
      {#each result.lines as line, i (i)}
        <li>{line}</li>
      {/each}
    </ul>
  </section>
{/if}

{#if scene.counterpart && (scene.counterpart.wants || scene.counterpart.hides)}
  <section class="page-card" aria-label="About {them}">
    <h2 class="eyebrow">About {them}</h2>
    {#if scene.counterpart.wants}
      <p class="label">What they wanted</p>
      <p class="words">{scene.counterpart.wants}</p>
    {/if}
    {#if scene.counterpart.hides}
      <p class="label">What they were not saying</p>
      <p class="words">{scene.counterpart.hides}</p>
    {/if}
  </section>
{/if}

{#if unasked.length > 0}
  <section class="page-card" aria-label="What you never asked about">
    <h2 class="eyebrow">What you never asked about</h2>
    <ul class="unasked">
      {#each unasked as fact, i (i)}
        <li>
          <p class="label">{fact.label}</p>
          <PracticeContentView content={fact.body} compact />
        </li>
      {/each}
    </ul>
  </section>
{/if}

{#if !result.bySelf}
  {@render guide()}
{/if}

<details class="page-card">
  <summary>{decide ? 'What was asked, and your answer' : 'The conversation'}</summary>
  <div class="fold">
    {#if scene.role}
      <p class="hint">{scene.role}</p>
    {/if}
    <PracticeContentView content={scene.brief} compact />
    <PracticeTurns turns={scene.turns} {them} {facts} />
    {#if scene.answer}
      <p class="label">Your answer</p>
      <p class="words">{scene.answer}</p>
    {/if}
  </div>
</details>

<PracticeOffers {item} />

<section class="page-card" aria-label="Ask about this">
  <h2 class="eyebrow">Ask about this</h2>
  <PracticeTurns turns={after} them="Reply" pending={sending} />
  <PracticeAnswerBox
    bind:value={() => (sending === null ? draft : ''), (v: string) => (practice.drafts[key] = v)}
    label="Ask about this case"
    placeholder="Ask about how it went…"
    rows={2}
    disabled={sending !== null}
    sendOnEnter
    onsubmit={ask}
  />
  <div>
    <button
      type="button"
      class="btn btn-outline"
      disabled={sending !== null || !draft.trim()}
      onclick={ask}
    >
      Ask
    </button>
  </div>
  {#if failed === 'ask' && practice.problem}
    <p class="error" role="alert">{practice.problem}</p>
  {/if}
</section>

<style>
  section,
  .fold {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  h2,
  h3,
  p {
    margin: 0;
  }
  h3 {
    font-size: var(--text-base);
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .summary,
  .words,
  blockquote {
    max-width: var(--measure);
    line-height: var(--leading-normal);
    overflow-wrap: anywhere;
    user-select: text;
  }
  .words {
    white-space: pre-wrap;
  }
  .label {
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--fg-muted);
  }
  ul {
    margin: 0;
    padding: 0;
  }
  .marks {
    list-style: none;
  }
  .marks li {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-3) 0;
    border-top: 1px solid var(--border);
  }
  .marks li:first-child {
    border-top: 0;
    padding-top: 0;
  }
  /* Struck through as well as quietened, so that it reads without colour. */
  .marks li.struck h3 {
    text-decoration: line-through;
    color: var(--fg-subtle);
  }
  /* The words and the sign say how it went; the colour only helps the eye. */
  .verdict {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .judged {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  /* Words only: it answers a mark, and is not to be louder than one. */
  .disagree {
    color: var(--fg-subtle);
  }
  .verdict.shown :global(svg) {
    color: var(--success);
  }
  .verdict.notShown :global(svg) {
    color: var(--warning);
  }
  .verdict.notTested {
    color: var(--fg-subtle);
  }
  blockquote {
    margin: 0;
    padding-left: var(--sp-3);
    border-left: 2px solid var(--border-strong);
  }
  .lines,
  .unasked {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding-left: 1.25em;
    overflow-wrap: anywhere;
  }
  summary {
    min-height: 32px;
    cursor: pointer;
    font-weight: 600;
  }
  .fold {
    margin-top: var(--sp-3);
  }
  :global([data-phone]) summary {
    /* Not a flex box, which would take its triangle away. */
    padding-block: 10px;
  }
</style>
