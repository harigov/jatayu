<script lang="ts">
  // Find an exercise by name, to put in or to take another's place.

  import { isStretch } from '../../lib/health/health'
  import { health } from '../../lib/health/health.svelte'
  import type { ExerciseInfo } from '../../lib/types'
  import { focusOnMount } from '../../lib/ui/focus'
  import type { Picked } from './intent'

  let {
    placeholder,
    onpick,
  }: {
    placeholder: string
    /** A library exercise, or only the name typed. */
    onpick: (picked: Picked) => void
  } = $props()

  let query = $state('')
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

  const typed = $derived(query.trim())
  const exact = $derived(found.some((e) => e.name.toLowerCase() === typed.toLowerCase()))
</script>

<div class="pick">
  <input class="field" bind:value={query} {placeholder} aria-label={placeholder} use:focusOnMount />
  {#each found as e (e.id)}
    <button onclick={() => pick(e)}>{e.name}</button>
  {/each}
  {#if typed && !exact}
    <button onclick={() => onpick({ name: typed, measure: 'weightReps' })}>Add “{typed}”</button>
  {/if}
</div>

<style>
  .pick {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--sp-2) 0;
  }
  button {
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    text-align: left;
  }
  button:hover {
    background: var(--bg-hover);
  }
  :global([data-phone]) button {
    min-height: 44px;
  }
</style>
