<script lang="ts">
  // That Apple Health is getting this session, on an iPhone that records it, or
  // that it waits for the person to allow it.

  import { workoutHealth } from '../../lib/phone/workout-health.svelte'
  import type { Sitting } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'

  let { sitting }: { sitting: Sitting } = $props()
</script>

{#if workoutHealth.recording(sitting)}
  <p>
    <Icon name="heart-pulse" size={13} />
    {workoutHealth.status?.state === 'live'
      ? 'Recording in Apple Health'
      : workoutHealth.status?.access === 'ask'
        ? 'Not saved to Apple Health until you allow it in Settings → Health'
        : 'Saved to Apple Health when you finish'}
  </p>
{/if}

<style>
  p {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--sp-1);
    margin: 0;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
</style>
