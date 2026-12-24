<script lang="ts">
  // "Later today, this evening, tomorrow, this weekend, next week, or pick
  // a date and time" -- the small picker `h` opens. The fixed choices come
  // from `mail.ts`'s `snoozeChoices`, pure and tested; this component only
  // draws them (and lets 1-5 pick one without the mouse) and reads a date
  // and time for the custom choice.

  import { focusOnMount } from '../../lib/ui/focus'
  import { isTyping } from '../../lib/ui/keys'
  import Sheet from '../ui/Sheet.svelte'
  import { mail } from '../../lib/mail/mail.svelte'
  import { customSnoozeInstant, earliestSnoozeDate, weekdayAndTime } from '../../lib/mail/mail'

  let { onchoose, oncancel }: { onchoose: (at: Date) => void; oncancel: () => void } = $props()

  // Called from the template rather than cached in a `const`: `mail.ts`'s
  // own doc on `snoozeChoices` warns that a fixed instant baked in at load
  // time would drift false, and a `const` read once here at mount was
  // exactly that -- correct the moment the sheet opened, quietly wrong (a
  // dropped "Later today", a stale "in 3 hours") the longer it stayed open.

  let customDate = $state('')
  let customTime = $state('08:00')

  function pickCustom() {
    if (!customDate) return
    onchoose(customSnoozeInstant(customDate, customTime))
  }

  /** 1-5 picks a preset while the picker is open -- the digit matching
   *  whichever row that number is, top to bottom, same as the row order
   *  `mail.snoozeOptions()` already draws. Guarded by `isTyping` the same
   *  way `MailQuickReplies.svelte` guards its own digit shortcut: the date
   *  and time fields below are typed into with digits too, and a global
   *  `keydown` would otherwise steal every one of them. */
  function onKeydown(e: KeyboardEvent) {
    if (isTyping(e.target)) return
    const n = Number(e.key)
    if (!Number.isInteger(n) || n < 1 || n > 5) return
    const choice = mail.snoozeOptions()[n - 1]
    if (choice) onchoose(choice.at)
  }
</script>

<svelte:window onkeydown={onKeydown} />

<Sheet
  title="Snooze until…"
  label="Snooze this conversation"
  onclose={oncancel}
  onsubmit={pickCustom}
>
  <div class="choices">
    {#each mail.snoozeOptions() as choice, i (choice.key)}
      <button class="choice" use:focusOnMount={i === 0} onclick={() => onchoose(choice.at)}>
        <span class="name"><kbd aria-hidden="true">{i + 1}</kbd>{choice.label}</span>
        <span class="when">{weekdayAndTime(choice.at.toISOString())}</span>
      </button>
    {/each}
  </div>
  <div class="custom">
    <!-- Never today: today's 8am may already be behind `now`, which would
         release the thread almost immediately -- `snoozeChoices`'s own
         "Later today" is what picking "later, today" means instead. -->
    <input type="date" bind:value={customDate} min={earliestSnoozeDate()} aria-label="Date" />
    <input type="time" bind:value={customTime} aria-label="Time" />
  </div>

  {#snippet footer()}
    <span class="hint">Only in Jatayu. Other mail apps still show it.</span>
    <span class="spacer"></span>
    <button class="btn" onclick={oncancel}>Cancel</button>
    <button class="btn btn-primary" disabled={!customDate} onclick={pickCustom}>Snooze</button>
  {/snippet}
</Sheet>

<style>
  .choices {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .choice {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    text-align: left;
  }
  .choice:hover {
    background: var(--bg-hover);
  }
  .name {
    display: inline-flex;
    align-items: baseline;
    gap: var(--sp-2);
  }
  /* The digit that picks the row, quiet; a phone has no keyboard for it. */
  kbd {
    min-width: 1ch;
    font: inherit;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  :global([data-phone]) kbd {
    display: none;
  }
  .when {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .custom {
    display: flex;
    gap: var(--sp-2);
    margin-top: var(--sp-3);
    padding-top: var(--sp-3);
    border-top: 1px solid var(--border);
  }
  .custom input {
    flex: 1;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: 6px var(--sp-2);
    background: var(--bg-raised);
    color: var(--fg);
  }
  .custom input[type='time'] {
    flex: none;
    width: 6.5em;
  }

  /* ── On a phone ─────────────────────────────────────────────────────
     Rows to tap, and the date on a line of its own above the time: side by
     side they were wider than the sheet. */
  :global([data-phone]) .choice {
    min-height: 48px;
    padding: 0 var(--sp-3);
  }
  :global([data-phone]) .custom {
    flex-wrap: wrap;
  }
  :global([data-phone]) .custom input {
    min-height: 44px;
    min-width: 0;
    font-size: var(--text-md);
  }
  :global([data-phone]) .custom input[type='date'] {
    flex: 1 1 100%;
  }
  :global([data-phone]) .custom input[type='time'] {
    flex: 1;
    width: auto;
  }
</style>
