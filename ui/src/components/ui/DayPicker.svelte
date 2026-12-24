<script lang="ts" generics="D extends string | number">
  // The days of the week, any number of them picked: seven circles, filled the
  // way a tick box is once chosen. For whatever happens on some days and not
  // others -- a brief, a repeat, a medicine, a limit.

  import type { WeekDay } from '../../lib/ui/week'

  interface Props {
    /** The seven, in the order they are drawn: `NUMBERED_WEEK`, `LETTERED_WEEK`. */
    week: readonly WeekDay<D>[]
    picked: readonly D[]
    ontoggle: (day: D) => void
    /** What the group is read out as, or the id of the words that say so. */
    label?: string
    labelledby?: string
    disabled?: boolean
    /** A day that cannot be let go of: shown picked, and not pressable. */
    keeps?: (day: D) => boolean
  }

  let {
    week,
    picked,
    ontoggle,
    label = 'Days of the week',
    labelledby,
    disabled = false,
    keeps,
  }: Props = $props()
</script>

<div
  class="daypicker"
  role="group"
  aria-label={labelledby ? undefined : label}
  aria-labelledby={labelledby}
>
  {#each week as day (day.value)}
    {@const on = picked.includes(day.value)}
    <button
      type="button"
      class:on
      class:kept={on && keeps?.(day.value)}
      aria-pressed={on}
      aria-label={day.name}
      disabled={disabled || (on && keeps?.(day.value))}
      onclick={() => ontoggle(day.value)}>{day.name.charAt(0)}</button
    >
  {/each}
</div>

<style>
  .daypicker {
    display: flex;
    gap: var(--sp-1);
  }
  button {
    flex: none;
    width: var(--ctl-sm);
    height: var(--ctl-sm);
    border-radius: 50%;
    background: var(--bg-hover);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 500;
    transition:
      background var(--fast) var(--ease),
      color var(--fast) var(--ease);
  }
  button:hover:not(:disabled) {
    background: var(--bg-active);
    color: var(--fg);
  }
  button.on,
  button.on:hover:not(:disabled) {
    background: var(--accent);
    color: var(--fg-on-accent);
  }
  button:disabled {
    cursor: default;
    opacity: 0.5;
  }
  button.kept {
    opacity: 1;
  }

  /* A phone: seven that a finger can hit, sharing the line. */
  :global([data-phone]) .daypicker {
    justify-content: space-between;
    width: 100%;
    max-width: 340px;
  }
  :global([data-phone]) button {
    width: 40px;
    height: 40px;
    font-size: var(--text-sm);
  }
  :global([data-phone] .set-row > .set-control:has(> .daypicker)) {
    flex: 1 1 100%;
  }
</style>
