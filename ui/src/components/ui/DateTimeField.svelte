<script lang="ts">
  // A day and a time of day, side by side: `DateField` and `TimeField` as one
  // value, `YYYY-MM-DDTHH:MM` in local time, or empty for none -- what
  // `toLocalInputValue` gives and `new Date()` reads.
  //
  // Choosing a day gives it `defaultTime` until a time is said. Today that may
  // be the wrong side of now: the next half hour where it has gone by, since a
  // reminder for this morning would ring at once, and `max` on the last day
  // there may be, for what has happened already. Taking the day away takes the
  // time with it, since an hour of no day is nothing.

  import { toLocalInputValue } from '../../lib/format'
  import { pad2, todayIso } from '../../lib/time'
  import DateField from './DateField.svelte'
  import TimeField from './TimeField.svelte'

  let {
    value = $bindable(''),
    onchange,
    min,
    max,
    id,
    label,
    placeholder,
    defaultTime = '09:00',
    step,
    required = false,
    disabled = false,
    class: kind = 'field',
  }: {
    value?: string | null
    onchange?: (local: string) => unknown
    /** The first and last moment it may be: only the day is held to them. */
    min?: string | null
    max?: string | null
    id?: string
    label?: string
    placeholder?: string
    defaultTime?: string
    step?: number
    required?: boolean
    disabled?: boolean
    class?: string
  } = $props()

  const day = $derived((value ?? '').slice(0, 10))
  const time = $derived((value ?? '').slice(11, 16))

  /** The time a day starts out with. */
  function firstTime(iso: string): string {
    if (max && iso === max.slice(0, 10)) return max.slice(11, 16) || defaultTime
    const now = toLocalInputValue(new Date()).slice(11, 16)
    if (iso !== todayIso() || defaultTime > now) return defaultTime
    const half = Math.ceil((Number(now.slice(0, 2)) * 60 + Number(now.slice(3)) + 1) / 30) * 30
    if (half >= 24 * 60) return '23:59'
    return `${pad2(Math.floor(half / 60))}:${pad2(half % 60)}`
  }

  function set(next: string) {
    if (next === (value ?? '')) return
    value = next
    onchange?.(next)
  }
</script>

<div class="datetime">
  <DateField
    class={kind}
    {id}
    {label}
    {placeholder}
    {required}
    {disabled}
    min={min?.slice(0, 10)}
    max={max?.slice(0, 10)}
    value={day}
    onchange={(iso: string) => set(iso ? `${iso}T${time || firstTime(iso)}` : '')}
  />
  <TimeField
    class={kind}
    label={label ? `${label}, time` : 'Time'}
    {step}
    required
    disabled={disabled || !day}
    value={time}
    onchange={(hhmm) => day && set(`${day}T${hhmm}`)}
  />
</div>

<style>
  .datetime {
    display: grid;
    grid-template-columns: minmax(0, 1.5fr) minmax(84px, 1fr);
    gap: var(--sp-2);
    min-width: 0;
  }
</style>
