<script lang="ts">
  // What a case or a round of questions should be about, asked before it is
  // written, and which kind of case. In a topic it can be left to the topic; in none it has to be
  // said, as there is nothing else to go on.

  import { practice } from '../../lib/practice/practice.svelte'
  import { MODE_LABELS } from '../../lib/practice/practice'
  import type { PracticeCaseMode, PracticeTopicId } from '../../lib/types'
  import Segmented from '../ui/Segmented.svelte'
  import Sheet from '../ui/Sheet.svelte'

  let {
    kind,
    mode: asked = 'decide',
    topicId,
    onclose,
  }: {
    kind: 'case' | 'gaps'
    mode?: PracticeCaseMode
    topicId: PracticeTopicId | null
    onclose: () => void
  } = $props()

  practice.problem = null

  const WORDS = {
    decide: {
      title: 'A decision to make',
      label: 'What it should be about',
      action: 'Write the case',
    },
    talk: {
      title: 'A conversation to have',
      label: 'What it should be about',
      action: 'Write the case',
    },
    teach: { title: 'Teach it back', label: 'What you’ll explain', action: 'Set it up' },
    gaps: { title: 'Find my gaps', label: 'What to ask about', action: 'Write the questions' },
  }
  // The kind of case asked for is where the choice starts.
  // svelte-ignore state_referenced_locally
  let mode = $state(asked)
  const MODES = Object.entries(MODE_LABELS).map(([value, label]) => ({
    value: value as PracticeCaseMode,
    label,
  }))
  const words = $derived(WORDS[kind === 'gaps' ? 'gaps' : mode])

  // The sheet is made again each time it is opened, so this is read once.
  // svelte-ignore state_referenced_locally
  let topic = $state<string>(topicId ?? '')
  let about = $state('')
  let busy = $state(false)

  const chosen = $derived(practice.home?.topics.find((t) => t.topic.id === topic)?.topic ?? null)
  const needed = $derived(!topic)
  const ready = $derived(!needed || !!about.trim())

  /** So Ctrl/Cmd Enter and the foot's button can send it. */
  let form = $state<HTMLFormElement | null>(null)
  const id = $props.id()

  async function start(e: SubmitEvent) {
    e.preventDefault()
    if (busy || !ready) return
    busy = true
    // Success closes the sheet and opens what was asked for.
    const to = topic || null
    if (kind === 'gaps') await practice.findGaps(to, about.trim())
    else await practice.newCase(mode, to, about.trim())
    busy = false
  }
</script>

<Sheet
  title={words.title}
  size="medium"
  sheetClass="practice-sheet"
  {onclose}
  onsubmit={() => form?.requestSubmit()}
>
  <form {id} class="practice-form" bind:this={form} onsubmit={start}>
    {#if kind === 'case'}
      <Segmented
        type="button"
        keys
        label="Kind of case"
        value={mode}
        options={MODES}
        onchange={(to: PracticeCaseMode) => (mode = to)}
      />
    {/if}
    <label>
      <span class="field-label">{words.label}{needed ? '' : ' (optional)'}</span>
      <textarea class="field" rows="3" maxlength="1000" bind:value={about}></textarea>
    </label>
    <label>
      <span class="field-label">Topic</span>
      <select class="field" bind:value={topic}>
        <option value="">No topic</option>
        {#each practice.topics as t (t.id)}
          <option value={t.id}>{t.name}</option>
        {/each}
      </select>
    </label>
    {#if kind === 'case' && mode !== 'teach' && !chosen?.skills.length}
      <p class="hint">Without skills from a topic, Jatayu picks what to judge.</p>
    {/if}
    {#if practice.problem}<p class="error" role="alert">{practice.problem}</p>{/if}
  </form>

  {#snippet footer()}
    <span class="spacer"></span>
    <button type="button" class="btn" onclick={onclose}>Cancel</button>
    <button class="btn btn-primary" form={id} disabled={busy || !ready}>{words.action}</button>
  {/snippet}
</Sheet>

<style>
  .hint {
    margin: 0;
  }
</style>
