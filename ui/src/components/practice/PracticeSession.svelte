<script lang="ts">
  // A session: a few cards, one at a time, over the whole page.
  //
  // The session itself lives in the store, so leaving in the middle -- back,
  // or another app -- comes back to the same card with the same words in the
  // box. This draws where it has got to: a card being asked, the card that
  // has just been missed once too often, or the end.

  import { plural } from '../../lib/format'
  import { phone } from '../../lib/phone/phone.svelte'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import { GRADES, cardOf } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import ActionPane from '../ui/ActionPane.svelte'
  import PracticeCardSheet from './PracticeCardSheet.svelte'
  import PracticeContentView from './PracticeContentView.svelte'
  import PracticeQuestionView from './PracticeQuestionView.svelte'

  const session = $derived(practice.session)
  const card = $derived(practice.sessionCard)
  const stuck = $derived(session?.stuck ?? null)
  const topic = $derived(card?.topic ?? practice.topicName(session?.topicId))

  const backLabel = $derived(practice.depth > 1 ? 'Back to the topic' : 'Back to Practice')

  const asked = $derived(!stuck && card && session ? card : null)
  const progress = $derived(
    card && session ? `${session.at + 1} of ${session.cards.length}` : undefined,
  )

  inTopBar(() => ({
    title: topic || 'Practice',
    detail: progress,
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

  // The same row as over a topic or a case. A phone's way back and title are in
  // its top bar, so there it holds only what can be done with the card.
  const pane = $derived<ActionPaneSpec>({
    back: phone.on ? undefined : { label: backLabel, run: () => practice.back() },
    title: topic || 'Practice',
    detail: progress,
    actions: asked
      ? [
          {
            id: 'edit',
            label: 'Edit',
            icon: 'pencil',
            run: () => void practice.editCard(asked.item.id),
          },
          { id: 'archive', label: 'Put away', icon: 'archive', run: () => putAway(asked.item.id) },
          {
            id: 'delete',
            label: 'Delete',
            icon: 'trash',
            danger: true,
            run: () => remove(asked.item.id),
          },
        ]
      : [],
  })
</script>

<div class="session-page">
  <!-- The row above says where this has got to; this says it aloud. Outside
       the column, which would stretch it past a phone’s edge. -->
  <p class="sr-only" role="status">{progress}</p>
  {#if !phone.on || asked}
    <ActionPane spec={pane} label="Actions for this card" />
  {/if}
  <div class="scroll session">
    <div class="page-column narrow">
      <!-- With a card on the screen, it is said under the card. -->
      {#if practice.problem && !practice.sheet && !mending && (stuck || !card)}
        <p class="error" role="alert">{practice.problem}</p>
      {/if}

      {#if stuck}
        <section class="page-card" aria-label="A stuck card">
          <h2 class="eyebrow">Missed four times in a row</h2>
          <PracticeContentView content={{ text: cardOf(stuck)?.statement ?? '' }} />
          <p class="quiet">
            Jatayu won’t ask it for now. A card you keep missing usually asks too much at once.
            Rewrite it, or split it.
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
          />
        {/key}
      {:else if session}
        <section class="page-card end" aria-label="The end of the session">
          {#if session.cards.length === 0}
            <p class="count">Nothing due here today.</p>
          {:else}
            <p class="count">{plural(session.cards.length, 'card')}</p>
            <p class="quiet">
              {tally
                ? `You marked them ${tally}. Each comes back when it’s due.`
                : 'No cards graded.'}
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
  .session-page {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .session {
    flex: 1;
    min-height: 0;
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

  :global([data-phone]) .choices :global(.btn) {
    min-height: 44px;
  }
</style>
