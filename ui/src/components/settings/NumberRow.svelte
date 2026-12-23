<script lang="ts">
  // A number, with its unit. Told once it has been typed, and put back inside
  // its bounds first; an emptied box keeps what was there.
  //
  // `live` is for a page with a Save bar: a number that will do is told as it
  // is typed too, or Save would still be off under the finger.

  import SettingRow from './SettingRow.svelte'

  let {
    label,
    hint,
    info,
    value,
    min,
    max,
    step = 1,
    unit,
    disabled = false,
    child = false,
    clearable = false,
    live = false,
    placeholder,
    onchange,
  }: {
    label: string
    hint?: string | null
    info?: string | null
    value: number | null
    min?: number
    max?: number
    step?: number | 'any'
    unit?: string
    disabled?: boolean
    child?: boolean
    /** An emptied box is an answer: none. */
    clearable?: boolean
    /** Told at each keystroke that leaves a number inside the bounds. */
    live?: boolean
    placeholder?: string
    onchange: (value: number | null) => unknown
  } = $props()

  const id = $props.id()

  function typing(e: Event & { currentTarget: HTMLInputElement }) {
    if (!live) return
    const box = e.currentTarget
    const typed = box.valueAsNumber
    const fits =
      typed >= (min ?? -Infinity) &&
      typed <= (max ?? Infinity) &&
      (step !== 1 || Number.isInteger(typed))
    if (fits) onchange(typed)
    else if (clearable && box.value === '' && !box.validity.badInput) onchange(null)
  }

  async function changed(e: Event & { currentTarget: HTMLInputElement }) {
    const box = e.currentTarget
    const typed = box.valueAsNumber
    if (Number.isFinite(typed)) {
      const whole = step === 1 ? Math.round(typed) : typed
      await onchange(Math.min(max ?? Infinity, Math.max(min ?? -Infinity, whole)))
    } else if (clearable && box.value === '') await onchange(null)
    box.value = value === null ? '' : String(value)
  }
</script>

<SettingRow {label} {hint} {info} for={id} hintId="{id}-hint" {disabled} {child}>
  <input
    {id}
    class="field set-number"
    type="number"
    inputmode={step === 1 ? 'numeric' : 'decimal'}
    aria-describedby={hint ? `${id}-hint` : undefined}
    {min}
    {max}
    {step}
    {disabled}
    {placeholder}
    value={value ?? ''}
    oninput={typing}
    onchange={changed}
  />
  {#if unit}<span class="set-unit">{unit}</span>{/if}
</SettingRow>
