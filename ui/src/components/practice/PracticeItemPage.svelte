<script lang="ts">
  // The page for one case, round or set of cards, whatever stage it is at:
  // being written, ready or under way, being marked, or done. What a model is
  // still doing is said here in words, since it takes a minute or two and
  // nobody has to stay. A set draws its own stages.

  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import type { MenuItem } from '../../lib/ui/menu'
  import { phone } from '../../lib/phone/phone.svelte'
  import {
    cardOf,
    caseOf,
    gapsOf,
    gaveUp,
    importOf,
    MODE_LABELS,
    setOf,
  } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import type { TopBarAction } from '../../lib/ui/topbar'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import ActionPane from '../ui/ActionPane.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Loading from '../ui/Loading.svelte'
  import PracticeCase from './PracticeCase.svelte'
  import PracticeContentView from './PracticeContentView.svelte'
  import PracticeGaps from './PracticeGaps.svelte'
  import PracticeResult from './PracticeResult.svelte'
  import PracticeSet from './PracticeSet.svelte'

  const item = $derived(practice.item)
  const scene = $derived(caseOf(item))
  const round = $derived(gapsOf(item))
  const chapter = $derived(importOf(item))
  const card = $derived(cardOf(item))
  const set = $derived(setOf(item))
  const phase = $derived(scene?.phase ?? round?.phase ?? null)

  const title = $derived.by(() => {
    if (scene) return scene.title || 'A case'
    if (round) return 'Find my gaps'
    if (set) return set.title || 'A set of cards'
    if (chapter) return chapter.label || 'A chapter'
    return card ? 'A card' : 'Practice'
  })
  const detail = $derived(
    [scene ? MODE_LABELS[scene.mode] : round?.about, practice.topicName(item?.topicId)]
      .filter(Boolean)
      .join(' · '),
  )

  let busy = $state(false)
  /** Something done from the bar did not take, so the bar says why. */
  let failed = $state(false)
  $effect.pre(() => {
    void item?.id
    failed = false
  })

  async function run(act: () => Promise<boolean>) {
    if (busy) return
    busy = true
    failed = false
    failed = !(await act())
    busy = false
  }

  function reopen() {
    practice.problem = null
    void practice.reload()
  }

  function moves(): MenuItem[] {
    const at = item
    if (!at) return []
    // A set's cards go in the topic chosen here, or in one made for them.
    return [{ id: null, name: set ? 'A new topic' : 'No topic' }, ...practice.topics].map(
      ({ id, name }) => ({
        label: name,
        checked: (at.topicId ?? null) === id,
        run: () => run(() => practice.moveItems([at.id], id)),
      }),
    )
  }

  const again = $derived<TopBarAction | null>(
    item && scene && phase !== 'preparing' && phase !== 'ready'
      ? {
          id: 'again',
          label: 'Try it again',
          icon: 'repeat',
          disabled: busy,
          run: () => run(() => practice.tryAgain(item.id)),
        }
      : null,
  )
  const another = $derived.by<TopBarAction | null>(() => {
    if (!item) return null
    const id = item.topicId ?? null
    if (set) {
      const { about, stage } = set
      if (stage !== 'added') return null
      return {
        id: 'new',
        label: 'More like these…',
        icon: 'plus',
        run: () => (practice.sheet = { kind: 'set', topicId: id, about }),
      }
    }
    if (phase === null || phase === 'preparing') return null
    if (scene) {
      const { mode, about } = scene
      return {
        id: 'new',
        label: 'New case like this',
        icon: 'plus',
        disabled: busy,
        run: () => run(() => practice.newCase(mode, id, about)),
      }
    }
    const { about } = round!
    return {
      id: 'new',
      label: 'Another round',
      icon: 'plus',
      disabled: busy,
      run: () => run(() => practice.findGaps(id, about)),
    }
  })
  const rest = $derived<TopBarAction[]>(
    item
      ? [
          // Once a set's cards are added, they are what is moved.
          ...(set?.stage === 'added'
            ? []
            : ([
                {
                  id: 'move',
                  label: set ? 'Topic for these cards' : 'Move to a topic',
                  icon: 'folder',
                  menu: moves,
                },
              ] as const)),
          {
            id: 'delete',
            label: 'Delete',
            icon: 'trash',
            danger: true,
            disabled: busy,
            run: () => run(() => practice.deleteItems([item.id])),
          },
        ]
      : [],
  )

  const pane = $derived<ActionPaneSpec>({
    // A phone's way back is in its top bar.
    back: phone.on ? undefined : { label: 'Back', run: () => practice.back() },
    title: item ? title : undefined,
    detail: item ? detail : undefined,
    main: phase === 'done' ? again : null,
    actions: [phase === 'done' ? null : again, another, ...rest],
  })

  inTopBar(() => ({
    title,
    detail,
    back: { label: 'Back', run: () => practice.back() },
    problem: failed ? practice.problem : null,
  }))
