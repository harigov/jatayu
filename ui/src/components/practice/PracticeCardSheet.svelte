<script lang="ts">
  // A card, written or changed.
  //
  // Writing one asks for one idea, and a question of one's own if there is
  // one: the rest are written in the background. Changing one shows all of
  // it -- what it says, what it is asked and the answers, where it came from
  // and how it has gone -- and offers to split a card that holds too much.
  // A question keeps its pictures and known mistakes through an edit, which
  // changes only the words.

  import { friendlyDate } from '../../lib/format'
  import { RUNG_LABELS, cardOf, gaveUp, gradeLabel, parts } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import type { PracticeItem, PracticeTopicId } from '../../lib/types'
  import Sheet from '../ui/Sheet.svelte'
  import PracticeSourceLink from './PracticeSourceLink.svelte'

  /** The most one card is split into, as the core has it. */
  const MOST = 6

  let {
    item,
    topicId,
    onclose,
    splitting = false,
    ondone,
  }: {
    /** The card being changed. Null to write one. */
    item: PracticeItem | null
    /** The topic a new one goes in. */
    topicId: PracticeTopicId | null
    onclose: () => void
    /** Open on splitting it. */
    splitting?: boolean
    /** What was done, before the sheet closes. `restarted`: saved, to be
     *  asked afresh. */
    ondone?: (did: 'saved' | 'restarted' | 'split') => void
  } = $props()

  practice.problem = null

  // The sheet is made again for each card, so these are read once.
  // svelte-ignore state_referenced_locally
  const card = cardOf(item)

  let statement = $state(card?.statement ?? '')
  // svelte-ignore state_referenced_locally
  let topic = $state<string>(topicId ?? '')
  /** A question of the person's own, on a new card. */
  let ask = $state('')
  let answer = $state('')
  let questions = $state(
    (card?.questions ?? []).map((q) => ({ ...q, asked: q.ask.text, answered: q.answer.text })),
  )
  /** One of its questions says something else than it did. */
  const reworded = $derived(
    questions.some((q) => q.asked !== q.ask.text || q.answered !== q.answer.text),
  )
  let restart = $state(card?.state === 'stuck')
  /** The cards it is being split into. Null while it is not. */
  // svelte-ignore state_referenced_locally
  let pieces = $state<string[] | null>(splitting && card ? halves(card.statement) : null)
  let busy = $state(false)

  const history = $derived([...(card?.log ?? [])].reverse())
  const filled = $derived(pieces?.filter((p) => p.trim()).length ?? 0)
  const halfAsked = $derived(!item && !ask.trim() !== !answer.trim())
  const ready = $derived(!!statement.trim() && !halfAsked)
  /** Something here would be lost by going to where the card is from. */
  const unsaved = $derived(
    reworded || statement !== (card?.statement ?? '') || topic !== (topicId ?? ''),
  )

  /** Something to start from: its paragraphs or sentences, and room for a
   *  second where it has only one. */
  function halves(text: string): string[] {
    const found = parts(text)
    return found.length > 1 ? found : [text, '']
  }

  async function run(did: 'saved' | 'restarted' | 'split', write: () => Promise<boolean>) {
    if (busy) return
    busy = true
    const done = await write()
    busy = false
    if (!done) return
    ondone?.(did)
    onclose()
  }

  /** Whichever form is shown, so Ctrl/Cmd Enter and the foot can send it. */
  let form = $state<HTMLFormElement | null>(null)
  const id = $props.id()

  function save(e: SubmitEvent) {
    e.preventDefault()
    if (!ready) return
    const to = topic || null
    if (!item) {
      const question = ask.trim()
        ? {
            rung: 'recall' as const,
            ask: { text: ask.trim() },
            answer: { text: answer.trim() },
            mistakes: [],
          }
        : null
      void run('saved', () => practice.writeCard(statement.trim(), to, question))
      return
    }
    void run(restart ? 'restarted' : 'saved', () =>
      practice.saveCard({
        id: item.id,
        statement: statement.trim(),
        topicId: to,
        // Left out unless they were changed: more may have been written since
        // the sheet was opened.
        questions: reworded
          ? questions.map(({ asked, answered, ...q }) => ({
              ...$state.snapshot(q),
              ask: { ...q.ask, text: asked.trim() },
              answer: { ...q.answer, text: answered.trim() },
            }))
          : null,
        restart,
      }),
    )
  }

  function split(e: SubmitEvent) {
    e.preventDefault()
    if (!item || !pieces || filled < 2) return
    const statements = pieces.map((p) => p.trim()).filter(Boolean)
    void run('split', () => practice.splitCard(item.id, statements))
  }
</script>

<Sheet
  title={pieces ? 'Split into several cards' : item ? 'Edit card' : 'New card'}
  size="medium"
  sheetClass="practice-sheet"
  {onclose}
  onsubmit={() => form?.requestSubmit()}
