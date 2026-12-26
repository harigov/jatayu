<script lang="ts">
  // Change today: what is left, made lighter or shorter or different, for this
  // once. What is saved stays as it is.

  import { act } from '../../lib/sessions/sitting'
  import { easedWords, type TodayDraft, type TodayPreset } from '../../lib/sessions/sessions'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import { health } from '../../lib/health/health.svelte'
  import type { Sitting, TodayChange, TodayExercise } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import Segmented from '../ui/Segmented.svelte'
  import SessionHead from './SessionHead.svelte'
  import TodayExercises from './TodayExercises.svelte'
  import TodaySteps from './TodaySteps.svelte'
  import type { Intent, TodayItem } from './intent'
  import { weightStep, weightUnit } from './unit'

  let {
    sitting,
    intent,
    onuse,
    oncancel,
    onclose,
  }: {
    sitting: Sitting
    intent: Intent
    onuse: (change: TodayChange) => void
    oncancel: () => void
    onclose: () => void
  } = $props()

  /** The exercises as they are now, with what their sets still to come ask. */
  function exercisesOf(s: Sitting): TodayExercise[] {
    return (s.exercises ?? []).map((e) => {
      const sets = s.steps.filter((x) => x.kind === 'set' && x.exercise === e.id)
      const amount = (sets.find((x) => x.state === 'waiting') ?? sets.at(-1))?.amount
      const { id, name, exercise, measure } = e
      return { id, name, exercise, measure, sets: sets.length, ...amount }
    })
  }

  function itemsOf(s: Sitting): TodayItem[] {
    const items: TodayItem[] = []
    for (const x of s.steps.filter((x) => x.state === 'waiting')) {
      const step = {
        id: x.id,
        what: x.what,
        how: x.how,
        seconds: x.seconds,
        rest: x.kind === 'rest',
        ask: x.ask,
      }
      const before = items.at(-1)
      if (step.rest && before && !before.rest) before.rest = step
      else items.push({ step })
    }
    return items
  }

  function fresh(): TodayDraft {
    const s = $state.snapshot(sitting)
    return {
      sitting: s.id,
      preset: s.exercises?.some((e) => e.eased) ? null : 'planned',
      exercises: exercisesOf(s),
      items: itemsOf(s),
      adding: '',
      feel: '',
      said: '',
    }
  }

  // Read once: the list being changed stays put while the clock runs on. The
  // store keeps it, for when the pane turns into the column in Tasks.
  // svelte-ignore state_referenced_locally
  const started = sessions.draft?.sitting !== sitting.id
  if (started) sessions.draft = fresh()
  const draft = sessions.draft!
  // svelte-ignore state_referenced_locally
  const workout = !!sitting.exercises?.length

  const presets = workout
    ? [
        { value: 'planned' as const, label: 'As planned' },
        { value: 'lighter' as const, label: '25% lighter' },
        { value: 'fewer' as const, label: 'Fewer sets' },
      ]
    : [
        { value: 'planned' as const, label: 'As planned' },
        { value: 'short' as const, label: 'Short on time' },
      ]

  /** Three quarters of a weight, as near as the plates come to it. */
  function lighter(kg: number): number {
    const now = health.toDisplay('weight', kg)
    // A small one has no plates that come near: by the half, and then as it is.
    const to = [weightStep(), 0.5].map((step) => Math.round((now * 0.75) / step) * step)
    const less = to.find((n) => n > 0 && n < now)
    return less === undefined ? kg : health.weightKg(less)
  }

  function choose(to: TodayPreset) {
    draft.preset = to
    if (workout) {
      draft.exercises = exercisesOf($state.snapshot(sitting)).map((now) => {
        const plan = sitting.exercises?.find((e) => e.id === now.id)?.planned
        if (!plan) return now
        const { sets, ...amount } = plan
        const planned = { ...now, ...amount, sets }
        if (to === 'lighter' && plan.weightKg !== undefined)
          return { ...planned, weightKg: lighter(plan.weightKg) }
        if (to === 'fewer') return { ...planned, sets: Math.ceil(sets * 0.6) }
        return planned
      })
      return
    }
    draft.items = itemsOf($state.snapshot(sitting))
    if (to !== 'short') return
    const half = (s: TodayItem['step']) =>
      s.seconds ? { ...s, seconds: Math.max(Math.round(s.seconds / 2), 1) } : s
    draft.items = draft.items.map((i) => ({ step: half(i.step), rest: i.rest && half(i.rest) }))
  }

  // svelte-ignore state_referenced_locally
  if (started && intent?.type === 'short') choose(workout ? 'fewer' : 'short')

  const change = $derived<TodayChange>(
    workout
      ? { exercises: draft.exercises }
      : { steps: draft.items.flatMap((i) => (i.rest ? [i.step, i.rest] : [i.step])) },
  )
  const empty = $derived(workout ? !draft.exercises.length : !draft.items.length)

  /** What using it would mean for next time, in the words the pane says. */
  const note = $derived.by(() => {
    if (!workout) return ''
    const copy = $state.snapshot(sitting)
    act(copy, {
      op: 'preview',
      at: new Date().toISOString(),
      act: { type: 'change', change: $state.snapshot(change) },
    })
    if (!copy.exercises?.some((e) => e.eased)) return ''
    const next = easedWords(copy, weightUnit()).replace(/^Lighter today\. /, '')
    return `A lighter day never counts as a miss. ${next}`
  })

  let asking = $state(false)

  async function suggest() {
    const feel = draft.feel.trim()
    if (!feel || asking) return
    asking = true
    const got = await sessions.suggest(feel, sitting.id)
    asking = false
    if (!got) return
    draft.said = got.words
    draft.preset = null
    if (got.change.exercises) draft.exercises = got.change.exercises
    if (got.change.steps) draft.items = got.change.steps.map((step) => ({ step }))
  }
