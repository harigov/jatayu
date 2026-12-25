<script lang="ts">
  // The step somebody is on: what it is, what it asks for, and the one button
  // that ends it.

  import { health } from '../../lib/health/health.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import {
    amountWords,
    clockLeft,
    clockWords,
    lookOf,
    overBy,
    stepPlace,
    stepTitle,
  } from '../../lib/sessions/sessions'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import type { Did, Sitting, Step } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import SetPips from './SetPips.svelte'
  import Stepper from './Stepper.svelte'
  import TimerRing from './TimerRing.svelte'
  import { durationWords, weightStep, weightUnit } from './unit'

  let {
    sitting,
    step,
    onchange,
    onswap,
    onshort,
  }: {
    sitting: Sitting
    step: Step
    onchange: () => void
    onswap: (exercise: number) => void
    onshort: () => void
  } = $props()

  const unit = $derived(weightUnit())
  const color = $derived(lookOf(sitting.look).color)
  const left = $derived(clockLeft(sitting, sessions.nowMs))
  const over = $derived(overBy(sitting, sessions.nowMs))
  const exercise = $derived(sitting.exercises?.find((e) => e.id === step.exercise))
  const sets = $derived(
    step.exercise === undefined
      ? []
      : sitting.steps.filter((s) => s.kind === 'set' && s.exercise === step.exercise),
  )
  /** The set a rest is before, and the one just made. */
  const after = $derived(
    sitting.steps.slice(sitting.steps.indexOf(step) + 1).find((s) => s.kind !== 'rest'),
  )
  const last = $derived(
    sitting.steps
      .slice(0, sitting.steps.indexOf(step))
      .filter((s) => s.kind === 'set' && s.state === 'done')
      .at(-1),
  )

  // What was typed or stepped to before Done, kept with the step it is for, so
  // that the next one starts from what it asks for.
  let entered = $state<{ step: number; did: Did; answer: string }>({
    step: -1,
    did: {},
    answer: '',
  })
  const did = $derived(entered.step === step.id ? entered.did : {})
  const answer = $derived(entered.step === step.id ? entered.answer : '')
  const amount = $derived({ ...step.amount, ...did })

  function enter(more: Did) {
    entered = { step: step.id, did: { ...did, ...more }, answer }
  }

  function done() {
    if (step.kind !== 'ask') return sessions.done(Object.keys(did).length ? did : undefined)
    const text = answer.trim()
    if (!text) return sessions.done()
    if (step.ask?.to !== 'tracker') return sessions.done({ text })
    const value = Number(text)
    if (Number.isFinite(value)) sessions.done({ value })
  }

  /** The set just made, being put right from the rest after it. */
  let fixing = $state<number | null>(null)

  function fix(set: Step, more: Did) {
    sessions.press({ type: 'fix', step: set.id, did: more })
  }

  const sub = $derived.by(() => {
    if (step.kind === 'rest') {
      if (!after) return ''
      const place = stepPlace(sitting, after).toLowerCase()
      return `${stepTitle(sitting, after)}${place ? `, ${place}` : ''} is next`
    }
    if (step.kind === 'set') return stepPlace(sitting, step)
    const place = stepPlace(sitting, step)
    const how = [step.of > 1 ? place : '', step.how].filter(Boolean).join(' · ') || place
    if (!sitting.clock || !sessions.soundOn) return how
    return [how, 'A soft sound at the end.'].filter(Boolean).join(' ')
  })
</script>

