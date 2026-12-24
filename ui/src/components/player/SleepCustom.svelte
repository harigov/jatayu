<script lang="ts">
  // The sleep timer's "Custom…": a number of minutes, and when that is. The
  // menu offers the usual lengths (`sleep.svelte.ts`); this is for the rest.
  // Shown while `sleep.asking`, from `PlayerHost`, so the player's panel and
  // the Listen pill raise the same one.

  import { focusOnMount } from '../../lib/ui/focus'
  import { timeOfDay } from '../../lib/format'
  import { SLEEP_MAX_MINUTES, minutesLabel, sleep } from '../../lib/player/sleep.svelte'
  import Sheet from '../ui/Sheet.svelte'

  let minutes = $state<number | null>(20)

  const valid = $derived(
    minutes !== null && Number.isFinite(minutes) && minutes >= 1 && minutes <= SLEEP_MAX_MINUTES,
  )
  const when = $derived(
    valid ? timeOfDay(new Date(Date.now() + Math.round(minutes!) * 60_000)) : '',
  )

  function start(e?: SubmitEvent) {
    e?.preventDefault()
    if (!valid) return
    sleep.set(minutes!)
    sleep.asking = false
  }

  function close() {
    sleep.asking = false
  }
</script>

<Sheet title="Stop playing in" label="Sleep timer" onclose={close} onsubmit={() => start()}>
  <form id="sleep-custom" onsubmit={start}>
    <label class="amount">
      <input
        type="number"
        inputmode="numeric"
        min="1"
        max={SLEEP_MAX_MINUTES}
        step="1"
        aria-label="Minutes"
        bind:value={minutes}
        use:focusOnMount
      />
      <span>minutes</span>
    </label>
    <p class="hint">
      {valid
        ? `${minutesLabel(Math.round(minutes!))}, at about ${when}.`
        : `Between a minute and ${minutesLabel(SLEEP_MAX_MINUTES)}.`}
    </p>
  </form>

  {#snippet footer()}
    <span class="spacer"></span>
    <button type="button" class="btn" onclick={close}>Cancel</button>
    <button type="submit" class="btn btn-primary" form="sleep-custom" disabled={!valid}
      >Start</button
    >
  {/snippet}
</Sheet>

<style>
  .amount {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin: 0 0 var(--sp-1);
    color: var(--fg-muted);
  }
  input {
    width: 7em;
    height: var(--ctl-lg);
    padding: 0 var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
    color: var(--fg);
    font-size: var(--text-base);
    font-variant-numeric: tabular-nums;
  }
  input:focus {
    outline: none;
    border-color: var(--accent);
  }
</style>