</script>

{#snippet waiting(words: string)}
  <div class="waiting" role="status">
    <span class="spinner" aria-hidden="true"></span>
    <p>{item?.failure ?? words}</p>
  </div>
{/snippet}

{#snippet markIt(id: string)}
  <button
    type="button"
    class="btn btn-outline"
    disabled={busy}
    onclick={() => run(() => practice.markYourself(id))}
  >
    Mark it yourself
  </button>
{/snippet}

{#snippet notDone(why: string, id: string, self: boolean)}
  <section class="page-card gave-up" aria-label="It couldn’t be done">
    <p role="alert">{why}</p>
    <div class="row">
      <button
        type="button"
        class="btn btn-outline"
        disabled={busy}
        onclick={() => run(() => practice.retry(id))}
      >
        Try again
      </button>
      {#if self}{@render markIt(id)}{/if}
    </div>
    {#if failed && practice.problem}
      <p class="error" role="alert">{practice.problem}</p>
    {/if}
  </section>
{/snippet}

<div class="item-page card-page" style:--tint="var(--app-practice)">
  {#if item}
    <ActionPane spec={pane} label="Actions for this {set ? 'set' : round ? 'round' : 'case'}" />
  {/if}
  <div class="scroll body">
    <!-- A decision under way has the situation beside its questions. -->
    <div class="page-column" class:narrow={!(scene?.mode === 'decide' && phase !== 'done')}>
      {#if practice.gone}
        <EmptyState lead="This was deleted.">
          {#snippet action()}
            <button type="button" class="btn" onclick={() => practice.back()}>Go back</button>
          {/snippet}
        </EmptyState>
      {:else if !item && practice.problem}
        <EmptyState lead="Couldn’t open that.">
          {#snippet note()}{practice.problem}{/snippet}
          {#snippet action()}
            <button type="button" class="btn" onclick={reopen}>Try again</button>
          {/snippet}
        </EmptyState>
      {:else if !item}
        <Loading centred />
      {:else}
        {#if !phone.on && failed && practice.problem && !gaveUp(item)}
          <p class="error" role="alert">{practice.problem}</p>
        {/if}

        {#key item.id}
          {#if card}
            <section class="page-card">
              <PracticeContentView content={{ text: card.statement }} />
              <div class="row">
                <button
                  type="button"
                  class="btn btn-outline"
                  onclick={() => practice.editCard(item.id)}
                >
                  Edit card
                </button>
              </div>
            </section>
          {:else if set}
            {#if gaveUp(item)}
              {@render notDone(item.failure!, item.id, false)}
            {/if}
            <PracticeSet {item} {set} />
          {:else if chapter}
            {#if gaveUp(item)}
              {@render notDone(item.failure!, item.id, false)}
            {:else}
              {@render waiting(
                'Reading the chapter. You can leave. Jatayu will notify you when it’s ready.',
              )}
            {/if}
          {:else if phase === 'preparing'}
            {#if gaveUp(item)}
              {@render notDone(item.failure!, item.id, false)}
            {:else}
              {@render waiting(
                `Writing your ${scene ? 'case' : 'questions'}. This takes a minute or two. ` +
                  'You can leave. Jatayu will notify you when it’s ready.',
              )}
            {/if}
          {:else if phase === 'marking'}
            {#if gaveUp(item)}
              {@render notDone(item.failure!, item.id, true)}
            {:else}
              {@render waiting(
                'Marking your case. This takes a minute or two. You can leave. ' +
                  'Jatayu will notify you when it’s ready.',
              )}
              <!-- Held up, by a limit say: nobody has to wait for that. -->
              {#if item.failure}
                <div class="row">{@render markIt(item.id)}</div>
              {/if}
            {/if}
          {:else}
            <!-- Something extra, a picture say, was given up on; the rest
                 can be used as it is. -->
            {#if gaveUp(item)}
              {@render notDone(item.failure!, item.id, false)}
            {/if}
            {#if round}
              <PracticeGaps {item} />
            {:else if phase === 'done'}
              <PracticeResult {item} />
            {:else}
              <PracticeCase {item} />
            {/if}
          {/if}
        {/key}
      {/if}
    </div>
  </div>
</div>

<style>
  .item-page {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    height: 100%;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  p {
    margin: 0;
  }
  .waiting {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    max-width: var(--measure);
    padding: var(--sp-6) 0;
    color: var(--fg-muted);
    line-height: var(--leading-normal);
  }
  .waiting .spinner {
    margin-top: 4px;
  }
  .gave-up {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
  }
</style>
