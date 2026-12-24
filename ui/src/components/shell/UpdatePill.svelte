<script lang="ts">
  // "Update" in the top bar, once there is a newer version: there to be
  // pressed when it suits, and leading to Settings, where it says what will
  // happen. What stays after the one notice the shell gives of each version
  // (`tell`, in `crates/jatayu-app/src/updates`) has come and gone.

  import { pinned } from '../../lib/shell/appwindow'
  import { panels } from '../../lib/ui/panels.svelte'
  import { updates } from '../../lib/shell/updates.svelte'

  // A window of one app leaves it to the main one.
  if (!pinned) updates.start()
</script>

{#if !pinned && updates.ready}
  <button
    class="pill"
    title="Jatayu {updates.status?.available?.version} is out"
    onclick={() => panels.openSettings('general')}
  >
    {updates.status?.progress ? 'Updating…' : 'Update'}
  </button>
{/if}

<style>
  .pill {
    flex: none;
    height: var(--ctl-sm);
    padding: 0 var(--sp-3);
    margin: 0 var(--sp-2);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    color: var(--fg);
    font-size: var(--text-xs);
    font-weight: 500;
  }
  .pill:hover {
    background: var(--bg-active);
  }
</style>
