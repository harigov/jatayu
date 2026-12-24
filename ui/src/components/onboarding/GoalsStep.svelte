<script lang="ts">
  // What matters now, in the person's own words: up to three lines. The first
  // is this month's priority and each is a goal, filed under the area its
  // words point at (`areaFor`), so the first brief has something to be about.
  import { errorMessage } from '../../lib/errors'
  import { MATTERS } from '../../lib/onboarding/first-run'
  import { composeDraft, priorityLines } from '../../lib/onboarding/interview'
  import { onboarding, type StepProps } from '../../lib/onboarding/onboarding.svelte'
  import { focusOnMount } from '../../lib/ui/focus'
  import { applyDraft } from '../interview/apply'
  import Stage from './Stage.svelte'

  let { done, skip, onback, at, of }: StepProps = $props()

  const EXAMPLES = [
    'Run a half marathon in May',
    'Launch the new site',
    'See my parents more often',
  ]
  const before = priorityLines(onboarding.answers.priorities)
  let lines = $state(Array.from({ length: MATTERS }, (_, i) => before[i] ?? ''))
  let busy = $state(false)
  let error = $state<string | null>(null)
  const some = $derived(lines.some((l) => l.trim()))

  async function next() {
    busy = true
    error = null
    try {
      const kept = lines.map((l) => l.trim()).filter(Boolean)
      // Back here a second time, what was said the first is already a goal.
      const fresh = kept.filter((l) => !before.includes(l))
      if (fresh.length === 0) return await done()
      const answers = { ...onboarding.answers, priorities: fresh.join('\n') }
      const draft = composeDraft(answers)
      const made = await applyDraft(draft, answers, {
        soul: false,
        about: false,
        month: before.length === 0,
        goals: draft.goals.map(() => true),
        habits: [],
        family: [],
        interests: false,
        brief: false,
      })
      const lost = made.find((m) => !m.ok)
      if (lost) {
        error = lost.note
        return
      }
      await onboarding.saveAnswers({ ...answers, priorities: kept.join('\n') })
      await done()
    } catch (e) {
      error = errorMessage(e)
    } finally {
      busy = false
    }
  }
</script>

<Stage
  mark={{ app: 'target', tint: 'var(--app-todo)' }}
  title="What matters to you right now?"
  line="Jatayu keeps these in view when it helps you plan. One is plenty."
  {onback}
  {at}
  {of}
  {error}
  next={{ label: 'Continue', run: next, disabled: !some, busy }}
  later={{ label: 'Not now', run: skip }}
>
  <div class="lines">
    {#each lines as _, i (i)}
      {#if i === 0}
        <input
          class="field"
          data-first
          aria-label="What matters most"
          placeholder={EXAMPLES[i]}
          maxlength="200"
          bind:value={lines[i]}
          use:focusOnMount
        />
      {:else}
        <input
          class="field"
          aria-label="And another"
          placeholder={EXAMPLES[i]}
          maxlength="200"
          bind:value={lines[i]}
        />
      {/if}
    {/each}
  </div>
  {#snippet under()}Each becomes a goal in Tasks, where you can change it or give it a plan.{/snippet}
</Stage>

<style>
  .lines {
    display: grid;
    gap: var(--sp-3);
  }
</style>
