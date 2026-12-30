<script lang="ts">
  // A topic, made or changed: its name, what good looks like, what its cases
  // are judged on, how its cards are answered, and the goal or area it is for. A new one can start from a
  // suggestion, every word of which is the person's to change.

  import { STARTER_TOPICS, type StarterTopic } from '../../lib/practice/practice'
  import { practice } from '../../lib/practice/practice.svelte'
  import { purpose as purposes } from '../../lib/goals/purpose.svelte'
  import type { PracticeTopic, Purpose } from '../../lib/types'
  import IconButton from '../ui/IconButton.svelte'
  import InfoTip from '../ui/InfoTip.svelte'
  import PurposeField from '../goals/PurposeField.svelte'
  import Segmented from '../ui/Segmented.svelte'
  import Sheet from '../ui/Sheet.svelte'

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
  // svelte-ignore state_referenced_locally
  let flip = $state(topic?.flip ?? false)
  // svelte-ignore state_referenced_locally
  let spelling = $state(topic?.spelling ?? false)
  let busy = $state(false)

  function use(starter: StarterTopic) {
    name = starter.name
    aim = starter.aim
    skills = [...starter.skills]
  }

  /** So Ctrl/Cmd Enter and the foot's button can send it. */
  let form = $state<HTMLFormElement | null>(null)
  const id = $props.id()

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
      saved = await practice.saveTopic({ ...current, ...written, purpose, flip, spelling })
    } else {
      const made = await practice.newTopic(written)
      saved = made && (await practice.saveTopic({ ...made, purpose, flip, spelling }))
    }
    busy = false
    if (!saved) return
    onclose()
    if (!topic) practice.openTopic(saved.id)
  }
</script>

<Sheet
  title={topic ? 'Edit topic' : 'New topic'}
  size="medium"
  sheetClass="practice-sheet spills"
  {onclose}
  onsubmit={() => form?.requestSubmit()}
>
  <form {id} class="practice-form" bind:this={form} onsubmit={save}>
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
      <span class="field-label"
        >What good looks like
        <InfoTip
          label="What good looks like"
          text="Jatayu writes and judges questions with this in mind."
        /></span
      >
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
          <IconButton
            icon="close"
            label="Remove skill {i + 1}"
            size="small"
            onclick={() => skills.splice(i, 1)}
          />
        </div>
      {/each}
      {#if skills.length < MOST}
        <button type="button" class="btn btn-sm add" onclick={() => skills.push('')}>
          Add a skill
        </button>
      {/if}
    </fieldset>

    <div class="answered">
      <span class="field-label" id="{id}-how">How you answer</span>
      <Segmented
        labelledby="{id}-how"
        type="button"
        value={flip}
        options={[
          { value: false, label: 'Say or type it' },
          { value: true, label: 'Think, then turn it over' },
        ]}
        onchange={(next: boolean) => (flip = next)}
      />
    </div>
    {#if !flip}
      <label class="check-row">
        <input type="checkbox" bind:checked={spelling} />
        <span>
          <b>Spelling counts</b>
          <small>A misspelled word or a missing accent is marked against an answer.</small>
        </span>
      </label>
    {/if}

    <div class="purpose">
      <span class="field-label">For</span>
      <PurposeField value={purpose} onchange={(next: Purpose | null) => (purpose = next)} />
    </div>

    {#if practice.problem}<p class="error" role="alert">{practice.problem}</p>{/if}
  </form>

  {#snippet footer()}
    <span class="spacer"></span>
    <button type="button" class="btn" onclick={onclose}>Cancel</button>
    <button class="btn btn-primary" form={id} disabled={busy || !name.trim()}>
      {topic ? 'Save' : 'Create'}
    </button>
  {/snippet}
</Sheet>

<style>
  .starters {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .chip {
    height: var(--ctl-sm);
    padding: 0 var(--sp-3);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .chip:hover {
    color: var(--fg);
  }
  .chip.on {
    background: var(--bg-active);
    color: var(--fg);
    font-weight: 500;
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
  .answered {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-1);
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
    height: 40px;
  }
</style>
