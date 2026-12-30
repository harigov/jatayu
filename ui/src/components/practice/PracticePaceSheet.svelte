<script lang="ts">
  // A topic's daily pace, changed from the line that says it.

  import { DECK_PACE } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import type { PracticeTopic } from '../../lib/types'
  import Sheet from '../ui/Sheet.svelte'
  import PracticePaceFields from './PracticePaceFields.svelte'

  let { topic, onclose }: { topic: PracticeTopic; onclose: () => void } = $props()

  practice.problem = null

  // The sheet is made again for each topic, so this is read once.
  // svelte-ignore state_referenced_locally
  let pace = $state.raw(topic.pace ?? null)
  let busy = $state(false)

  const unasked = $derived(
    practice.home?.topics.find((t) => t.topic.id === topic.id)?.counts.unasked ?? 0,
  )

  async function save() {
    if (busy) return
    busy = true
    // The topic as it is now: notes may have been added since this opened.
    const current = practice.topics.find((t) => t.id === topic.id) ?? topic
    const saved = await practice.saveTopic({ ...current, pace })
    busy = false
    if (saved) onclose()
  }
</script>

<Sheet title="Daily pace" size="small" sheetClass="practice-sheet" {onclose} onsubmit={save}>
  <PracticePaceFields bind:pace cards={unasked} suggested={DECK_PACE} />
  {#if practice.problem}<p class="error" role="alert">{practice.problem}</p>{/if}

  {#snippet footer()}
    <span class="spacer"></span>
    <button type="button" class="btn" onclick={onclose}>Cancel</button>
    <button type="button" class="btn btn-primary" disabled={busy} onclick={save}>Save</button>
  {/snippet}
</Sheet>
