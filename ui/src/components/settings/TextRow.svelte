<script lang="ts">
  // Words. `onchange` is told once they are typed (on leaving the box, or
  // Enter in a one-line one); a page with a Save of its own uses `oninput`.

  import type { FullAutoFill, HTMLInputAttributes } from 'svelte/elements'
  import SettingRow from './SettingRow.svelte'

  let {
    label,
    hint,
    info,
    value,
    type = 'text',
    lines = 1,
    placeholder,
    maxlength,
    autocomplete = 'off',
    autocapitalize,
    enterkeyhint,
    disabled = false,
    child = false,
    inline = false,
    onchange,
    oninput,
  }: {
    label: string
    hint?: string | null
    info?: string | null
    value: string
    type?: 'text' | 'email' | 'url' | 'date' | 'time'
    /** More than one is a box of that many lines. */
    lines?: number
    placeholder?: string
    maxlength?: number
    autocomplete?: FullAutoFill
    /** What a phone's keyboard does: capitals, and what its Return key says. */
    autocapitalize?: HTMLInputAttributes['autocapitalize']
    enterkeyhint?: HTMLInputAttributes['enterkeyhint']
    disabled?: boolean
    child?: boolean
    /** Beside its name rather than under it: a date, a time, a short word. */
    inline?: boolean
    onchange?: (value: string) => unknown
    oninput?: (value: string) => unknown
  } = $props()

  const id = $props.id()
  const describedby = $derived(hint ? `${id}-hint` : undefined)
</script>

<SettingRow
  {label}
  {hint}
  {info}
  for={id}
  hintId="{id}-hint"
  {disabled}
  {child}
  stack={!inline && type !== 'date' && type !== 'time'}
>
  {#if lines > 1}
    <textarea
      {id}
      class="field"
      rows={lines}
      aria-describedby={describedby}
      {placeholder}
      {maxlength}
      {disabled}
      {value}
      oninput={(e) => oninput?.(e.currentTarget.value)}
      onchange={(e) => onchange?.(e.currentTarget.value)}
    ></textarea>
  {:else}
    <input
      {id}
      class="field"
      {type}
      aria-describedby={describedby}
      {placeholder}
      {maxlength}
      {autocomplete}
      {autocapitalize}
      {enterkeyhint}
      spellcheck="false"
      {disabled}
      {value}
      oninput={(e) => oninput?.(e.currentTarget.value)}
      onchange={(e) => onchange?.(e.currentTarget.value)}
    />
  {/if}
</SettingRow>
