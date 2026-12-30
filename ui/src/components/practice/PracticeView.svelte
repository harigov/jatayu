<script lang="ts">
  // Practice. Its sidebar (`PracticeNav`) lists the first page and the topics;
  // what is drawn here is the page `practice.place` names (the first page, a
  // topic, a session, or a case, round or set) and the sheet `practice.sheet`
  // names. The sheets are all drawn here so that any page can ask for one.

  import { closesOnBack } from '../../lib/phone/phone.svelte'
  import { practice } from '../../lib/practice/practice.svelte'
  import PracticeCardSheet from './PracticeCardSheet.svelte'
  import PracticeImportSheet from './PracticeImportSheet.svelte'
  import PracticeItemPage from './PracticeItemPage.svelte'
  import PracticeOverview from './PracticeOverview.svelte'
  import PracticePaceSheet from './PracticePaceSheet.svelte'
  import PracticeSession from './PracticeSession.svelte'
  import PracticeSetSheet from './PracticeSetSheet.svelte'
  import PracticeStartSheet from './PracticeStartSheet.svelte'
  import PracticeTopicPage from './PracticeTopicPage.svelte'
  import PracticeTopicSheet from './PracticeTopicSheet.svelte'

  void practice.start()

  // A phone's back button goes up one page, twice from a page opened over a
  // topic. The second is a step: the same page shows what was under it.
  closesOnBack(
    () => practice.depth > 0,
    () => practice.back(),
  )
  closesOnBack(
    () => practice.depth > 1,
    () => practice.back(),
    { step: true },
  )

  function closeSheet() {
    practice.problem = null
    practice.closeSheet()
  }
</script>

<div class="practice card-page column-page" style:--tint="var(--app-practice)">
  {#if practice.place.at === 'home'}
    <PracticeOverview />
  {:else if practice.place.at === 'topic'}
    {#key practice.place.id}
      <PracticeTopicPage />
    {/key}
  {:else if practice.place.at === 'session'}
    <PracticeSession />
  {:else}
    {#key practice.place.id}
      <PracticeItemPage />
    {/key}
  {/if}
</div>

{#if practice.sheet}
  {@const sheet = practice.sheet}
  {#key sheet}
    {#if sheet.kind === 'card'}
      <PracticeCardSheet item={sheet.item} topicId={sheet.topicId} onclose={closeSheet} />
    {:else if sheet.kind === 'topic'}
      <PracticeTopicSheet topic={sheet.topic} onclose={closeSheet} />
    {:else if sheet.kind === 'case'}
      <PracticeStartSheet
        kind="case"
        mode={sheet.mode}
        topicId={sheet.topicId}
        onclose={closeSheet}
      />
    {:else if sheet.kind === 'gaps'}
      <PracticeStartSheet kind="gaps" topicId={sheet.topicId} onclose={closeSheet} />
    {:else if sheet.kind === 'set'}
      <PracticeSetSheet topicId={sheet.topicId} about={sheet.about} onclose={closeSheet} />
    {:else if sheet.kind === 'pace'}
      <PracticePaceSheet topic={sheet.topic} onclose={closeSheet} />
    {:else}
      <PracticeImportSheet topicId={sheet.topicId} fileId={sheet.fileId} onclose={closeSheet} />
    {/if}
  {/key}
{/if}

<style>
  .practice {
    /* A stated height, not a stretched one: see `.shell-stage` in app.css. */
    height: 100%;
    display: flex;
    flex: 1;
    min-width: 0;
    flex-direction: column;
  }

  /* What Practice's sheets share. `Sheet` draws the frame and carries no
     styles for what is inside, so the forms are dressed once here. */
  :global(.practice-sheet .practice-form) {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  :global(.practice-sheet .practice-form label:not(.check-row)) {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  :global(.practice-sheet .practice-form .field) {
    width: 100%;
  }
  :global(.practice-sheet .practice-form textarea) {
    resize: vertical;
  }
  :global(.practice-sheet .practice-form .seg-group) {
    white-space: nowrap;
  }
  :global([data-phone] .practice-sheet .practice-form .seg-group) {
    width: 100%;
  }
</style>
