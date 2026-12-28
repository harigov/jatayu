<script lang="ts">
  // What is under way: the step somebody is on, then what is left. A clock
  // alone is only its figure and Stop.

  import { phone } from '../../lib/phone/phone.svelte'
  import {
    amountWords,
    clockLeft,
    clockWords,
    elapsedSeconds,
    overBy,
    progressWords,
    stepPlace,
    stepTitle,
  } from '../../lib/sessions/sessions'
  import { openSessionsPage } from '../../lib/sessions/go'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import { app } from '../../lib/state.svelte'
  import type { Sitting } from '../../lib/types'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu } from '../../lib/ui/menu'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import AppleHealthLine from './AppleHealthLine.svelte'
  import SessionHead from './SessionHead.svelte'
  import SessionStep from './SessionStep.svelte'
  import SessionSteps from './SessionSteps.svelte'
  import type { Intent } from './intent'
  import { durationWords, weightUnit } from './unit'

  let {
    sitting,
    onchange,
    onfinish,
    onback,
    onclose,
  }: {
    sitting: Sitting
    onchange: (intent: Intent) => void
    onfinish: () => void
    /** To the list, where it is in the pane. */
    onback?: () => void
    onclose: () => void
  } = $props()

  const clock = $derived(sitting.look === 'clock')
  const step = $derived(sitting.steps.find((s) => s.id === sitting.current))
  const sub = $derived(
    [
      `${Math.floor(elapsedSeconds(sitting, sessions.nowMs) / 60)} min`,
      clock ? '' : progressWords(sitting),
      sitting.pausedAt ? 'Paused' : '',
    ]
      .filter(Boolean)
      .join(' · '),
  )
  const then = $derived.by(() => {
    if (!step) return ''
    const next = sitting.steps.slice(sitting.steps.indexOf(step) + 1)
    const found = next.find((s) => s.state === 'waiting')
    if (!found) return ''
    if (found.kind === 'rest') return `rest ${durationWords(found.seconds ?? 0)}`
    // Which one it is, where that is news: another exercise, the other side
    // or a warm-up. How much, only for a further set of the same.
    if (found.kind !== 'set' || found.exercise !== step.exercise) return stepTitle(sitting, found)
    if (found.warmup || found.how) return stepPlace(sitting, found)
    return found.amount ? amountWords(found.amount, weightUnit()) : stepTitle(sitting, found)
  })

  /** A clock's figure: what is left of it, how far over, or how long so far. */
  const figure = $derived.by(() => {
    const over = overBy(sitting, sessions.nowMs)
    if (over !== null) return `+${clockWords(over)}`
    const left = clockLeft(sitting, sessions.nowMs)
    return clockWords(left ?? elapsedSeconds(sitting, sessions.nowMs))
  })

  let all = $state(false)
  let dropping = $state(false)
  /** The step a video was asked for. */
  let asked = $state<number | null>(null)

  function more(e: MouseEvent) {
    const workout = !!sitting.exercises?.length
    menu.show(
      e,
      tidyMenu([
        {
          label: sitting.pausedAt ? 'Carry on' : 'Pause',
          icon: sitting.pausedAt ? 'play' : 'pause',
          run: () => sessions.togglePause(),
        },
        !clock && {
          label: 'Short on time',
          icon: 'hourglass',
          run: () => onchange({ type: 'short' }),
        },
        !clock && {
          label: workout ? 'Add an exercise' : 'Add a step',
          icon: 'plus',
          run: () => onchange({ type: 'add' }),
        },
        sessions.canAddWarmUp && {
          label: 'Add a warm-up set',
          icon: 'plus',
          run: () => sessions.addWarmUp(),
        },
        !clock &&
          step &&
          step.kind !== 'rest' &&
          step.exercise === undefined && {
            label: 'Find a video of this',
            icon: 'play',
            run: () => {
              all = false
              asked = step.id
            },
          },
        sessions.canKeep(sitting.from) && {
          label: 'Save to do again',
          icon: 'star',
          run: () => void sessions.keep(sitting),
        },
        // With Tasks put away there is no page of them.
        app.canShow('todo') && {
          label: 'All sessions',
          icon: 'list',
          run: () => void openSessionsPage(),
        },
        SEP,
        !clock && { label: 'Finish early', icon: 'flag', run: onfinish },
        { label: 'Throw away', icon: 'trash', danger: true, run: () => (dropping = true) },
        SEP,
        {
          label: 'Sound at the end',
          checked: sessions.soundOn,
          run: () => (sessions.soundOn = !sessions.soundOn),
        },
      ]),
    )
  }
</script>

<SessionHead title={sitting.name} {sub} {onback} away {onclose}>
  <IconButton icon="more" label="More" menu data-menu-trigger onclick={more} />
</SessionHead>
<AppleHealthLine {sitting} />

<div class="body scroll">
  {#if clock}
    <div class="clock">
      <div class="figure" role="timer">{figure}</div>
      <button class="btn btn-primary" onclick={() => void sessions.stopClock()}>Stop</button>
    </div>
  {:else if step && !all}
    <SessionStep
      {sitting}
      {step}
      asked={asked === step.id}
      onchange={() => onchange(null)}
      onswap={(exercise: number) => onchange({ type: 'swap', exercise })}
      onshort={() => onchange({ type: 'short' })}
    />
  {/if}
  {#if !clock && (!phone.on || all)}
    <div class:ruled={!all && !phone.on}>
      <SessionSteps {sitting} onchange={() => onchange(null)} />
    </div>
  {/if}
</div>

{#if phone.on && !clock}
  <footer>
    {#if then && !all}<span>Then <b>{then}</b></span>{/if}
    <button onclick={() => (all = !all)}>{all ? 'This step' : 'All steps'}</button>
  </footer>
{/if}

{#if dropping}
  <ConfirmDialog
    title="Throw this session away?"
    detail="Nothing of it is logged."
    confirmLabel="Throw away"
    onconfirm={() => {
      dropping = false
      void sessions.drop()
    }}
    oncancel={() => (dropping = false)}
  />
{/if}

<style>
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  /* A tall list scrolls rather than squeezing the step above it. */
  .body > :global(*) {
    flex-shrink: 0;
  }
  :global([data-phone]) .body > :global(.now) {
    flex: 1 0 auto;
  }
  .ruled {
    border-top: 1px solid var(--border);
  }
  .clock {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-6);
    padding: var(--sp-10) var(--sp-5);
  }
  .figure {
    font-size: 60px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    line-height: var(--leading-tight);
  }
  .clock .btn {
    min-width: 200px;
    height: 48px;
  }
  footer {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-5) calc(var(--safe-bottom) + var(--sp-2));
    border-top: 1px solid var(--border);
    color: var(--fg-subtle);
  }
  footer span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  footer b {
    color: var(--fg);
    font-weight: 500;
  }
  footer button {
    flex: none;
    min-height: 44px;
    margin-left: auto;
    color: var(--fg);
    font-weight: 500;
  }
</style>
