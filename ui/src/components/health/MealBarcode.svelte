<script lang="ts">
  // A packaged food by the number under its bars. Only the number is sent.

  import { health } from '../../lib/health/health.svelte'
  import type { Food, FoodHit } from '../../lib/types'
  import { focusOnMount } from '../../lib/ui/focus'
  import { phone } from '../../lib/phone/phone.svelte'

  interface Props {
    onpick: (food: Food) => void
    onclose: () => void
  }

  const { onpick, onclose }: Props = $props()

  let code = $state('')
  let looking = $state(false)
  let hit = $state.raw<FoodHit | null>(null)
  let missed = $state('')

  async function lookup() {
    const wanted = code.trim().replace(/\s+/g, '')
    if (!wanted || looking) return
    looking = true
    hit = null
    missed = ''
    try {
      const found = await health.lookupBarcode(wanted)
      if (found) hit = found
      else missed = wanted
    } finally {
      looking = false
    }
  }
</script>

<!-- Escape puts the form away, and not the dialog round it. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<form
  class="barcode"
  data-escape
  onsubmit={(e) => {
    e.preventDefault()
    void lookup()
  }}
  onkeydown={(e) => {
    if (e.key !== 'Escape') return
    e.preventDefault()
    onclose()
  }}
>
  <label class="field-label" for="food-code">Barcode</label>
  <div class="row">
    <input
      id="food-code"
      class="field"
      bind:value={code}
      inputmode="numeric"
      placeholder="The number under the bars"
      autocomplete="off"
      use:focusOnMount={!phone.on}
    />
    <button class="btn btn-outline" type="submit" disabled={looking || !code.trim()}>
      {looking ? 'Looking…' : 'Look up'}
    </button>
    <button class="btn" type="button" onclick={onclose}>Cancel</button>
  </div>
  {#if hit}
    {@const food = hit.food}
    <button class="hit" type="button" onclick={() => onpick(food)}>
      <span class="name">{food.name}{food.brand ? ` (${food.brand})` : ''}</span>
      <span class="sub">Per 100 g: {health.display('dietary_energy', food.per100g.kcal)}</span>
    </button>
  {:else if missed}
    <p class="quiet" role="status">No product was found for {missed}.</p>
  {/if}
</form>

<style>
  .barcode {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .field-label {
    margin: 0;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .row .field {
    flex: 1 1 140px;
    min-width: 0;
  }
  .hit {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-height: var(--ctl-lg);
    padding: var(--sp-2);
    border-radius: var(--radius);
    text-align: left;
    color: var(--fg);
  }
  .hit:hover {
    background: var(--bg-hover);
  }
  .name {
    font-weight: 500;
  }
  .sub,
  .quiet {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  :global([data-phone]) .barcode .btn {
    min-height: 44px;
  }
</style>
