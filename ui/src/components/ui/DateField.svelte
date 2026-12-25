<script lang="ts">
  // A day, said as people say it: "Today", "Fri, Dec 4". The one field for a
  // date in every app, in place of the browser's own, which writes 12/04/2026
  // with the operating system's icon and opens the operating system's calendar.
  //
  // Beside a pointer it opens a panel: a line to type in, which reads
  // "tomorrow", "next fri" and "dec 4" (`lib/ui/date-words.ts`), three quick
  // picks, and a month. On a phone the platform's own picker lies under it,
  // which a thumb already knows.
  //
  // `value` is `YYYY-MM-DD`, or empty for none. Anything else -- "March 12",
  // kept as a birthday by an import -- is shown as it is and is no day until
  // one is chosen. `onchange` runs once for a day that was chosen, never for a
  // year half typed. `class="field"` in a form, `class="field-quiet"` in a
  // pane of properties.

  import {
    addDays,
    addMonths,
    localeWeekStart,
    nextWeekday,
    startOfDay,
    todayIso,
  } from '../../lib/time'
  import { dateFormat, longDate } from '../../lib/format'
  import { dateFromWords, dayInWords } from '../../lib/ui/date-words'
  import { floating } from '../../lib/ui/floating'
  import { trapFocus } from '../../lib/ui/focus'
  import { phone } from '../../lib/phone/phone.svelte'
  import MiniMonth from './MiniMonth.svelte'
  import Icon from './Icon.svelte'

  let {
    value = $bindable(''),
    onchange,
    min,
    max,
    id,
    label,
    placeholder = 'Add a date',
    required = false,
    disabled = false,
    open = $bindable(false),
    class: kind = 'field',
  }: {
    value?: string | null
    onchange?: (iso: string) => unknown
    min?: string | null
    max?: string | null
    id?: string
    /** Its name for a screen reader, where no `<label for>` gives it one. */
    label?: string
    /** What it says with no date in it. */
    placeholder?: string
    /** A date that is always one: no Clear. */
    required?: boolean
    disabled?: boolean
    /** Whether the panel is out: a dialog that is only for a date opens it. */
    open?: boolean
    class?: string
  } = $props()

  const uid = $props.id()
  let trigger = $state<HTMLElement | null>(null)
  let typed = $state('')
  /** The day the arrows are on, which the line only says. */
  let stepped = $state('')
  /** The month on show, as a day in it. */
  let shown = $state(todayIso())

  /** The day it holds, or empty. */
  const iso = $derived(/^\d{4}-\d{2}-\d{2}$/.test(value ?? '') ? value! : '')
  const said = $derived(iso ? dayInWords(iso) : value || placeholder)

  const weekStart = localeWeekStart()
  const allowed = (iso: string) => (!min || iso >= min) && (!max || iso <= max)

  const picks = $derived.by(() => {
    const today = todayIso()
    return [
      { label: 'Today', iso: today },
      { label: 'Tomorrow', iso: addDays(today, 1) },
      { label: 'Next week', iso: nextWeekday(today, 1) },
    ].filter((p) => allowed(p.iso))
  })
  const read = $derived(stepped || (typed.trim() ? dateFromWords(typed, todayIso(), max) : null))
  const readable = $derived(!!read && allowed(read))

  $effect(() => {
    if (!open) return
    typed = ''
    stepped = ''
    shown = iso || (max && max < todayIso() ? max : todayIso())
  })
  $effect(() => {
    if (read) shown = read
  })

  /** Away, and the keyboard back on the button: by the time the panel has gone
   *  from the page there is nothing left to say where the keyboard was. */
  function close() {
    trigger?.focus()
    open = false
  }

  function set(next: string) {
    if (next && !allowed(next)) return
    close()
    if (next === (value ?? '')) return
    value = next
    onchange?.(next)
  }

  function onkeydown(e: KeyboardEvent) {
    // The panel has the keyboard while it is out: Escape is not also the
    // dialog's under it, nor a letter an app's shortcut.
    e.stopPropagation()
    if (e.key !== 'Escape') return
    e.preventDefault()
    close()
  }
  function ontype(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault()
      if (read && readable) set(read)
      return
    }
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
    e.preventDefault()
    const next = addDays(read ?? (iso || todayIso()), e.key === 'ArrowDown' ? 1 : -1)
    if (!allowed(next)) return
    stepped = next
    typed = dateFormat({ month: 'short', day: 'numeric', year: 'numeric' }).format(startOfDay(next))
  }
</script>

