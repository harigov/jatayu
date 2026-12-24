<script lang="ts">
  // The cards a case or a round suggests keeping: what was missed, each as
  // the one thing to learn. All ticked to begin with, and one button keeps
  // what is left ticked. Nothing is drawn when nothing was suggested.

  import { plural } from '../../lib/format'
  import { practice } from '../../lib/practice/practice.svelte'
  import type { PracticeItem } from '../../lib/types'

  let { item }: { item: PracticeItem } = $props()

  const offers = $derived((item.offers ?? []).map((offer, index) => ({ ...offer, index })))
  const open = $derived(offers.filter((o) => !o.taken))
  const kept = $derived(offers.filter((o) => o.taken))

  let unticked = $state<number[]>([])
  const ticked = $derived(open.map((o) => o.index).filter((i) => !unticked.includes(i)))
  let saving = $state(false)
  let failed = $state(false)

  function tick(index: number, on: boolean) {
    unticked = on ? unticked.filter((i) => i !== index) : [...unticked, index]
  }

  async function keep() {
    if (saving || ticked.length === 0) return
    saving = true
    failed = !(await practice.takeOffers(item.id, ticked))
    saving = false
  }
</script>

{#if offers.length > 0}
  <section class="page-card offers" aria-label="Cards worth keeping">
    <h2 class="eyebrow">Cards worth keeping</h2>
    {#if open.length > 0}
      <ul>
        {#each open as offer (offer.index)}
          <li>
            <label class="check-row">
              <input
                type="checkbox"
                checked={!unticked.includes(offer.index)}
                disabled={saving}
                onchange={(e) => tick(offer.index, e.currentTarget.checked)}
              />
              <span>{offer.statement}</span>
            </label>
          </li>
        {/each}
      </ul>
      <div>
        <button
          type="button"
          class="btn btn-outline"
          disabled={saving || ticked.length === 0}
          onclick={keep}
        >
          {ticked.length > 0 ? `Keep ${plural(ticked.length, 'card')}` : 'Keep cards'}
        </button>
      </div>
    {/if}
    {#if failed && practice.problem}
      <p class="error" role="alert">{practice.problem}</p>
    {/if}
    <div role="status">
      {#if kept.length > 0}
        <p class="hint">
          Kept {plural(kept.length, 'card')}. A kept card isn’t asked until you press Begin.
        </p>
        <ul class="kept">
          {#each kept as offer (offer.index)}
            <li>{offer.statement}</li>
          {/each}
        </ul>
      {/if}
    </div>
  </section>
{/if}

<style>
  .offers {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  h2,
  p {
    margin: 0;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin: 0;
    padding: 0;
    list-style: none;
    overflow-wrap: anywhere;
  }
  .kept {
    margin-top: var(--sp-2);
    padding-left: 1.25em;
    list-style: disc;
    color: var(--fg-muted);
  }
  :global([data-phone]) .check-row {
    min-height: 40px;
  }
</style>
