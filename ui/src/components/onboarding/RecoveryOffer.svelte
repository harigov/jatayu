<script lang="ts">
  // For a vault made before new ones came with a recovery code: said once, on
  // Home, until there is one or somebody says they don't want it.
  import { onboarding } from '../../lib/onboarding/onboarding.svelte'
  import { app } from '../../lib/state.svelte'
  import { panels } from '../../lib/ui/panels.svelte'

  const show = $derived(
    app.status?.encrypted === true &&
      app.status.recoverySet === false &&
      app.boot?.local !== false &&
      !app.remote &&
      !onboarding.progress.done.includes('recovery'),
  )
</script>

{#if show}
  <section class="offer" aria-label="Recovery code">
    <div>
      <h2>Save a recovery code</h2>
      <p>If you forget your password, it’s the only other way in. You don’t have one yet.</p>
    </div>
    <div class="ways">
      <button type="button" class="btn btn-sm" onclick={() => void onboarding.tookUp('recovery')}
        >No thanks</button
      >
      <button
        type="button"
        class="btn btn-outline btn-sm"
        onclick={() => panels.openSettings('vault')}>Make one</button
      >
    </div>
  </section>
{/if}

<style>
  .offer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    margin-bottom: var(--sp-4);
    padding: var(--sp-4) var(--sp-5);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--card);
  }
  h2 {
    margin: 0;
    font-size: var(--text-base);
    font-weight: 600;
  }
  p {
    margin: 2px 0 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .ways {
    display: flex;
    gap: var(--sp-2);
  }
</style>
