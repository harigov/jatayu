<script lang="ts">
  // A saved workout, edited: its name and each exercise's numbers, with how
  // long to rest between sets and what goes on after a day when every rep was
  // made. Left blank, those two are the usual rest and the usual jump. A timed
  // exercise has its seconds instead of reps and weight, and shows those only
  // when it was given reps, which are then what is asked for. One lifted for
  // reps can have warm-up sets.

  import { health } from '../../lib/health/health.svelte'
  import { isStretch } from '../../lib/health/health'
  import { MAX_WARMUP_SETS } from '../../lib/sessions/sitting'
  import type { RoutineItem, TrainingRoutine } from '../../lib/types'
  import ExercisePick from '../sessions/ExercisePick.svelte'
  import { switchUnit } from '../sessions/unit'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Sheet from '../ui/Sheet.svelte'

  let { routine, onclose }: { routine: TrainingRoutine; onclose: () => void } = $props()

  // A copy, taken once: what is typed is kept only by Save.
  // svelte-ignore state_referenced_locally
  let draft = $state($state.snapshot(routine))
  let busy = $state(false)
  /** The search for one more exercise is open. */
  let adding = $state(false)
  /** What is typed in it and not yet chosen. */
  let typed = $state('')

  const unit = $derived(health.liftingUnit)
  const switchTo = $derived(unit === 'kg' ? 'Switch to pounds' : 'Switch to kilograms')
  const usualRest = $derived(health.settings?.training?.restSeconds ?? 90)
  const ready = $derived(
    draft.name.trim() !== '' &&
      (typed.trim() !== '' || draft.items.some((i) => i.name.trim() !== '')),
  )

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
    value == null ? '' : String(Math.round(health.lifted(value) * 10) / 10)

  // What each exercise is, for which fields are its own.
  $effect(() => {
    for (const { exercise, name } of draft.items) {
      if (exercise && !health.exerciseFor(exercise)) void health.loadExercise(exercise, name)
    }
  })

  function add(picked: { name: string; exercise?: string }) {
    const { name, exercise = '' } = picked
    const info = health.exerciseFor(exercise)
    // A name typed in says it is a stretch by saying so.
    const stretch = info ? isStretch(info) : /stretch/i.test(name)
    draft.items.push(
      stretch
        ? { exercise, name, sets: info?.sides ? 2 : 1, seconds: 30 }
        : info?.measure === 'time'
          ? { exercise, name, sets: 3, seconds: 30 }
          : { exercise, name, sets: 3, reps: 5 },
    )
    stopAdding()
  }

  function stopAdding() {
    adding = false
    typed = ''
  }

  function rename(item: RoutineItem, name: string) {
    // Another name is another exercise, which saving looks up afresh.
    item.name = name
    item.exercise = ''
  }

  /** Held for `seconds`: reps it was given before would be asked for instead.
   *  Emptied, one that is not always timed is counted again. */
  function hold(item: RoutineItem, seconds: number | null) {
    if (seconds !== null) {
      item.seconds = seconds
      item.reps = null
    } else if (health.exerciseFor(item.exercise)?.measure !== 'time') {
      item.seconds = null
      item.reps ??= 5
    }
  }

  async function save() {
    if (busy || !ready) return
    busy = true
    // A name typed and not chosen is meant.
    if (typed.trim()) add({ name: typed.trim() })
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
    {@const info = health.exerciseFor(item.exercise)}
    {@const timed = item.seconds != null || info?.measure === 'time'}
    {@const counted = item.reps != null || !timed}
    {@const stretch = !counted && (info ? isStretch(info) : /stretch/i.test(item.name))}
    {@const auto = info?.equipment === 'barbell' && info.mechanic !== 'isolation'}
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
        {#if timed}
          <label>
            <span class="field-label">Seconds</span>
            <input
              class="field"
              inputmode="numeric"
              value={item.seconds ?? ''}
              onchange={(e) => {
                hold(item, whole(e.currentTarget.value))
                e.currentTarget.value = String(item.seconds ?? '')
              }}
            />
          </label>
        {/if}
        {#if counted}
          <label>
            <span class="field-label">Reps</span>
            <input
              class="field"
              inputmode="numeric"
              value={item.reps ?? ''}
              onchange={(e) => (item.reps = whole(e.currentTarget.value))}
            />
          </label>
          <div class="weigh">
            <span class="field-label">Weight</span>
            <span class="with-unit">
              <input
                class="field"
                inputmode="decimal"
                aria-label="Weight ({unit})"
                value={shownWeight(item.weightKg)}
                onchange={(e) => (item.weightKg = kg(e.currentTarget.value))}
              />
              <button
                type="button"
                class="btn btn-sm unit-switch"
                aria-label={switchTo}
                onclick={switchUnit}>{unit}</button
              >
            </span>
          </div>
          {#if (info?.measure ?? 'weightReps') === 'weightReps' || item.warmupSets != null}
            <label>
              <span class="field-label">Warm-up sets</span>
              <input
                class="field"
                inputmode="numeric"
                placeholder={auto ? 'Auto' : 'None'}
                title={auto ? 'Empty is as the weight asks' : 'Empty is none'}
                value={item.warmupSets ?? ''}
                onchange={(e) => {
                  const n = whole(e.currentTarget.value)
                  item.warmupSets = n === null ? null : Math.min(n, MAX_WARMUP_SETS)
                  e.currentTarget.value = String(item.warmupSets ?? '')
                }}
              />
            </label>
          {/if}
        {/if}
        <label>
          <span class="field-label">Rest (s)</span>
          <input
            class="field"
            inputmode="numeric"
            placeholder={stretch ? '0' : String(usualRest)}
            value={item.restSeconds ?? ''}
            onchange={(e) => (item.restSeconds = whole(e.currentTarget.value))}
          />
        </label>
        {#if counted}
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
      {#if stretch && info?.sides}
        <p class="sides">One set for each side</p>
      {/if}
    </fieldset>
  {/each}

  {#if adding}
    <ExercisePick
      placeholder="Add an exercise…"
      bind:query={typed}
      onpick={add}
      oncancel={stopAdding}
    />
  {:else}
    <button class="btn btn-outline btn-sm" onclick={() => (adding = true)}>
      <Icon name="plus" size={13} /> Add exercise
    </button>
  {/if}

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
  label,
  .weigh {
    min-width: 0;
  }
  .with-unit {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .with-unit .field {
    min-width: 0;
  }
  .sides {
    margin: var(--sp-2) 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  :global([data-phone]) .unit-switch {
    min-width: 44px;
    min-height: 44px;
    /* The taller button would push its box below the one beside it. */
    margin-block: calc((var(--ctl-lg) - 44px) / 2);
  }
</style>
