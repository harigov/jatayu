<!-- A model's name: free text, with what the provider lists offered. -->
<script lang="ts">
  import SettingRow from '../SettingRow.svelte'

  let {
    id,
    value,
    placeholder,
    names,
    set,
    label = 'Model name',
  }: {
    id: string
    value: string
    placeholder: string | undefined
    names: string[]
    set: (v: string) => void
    label?: string
  } = $props()
</script>

<SettingRow {label} for={id} stack>
  <input
    {id}
    class="field"
    list="{id}-names"
    {value}
    {placeholder}
    autocomplete="off"
    spellcheck="false"
    oninput={(e) => set(e.currentTarget.value)}
  />
  <datalist id="{id}-names">
    {#each names as name (name)}<option value={name}></option>{/each}
  </datalist>
</SettingRow>