{#snippet ring()}
  {#if sitting.clock}
    <TimerRing
      left={(left ?? 0) / sitting.clock.seconds}
      {color}
      figure={over ? `+${clockWords(over)}` : clockWords(left ?? 0)}
      note="of {durationWords(sitting.clock.seconds)}"
    />
  {/if}
{/snippet}

{#snippet weights(at: Step, from: Did, set: (more: Did) => void)}
  {#if from.weightKg !== undefined || exercise?.measure === 'weightReps'}
    <Stepper
      name="weight"
      {unit}
      step={weightStep()}
      value={from.weightKg === undefined ? undefined : health.toDisplay('weight', from.weightKg)}
      onchange={(n) => set({ weightKg: health.weightKg(n) })}
    />
  {/if}
  {#if at.amount?.reps !== undefined}
    <Stepper name="reps" unit="reps" value={from.reps} onchange={(n) => set({ reps: n })} />
  {/if}
{/snippet}

<div class="now">
  <div class="what">{stepTitle(sitting, step)}</div>
  {#if sub}<div class="sub">{sub}</div>{/if}

  {#if sets.length > 1}
    <SetPips
      {sets}
      current={step.kind === 'rest' ? after?.id : step.id}
      resting={step.kind === 'rest'}
    />
  {/if}

  {#if step.kind === 'rest'}
    {@render ring()}
    {#if last}
      {@const made = { ...last.amount, ...last.did }}
      <p class="last">
        <Icon name="tick" size={16} />
        Set {last.n}: {amountWords(made, unit)}
        <button class="link" onclick={() => (fixing = fixing === last.id ? null : last.id)}>
          {fixing === last.id ? 'Close' : 'Change'}
        </button>
      </p>
      {#if fixing === last.id}
        <div class="steppers">{@render weights(last, made, (more) => fix(last, more))}</div>
      {/if}
    {/if}
    <div class="two">
      <button class="btn btn-outline" onclick={() => sessions.more(30)}>+30 s</button>
      <button class="btn btn-outline" onclick={() => sessions.done()}>Skip rest</button>
    </div>
  {:else if step.kind === 'do' && sitting.clock}
    {@render ring()}
    <div class="two">
      <button class="btn btn-outline" onclick={() => sessions.togglePause()}>
        {sitting.pausedAt ? 'Carry on' : 'Pause'}
      </button>
      <button class="btn btn-outline" onclick={done}>Done</button>
    </div>
  {:else}
    {#if step.kind === 'set'}
      {#if sitting.clock}
        {@render ring()}
      {:else}
        <div class="steppers">
          {@render weights(step, amount, enter)}
          {#if step.seconds !== undefined}
            <Stepper
              name="time"
              unit="s"
              step={5}
              value={amount.seconds}
              onchange={(n) => enter({ seconds: n })}
            />
          {/if}
          {#if step.amount?.metres !== undefined}
            <div class="far">{amountWords({ metres: step.amount.metres }, unit)}</div>
          {/if}
        </div>
        {#if step.seconds !== undefined}
          <button
            class="btn btn-outline wide"
            onclick={() => sessions.press({ type: 'clock', step: step.id })}
          >
            <Icon name="play" size={14} filled />Start the clock
          </button>
        {/if}
      {/if}
    {:else if step.kind === 'ask'}
      {#if step.ask?.to === 'tracker'}
        <input
          class="field answer"
          inputmode="decimal"
          aria-label={step.what}
          value={answer}
          oninput={(e) => (entered = { step: step.id, did, answer: e.currentTarget.value })}
          onkeydown={(e) => e.key === 'Enter' && done()}
        />
      {:else}
        <textarea
          class="field answer"
          rows="4"
          aria-label={step.what}
          value={answer}
          oninput={(e) => (entered = { step: step.id, did, answer: e.currentTarget.value })}
        ></textarea>
      {/if}
    {:else}
      <div class="space"></div>
    {/if}
    <button class="btn btn-primary wide main" onclick={done}>
      <Icon name="tick" size={18} weight={2.2} />Done
    </button>
  {/if}

  <div class="minor">
    {#if sitting.order?.length}<button onclick={() => sessions.undo()}>Undo</button>{/if}
    {#if step.kind !== 'rest'}<button onclick={() => sessions.skip()}>Skip</button>{/if}
    {#if step.kind === 'set' && step.exercise !== undefined}
      <button onclick={() => onswap(step.exercise!)}>{phone.on ? 'Swap' : 'Swap exercise'}</button>
    {/if}
    {#if step.kind === 'do' && sitting.clock}
      <button onclick={onshort}>Short on time</button>
    {/if}
    {#if phone.on && sitting.exercises?.length}
      <button onclick={onchange}>Change today</button>
    {/if}
  </div>
</div>

<style>
  .now {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    padding: var(--sp-2) var(--sp-5) var(--sp-4);
    text-align: center;
  }
  .what {
    font-size: var(--text-lg);
    font-weight: 600;
    line-height: var(--leading-tight);
  }
  .sub {
    margin-top: 2px;
    color: var(--fg-subtle);
  }

  .steppers {
    --stepper-figure: var(--text-3xl);
    display: flex;
    gap: var(--sp-3);
    margin: var(--sp-4) 0;
  }
  .far {
    flex: 1;
    font-size: var(--text-3xl);
    font-weight: 600;
  }
  .space {
    height: var(--sp-5);
  }
  .answer {
    margin: var(--sp-4) 0;
    text-align: left;
  }
  textarea.answer {
    resize: none;
  }

  .wide {
    width: 100%;
  }
  .wide + .wide {
    margin-top: var(--sp-2);
  }
  .main {
    height: 48px;
    font-size: var(--text-md);
    font-weight: 600;
  }
  .two {
    display: flex;
    gap: var(--sp-2);
  }
  .two .btn {
    flex: 1;
    height: 48px;
  }
  .last {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--sp-2);
    margin: 0 0 var(--sp-3);
    color: var(--fg-muted);
  }
  .link {
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .minor {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--sp-5);
    margin-top: var(--sp-3);
  }
  .minor button {
    padding: var(--sp-1);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .minor button:hover {
    color: var(--fg);
  }

  /* A phone: the figures in the middle of the screen, one over the other, and
     the button under the thumb. */
  :global([data-phone]) .now {
    flex: 1;
    padding-inline: var(--sp-5);
  }
  :global([data-phone]) .what {
    font-size: var(--text-2xl);
  }
  :global([data-phone]) .steppers {
    --stepper-figure: 60px;
    flex-direction: column;
    justify-content: center;
    gap: var(--sp-6);
    margin-block: auto;
  }
  :global([data-phone]) .steppers :global(.stepper) {
    flex: none;
  }
  :global([data-phone]) .steppers :global(.round) {
    width: 56px;
    height: 56px;
  }
  :global([data-phone]) .space {
    flex: 1;
  }
  :global([data-phone]) .main {
    height: 64px;
    font-size: var(--text-lg);
  }
  :global([data-phone]) .two .btn {
    height: 56px;
  }
  :global([data-phone]) .minor {
    justify-content: space-around;
    gap: var(--sp-2);
  }
  :global([data-phone]) .minor button {
    min-height: 44px;
  }
</style>