</script>

<SessionHead
  title="Change today"
  sub="{sitting.name} itself stays as it is"
  onback={oncancel}
  {onclose}
/>

<div class="body scroll">
  <Segmented
    value={draft.preset}
    options={presets}
    onchange={(p: TodayPreset | null) => p && choose(p)}
    label="Today"
  />
  {#if workout}
    <TodayExercises
      {sitting}
      bind:exercises={draft.exercises}
      {intent}
      onedit={() => (draft.preset = null)}
    />
  {:else}
    <TodaySteps
      bind:items={draft.items}
      bind:what={draft.adding}
      {intent}
      onedit={() => (draft.preset = null)}
    />
  {/if}
  <form
    class="feel"
    onsubmit={(e) => {
      e.preventDefault()
      void suggest()
    }}
  >
    <Icon name="sparkle" size={16} />
    <input
      bind:value={draft.feel}
      disabled={asking}
      placeholder="Or say how you feel: “slept badly, knees sore”"
      aria-label="Say how you feel"
    />
  </form>
  {#if draft.said}<p class="said" role="status">{draft.said}</p>{/if}
</div>

<footer>
  {#if note}<p>{note}</p>{/if}
  <div>
    <button class="btn" onclick={oncancel}>Cancel</button>
    <button class="btn btn-primary" disabled={empty} onclick={() => onuse($state.snapshot(change))}>
      Use for today
    </button>
  </div>
</footer>

<style>
  .body {
    flex: 1;
    min-height: 0;
    padding: var(--sp-1) var(--sp-5) var(--sp-4);
  }
  .body > :global(.seg-group) {
    display: flex;
  }
  .body > :global(.seg-group button) {
    flex: 1;
  }
  .feel {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin-top: var(--sp-3);
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-hover);
    color: var(--wing-ink);
  }
  .feel input {
    flex: 1;
    min-width: 0;
    border: none;
    background: none;
    color: var(--fg);
    font-size: var(--text-sm);
  }
  .said {
    margin: var(--sp-2) 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  footer {
    flex: none;
    padding: var(--sp-3) var(--sp-5) calc(var(--safe-bottom) + var(--sp-4));
    border-top: 1px solid var(--border);
  }
  footer p {
    margin: 0 0 var(--sp-3);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  footer div {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
  :global([data-phone]) footer .btn {
    flex: 1;
    height: 48px;
  }
</style>
