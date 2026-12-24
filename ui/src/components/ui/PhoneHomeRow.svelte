<script lang="ts">
  // The way to an app's home from its list on a phone, which has no pane
  // beside the list to show it in: Mail's home, the Feed's. Not drawn on a
  // desktop, where the home is what the reading pane shows with nothing open.

  import { phone } from '../../lib/phone/phone.svelte'
  import Icon from './Icon.svelte'

  const { onopen }: { onopen: () => void } = $props()
</script>

{#if phone.on}
  <div class="phone-home-row">
    <button class="btn btn-sm btn-outline" onclick={onopen}>
      <Icon name="grid" size={14} /> Overview
    </button>
  </div>
{/if}

<style>
  .phone-home-row {
    flex: none;
    padding: var(--sp-2) var(--sp-4);
  }
  .phone-home-row .btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
</style>