{#if phone.on}
  <span class="{kind} datefield" class:blank={!value} class:off={disabled}>
    <span class="said">{said}</span>
    <span class="mark"><Icon name="calendar" size={16} /></span>
    <input
      {id}
      type="date"
      aria-label={label}
      min={min ?? undefined}
      max={max ?? undefined}
      {required}
      {disabled}
      value={iso}
      onchange={(e) => {
        const next = e.currentTarget.value
        if (next && next < '1000') return
        // The picker has a Reset whatever the field says.
        if (!next && required) {
          e.currentTarget.value = iso
          return
        }
        value = next
        onchange?.(next)
      }}
    />
  </span>
{:else}
  <button
    bind:this={trigger}
    {id}
    type="button"
    class="{kind} datefield"
    class:blank={!value}
    class:out={open}
    {disabled}
    aria-label={label ? `${label}: ${iso ? longDate(iso) : said}` : undefined}
    aria-describedby={label ? undefined : `${uid}-said`}
    aria-haspopup="dialog"
    aria-expanded={open}
    onclick={() => (open = !open)}
  >
    <span class="said" id="{uid}-said">{said}</span>
    <span class="mark"><Icon name="calendar" size={14} /></span>
  </button>
  {#if open && trigger}
    <div
      class="datepanel frost"
      role="dialog"
      aria-label={label ?? 'Choose a date'}
      tabindex="-1"
      {onkeydown}
      use:floating={{ trigger, onaway: () => (open = false) }}
      use:trapFocus
    >
      <input
        class="field"
        type="text"
        placeholder="Type a date, like next fri"
        aria-label="Type a date"
        autocomplete="off"
        spellcheck="false"
        bind:value={typed}
        oninput={() => (stepped = '')}
        onkeydown={ontype}
      />
      {#if typed.trim()}
        <button class="read" type="button" disabled={!readable} onclick={() => read && set(read)}>
          {#if !read}Keep typing{:else if !readable}{longDate(read)} can’t be chosen here{:else}{longDate(
              read,
            )}{/if}
        </button>
      {:else if picks.length > 0 || (value && !required)}
        <div class="picks">
          {#each picks as p (p.label)}
            <button type="button" class:on={p.iso === iso} onclick={() => set(p.iso)}
              >{p.label}</button
            >
          {/each}
          {#if value && !required}
            <button type="button" class="clear" onclick={() => set('')}>Clear</button>
          {/if}
        </div>
      {/if}
      <MiniMonth
        anchor={shown}
        {weekStart}
        prevLabel="Earlier month"
        nextLabel="Later month"
        onstep={(n: number) => (shown = addMonths(shown, n))}
        ontitle={() => (shown = todayIso())}
        titleTitle="Back to this month"
        isOn={(day) => day === (read ?? iso)}
        isPickable={allowed}
        dayLabel={longDate}
        onpick={set}
        hideHeadings
      />
    </div>
  {/if}
{/if}

<style>
  .datefield {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    text-align: left;
  }
  .said {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .blank .said {
    color: var(--fg-faint);
  }
  .mark {
    flex: none;
    display: grid;
    color: var(--fg-faint);
  }
  /* In a pane of properties the words are the thing; the mark comes with the
     fill when it is pointed at, in room that was always there. */
  .datefield:global(.field-quiet) .mark {
    opacity: 0;
  }
  .datefield:global(.field-quiet):is(:hover, :focus-visible, .out) .mark {
    opacity: 1;
  }
  .datefield:global(.field-quiet).out {
    background: var(--bg-hover);
  }
  .datefield:disabled,
  .off {
    opacity: 0.45;
    cursor: default;
  }
  /* The platform's own, over the words and unseen: a tap anywhere on them is a
     tap on it. */
  .datefield > input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    padding: 0;
    border: 0;
    opacity: 0;
    -webkit-appearance: none;
    appearance: none;
  }
  .datefield:has(> input:focus-visible) {
    border-color: var(--accent);
  }

  .datepanel {
    position: fixed;
    z-index: 71;
    width: 264px;
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-lg);
  }
  .datepanel:focus {
    outline: none;
  }
  .datepanel > .field {
    height: var(--ctl);
  }
  .picks {
    display: flex;
    gap: 2px;
    margin: var(--sp-2) 0;
  }
  .picks button,
  .read {
    height: var(--ctl-sm);
    padding: 0 var(--sp-2);
    border-radius: var(--radius-pill);
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--fg-muted);
    white-space: nowrap;
  }
  .picks button:hover,
  .read:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .picks button.on {
    background: var(--bg-active);
    color: var(--fg);
  }
  .picks .clear {
    margin-left: auto;
    color: var(--fg-subtle);
  }
  .read {
    display: block;
    width: 100%;
    margin: var(--sp-2) 0;
    text-align: left;
    color: var(--fg);
  }
  .read:disabled {
    color: var(--fg-subtle);
    cursor: default;
  }
  /* The month at a size to choose from: the day chosen is the filled one, and
     today is in the accent's ink. */
  .datepanel :global(.minday) {
    justify-self: center;
    width: 32px;
    height: 30px;
    border-radius: var(--radius-pill);
    font-size: var(--text-sm);
  }
  .datepanel :global(.minday.today) {
    width: 32px;
    background: none;
    color: var(--accent);
  }
  .datepanel :global(.minday:disabled) {
    opacity: 0.35;
  }
  .datepanel :global(.minday.on) {
    background: var(--accent);
    color: var(--fg-on-accent);
  }
</style>
