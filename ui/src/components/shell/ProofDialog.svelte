<script lang="ts">
  // The password, when a server asks for it again -- see `lib/ui/proof.svelte.ts`.
  // Drawn once, in App.svelte, over whatever asked.
  import { focusOnMount } from '../../lib/ui/focus'
  import { proof } from '../../lib/ui/proof.svelte'
  import Sheet from '../ui/Sheet.svelte'

  let password = $state('')

  // Not kept for the next time it is asked.
  $effect(() => {
    if (!proof.open) password = ''
  })

  function submit(e?: Event) {
    e?.preventDefault()
    if (password && !proof.busy) void proof.submit(password)
  }
</script>

{#if proof.open}
  <Sheet title="Confirm with your password" onclose={() => proof.cancel()} onsubmit={submit}>
    <form id="proof" onsubmit={submit}>
      <p class="hint">
        This change is kept for you at the keyboard. Type your password to go ahead.
      </p>
      <input
        class="field"
        type="password"
        autocomplete="current-password"
        aria-label="Password"
        bind:value={password}
        use:focusOnMount
      />
      {#if proof.error}<p class="error" role="alert">{proof.error}</p>{/if}
    </form>
    {#snippet footer()}
      <span class="spacer"></span>
      <button class="btn" onclick={() => proof.cancel()}>Cancel</button>
      <button type="submit" form="proof" class="btn btn-primary" disabled={proof.busy || !password}>
        Confirm
      </button>
    {/snippet}
  </Sheet>
{/if}

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
</style>
