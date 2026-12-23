<script lang="ts" generics="T">
  // One of a few, on a row. See `Choice`.

  import Choice from './Choice.svelte'
  import SettingRow from './SettingRow.svelte'

  let {
    label,
    hint,
    info,
    value,
    options,
    disabled = false,
    child = false,
    onchange,
  }: {
    label: string
    hint?: string | null
    info?: string | null
    value: T
    options: readonly { value: T; label: string; disabled?: boolean }[]
    disabled?: boolean
    child?: boolean
    onchange: (value: T) => unknown
  } = $props()

  const id = $props.id()
</script>

<SettingRow {label} {hint} {info} hintId="{id}-hint" {disabled} {child}>
  <Choice
    {label}
    {value}
    {options}
    {disabled}
    describedby={hint ? `${id}-hint` : undefined}
    {onchange}
  />
</SettingRow>
