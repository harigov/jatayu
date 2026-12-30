<script lang="ts">
  // A set's cards, to look at before they are added: first the ones Jatayu was
  // unsure of, then the rest by part, then the ones left out. A card opens to
  // what it asks and the words it rests on, and can be put right or left out.
  // A part that is closed draws nothing inside.

  import { untrack } from 'svelte'
  import { plural } from '../../lib/format'
  import { RUNG_LABELS, SET_PACE, setCards, toAdd } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import type {
    PracticeItem,
    PracticePace,
    PracticeSet,
    PracticeSetLine,
    PracticeSource,
  } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import PracticeContentView from './PracticeContentView.svelte'
  import PracticePaceFields from './PracticePaceFields.svelte'
  import PracticeSourceLink from './PracticeSourceLink.svelte'

  let { item, set }: { item: PracticeItem; set: PracticeSet } = $props()

  type Row = ReturnType<typeof setCards>[number]

  const cards = $derived(setCards(set))
  const unsure = $derived(cards.filter(({ card }) => card.note && !card.leftOut))
  const out = $derived(cards.filter(({ card }) => card.leftOut))
  const parts = $derived(
    (set.parts ?? []).map((part, i) => ({
      name: part.name,
      rows: cards.filter((r) => r.part === i && !r.card.note && !r.card.leftOut),
    })),
  )
  const total = $derived(toAdd(set))
  const lost = $derived(
    (set.parts ?? []).reduce((n, part) => n + part.lines.filter((l) => !l.card).length, 0),
  )

  // ── One card ─────────────────────────────────────────────────────────

  let openParts = $state<Record<number, boolean>>({ 0: true })
  let opened = $state<Record<string, boolean>>({})
  /** The card being corrected. */
  let editing = $state<{
    key: string
    statement: string
    questions: { ask: string; answer: string }[]
  } | null>(null)
  let busy = $state(false)
  /** The card, or `add`, whose last change did not take. */
  let failed = $state<string | null>(null)

  const keyOf = (row: Row) => `${row.part}/${row.line}`

  /** Where the words it rests on were read. */
  function source(of: PracticeSetLine): PracticeSource | null {
    if (set.from.type === 'file') {
      return { label: set.from.label, link: { type: 'file', id: set.from.fileId } }
    }
    const read = of.from == null ? undefined : set.material?.[of.from]
    if (!read) return null
    return { label: read.label, link: read.url ? { type: 'web', url: read.url } : null }
  }

  function edit({ card, ...row }: Row) {
    editing = {
      key: `${row.part}/${row.line}`,
      statement: card.statement,
      questions: card.questions.map((q) => ({ ask: q.ask.text, answer: q.answer.text })),
    }
  }

  async function change(row: Row, what: Parameters<typeof practice.saveSetCard>[2]) {
    if (busy) return false
    busy = true
    const done = await practice.saveSetCard(item.id, { part: row.part, line: row.line }, what)
    failed = done ? null : keyOf(row)
    busy = false
    return done
  }

  async function save(e: SubmitEvent, row: Row) {
    e.preventDefault()
    if (!editing) return
    const done = await change(row, {
      statement: editing.statement.trim(),
      // Only the words: a question keeps its pictures and known mistakes.
      questions: $state.snapshot(row.card.questions).map((q, i) => ({
        ...q,
        ask: { ...q.ask, text: editing!.questions[i]!.ask.trim() },
        answer: { ...q.answer, text: editing!.questions[i]!.answer.trim() },
      })),
    })
    if (done) editing = null
  }

  const complete = $derived(
    !!editing?.statement.trim() && editing.questions.every((q) => q.ask.trim() && q.answer.trim()),
  )

  // ── Adding them ──────────────────────────────────────────────────────

  const topic = $derived(practice.topics.find((t) => t.id === item.topicId) ?? null)
  const paced = $derived(!topic?.pace)
  let pace = $state<PracticePace | null>(untrack(() => ({ ...SET_PACE })))

  async function add() {
    if (busy) return
    busy = true
    const done = await practice.addSet(item.id, topic?.id ?? null, paced ? pace : null)
    failed = done ? null : 'add'
    busy = false
  }
</script>

