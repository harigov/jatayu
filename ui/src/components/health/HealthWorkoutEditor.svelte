<script lang="ts">
  // A saved workout, edited: its name and each exercise's numbers, with how
  // long to rest between sets and what goes on after a day when every rep was
  // made. Left blank, those two are the usual rest and the usual jump.

  import { health } from '../../lib/health/health.svelte'
  import type { RoutineItem, TrainingRoutine } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Sheet from '../ui/Sheet.svelte'

  let { routine, onclose }: { routine: TrainingRoutine; onclose: () => void } = $props()

  // A copy, taken once: what is typed is kept only by Save.
  // svelte-ignore state_referenced_locally
  let draft = $state($state.snapshot(routine))
  let busy = $state(false)

  const unit = $derived(health.displayUnit('weight') || 'kg')
  const usualRest = $derived(health.settings?.training?.restSeconds ?? 90)
  const ready = $derived(draft.name.trim() !== '' && draft.items.some((i) => i.name.trim() !== ''))

  /** What was typed, or nothing for an empty or unusable field. */
  function numberFrom(raw: string): number | null {
    const text = raw.trim().replace(',', '.')
    const n = Number(text)
    return text !== '' && Number.isFinite(n) && n >= 0 ? n : null
  }

  function whole(raw: string): number | null {
    const n = numberFrom(raw)
    return n === null ? null : Math.round(n)
  }

  function kg(raw: string): number | null {
    const n = numberFrom(raw)
    return n === null ? null : health.weightKg(n)
  }

  const shownWeight = (value: number | null | undefined) =>
    value == null ? '' : String(health.toDisplay('weight', value))

  function rename(item: RoutineItem, name: string) {
    // Another name is another exercise, which saving looks up afresh.
    item.name = name
    item.exercise = ''
  }

  async function save() {
    if (busy || !ready) return
    busy = true
    const items = draft.items.filter((i) => i.name.trim() !== '')
    const saved = await health.saveRoutine({ ...draft, items })
    busy = false
    if (saved) onclose()
  }
</script>

<Sheet
  title="Saved workout"
  size="medium"
  scrimCloses={false}
  {onclose}
  onsubmit={() => {
    // A field kept on leaving it is left first, as a press on Save would.
    ;(document.activeElement as HTMLElement | null)?.blur()
    void save()
  }}
>
  <label class="one">
    <span class="field-label">Name</span>
    <input class="field" bind:value={draft.name} autocomplete="off" />
  </label>

  {#each draft.items as item, i (i)}
    <fieldset class="exercise">
      <div class="head">
        <input
          class="field"
          aria-label="Exercise"
          placeholder="Exercise"
          autocomplete="off"
          value={item.name}
          onchange={(e) => rename(item, e.currentTarget.value)}
        />
        <IconButton
          icon="close"
          size="small"
          label="Remove {item.name || 'this exercise'}"
          onclick={() => draft.items.splice(i, 1)}
        />
      </div>
      <div class="numbers">
        <label>
          <span class="field-label">Sets</span>
          <input
            class="field"
            inputmode="numeric"
            value={item.sets}
            onchange={(e) => (item.sets = Math.max(1, whole(e.currentTarget.value) ?? 1))}
          />
        </label>
        {#if item.seconds != null}
          <label>
            <span class="field-label">Seconds</span>
            <input
              class="field"
              inputmode="numeric"
              value={item.seconds}
              onchange={(e) => (item.seconds = whole(e.currentTarget.value))}
            />
          </label>
        {:else}
          <label>
            <span class="field-label">Reps</span>
            <input
              class="field"
              inputmode="numeric"
              value={item.reps ?? ''}
              onchange={(e) => (item.reps = whole(e.currentTarget.value))}
            />
          </label>
          <label>
            <span class="field-label">Weight ({unit})</span>
            <input
              class="field"
              inputmode="decimal"
              value={shownWeight(item.weightKg)}
              onchange={(e) => (item.weightKg = kg(e.currentTarget.value))}
            />
          </label>
        {/if}
        <label>
          <span class="field-label">Rest (s)</span>
          <input
            class="field"
            inputmode="numeric"
            placeholder={String(usualRest)}
            value={item.restSeconds ?? ''}
            onchange={(e) => (item.restSeconds = whole(e.currentTarget.value))}
          />
        </label>
        {#if item.seconds == null}
          <label>
            <span class="field-label">Goes up by ({unit})</span>
            <input
              class="field"
              inputmode="decimal"
              placeholder="Usual"
              value={shownWeight(item.stepKg)}
              onchange={(e) => (item.stepKg = kg(e.currentTarget.value))}
            />
          </label>
        {/if}
      </div>
    </fieldset>
  {/each}

  <button
    class="btn btn-outline btn-sm"
    onclick={() => draft.items.push({ exercise: '', name: '', sets: 3, reps: 5 })}
  >
    <Icon name="plus" size={13} /> Add exercise
  </button>

  {#snippet footer()}
    <span class="spacer"></span>
    <button class="btn" onclick={onclose}>Cancel</button>
    <button class="btn btn-primary" disabled={busy || !ready} onclick={() => void save()}>
      Save
    </button>
  {/snippet}
</Sheet>

<style>
  .one {
    display: block;
    margin-bottom: var(--sp-3);
  }
  .exercise {
    margin: 0 0 var(--sp-3);
    padding: var(--sp-3) 0 0;
    border: none;
    border-top: 1px solid var(--border);
  }
  .head {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin-bottom: var(--sp-2);
  }
  .numbers {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(7rem, 1fr));
    gap: var(--sp-2);
  }
  label {
    min-width: 0;
  }
</style>