>
  {#if pieces}
    <form {id} class="practice-form" bind:this={form} onsubmit={split}>
      <p class="hint">Each is asked on its own. This card moves to Recently deleted.</p>
      {#each pieces as _, i (i)}
        <div class="piece">
          <textarea class="field" rows="2" aria-label="Card {i + 1}" bind:value={pieces[i]}
          ></textarea>
          {#if pieces.length > 2}
            <button type="button" class="btn btn-sm" onclick={() => pieces!.splice(i, 1)}>
              Remove
            </button>
          {/if}
        </div>
      {/each}
      {#if pieces.length < MOST}
        <button type="button" class="btn btn-sm add" onclick={() => pieces!.push('')}>
          Add a card
        </button>
      {/if}
      {#if practice.problem}<p class="error" role="alert">{practice.problem}</p>{/if}
    </form>
  {:else}
    <form {id} class="practice-form" bind:this={form} onsubmit={save}>
      {#if item && gaveUp(item)}
        <p class="error">{item.failure}</p>
        <button
          type="button"
          class="btn btn-sm add"
          disabled={busy}
          onclick={() => void run('saved', () => practice.retry(item.id))}
        >
          Try again
        </button>
      {:else if item?.work === 'prepare'}
        <p class="hint" role="status">Questions are still being written.</p>
      {/if}

      <label>
        <span class="field-label">What to remember</span>
        <textarea class="field" rows="3" placeholder="One idea" bind:value={statement}></textarea>
      </label>

      {#if item}
        <!-- By place: a set's or a deck's card can ask two things of one kind. -->
        {#each questions as q, i (i)}
          <fieldset>
            <legend>{RUNG_LABELS[q.rung]}</legend>
            <label>
              <span class="field-label">Question</span>
              <textarea class="field" rows="2" bind:value={questions[i]!.asked}></textarea>
            </label>
            <label>
              <span class="field-label">A strong answer</span>
              <textarea class="field" rows="3" bind:value={questions[i]!.answered}></textarea>
            </label>
          </fieldset>
        {/each}
      {:else}
        <label>
          <span class="field-label">Your own question (optional)</span>
          <textarea class="field" rows="2" bind:value={ask}></textarea>
        </label>
        <label>
          <span class="field-label">Answer</span>
          <textarea class="field" rows="2" bind:value={answer}></textarea>
        </label>
        {#if halfAsked}
          <p class="hint">Fill in both the question and the answer, or neither.</p>
        {/if}
      {/if}

      <label>
        <span class="field-label">Topic</span>
        <select class="field" bind:value={topic}>
          <option value="">No topic</option>
          {#each practice.topics as t (t.id)}
            <option value={t.id}>{t.name}</option>
          {/each}
        </select>
      </label>

      {#if card?.passage}
        <div>
          <span class="field-label">Source text</span>
          <blockquote>{card.passage}</blockquote>
        </div>
      {/if}
      {#if card?.tags?.length}
        <p class="hint">Tags: {card.tags.join(', ')}</p>
      {/if}
      {#if card?.source}
        <p class="hint"><PracticeSourceLink source={card.source} plain={unsaved} /></p>
      {:else if item?.origin.type === 'imported'}
        <p class="hint">Imported from {item.origin.from}</p>
      {/if}

      {#if history.length > 0}
        <details>
          <summary class="field-label">History</summary>
          <ul>
            {#each history as review, i (i)}
              <li>
                {friendlyDate(review.on)} · {RUNG_LABELS[review.rung]} · {gradeLabel(review.grade)}
                {#if review.said}<span class="said">{review.said}</span>{/if}
              </li>
            {/each}
          </ul>
        </details>
      {/if}

      {#if item}
        <label class="check-row">
          <input type="checkbox" bind:checked={restart} />
          <span>
            <b>Start over</b>
            <small>Clears its history, as if the card were new.</small>
          </span>
        </label>
      {/if}

      {#if practice.problem}<p class="error" role="alert">{practice.problem}</p>{/if}
    </form>
  {/if}

  {#snippet footer()}
    {#if pieces}
      <span class="spacer"></span>
      <button type="button" class="btn" onclick={() => (splitting ? onclose() : (pieces = null))}>
        Cancel
      </button>
      <button class="btn btn-primary" form={id} disabled={busy || filled < 2}>Split</button>
    {:else}
      {#if item}
        <button type="button" class="btn" onclick={() => (pieces = halves(statement.trim()))}>
          Split…
        </button>
      {/if}
      <span class="spacer"></span>
      <button type="button" class="btn" onclick={onclose}>Cancel</button>
      <button class="btn btn-primary" form={id} disabled={busy || !ready}>
        {item ? 'Save' : 'Add'}
      </button>
    {/if}
  {/snippet}
</Sheet>

<style>
  .hint {
    margin: 0;
  }
  fieldset {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  /* Each way of asking is a group of its own, set apart and named. */
  fieldset {
    margin-top: var(--sp-2);
  }
  legend {
    padding: 0;
    margin-bottom: var(--sp-2);
    color: var(--fg);
    font-size: var(--text-base);
    font-weight: 600;
  }
  fieldset .field-label {
    font-weight: 400;
  }
  blockquote {
    max-height: 10em;
    margin: var(--sp-1) 0 0;
    padding-left: var(--sp-3);
    overflow-y: auto;
    border-left: 2px solid var(--border-strong);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    white-space: pre-wrap;
  }
  summary {
    /* A label is a block, which would take the triangle away. */
    display: list-item;
    cursor: pointer;
    padding: var(--sp-1) 0;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  li {
    padding: var(--sp-1) 0;
  }
  .said {
    display: block;
    overflow-wrap: anywhere;
    color: var(--fg-subtle);
  }
  .piece {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
  }
  .add {
    align-self: flex-start;
  }
  :global([data-phone]) summary {
    min-height: 40px;
    align-content: center;
  }
</style>
