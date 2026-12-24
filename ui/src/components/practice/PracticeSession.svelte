<script lang="ts">
  // A session: a few cards, one at a time, over the whole page.
  //
  // The session itself lives in the store, so leaving in the middle -- back,
  // or another app -- comes back to the same card with the same words in the
  // box. This draws where it has got to: a card being asked, the card that
  // has just been missed once too often, or the end.

  import { plural } from '../../lib/format'
  import { phone } from '../../lib/phone/phone.svelte'
  import { GRADES, cardOf } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import Icon from '../ui/Icon.svelte'
  import PracticeCardSheet from './PracticeCardSheet.svelte'
  import PracticeContentView from './PracticeContentView.svelte'
  import PracticeQuestionView from './PracticeQuestionView.svelte'

  const session = $derived(practice.session)
  const card = $derived(practice.sessionCard)
  const stuck = $derived(session?.stuck ?? null)
  const topic = $derived(card?.topic ?? practice.topicName(session?.topicId))

  const backLabel = $derived(practice.depth > 1 ? 'Back to the topic' : 'Back to Practice')

  inTopBar(() => ({
    title: topic || 'Practice',
    back: { label: backLabel, run: () => practice.back() },
  }))

  /** The sheet raised from the stuck screen. */
  let mending = $state<'rewrite' | 'split' | null>(null)

  /** How many went each way, in a sentence: a count, and no verdict. */
  const tally = $derived(
    GRADES.map(({ grade, label }) => {
      const n = session?.grades.filter((g) => g === grade).length ?? 0
      return n > 0 ? `${n} ${label.toLowerCase()}` : ''
    })
      .filter(Boolean)
      .join(', '),
  )
  const more = $derived(session?.more ?? 0)

  // The store goes on to the next card once this one is not to be asked.
  const putAway = (id: string) => void practice.setCardState([id], 'retired')
  const remove = (id: string) => void practice.deleteItems([id])
</script>

<div class="scroll session">
  <div class="column">
    <div class="meta">
      {#if !phone.on}
        <button class="btn btn-sm leave" onclick={() => practice.back()}>
          <span class="chevron" aria-hidden="true"><Icon name="chevron" size={14} /></span>
          {backLabel}
        </button>
      {/if}
      {#if card && session}
        <p class="at" role="status">{session.at + 1} of {session.cards.length}</p>
        {#if !(phone.on && session.topicId)}<p class="topic">{topic}</p>{/if}
      {/if}
    </div>

    <!-- With a card on the screen, it is said under the card. -->
    {#if practice.problem && !practice.sheet && !mending && (stuck || !card)}
      <p class="error" role="alert">{practice.problem}</p>
    {/if}

    {#if stuck}
      <section class="page-card" aria-label="A stuck card">
        <h2 class="eyebrow">Missed four times in a row</h2>
        <PracticeContentView content={{ text: cardOf(stuck)?.statement ?? '' }} />
        <p class="quiet">
          It is out of the queue for now. A card that keeps being missed usually asks too much at
          once, or says it in words that do not stick.
        </p>
        <div class="choices">
          <button class="btn btn-outline" onclick={() => (mending = 'rewrite')}>Rewrite</button>
          <button class="btn btn-outline" onclick={() => (mending = 'split')}>Split</button>
          <button class="btn btn-outline" onclick={() => putAway(stuck.id)}>Put away</button>
          <button class="btn btn-ghost-danger" onclick={() => remove(stuck.id)}>Delete</button>
          <button class="btn" onclick={() => practice.nextCard()}>Keep going</button>
        </div>
      </section>
    {:else if card && session}
      {#key card.item.id}
        <PracticeQuestionView
          question={card.question}
          answering={session.answering}
          source={cardOf(card.item)?.source}
          passage={cardOf(card.item)?.passage}
          nextLabel={session.at + 1 === session.cards.length ? 'Finish' : 'Next'}
          oncheck={() => practice.checkCard()}
          onshow={() => practice.showCardAnswer()}
          onsettle={() => practice.settleCard()}
          onask={() => practice.askAboutCard()}
        >
          {#snippet actions()}
            <button class="btn btn-sm" onclick={() => void practice.editCard(card.item.id)}>
              Edit
            </button>
            <button class="btn btn-sm" onclick={() => putAway(card.item.id)}>Put away</button>
            <button class="btn btn-sm btn-ghost-danger" onclick={() => remove(card.item.id)}>
              Delete
            </button>
          {/snippet}
        </PracticeQuestionView>
      {/key}
    {:else if session}
      <section class="page-card end" aria-label="The end of the session">
        {#if session.cards.length === 0}
          <p class="count">Nothing to go over here today.</p>
        {:else}
          <p class="count">{plural(session.cards.length, 'card')}</p>
          <p class="quiet">
            {tally
              ? `You marked them ${tally}. Each comes back when it is due.`
              : 'None of them was graded.'}
          </p>
        {/if}
        <div class="choices">
          <button class="btn btn-primary" onclick={() => practice.endSession()}>Done</button>
          {#if session.cards.length > 0 && more > 0}
            <button
              class="btn btn-outline"
              onclick={() => void practice.startSession(session.topicId)}
            >
              {more >= 5 ? 'Another five' : `Another ${more}`}
            </button>
          {/if}
        </div>
      </section>
    {/if}
  </div>
</div>

{#if stuck && mending}
  <PracticeCardSheet
    item={stuck}
    topicId={stuck.topicId ?? null}
    splitting={mending === 'split'}
    onclose={() => {
      practice.problem = null
      mending = null
    }}
    ondone={(did) => {
      // Rewritten, it is dealt with; split, the store has gone on already.
      // Saved without starting it again, it is still stuck, and the choice is
      // still to be made.
      if (did === 'restarted') practice.nextCard()
    }}
  />
{/if}

<style>
  .session {
    flex: 1;
    min-height: 0;
    padding: var(--sp-4) var(--sp-5) var(--fab-clear);
  }
  .column {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    max-width: var(--measure);
    margin-inline: auto;
  }
  .meta {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-width: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .meta p {
    margin: 0;
  }
  .at {
    font-variant-numeric: tabular-nums;
  }
  .topic {
    min-width: 0;
    margin-left: auto !important;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* The one chevron there is points the other way. */
  .chevron {
    display: inline-flex;
    rotate: 180deg;
  }

  .page-card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .page-card h2,
  .page-card p {
    margin: 0;
  }
  .quiet {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
  .count {
    font-size: var(--text-lg);
    font-weight: 600;
  }
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }

  :global([data-phone]) .session {
    padding: var(--sp-3) var(--sp-3) var(--fab-clear);
  }
  :global([data-phone]) .choices :global(.btn) {
    min-height: 44px;
  }
</style>
