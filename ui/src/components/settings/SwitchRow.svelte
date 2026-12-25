<script lang="ts">
  // On or off. The only way Settings draws that.
  //
  // `onchange` may answer a promise of whether it was taken: the switch is put
  // back to `checked` after every press, so one that waits for a password, or
  // is refused, never says it is on when it is not.

  import type { SymbolName } from '../../lib/symbols'
  import SettingRow from './SettingRow.svelte'

  let {
    label,
    symbol,
    tint,
    hint,
    info,
    checked,
    mixed = false,
    disabled = false,
    child = false,
    onchange,
  }: {
    label: string
    symbol?: SymbolName
    tint?: string
    hint?: string | null
    info?: string | null
    checked: boolean
    /** On for some of what it covers and off for the rest. Say which in `hint`. */
    mixed?: boolean
    disabled?: boolean
    child?: boolean
    onchange: (on: boolean) => unknown
  } = $props()

  const id = $props.id()

  async function changed(e: Event & { currentTarget: HTMLInputElement }) {
    const box = e.currentTarget
    await onchange(box.checked)
    box.checked = checked
    box.indeterminate = mixed
  }
</script>

<SettingRow
  {label}
  {symbol}
  {tint}
  {hint}
  {info}
  for={id}
  labelId="{id}-name"
  hintId="{id}-hint"
  {disabled}
  {child}
>
  <input
    {id}
    class="switch"
    type="checkbox"
    role="switch"
    aria-describedby={hint ? `${id}-hint` : undefined}
    {checked}
    indeterminate={mixed}
    {disabled}
    onchange={changed}
  />
</SettingRow>
