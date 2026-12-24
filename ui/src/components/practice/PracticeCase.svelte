<script lang="ts">
  // A case that is ready or under way. A decision is asked about before it is
  // made: the situation and what has been learned on one side, the questions
  // and answers on the other, and the answer given when the person is ready.
  // A conversation and a lesson are simply had, and ended when they are done.

  import { tick, untrack } from 'svelte'
  import { caseOf } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import { closesOnBack } from '../../lib/phone/phone.svelte'
  import type { PracticeItem } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import PracticeAnswerBox from './PracticeAnswerBox.svelte'
  import PracticeContentView from './PracticeContentView.svelte'
  import PracticeTurns from './PracticeTurns.svelte'

  let { item }: { item: PracticeItem } = $props()

  const scene = $derived(caseOf(item)!)
  const decide = $derived(scene.mode === 'decide')
  const them = $derived(scene.counterpart?.name || (decide ? 'The file' : 'Them'))
  const facts = $derived(scene.facts ?? [])
  const learned = $derived(facts.filter((f) => f.revealed))
  const sending = $derived(practice.sending)

  const sayKey = $derived(`${item.id}:say`)
  const answerKey = $derived(`${item.id}:answer`)
  const draft = $derived(practice.drafts[sayKey] ?? '')
  const answer = $derived(practice.drafts[answerKey] ?? '')

  // Two panes where there is room for them, one column where there is not.
  // Measured here, the page's own width, not the window's.
  let width = $state(0)
  const wide = $derived(decide && width >= 760)
  // Open until the questions begin, so that they are not pushed off a phone.
  let folded = $state(untrack(() => caseOf(item)!.turns.length > 0))

  let answering = $state(untrack(() => !!practice.drafts[`${item.id}:answer`]))
  let finishing = $state(false)
  let failed = $state<'say' | 'finish' | null>(null)
  closesOnBack(
    () => answering,
    () => (answering = false),
    { step: true },
  )

  async function say() {
    const key = sayKey
    const text = draft.trim()
    if (!text || sending !== null) return
    failed = null
    if (await practice.say(item.id, text)) delete practice.drafts[key]
    else failed = 'say'
  }

  async function finish() {
    const key = answerKey
    const text = decide ? answer.trim() : ''
    if (finishing || sending !== null || (decide && !text)) return
    failed = null
    finishing = true
    if (await practice.finishCase(item.id, text)) delete practice.drafts[key]
    else failed = 'finish'
    finishing = false
  }

  // What has just been said is brought into view, with the box and the buttons
  // under it. Opening a case is left at the top, where the situation is.
  let foot = $state<HTMLElement | null>(null)
  const showFoot = () => void tick().then(() => foot?.scrollIntoView({ block: 'nearest' }))
  let seen = untrack(() => caseOf(item)!.turns.length)
  $effect(() => {
    const count = scene.turns.length + (sending === null ? 0 : 1)
    const more = count > seen
    seen = count
    if (more) showFoot()
  })
</script>

<div class="case" class:wide bind:clientWidth={width}>
  <section class="page-card about" aria-label="The situation">
    {#if decide && !wide}
      <button
        type="button"
        class="fold"
        class:open={!folded}
        aria-expanded={!folded}
        onclick={() => (folded = !folded)}
      >
        <Icon name="chevron" size={14} />
        The situation
        {#if folded && learned.length > 0}
          <span class="hint">{learned.length} learned</span>
        {/if}
      </button>
    {/if}
    {#if wide || !decide || !folded}
      {#if scene.role}
        <p class="role">{scene.role}</p>
      {/if}
      <PracticeContentView content={scene.brief} />
      {#if scene.counterpart}
        <p class="role">
          {scene.mode === 'teach' ? 'Explain this to' : 'You are talking to'}
          <b>{scene.counterpart.name}</b>. {scene.counterpart.who}
        </p>
      {/if}
      {#if decide}
        <h2 class="eyebrow">What you have learned</h2>
        {#if learned.length === 0}
          <p class="hint">Nothing yet. Ask for what you need to know before you decide.</p>
        {:else}
          <ul class="learned">
            {#each learned as fact, i (i)}
              <li><PracticeContentView content={fact.body} compact /></li>
            {/each}
          </ul>
        {/if}
      {/if}
    {/if}
  </section>

  <div class="talk">
    <PracticeTurns turns={scene.turns} {them} {facts} pending={sending} />

    {#if answering}
      <p class="hint">Say what you would do, why, and what would change your mind.</p>
      <PracticeAnswerBox
        bind:value={() => answer, (v: string) => (practice.drafts[answerKey] = v)}
        label="Your answer"
        placeholder="What you would do…"
        rows={6}
        disabled={finishing}
        autofocus
        onsubmit={finish}
      />
      <div class="row">
        <button
          type="button"
          class="btn btn-primary"
          disabled={finishing || sending !== null || !answer.trim()}
          onclick={finish}
        >
          Send for marking
        </button>
        <button
          type="button"
          class="btn btn-outline"
          disabled={finishing}
          onclick={() => (answering = false)}
        >
          Keep asking
        </button>
      </div>
    {:else}
      {#if !decide && scene.turns.length === 0 && sending === null}
        <p class="hint">
          {scene.mode === 'teach' ? 'Start explaining when you are ready.' : 'You speak first.'}
        </p>
      {/if}
      <PracticeAnswerBox
        bind:value={
          () => (sending === null ? draft : ''), (v: string) => (practice.drafts[sayKey] = v)
        }
        label={decide ? 'Ask about the situation' : 'Your reply'}
        placeholder={decide ? 'Ask…' : 'Reply…'}
        rows={2}
        disabled={sending !== null || finishing}
        sendOnEnter
        onsubmit={say}
      />
      <div class="row">
        <button
          type="button"
          class="btn btn-primary"
          disabled={sending !== null || finishing || !draft.trim()}
          onclick={say}
        >
          {decide ? 'Ask' : 'Send'}
        </button>
        <span class="spacer"></span>
        {#if decide}
          <button
            type="button"
            class="btn btn-outline"
            onclick={() => {
              failed = null
              answering = true
              showFoot()
            }}
          >
            Give my answer
          </button>
        {:else}
          <button
            type="button"
            class="btn btn-outline"
            disabled={scene.turns.length === 0 || sending !== null || finishing}
            onclick={finish}
          >
            End and mark
          </button>
        {/if}
      </div>
    {/if}
    {#if failed && practice.problem}
      <p class="error" role="alert">{practice.problem}</p>
    {/if}
    <div class="foot" bind:this={foot}></div>
  </div>
</div>

<style>
  .case {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    min-width: 0;
  }
  .case.wide {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 3fr);
    align-items: start;
  }
  .about,
  .talk {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  /* The situation stays beside a long run of questions. */
  .wide .about {
    position: sticky;
    top: 0;
    max-height: calc(100vh - 180px);
    overflow-y: auto;
  }
  h2,
  p {
    margin: 0;
  }
  h2 {
    margin-top: var(--sp-2);
  }
  .role {
    line-height: var(--leading-normal);
    overflow-wrap: anywhere;
  }
  .fold {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-height: 40px;
    font-weight: 600;
    text-align: left;
  }
  .fold.open :global(svg) {
    transform: rotate(90deg);
  }
  .learned {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin: 0;
    padding-left: 1.25em;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .spacer {
    flex: 1;
  }
  /* Scrolled to, so it stops clear of what floats over the page's foot. */
  .foot {
    scroll-margin-bottom: var(--fab-clear);
  }
</style>
