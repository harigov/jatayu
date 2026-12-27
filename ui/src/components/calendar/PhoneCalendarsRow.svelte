<script lang="ts">
  // The calendars on this phone as one row: how many are in Jatayu, and the
  // way to choose them, in a dialog. Used after pairing and in Settings. Draws
  // nothing where the phone has none to offer.

  import { calendar } from '../../lib/calendar/calendar.svelte'
  import { plural } from '../../lib/format'
  import type { PhoneCalendarPicker } from '../../lib/phone/phone-calendars.svelte'
  import { handheld } from '../../lib/platform'
  import { portal } from '../../lib/ui/portal'
  import ActionRow from '../settings/ActionRow.svelte'
  import Sheet from '../ui/Sheet.svelte'
  import PhoneCalendarList from './PhoneCalendarList.svelte'

  let {
    picker,
    setting = false,
  }: {
    picker: PhoneCalendarPicker
    /** A row of a Settings card. */
    setting?: boolean
  } = $props()

  let open = $state(false)
  const device = handheld()

  const said = $derived(
    picker.chosen > 0
      ? `${plural(picker.chosen, 'calendar')} added.${picker.turnedOnCalendar ? ' Calendar is now on.' : ''}`
      : 'Jatayu shows their events and never changes them.',
  )

  async function choose() {
    open = true
    await calendar.start()
    // Read again, so that boxes checked and then cancelled are not kept.
    await picker.load()
    // The person has just said what for.
    if (picker.status?.access === 'ask') await picker.allow()
  }

  async function save() {
    if (await picker.save()) open = false
  }
</script>

{#if picker.available}
  {#if setting}
    <ActionRow label="Calendars" hint={said} button="Choose…" onclick={choose} />
  {:else}
    <div class="calendars">
      <p class="title">Calendars on this {device}</p>
      <p>{said}</p>
      <button type="button" class="btn btn-outline" onclick={() => void choose()}>Choose…</button>
    </div>
  {/if}
{/if}

{#if open}
  <!-- Over the window: this row can stand inside another dialog, which would
       hold this one inside itself. -->
  <div class="over" use:portal>
    <Sheet title="Calendars on this {device}" onclose={() => (open = false)}>
      {#if picker.status?.access === 'ask'}
        <p class="hint">
          Choose calendars, then allow Jatayu to read them when your {device} asks. It never changes them.
        </p>
      {/if}
      <PhoneCalendarList {picker} />
      {#if picker.error}<p class="problem" role="alert">{picker.error}</p>{/if}
      {#snippet footer()}
        <span class="spacer"></span>
        <button type="button" class="btn" onclick={() => (open = false)}>Cancel</button>
        {#if picker.status?.access === 'ask'}
          <button
            type="button"
            class="btn btn-primary"
            disabled={picker.busy}
            onclick={() => void picker.allow()}>Choose calendars</button
          >
        {:else if picker.status?.access === 'granted'}
          <button
            type="button"
            class="btn btn-primary"
            disabled={picker.busy || (picker.checked.length === 0 && picker.chosen === 0)}
            onclick={() => void save()}>{picker.busy ? 'Saving…' : 'Save'}</button
          >
        {/if}
      {/snippet}
    </Sheet>
  </div>
{/if}

<style>
  .calendars {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-2);
    padding: var(--sp-4);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--card);
  }
  /* A layer of its own, so that its scrim is over a dialog under it too. */
  .over {
    position: relative;
    z-index: 71;
  }
  p {
    margin: 0;
  }
  .title {
    font-weight: 600;
  }
  .problem {
    margin-top: var(--sp-3);
    color: var(--danger);
  }
  :global([data-phone]) .calendars .btn {
    min-height: 44px;
  }
</style>
