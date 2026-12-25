<script lang="ts">
  // For a vault made before new ones came with a recovery code: said once, on
  // Home, until there is one or somebody says they don't want it.
  import { onboarding } from '../../lib/onboarding/onboarding.svelte'
  import { app } from '../../lib/state.svelte'
  import { panels } from '../../lib/ui/panels.svelte'

  const show = $derived(
    app.status?.encrypted === true &&
      !app.status.recoverySet &&
      app.boot?.local !== false &&
      !app.remote &&
      !onboarding.progress.done.includes('recovery'),
  )
</script>

{#if show}
  <section class="offer" aria-label="Recovery code">
    <p>
      <strong>Save a recovery code</strong>
      <span>Without it, a lost password locks you out.</span>
    </p>
    <div class="ways">
      <button type="button" class="btn btn-sm" onclick={() => void onboarding.tookUp('recovery')}
        >Not now</button
      >
      <button
        type="button"
        class="btn btn-outline btn-sm"
        onclick={() => panels.openSettings('vault')}>Save a code</button
      >
    </div>
  </section>
{/if}

<style>
  /* One line, and the last thing said before the cards: worth doing once, and
     not worth a card of its own every day until then. */
  .offer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-1) var(--sp-3);
    padding: var(--sp-2) var(--sp-5);
    border: 1px solid var(--card-line);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--card-edge);
  }
  p {
    display: flex;
    flex-wrap: wrap;
    gap: 0 var(--sp-3);
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  strong {
    color: var(--fg);
    font-weight: 500;
  }
  .ways {
    display: flex;
    gap: var(--sp-1);
    margin-left: auto;
  }
</style>
