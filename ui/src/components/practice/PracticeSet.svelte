<script lang="ts">
  // The page of a set of cards, at whatever stage it is: being planned, its
  // plan to look at, being written, its cards to look at, or added. That a
  // stage was given up on is said over this, by the page that draws it.

  import { friendlyDate, plural } from '../../lib/format'
  import { gaveUp, setCards, toAdd } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import { isoDate } from '../../lib/time'
  import type { PracticeItem, PracticeSet } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'
  import Meter from '../ui/Meter.svelte'
  import PracticeSetCards from './PracticeSetCards.svelte'
  import PracticeSetPlan from './PracticeSetPlan.svelte'

  let { item, set }: { item: PracticeItem; set: PracticeSet } = $props()

  const parts = $derived(set.parts ?? [])
  const lines = $derived(parts.reduce((n, part) => n + part.lines.length, 0))
  const written = $derived(setCards(set).length)
  const planning = $derived(
    set.stage === 'research' || set.stage === 'plan' || set.stage === 'lines',
  )
  const writing = $derived(set.stage === 'write' || set.stage === 'last')

  const happening = $derived(
    {
      research: 'Jatayu is reading about it',
      plan: 'Jatayu is planning your set',
      lines: 'Jatayu is writing out the plan, part by part',
    }[set.stage as 'research' | 'plan' | 'lines'],
  )

  const source = $derived(
    set.from.type === 'file'
      ? set.from.label
      : set.from.type === 'web'
        ? 'The web'
        : 'What Jatayu knows',
  )

  /** The parts of an added set's plan that are open, by their places. */
  let open = $state<Record<number, boolean>>({ 0: true })
</script>

{#if planning || writing}
  {#if !gaveUp(item)}
    <!-- With work still on it, a failure only says what it is waiting for. -->
    <Loading
      label={item.failure ??
        (planning
          ? `${happening}. This takes a minute or two; you can leave this page.`
          : set.stage === 'write'
            ? `Writing cards: ${written} of ${lines}. You can leave this page.`
            : 'Looking the cards over for repeats and gaps. You can leave this page.')}
    />
  {/if}

  {#if writing}
    <section class="page-card" aria-label="How far each part has got">
      {#each parts as part, i (i)}
        {@const done = part.lines.filter((l) => l.card).length}
        <Meter
          label={part.name}
          value={part.lines.length ? done / part.lines.length : 0}
          figure="{done} of {part.lines.length}"
          color="var(--app-practice)"
        />
      {/each}
    </section>
  {/if}

  <section class="page-card" aria-labelledby="practice-asked">
    <h2 class="eyebrow" id="practice-asked">What you asked for</h2>
    <p class="said">{set.about}</p>
    {#if set.known}<p class="said quiet">You know already: {set.known}</p>{/if}
    <p class="quiet">
      {set.wanted ? plural(set.wanted, 'card') : 'As many cards as it needs'} · {source}
    </p>
  </section>
{:else if set.stage === 'planned'}
  <PracticeSetPlan {item} {set} />
{:else if set.stage === 'ready'}
  <PracticeSetCards {item} {set} />
{:else}
  <section class="page-card" aria-label="Added">
    <p>
      {plural(toAdd(set), 'card')} added{item.topicId
        ? ` to “${practice.topicName(item.topicId)}”`
        : ''} · {friendlyDate(isoDate(new Date(item.updatedAt)))}
    </p>
    {#if set.why}<p class="quiet">{set.why}</p>{/if}
  </section>

  <section class="page-card" aria-labelledby="practice-plan">
    <h2 class="eyebrow" id="practice-plan">The plan</h2>
    <ul class="parts">
      {#each parts as part, i (i)}
        <li>
          <button
            type="button"
            class="list-row part"
            aria-expanded={!!open[i]}
            onclick={() => (open[i] = !open[i])}
          >
            <span class="chevron" class:open={open[i]}><Icon name="chevron" size={12} /></span>
            <span class="name">{part.name}</span>
            <span class="quiet">{plural(part.lines.length, 'card')}</span>
          </button>
          {#if open[i]}
            <ol class="said">
              {#each part.lines as line, l (l)}
                <li>{line.text}</li>
              {/each}
            </ol>
          {/if}
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .page-card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  h2,
  p {
    margin: 0;
  }
  .said {
    overflow-wrap: anywhere;
    line-height: var(--leading-normal);
    user-select: text;
  }
  .quiet {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .parts {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .parts > li + li {
    border-top: 1px solid var(--border);
  }
  .part {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    width: 100%;
    min-height: 44px;
    padding: var(--sp-2) 0;
    text-align: left;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
    font-weight: 500;
  }
  .chevron {
    display: grid;
  }
  .chevron.open {
    rotate: 90deg;
  }
  ol {
    margin: 0 0 var(--sp-3);
    padding-left: var(--sp-6);
  }
</style>
