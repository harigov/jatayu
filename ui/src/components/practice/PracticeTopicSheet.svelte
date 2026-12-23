<script lang="ts">
  // A topic, made or changed: its name, what good looks like, what its cases
  // are judged on, and the goal or area it is for. A new one can start from a
  // suggestion, every word of which is the person's to change.

  import { STARTER_TOPICS, type StarterTopic } from '../../lib/practice'
  import { practice } from '../../lib/practice.svelte'
  import { purpose as purposes } from '../../lib/purpose.svelte'
  import type { PracticeTopic, Purpose } from '../../lib/types'
  import PurposeField from '../PurposeField.svelte'
  import Sheet from '../Sheet.svelte'

  /** The most a case is judged on, as the core has it. */
  const MOST = 8

  let { topic, onclose }: { topic: PracticeTopic | null; onclose: () => void } = $props()

  practice.problem = null
  // So a purpose already set can be named before the picker is opened.
  void purposes.load()

  // The sheet is made again for each topic, so these are read once.
  // svelte-ignore state_referenced_locally
  let name = $state(topic?.name ?? '')
  // svelte-ignore state_referenced_locally
  let aim = $state(topic?.aim ?? '')
  // svelte-ignore state_referenced_locally
  let skills = $state([...(topic?.skills ?? [])])
  // svelte-ignore state_referenced_locally
  let purpose = $state.raw<Purpose | null>(topic?.purpose ?? null)
  let busy = $state(false)

  function use(starter: StarterTopic) {
    name = starter.name
    aim = starter.aim
    skills = [...starter.skills]
  }

  async function save(e: SubmitEvent) {
    e.preventDefault()
    if (busy || !name.trim()) return
    busy = true
    const written = {
      name: name.trim(),
      aim: aim.trim(),
      skills: skills.map((s) => s.trim()).filter(Boolean),
    }
    let saved: PracticeTopic | null
    if (topic) {
      // The topic as it is now: notes may have been added since this opened.
      const current = practice.topics.find((t) => t.id === topic.id) ?? topic
      saved = await practice.saveTopic({ ...current, ...written, purpose })
    } else {
      const made = await practice.newTopic(written)
      saved = made && (await practice.saveTopic({ ...made, purpose }))
    }
    busy = false
    if (!saved) return
    onclose()
    if (!topic) practice.openTopic(saved.id)
  }
</script>

<Sheet label={topic ? 'Edit topic' : 'New topic'} {onclose} sheetClass="wide practice-sheet" fit>
  <div class="sheet-scroll">
    <form class="practice-form" onsubmit={save}>
      <h2>{topic ? 'Edit topic' : 'New topic'}</h2>

      {#if !topic}
        <div class="starters" role="group" aria-label="Start from">
          {#each STARTER_TOPICS as starter (starter.name)}
            <button
              type="button"
              class="chip"
              class:on={name === starter.name}
              aria-pressed={name === starter.name}
              onclick={() => use(starter)}
            >
              {starter.name}
            </button>
          {/each}
        </div>
      {/if}

      <label>
        <span class="field-label">Name</span>
        <input class="field" maxlength="60" autocomplete="off" bind:value={name} />
      </label>
      <label>
        <span class="field-label">What good looks like</span>
        <textarea class="field" rows="3" maxlength="1000" bind:value={aim}></textarea>
      </label>

      <fieldset>
        <legend class="field-label">What its cases are judged on</legend>
        {#each skills as _, i (i)}
          <div class="skill">
            <input
              class="field"
              maxlength="90"
              aria-label="Skill {i + 1}"
              autocomplete="off"
              bind:value={skills[i]}
            />
            <button
              type="button"
              class="btn btn-sm"
              aria-label="Remove skill {i + 1}"
              onclick={() => skills.splice(i, 1)}
            >
              Remove
            </button>
          </div>
        {/each}
        {#if skills.length < MOST}
          <button type="button" class="btn btn-sm add" onclick={() => skills.push('')}>
            Add a skill
          </button>
        {/if}
      </fieldset>

      <div class="purpose">
        <span class="field-label">For</span>
        <PurposeField value={purpose} onchange={(next: Purpose | null) => (purpose = next)} />
      </div>

      {#if practice.problem}<p class="error" role="alert">{practice.problem}</p>{/if}
      <div class="sheet-row">
        <button type="button" class="btn" onclick={onclose}>Cancel</button>
        <button class="btn btn-primary" disabled={busy || !name.trim()}>
          {topic ? 'Save' : 'Create'}
        </button>
      </div>
    </form>
  </div>
</Sheet>

<style>
  .starters {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .chip {
    min-height: 30px;
    padding: 0 var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .chip.on {
    background: color-mix(in oklab, var(--accent) 16%, transparent);
    border-color: var(--accent);
    color: var(--fg);
  }
  fieldset {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  legend {
    padding: 0;
    margin-bottom: var(--sp-1);
  }
  .skill {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .add {
    align-self: flex-start;
  }
  /* The picker opens in the flow of the form: floating, it would be cut off
     by the sheet's own scrolling. */
  .purpose :global(.purposefield .pop) {
    position: static;
  }
  :global(:root:not([data-phone])) .purpose :global(.purposefield .pop) {
    width: fit-content;
  }
  :global([data-phone]) .chip {
    min-height: 40px;
  }
</style>
