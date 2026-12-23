<script lang="ts">
  // What a case or a round of questions should be about, asked before it is
  // written. In a topic it can be left to the topic; in none it has to be
  // said, as there is nothing else to go on.

  import { practice } from '../../lib/practice.svelte'
  import type { PracticeCaseMode, PracticeTopicId } from '../../lib/types'
  import Sheet from '../Sheet.svelte'

  let {
    kind,
    mode = 'decide',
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
    teach: { title: 'Teach it back', label: 'What you will explain', action: 'Set it up' },
    gaps: { title: 'Find my gaps', label: 'What to ask about', action: 'Write the questions' },
  }
  const words = $derived(WORDS[kind === 'gaps' ? 'gaps' : mode])

  // The sheet is made again each time it is opened, so this is read once.
  // svelte-ignore state_referenced_locally
  let topic = $state<string>(topicId ?? '')
  let about = $state('')
  let busy = $state(false)

  const chosen = $derived(practice.home?.topics.find((t) => t.topic.id === topic)?.topic ?? null)
  const needed = $derived(!topic)
  const ready = $derived(!needed || !!about.trim())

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

<Sheet label={words.title} {onclose} sheetClass="wide practice-sheet" fit>
  <div class="sheet-scroll">
    <form class="practice-form" onsubmit={start}>
      <h2>{words.title}</h2>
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
        <p class="hint">The case chooses what will be judged, as no topic here lists it.</p>
      {/if}
      {#if practice.problem}<p class="error" role="alert">{practice.problem}</p>{/if}
      <div class="sheet-row">
        <button type="button" class="btn" onclick={onclose}>Cancel</button>
        <button class="btn btn-primary" disabled={busy || !ready}>{words.action}</button>
      </div>
    </form>
  </div>
</Sheet>

<style>
  .hint {
    margin: 0;
  }
</style>
