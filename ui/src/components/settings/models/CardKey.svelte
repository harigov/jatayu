<!-- A card's API key. A key belongs to the address, so the box starts again
     when the address does, and when the pane saves. -->
<script lang="ts">
  import type { ModelsDraft } from '../../../lib/models/models-draft.svelte'
  import type { ModelSlot } from '../../../lib/types'
  import SecretRow from '../SecretRow.svelte'
  import SettingRow from '../SettingRow.svelte'

  let {
    form,
    card,
    address,
    hint,
    stored,
    storedNote,
    placeholder,
    removable,
  }: {
    form: ModelsDraft
    card: ModelSlot
    /** Where the card points as drafted. */
    address: string | null
    hint?: string | null
    stored: boolean
    storedNote: string
    placeholder?: string
    /** The card points there as saved too, which is what Remove acts on. */
    removable: boolean
  } = $props()
</script>

{#if form.canMove}
  {#key `${form.saves} ${address}`}
    <SecretRow
      label="API key"
      info="An API key is a password from your AI provider that lets Jatayu use it. Models at the same provider share one."
      {hint}
      {stored}
      {storedNote}
      {placeholder}
      value={form.keys[card]}
      oninput={(k: string) => (form.keys[card] = k)}
      onremove={removable ? () => form.removeKey(card) : undefined}
    />
  {/key}
{:else}
  <SettingRow label="API key">
    <span class="set-value">{stored ? 'Saved' : 'None'}</span>
  </SettingRow>
{/if}
