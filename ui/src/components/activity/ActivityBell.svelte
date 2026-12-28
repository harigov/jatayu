<script lang="ts">
  // The bell at the top right of the window, beside `?`: the way to Activity,
  // with a dot when something needs an answer or is new.

  import { activity } from '../../lib/activity/activity.svelte'
  import { panels } from '../../lib/ui/panels.svelte'
  import { views } from '../../lib/views.svelte'
  import Icon from '../ui/Icon.svelte'

  const on = $derived(panels.settings === 'activity')
  const label = $derived(
    activity.waiting === 0
      ? 'Activity'
      : `Activity, ${activity.waiting} ${activity.waiting === 1 ? 'needs' : 'need'} you`,
  )
</script>

<button
  type="button"
  class:on
  aria-label={label}
  aria-expanded={on}
  data-shortcut="app:activity"
  onclick={() => (on ? panels.closeSettings() : panels.openSettings('activity'))}
  onpointerenter={() => void views.ensure('activity')}
  onfocus={() => void views.ensure('activity')}
>
  <Icon name="bell" size={17} weight={1.7} />
  {#if activity.fresh}<span class="dot" aria-hidden="true"></span>{/if}
</button>

<style>
  button {
    position: relative;
    display: grid;
    place-items: center;
    flex: none;
    width: 30px;
    height: 28px;
    margin-left: var(--sp-1);
    border-radius: var(--radius-sm);
    color: var(--fg-subtle);
    transition:
      background var(--fast) var(--ease),
      color var(--fast) var(--ease);
  }
  button:hover,
  button.on {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .dot {
    position: absolute;
    top: 4px;
    right: 6px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 0 2px var(--chrome);
  }
</style>