{#snippet problem(key: string)}
  {#if failed === key && practice.problem}
    <p class="error" role="alert">{practice.problem}</p>
  {/if}
{/snippet}

{#snippet one(row: Row)}
  {@const key = keyOf(row)}
  {@const { of, card } = row}
  <li>
    <button
      type="button"
      class="list-row card"
      aria-expanded={!!opened[key]}
      onclick={() => (opened[key] = !opened[key])}
    >
      <span class="chevron" class:open={opened[key]}><Icon name="chevron" size={12} /></span>
      <span class="text">
        <span>{card.statement}</span>
        {#if card.note}<span class="quiet">{card.note}</span>{/if}
        {#if of.extra}<span class="quiet">Not in the plan</span>{/if}
      </span>
    </button>
    {#if opened[key]}
      <div class="inside">
        {#if editing?.key === key}
          <form onsubmit={(e) => save(e, row)}>
            <label>
              <span class="field-label">What to remember</span>
              <textarea class="field" rows="3" bind:value={editing.statement}></textarea>
            </label>
            {#each editing.questions as q, i (i)}
              <label>
                <span class="field-label">
                  {RUNG_LABELS[card.questions[i]!.rung]} question
                </span>
                <textarea class="field" rows="2" bind:value={q.ask}></textarea>
              </label>
              <label>
                <span class="field-label">A strong answer</span>
                <textarea class="field" rows="3" bind:value={q.answer}></textarea>
              </label>
            {/each}
            <div class="buttons">
              <button type="button" class="btn btn-sm" onclick={() => (editing = null)}>
                Cancel
              </button>
              <button class="btn btn-sm btn-outline" disabled={busy || !complete}>Save</button>
            </div>
          </form>
        {:else}
          {#each card.questions as q (q.rung)}
            <div>
              <span class="quiet">{RUNG_LABELS[q.rung]}</span>
              <PracticeContentView content={q.ask} compact />
              <div class="answer"><PracticeContentView content={q.answer} compact /></div>
            </div>
          {/each}
          {#if of.quote}
            {@const from = source(of)}
            <blockquote>{of.quote}</blockquote>
            {#if from}<PracticeSourceLink source={from} />{/if}
          {/if}
          <div class="buttons">
            <button type="button" class="btn btn-sm btn-outline" onclick={() => edit(row)}>
              Edit
            </button>
            {#if !card.leftOut}
              <button
                type="button"
                class="btn btn-sm"
                disabled={busy}
                onclick={() => change(row, { leftOut: true })}
              >
                Leave out
              </button>
            {/if}
          </div>
        {/if}
      </div>
    {/if}
    {#if card.leftOut}
      <button
        type="button"
        class="btn btn-sm put-back"
        disabled={busy}
        onclick={() => change(row, { leftOut: false })}
      >
        Put back
      </button>
    {/if}
    {@render problem(key)}
  </li>
{/snippet}

{#if set.why || set.cut}
  <header>
    {#if set.why}<p class="quiet">{set.why}</p>{/if}
    {#if set.cut}
      <p class="quiet">
        This is planned from the first part of the file: it is too long to use whole.
      </p>
    {/if}
  </header>
{/if}

{#if unsure.length > 0}
  <section class="page-card" aria-labelledby="practice-unsure">
    <h2 class="eyebrow" id="practice-unsure">To look at</h2>
    <ul>
      {#each unsure as row (keyOf(row))}{@render one(row)}{/each}
    </ul>
  </section>
{/if}

{#if parts.some((p) => p.rows.length > 0)}
  <section class="page-card" aria-label="The cards">
    {#each parts as part, i (i)}
      {#if part.rows.length > 0}
        <div class="group">
          <button
            type="button"
            class="list-row part"
            aria-expanded={!!openParts[i]}
            onclick={() => (openParts[i] = !openParts[i])}
          >
            <span class="chevron" class:open={openParts[i]}><Icon name="chevron" size={12} /></span>
            <span class="name">{part.name}</span>
            <span class="quiet">{plural(part.rows.length, 'card')}</span>
          </button>
          {#if openParts[i]}
            <ul class="under">
              {#each part.rows as row (keyOf(row))}{@render one(row)}{/each}
            </ul>
          {/if}
        </div>
      {/if}
    {/each}
  </section>
{/if}

{#if out.length > 0}
  <section class="page-card" aria-labelledby="practice-out">
    <h2 class="eyebrow" id="practice-out">Left out</h2>
    <ul>
      {#each out as row (keyOf(row))}{@render one(row)}{/each}
    </ul>
  </section>
{/if}

{#if set.repeats > 0 || lost > 0}
  <p class="quiet">
    {[
      set.repeats > 0 && `${plural(set.repeats, 'repeat was', 'repeats were')} dropped.`,
      lost > 0 && `${plural(lost, 'line')} got no card.`,
    ]
      .filter(Boolean)
      .join(' ')}
  </p>
{/if}

<section class="page-card add" aria-label="Add the cards">
  <p>
    {topic
      ? `They go in “${topic.name}”.`
      : `They go in a new topic, “${set.title || 'A set of cards'}”.`}
  </p>
  {#if paced}
    <PracticePaceFields bind:pace cards={total} suggested={SET_PACE} />
  {/if}
  {@render problem('add')}
  <div class="buttons">
    <button type="button" class="btn btn-primary" disabled={busy || total === 0} onclick={add}>
      Add {plural(total, 'card')}
    </button>
  </div>
</section>

<style>
  h2,
  p {
    margin: 0;
  }
  .quiet {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li + li,
  .group + .group {
    border-top: 1px solid var(--border);
  }
  .card,
  .part {
    display: flex;
    gap: var(--sp-2);
    width: 100%;
    min-height: 44px;
    padding: var(--sp-2) 0;
    text-align: left;
  }
  .part {
    align-items: center;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
    font-weight: 600;
  }
  .text {
    display: flex;
    flex: 1;
    min-width: 0;
    flex-direction: column;
    overflow-wrap: anywhere;
    line-height: var(--leading-normal);
  }
  .chevron {
    display: grid;
    flex: none;
    place-items: center;
    height: 1lh;
  }
  .chevron.open {
    rotate: 90deg;
  }
  .under,
  .inside {
    padding-left: var(--sp-5);
  }
  .inside,
  form,
  .add {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .inside {
    padding-bottom: var(--sp-3);
  }
  .answer {
    color: var(--fg-muted);
  }
  blockquote {
    margin: 0;
    padding-left: var(--sp-3);
    border-left: 2px solid var(--border-strong);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
  .put-back {
    margin: 0 0 var(--sp-2) var(--sp-4);
  }
</style>
