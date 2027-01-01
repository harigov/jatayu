<script lang="ts">
  // The step somebody is on: what it is, what it asks for, and the one button
  // that ends it.

  import { untrack } from 'svelte'
  import { health } from '../../lib/health/health.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import {
    amountWords,
    clockLeft,
    clockWords,
    leadLeft,
    lookOf,
    overBy,
    stepPlace,
    stepTitle,
    workingAhead,
  } from '../../lib/sessions/sessions'
  import { howto } from '../../lib/sessions/howto.svelte'
  import { isStretch } from '../../lib/sessions/sitting'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import type { Did, Sitting, Step } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import HowTo from './HowTo.svelte'
  import SetPips from './SetPips.svelte'
  import Stepper from './Stepper.svelte'
  import TimerRing from './TimerRing.svelte'
  import { durationWords, switchUnit, weightStep, weightUnit } from './unit'

  let {
    sitting,
    step,
    asked = false,
    onchange,
    onswap,
    onshort,
  }: {
    sitting: Sitting
    step: Step
    /** A video of this step was asked for, one that is no exercise. */
    asked?: boolean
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

  const stretch = $derived(isStretch(sitting, step))
  const lead = $derived(leadLeft(sitting, sessions.nowMs))
  /** What is known of a step that is no exercise. */
  const help = $derived(step.kind === 'do' && !exercise ? howto.of(step.what, null) : undefined)
  $effect(() => {
    const what = help && step.what
    if (what) untrack(() => void howto.read(what, null))
  })
  /** A stretch is held, and a step done, looking at the phone across the room:
   *  how goes above the clock, or in the space a step with no clock leaves. */
  const glance = $derived.by(() => {
    if (!phone.on || !howto.shown) return undefined
    if (stretch && exercise) {
      return howto.of(exercise.name, exercise.exercise ?? '').exercise?.cues
    }
    return help?.lines.length ? help.lines : undefined
  })
  const helped = $derived(!!help?.lines.length || !!help?.video)
  /** No clock under the lines: they have the middle of the screen. */
  const roomy = $derived(!!glance && !stretch && !sitting.clock)

  const answer = $derived(sessions.entered.answer)
  const amount = $derived({ ...step.amount, ...sessions.entered.did })

  const enter = (did: Did) => sessions.enter({ did })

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
    return [how, 'A soft sound at the end.'].filter(Boolean).join(how.endsWith('.') ? ' ' : ' · ')
  })

  const reveal = (node: HTMLElement) => node.scrollIntoView?.({ block: 'nearest' })
</script>

{#snippet ring()}
  {#if lead !== null}
    <TimerRing left={1} {color} figure={String(lead)} note="Get into place" />
  {:else if sitting.clock}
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
      value={from.weightKg === undefined ? undefined : health.lifted(from.weightKg)}
      onchange={(n: number) => set({ weightKg: health.weightKg(n) })}
      onunit={switchUnit}
    />
  {/if}
  {#if at.amount?.reps !== undefined}
    <Stepper name="reps" unit="reps" value={from.reps} onchange={(n: number) => set({ reps: n })} />
  {/if}
{/snippet}

<div class={['now', { peek: !!exercise || helped, glancing: !!glance }]}>
  <div class="what">{stepTitle(sitting, step)}</div>
  {#if sub}<div class="sub">{sub}</div>{/if}

  {#if sets.length > 1}
    <SetPips
      {sets}
      current={step.kind === 'rest' ? after?.id : step.id}
      resting={step.kind === 'rest'}
    />
  {/if}

  {#if glance}
    <ol class={['glance', { roomy }]}>
      {#each glance as cue, at (at)}<li>{cue}</li>{/each}
    </ol>
  {/if}

  {#if step.kind === 'rest'}
    {@render ring()}
    {#if last}
      {@const made = { ...last.amount, ...last.did }}
      <p class="last">
        <Icon name="tick" size={16} />
        {last.warmup ? `Warm-up${last.of > 1 ? ` ${last.n}` : ''}` : `Set ${last.n}`}: {amountWords(
          made,
          unit,
        )}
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
  {:else if (step.kind === 'do' || stretch) && sitting.clock}
    {@render ring()}
    <div class="two">
      <button class="btn btn-outline" onclick={() => sessions.togglePause()}>
        {sitting.pausedAt ? 'Carry on' : 'Pause'}
      </button>
      <button class="btn btn-outline" onclick={() => sessions.done()}>Done</button>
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
              onchange={(n: number) => enter({ seconds: n })}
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
          oninput={(e) => sessions.enter({ answer: e.currentTarget.value })}
          onkeydown={(e) => e.key === 'Enter' && sessions.done()}
        />
      {:else}
        <textarea
          class="field answer"
          rows="4"
          aria-label={step.what}
          value={answer}
          oninput={(e) => sessions.enter({ answer: e.currentTarget.value })}
        ></textarea>
      {/if}
    {:else}
      <div class="space"></div>
    {/if}
    <button class="btn btn-primary wide main" onclick={() => sessions.done()}>
      <Icon name="tick" size={18} weight={2.2} />Done
    </button>
  {/if}

  <div class="minor">
    {#if sitting.order?.length}<button onclick={() => sessions.undo()}>Undo</button>{/if}
    {#if step.kind !== 'rest'}<button onclick={() => sessions.skip()}>Skip</button>{/if}
    {#if workingAhead(sitting)}
      <button onclick={() => sessions.skipWarmUp()}>Skip warm-up</button>
    {/if}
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

<!-- Outside what changes with the step, so that a video goes on playing from a
     set through the rest after it. -->
{#if exercise}
  {#key `${exercise.id} ${exercise.name}`}
    <div class="how-slot">
      <HowTo
        what={exercise.name}
        exercise={exercise.exercise ?? ''}
        glanced={roomy ? 'always' : !!glance}
      />
    </div>
  {/key}
{:else if asked}
  {#key step.id}
    <div class="how-slot" use:reveal>
      <HowTo what={step.what} exercise={null} glanced={roomy ? 'always' : !!glance} />
    </div>
  {/key}
{:else if helped}
  {#key step.what}
    <div class="how-slot">
      <HowTo what={step.what} exercise={null} glanced={roomy ? 'always' : !!glance} />
    </div>
  {/key}
{/if}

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
    /* A weight to one decimal and its unit may want the line to itself. */
    flex-wrap: wrap;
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
  .how-slot {
    padding: var(--sp-2) var(--sp-5) var(--sp-4);
    border-top: 1px solid var(--border);
  }
  .glance {
    display: none;
    margin: var(--sp-2) 0 0;
    padding-left: var(--sp-5);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    text-align: left;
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
    flex-wrap: nowrap;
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
  .glance.roomy {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    margin-top: auto;
    padding-block: var(--sp-6);
    color: var(--fg);
    font-size: var(--text-lg);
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
  /* The figures and Done keep the first screen, with the head of "How it’s
     done" showing under them. */
  :global([data-phone]) .now.peek {
    min-height: calc(100% - 52px);
  }
  /* The same height as `.cues.glanced` in `HowTo`. */
  @media (min-height: 760px) {
    .glance {
      display: block;
    }
    :global([data-phone]) .now.glancing :global(.ring) {
      width: min(210px, 100%);
    }
  }
</style>
