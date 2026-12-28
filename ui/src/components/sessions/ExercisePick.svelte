<script lang="ts">
  // Find an exercise by name, to put in or to take another's place. Where it
  // can be put away again it has a Cancel, and Escape and Back close it before
  // whatever it is in.

  import { isStretch } from '../../lib/health/health'
  import { health } from '../../lib/health/health.svelte'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import type { ExerciseInfo } from '../../lib/types'
  import { focusOnMount } from '../../lib/ui/focus'
  import type { Picked } from './intent'

  let {
    placeholder,
    onpick,
    oncancel,
    query = $bindable(''),
  }: {
    placeholder: string
    /** A library exercise, or only the name typed. */
    onpick: (picked: Picked) => void
    oncancel?: () => void
    /** What is typed, for a form that must not lose it on saving. */
    query?: string
  } = $props()

  closesOnBack(
    () => phone.on && !!oncancel,
    () => oncancel?.(),
  )

  let found = $state<ExerciseInfo[]>([])
  let ticket = 0

  $effect(() => {
    const q = query.trim()
    const mine = ++ticket
    if (!q) {
      found = []
      return
    }
    const timer = setTimeout(async () => {
      const rows = await health.searchExercises(q, null, false, 6)
      if (mine === ticket) found = rows
    }, 180)
    return () => clearTimeout(timer)
  })

  function pick(e: ExerciseInfo) {
    const stretch = isStretch(e) ? { stretch: true, sides: !!e.sides } : {}
    onpick({ name: e.name, exercise: e.id, measure: e.measure, ...stretch })
  }

  /** A name typed in says it is a stretch by saying so: held for a time. */
  function pickTyped() {
    onpick(
      /stretch/i.test(typed)
        ? { name: typed, measure: 'time', stretch: true }
        : { name: typed, measure: 'weightReps' },
    )
  }

  const typed = $derived(query.trim())
  const exact = $derived(found.some((e) => e.name.toLowerCase() === typed.toLowerCase()))
</script>

<!-- On the way down, so it is taken before a dialog around this hears it. -->
<svelte:window
  onkeydowncapture={(e: KeyboardEvent) => {
    if (e.key !== 'Escape' || !oncancel) return
    e.preventDefault()
    oncancel()
  }}
/>

<div class="pick">
  <div class="find">
    <input
      class="field"
      bind:value={query}
      {placeholder}
      aria-label={placeholder}
      use:focusOnMount
    />
    {#if oncancel}
      <button type="button" class="btn" onclick={oncancel}>Cancel</button>
    {/if}
  </div>
  {#each found as e (e.id)}
    <button class="row" onclick={() => pick(e)}>{e.name}</button>
  {/each}
  {#if typed && !exact}
    <button class="row" onclick={pickTyped}>Add “{typed}”</button>
  {/if}
</div>

<style>
  .pick {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--sp-2) 0;
  }
  .find {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .find .field {
    flex: 1;
    min-width: 0;
  }
  .row {
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    text-align: left;
  }
  .row:hover {
    background: var(--bg-hover);
  }
  :global([data-phone]) button {
    min-height: 44px;
  }
</style>
